use std::time::Duration;

use reqwest::{Client, Method};
use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, Channel, Message};
use crate::store::chats::ChatLine;

#[derive(Debug, Clone)]
pub struct DiscordClient {
    http: Client,
    api_base: String,
    token: String,
}

impl DiscordClient {
    pub fn new(token: impl Into<String>, api_base: impl Into<String>) -> CommsResult<Self> {
        let tok = token.into();
        if tok.trim().is_empty() {
            return Err(CommsError::NotConfigured(
                "DISCORD_BOT_TOKEN is not set".to_string(),
            ));
        }
        let http = Client::builder().timeout(Duration::from_secs(20)).build()?;
        Ok(Self {
            http,
            api_base: api_base.into().trim_end_matches('/').to_string(),
            token: tok,
        })
    }

    pub fn from_config(cfg: &CommsConfig) -> CommsResult<Self> {
        let token = cfg.discord_token.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("DISCORD_BOT_TOKEN is not configured".to_string())
        })?;
        Self::new(token, &cfg.discord_api_base)
    }

    async fn request(&self, method: Method, path: &str, body: Option<Value>) -> CommsResult<Value> {
        let url = format!("{}{}", self.api_base, path);
        let mut req = self
            .http
            .request(method, &url)
            .header("Authorization", format!("Bot {}", self.token))
            .header("User-Agent", "commscraft/0.1 (Pure-Rust ArtCraft)");
        if let Some(payload) = body {
            req = req.json(&payload);
        }
        let resp = req.send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if status.as_u16() == 429 {
            return Err(CommsError::RateLimited(format!(
                "Discord 429 on {path}: {text}"
            )));
        }
        if !status.is_success() {
            return Err(CommsError::Http(format!(
                "Discord HTTP {} on {path}: {text}",
                status.as_u16()
            )));
        }
        if text.trim().is_empty() {
            return Ok(json!({ "ok": true }));
        }
        Ok(serde_json::from_str(&text)?)
    }

    pub async fn get_me(&self) -> CommsResult<Value> {
        self.request(Method::GET, "/users/@me", None).await
    }

    pub async fn list_guilds(&self) -> CommsResult<Value> {
        self.request(Method::GET, "/users/@me/guilds", None).await
    }

    pub async fn list_channels(&self, guild_id: &str) -> CommsResult<Vec<Channel>> {
        validate_snowflake("guild_id", guild_id)?;
        let val = self
            .request(Method::GET, &format!("/guilds/{guild_id}/channels"), None)
            .await?;
        let arr = val.as_array().cloned().unwrap_or_default();
        Ok(arr
            .into_iter()
            .map(|c| Channel {
                id: str_field(&c, "id"),
                adapter: AdapterKind::Discord,
                name: str_field(&c, "name"),
                kind: channel_type_label(c.get("type").and_then(Value::as_u64).unwrap_or(0))
                    .to_string(),
                parent_id: c
                    .get("parent_id")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                topic: c.get("topic").and_then(Value::as_str).map(str::to_string),
                position: c.get("position").and_then(Value::as_i64).unwrap_or(0),
            })
            .collect())
    }

    pub async fn channel_tree(&self, guild_id: &str) -> CommsResult<Value> {
        let channels = self.list_channels(guild_id).await?;
        let mut categories: Vec<Value> = Vec::new();
        let mut uncategorized: Vec<Value> = Vec::new();
        for ch in &channels {
            if ch.kind == "category" {
                let children: Vec<&Channel> = channels
                    .iter()
                    .filter(|c| c.parent_id.as_deref() == Some(ch.id.as_str()))
                    .collect();
                categories.push(json!({
                    "id": ch.id,
                    "name": ch.name,
                    "channels": children,
                }));
            } else if ch.parent_id.is_none() {
                uncategorized.push(serde_json::to_value(ch)?);
            }
        }
        Ok(json!({
            "guild_id": guild_id,
            "categories": categories,
            "uncategorized": uncategorized,
            "total": channels.len(),
        }))
    }

    pub async fn get_messages(&self, channel_id: &str, limit: usize) -> CommsResult<Vec<Message>> {
        validate_snowflake("channel_id", channel_id)?;
        let lim = limit.clamp(1, 100);
        let val = self
            .request(
                Method::GET,
                &format!("/channels/{channel_id}/messages?limit={lim}"),
                None,
            )
            .await?;
        let arr = val.as_array().cloned().unwrap_or_default();
        Ok(arr
            .into_iter()
            .map(|m| Message {
                id: str_field(&m, "id"),
                adapter: AdapterKind::Discord,
                channel_id: channel_id.to_string(),
                author: m
                    .get("author")
                    .and_then(|a| a.get("username"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                content: message_text(&m),
                timestamp: str_field(&m, "timestamp"),
                thread_id: m
                    .get("thread")
                    .and_then(|t| t.get("id"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
            })
            .collect())
    }

    /// Recent messages for display, newest first. `own_id` marks the bot's own messages.
    pub async fn get_chat_lines(
        &self,
        channel_id: &str,
        limit: usize,
        own_id: &str,
    ) -> CommsResult<Vec<ChatLine>> {
        validate_snowflake("channel_id", channel_id)?;
        let val = self
            .request(
                Method::GET,
                &format!(
                    "/channels/{channel_id}/messages?limit={}",
                    limit.clamp(1, 100)
                ),
                None,
            )
            .await?;
        Ok(val
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| {
                let author = m.get("author").unwrap_or(&Value::Null);
                ChatLine {
                    id: str_field(m, "id"),
                    author: str_field(author, "username"),
                    text: message_text(m),
                    at: str_field(m, "timestamp"),
                    mine: !own_id.is_empty() && str_field(author, "id") == own_id,
                    error: None,
                }
            })
            .collect())
    }

    pub async fn get_message_text(
        &self,
        channel_id: &str,
        message_id: &str,
    ) -> CommsResult<String> {
        validate_snowflake("channel_id", channel_id)?;
        validate_snowflake("message_id", message_id)?;
        let m = self
            .request(
                Method::GET,
                &format!("/channels/{channel_id}/messages/{message_id}"),
                None,
            )
            .await?;
        Ok(message_text(&m))
    }

    pub async fn send_message(
        &self,
        channel_id: &str,
        content: &str,
        embed: Option<Value>,
    ) -> CommsResult<Value> {
        validate_snowflake("channel_id", channel_id)?;
        let mut payload = json!({});
        if !content.is_empty() {
            payload["content"] = json!(content);
        }
        if let Some(em) = embed {
            payload["embeds"] = json!([em]);
        }
        self.request(
            Method::POST,
            &format!("/channels/{channel_id}/messages"),
            Some(payload),
        )
        .await
    }

    pub async fn edit_message(
        &self,
        channel_id: &str,
        message_id: &str,
        content: &str,
    ) -> CommsResult<Value> {
        validate_snowflake("channel_id", channel_id)?;
        validate_snowflake("message_id", message_id)?;
        self.request(
            Method::PATCH,
            &format!("/channels/{channel_id}/messages/{message_id}"),
            Some(json!({ "content": content })),
        )
        .await
    }

    pub async fn delete_message(&self, channel_id: &str, message_id: &str) -> CommsResult<Value> {
        validate_snowflake("channel_id", channel_id)?;
        validate_snowflake("message_id", message_id)?;
        self.request(
            Method::DELETE,
            &format!("/channels/{channel_id}/messages/{message_id}"),
            None,
        )
        .await
    }

    pub async fn get_pins(&self, channel_id: &str) -> CommsResult<Value> {
        validate_snowflake("channel_id", channel_id)?;
        self.request(Method::GET, &format!("/channels/{channel_id}/pins"), None)
            .await
    }

    pub async fn pin_message(&self, channel_id: &str, message_id: &str) -> CommsResult<Value> {
        validate_snowflake("channel_id", channel_id)?;
        validate_snowflake("message_id", message_id)?;
        self.request(
            Method::PUT,
            &format!("/channels/{channel_id}/pins/{message_id}"),
            None,
        )
        .await
    }

    pub async fn unpin_message(&self, channel_id: &str, message_id: &str) -> CommsResult<Value> {
        validate_snowflake("channel_id", channel_id)?;
        validate_snowflake("message_id", message_id)?;
        self.request(
            Method::DELETE,
            &format!("/channels/{channel_id}/pins/{message_id}"),
            None,
        )
        .await
    }

    pub async fn add_reaction(
        &self,
        channel_id: &str,
        message_id: &str,
        emoji: &str,
    ) -> CommsResult<Value> {
        validate_snowflake("channel_id", channel_id)?;
        validate_snowflake("message_id", message_id)?;
        let encoded = percent_encode_emoji(emoji);
        self.request(
            Method::PUT,
            &format!("/channels/{channel_id}/messages/{message_id}/reactions/{encoded}/@me"),
            None,
        )
        .await
    }

    pub async fn list_active_threads(&self, guild_id: &str) -> CommsResult<Value> {
        validate_snowflake("guild_id", guild_id)?;
        self.request(
            Method::GET,
            &format!("/guilds/{guild_id}/threads/active"),
            None,
        )
        .await
    }

    pub async fn create_thread_from_message(
        &self,
        channel_id: &str,
        message_id: &str,
        name: &str,
    ) -> CommsResult<Value> {
        validate_snowflake("channel_id", channel_id)?;
        validate_snowflake("message_id", message_id)?;
        self.request(
            Method::POST,
            &format!("/channels/{channel_id}/messages/{message_id}/threads"),
            Some(json!({ "name": name, "auto_archive_duration": 1440 })),
        )
        .await
    }

    pub async fn create_forum_post(
        &self,
        forum_channel_id: &str,
        title: &str,
        content: &str,
    ) -> CommsResult<Value> {
        validate_snowflake("forum_channel_id", forum_channel_id)?;
        self.request(
            Method::POST,
            &format!("/channels/{forum_channel_id}/threads"),
            Some(json!({
                "name": title,
                "message": { "content": content }
            })),
        )
        .await
    }

    pub async fn list_roles(&self, guild_id: &str) -> CommsResult<Value> {
        validate_snowflake("guild_id", guild_id)?;
        self.request(Method::GET, &format!("/guilds/{guild_id}/roles"), None)
            .await
    }

    pub async fn set_permission_overwrite(
        &self,
        channel_id: &str,
        overwrite_id: &str,
        overwrite_type: u8,
        allow: &str,
        deny: &str,
    ) -> CommsResult<Value> {
        validate_snowflake("channel_id", channel_id)?;
        validate_snowflake("overwrite_id", overwrite_id)?;
        self.request(
            Method::PUT,
            &format!("/channels/{channel_id}/permissions/{overwrite_id}"),
            Some(json!({
                "type": overwrite_type,
                "allow": allow,
                "deny": deny
            })),
        )
        .await
    }

    pub async fn ban_member(
        &self,
        guild_id: &str,
        user_id: &str,
        delete_message_seconds: u32,
    ) -> CommsResult<Value> {
        validate_snowflake("guild_id", guild_id)?;
        validate_snowflake("user_id", user_id)?;
        self.request(
            Method::PUT,
            &format!("/guilds/{guild_id}/bans/{user_id}"),
            Some(json!({ "delete_message_seconds": delete_message_seconds })),
        )
        .await
    }

    pub async fn timeout_member(
        &self,
        guild_id: &str,
        user_id: &str,
        until_iso: Option<&str>,
    ) -> CommsResult<Value> {
        validate_snowflake("guild_id", guild_id)?;
        validate_snowflake("user_id", user_id)?;
        self.request(
            Method::PATCH,
            &format!("/guilds/{guild_id}/members/{user_id}"),
            Some(json!({ "communication_disabled_until": until_iso })),
        )
        .await
    }

    pub async fn list_invites(&self, guild_id: &str) -> CommsResult<Value> {
        validate_snowflake("guild_id", guild_id)?;
        self.request(Method::GET, &format!("/guilds/{guild_id}/invites"), None)
            .await
    }

    pub async fn list_webhooks(&self, channel_id: &str) -> CommsResult<Value> {
        validate_snowflake("channel_id", channel_id)?;
        self.request(
            Method::GET,
            &format!("/channels/{channel_id}/webhooks"),
            None,
        )
        .await
    }

    pub async fn get_audit_log(&self, guild_id: &str, limit: usize) -> CommsResult<Value> {
        validate_snowflake("guild_id", guild_id)?;
        let lim = limit.clamp(1, 100);
        self.request(
            Method::GET,
            &format!("/guilds/{guild_id}/audit-logs?limit={lim}"),
            None,
        )
        .await
    }
}

fn validate_snowflake(field: &str, val: &str) -> CommsResult<()> {
    let trimmed = val.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(CommsError::InvalidInput(format!(
            "{field} must be a non-empty identifier (<= 64 chars)"
        )));
    }
    Ok(())
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Everything readable in a Discord message: the text with names instead of mention codes,
/// then embeds (bots such as GitHub post only those), then attachment names.
pub fn message_text(m: &Value) -> String {
    let mut text = str_field(m, "content");
    for user in m
        .get("mentions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (id, name) = (str_field(user, "id"), str_field(user, "username"));
        if !id.is_empty() {
            text = text
                .replace(&format!("<@{id}>"), &format!("@{name}"))
                .replace(&format!("<@!{id}>"), &format!("@{name}"));
        }
    }
    let mut parts = vec![text];
    for e in m
        .get("embeds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        // A link preview repeats what the text already links to.
        let is_preview = !matches!(e.get("type").and_then(Value::as_str), None | Some("rich"));
        if is_preview {
            continue;
        }
        parts.push(str_field(e, "title"));
        parts.push(str_field(e, "description"));
        for f in e
            .get("fields")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            parts.push(format!(
                "{}: {}",
                str_field(f, "name"),
                str_field(f, "value")
            ));
        }
    }
    for a in m
        .get("attachments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        parts.push(format!("[file] {}", str_field(a, "filename")));
    }
    parts.retain(|p| !p.trim().is_empty());
    parts.join("\n")
}

fn channel_type_label(kind: u64) -> &'static str {
    match kind {
        0 => "text",
        2 => "voice",
        4 => "category",
        5 => "announcement",
        11 => "public_thread",
        12 => "private_thread",
        15 => "forum",
        _ => "other",
    }
}

pub fn percent_encode_emoji(emoji: &str) -> String {
    let mut out = String::new();
    for b in emoji.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~' | b':') {
            out.push(char::from(*b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
