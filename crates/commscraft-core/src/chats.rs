//! Conversation operations shared by the messenger view and the MCP server.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::{json, Value};

use crate::adapters::{discord::DiscordClient, matrix::MatrixClient, slack::SlackClient};
use crate::bus::CommsEngine;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, Channel};
use crate::store::chats::{self_id_key, ChatLine};

/// Platforms whose channel list and history can be read back.
pub const SYNCED_KINDS: [AdapterKind; 3] = [
    AdapterKind::Discord,
    AdapterKind::Slack,
    AdapterKind::Matrix,
];

pub fn can_sync(engine: &CommsEngine, adapter: AdapterKind) -> bool {
    match adapter {
        AdapterKind::Discord => engine.config.discord_token.is_some(),
        AdapterKind::Slack => engine.config.slack_bot_token.is_some(),
        AdapterKind::Matrix => {
            engine.config.matrix_homeserver.is_some() && engine.config.matrix_access_token.is_some()
        }
        _ => false,
    }
}

/// Fetch channel names so the UI never shows a raw id. Returns how many were stored.
pub async fn sync(engine: &CommsEngine, adapter: AdapterKind) -> CommsResult<usize> {
    match adapter {
        AdapterKind::Discord => sync_discord(engine).await,
        AdapterKind::Slack => {
            let client = SlackClient::from_config(&engine.config)?;
            let channels = client.list_channels(200).await?;
            for (i, c) in channels.iter().enumerate() {
                let pos = i64::try_from(i).unwrap_or(0);
                engine
                    .store
                    .upsert_chat(adapter, &c.id, &c.name, "Slack", pos)?;
            }
            Ok(channels.len())
        }
        AdapterKind::Matrix => sync_matrix(engine).await,
        other => Err(CommsError::NotImplemented(format!(
            "{} has no channel list; conversations appear when a message arrives",
            other.as_str()
        ))),
    }
}

async fn sync_matrix(engine: &CommsEngine) -> CommsResult<usize> {
    let client = MatrixClient::from_config(&engine.config)?;
    let _ = own_matrix_id(engine, &client).await?;
    let rooms = client.joined_rooms().await?;
    for (i, room_id) in rooms.iter().enumerate() {
        let name = client
            .room_name(room_id)
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| room_id.clone());
        let pos = i64::try_from(i).unwrap_or(0);
        engine
            .store
            .upsert_chat(AdapterKind::Matrix, room_id, &name, "Matrix", pos)?;
    }
    Ok(rooms.len())
}

async fn own_matrix_id(engine: &CommsEngine, client: &MatrixClient) -> CommsResult<String> {
    let key = self_id_key(AdapterKind::Matrix);
    if let Some(id) = engine.store.get_setting(&key)?.filter(|s| !s.is_empty()) {
        return Ok(id);
    }
    let me = client.whoami().await?;
    let id = me
        .get("user_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    engine.store.set_setting(&key, &id)?;
    Ok(id)
}

async fn sync_discord(engine: &CommsEngine) -> CommsResult<usize> {
    let client = DiscordClient::from_config(&engine.config)?;
    own_discord_id(engine, &client).await?;
    let guilds = client.list_guilds().await?;
    let mut stored = 0;
    for g in guilds.as_array().into_iter().flatten() {
        let (Some(id), Some(guild)) = (
            g.get("id").and_then(Value::as_str),
            g.get("name").and_then(Value::as_str),
        ) else {
            continue;
        };
        let channels = client.list_channels(id).await?;
        let categories: HashMap<&str, &Channel> = channels
            .iter()
            .filter(|c| c.kind == "category")
            .map(|c| (c.id.as_str(), c))
            .collect();
        for c in &channels {
            if !matches!(c.kind.as_str(), "text" | "announcement") {
                continue;
            }
            let category = c.parent_id.as_deref().and_then(|p| categories.get(p));
            let group = match category {
                Some(cat) => format!("{guild} / {}", cat.name),
                None => guild.to_string(),
            };
            engine
                .store
                .upsert_chat(AdapterKind::Discord, &c.id, &c.name, &group, c.position)?;
            stored += 1;
        }
    }
    Ok(stored)
}

/// The bot's own account id, remembered so its messages can be told apart.
async fn own_discord_id(engine: &CommsEngine, client: &DiscordClient) -> CommsResult<String> {
    let key = self_id_key(AdapterKind::Discord);
    if let Some(id) = engine.store.get_setting(&key)?.filter(|s| !s.is_empty()) {
        return Ok(id);
    }
    let me = client.get_me().await?;
    let id = me
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    engine.store.set_setting(&key, &id)?;
    Ok(id)
}

/// Load a conversation, oldest message first. The second value explains why only the local
/// copy is shown, when the platform could not be asked.
pub async fn history(
    engine: &CommsEngine,
    adapter: AdapterKind,
    channel_id: &str,
    limit: usize,
) -> CommsResult<(Vec<ChatLine>, Option<String>)> {
    if can_sync(engine, adapter) {
        match remote_history(engine, adapter, channel_id, limit).await {
            Ok(lines) => return Ok((lines, None)),
            Err(e) => {
                let lines = engine.store.local_timeline(adapter, channel_id, limit)?;
                return Ok((lines, Some(e.to_string())));
            }
        }
    }
    Ok((
        engine.store.local_timeline(adapter, channel_id, limit)?,
        None,
    ))
}

async fn remote_history(
    engine: &CommsEngine,
    adapter: AdapterKind,
    channel_id: &str,
    limit: usize,
) -> CommsResult<Vec<ChatLine>> {
    let mut lines = match adapter {
        AdapterKind::Discord => {
            let client = DiscordClient::from_config(&engine.config)?;
            let own = own_discord_id(engine, &client).await?;
            client.get_chat_lines(channel_id, limit, &own).await?
        }
        AdapterKind::Matrix => {
            let client = MatrixClient::from_config(&engine.config)?;
            let own = own_matrix_id(engine, &client).await.unwrap_or_default();
            client
                .room_messages(channel_id, limit)
                .await?
                .into_iter()
                .map(|m| {
                    let at = m
                        .timestamp
                        .parse::<i64>()
                        .ok()
                        .and_then(DateTime::<Utc>::from_timestamp_millis)
                        .map(|t| t.to_rfc3339())
                        .unwrap_or_default();
                    let mine = !own.is_empty() && m.author == own;
                    ChatLine {
                        at,
                        id: m.id,
                        author: m.author,
                        text: m.content,
                        mine,
                        error: None,
                    }
                })
                .collect()
        }
        _ => SlackClient::from_config(&engine.config)?
            .conversations_history(channel_id, limit)
            .await?
            .into_iter()
            .map(|m| ChatLine {
                at: slack_time(&m.timestamp),
                id: m.id,
                author: m.author,
                text: m.content,
                mine: false,
                error: None,
            })
            .collect(),
    };
    lines.reverse();
    Ok(lines)
}

/// Slack timestamps are Unix seconds with a fraction, for example `1700000000.000100`.
pub fn slack_time(ts: &str) -> String {
    ts.split('.')
        .next()
        .and_then(|s| s.parse::<i64>().ok())
        .and_then(|s| DateTime::<Utc>::from_timestamp(s, 0))
        .map(|t| t.to_rfc3339())
        .unwrap_or_default()
}

pub async fn dispatch_chats(
    engine: &CommsEngine,
    operation: &str,
    p: &Value,
) -> Option<CommsResult<Value>> {
    match operation {
        "chat_list" => Some(engine.store.list_chats().map(|chats| {
            let unread: i64 = chats.iter().map(|c| c.unread).sum();
            json!({ "success": true, "count": chats.len(), "unread": unread, "chats": chats })
        })),
        "chat_sync" => Some(op_sync(engine).await),
        "chat_history" => Some(op_history(engine, p).await),
        "chat_mark_read" => Some(chat_args(p).and_then(|(adapter, id)| {
            engine.store.mark_chat_read(adapter, &id)?;
            Ok(json!({ "success": true }))
        })),
        _ => None,
    }
}

async fn op_sync(engine: &CommsEngine) -> CommsResult<Value> {
    let mut synced = Vec::new();
    let mut errors = Vec::new();
    for kind in SYNCED_KINDS {
        if !can_sync(engine, kind) {
            continue;
        }
        match sync(engine, kind).await {
            Ok(n) => synced.push(json!({ "adapter": kind, "channels": n })),
            Err(e) => errors.push(format!("{}: {e}", kind.as_str())),
        }
    }
    Ok(json!({
        "success": errors.is_empty(),
        "synced": synced,
        "error": errors.join("; "),
    }))
}

async fn op_history(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let (adapter, id) = chat_args(p)?;
    let limit = p
        .get("limit")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(50)
        .clamp(1, 100);
    let (lines, offline) = history(engine, adapter, &id, limit).await?;
    Ok(json!({ "success": true, "count": lines.len(), "lines": lines, "offline": offline }))
}

fn chat_args(p: &Value) -> CommsResult<(AdapterKind, String)> {
    let get = |key: &str| {
        p.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| CommsError::InvalidInput(format!("missing required string '{key}'")))
    };
    Ok((get("adapter")?.parse()?, get("channel_id")?.to_string()))
}
