//! Approvals an agent asks for and the owner answers, in the app or from the phone.
//!
//! A card goes to the Discord approvals channel (tap a reaction) and to every Telegram owner
//! as a private message (tap a button). `!approve <code>` and `!reject <code>` work on every
//! platform with a listener. The first decision is final, and every posted card then shows it.

use serde_json::{json, Value};

use crate::adapters::discord::DiscordClient;
use crate::adapters::telegram::{ButtonPress, TelegramClient};
use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::incoming::{is_owner, IncomingCtx};
use crate::model::{AdapterKind, ApprovalRecord};
use crate::notify::{dispatch_notify, NotifyRequest, RateLimiter};
use crate::store::needs::ApprovalPost;
use crate::store::CommsStore;

const CHECK: &str = "\u{2705}";
const CROSS: &str = "\u{274C}";
const MIN_CODE: usize = 4;

/// Short form of an approval id, for typing on a phone.
pub fn short_code(id: &str) -> String {
    id.chars().take(6).collect()
}

fn owners_on(
    store: &CommsStore,
    cfg: &CommsConfig,
    adapter: AdapterKind,
) -> CommsResult<Vec<String>> {
    let mut ids: Vec<String> = cfg
        .owner_ids
        .iter()
        .filter(|(a, _)| *a == adapter)
        .map(|(_, id)| id.clone())
        .chain(
            store
                .list_owners()?
                .into_iter()
                .filter(|o| o.adapter == adapter)
                .map(|o| o.user_id),
        )
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/// Record an approval and post its card. A dry run changes nothing and posts nothing.
#[allow(clippy::too_many_arguments)]
pub async fn create_approval_card(
    store: &CommsStore,
    cfg: &CommsConfig,
    limiter: &RateLimiter,
    title: &str,
    action: &str,
    details: &str,
    channel_id: &str,
    dry_run: bool,
) -> CommsResult<Value> {
    let channel = if channel_id.trim().is_empty() {
        cfg.discord_approvals_channel_id
            .clone()
            .or_else(|| cfg.discord_notify_channel_id.clone())
            .unwrap_or_default()
    } else {
        channel_id.trim().to_string()
    };
    let to_discord = !channel.is_empty() && cfg.discord_token.is_some();
    let telegram_owners = if cfg.telegram_token.is_some() {
        owners_on(store, cfg, AdapterKind::Telegram)?
    } else {
        Vec::new()
    };
    if dry_run {
        let mut targets: Vec<String> = telegram_owners
            .iter()
            .map(|id| format!("telegram:{id}"))
            .collect();
        if to_discord {
            targets.push(format!("discord:{channel}"));
        }
        return Ok(json!({
            "success": true,
            "dry_run": true,
            "title": title,
            "action": action,
            "would_post_to": targets,
        }));
    }

    let record =
        store.create_approval(title, action, details, AdapterKind::Discord, &channel, "")?;
    let code = short_code(&record.id);
    let mut posts = Vec::new();
    if to_discord {
        let sent = post_discord(store, cfg, limiter, &record, &code).await;
        posts.push(keep_post(
            store,
            &record.id,
            AdapterKind::Discord,
            &channel,
            sent,
        ));
    }
    for owner in telegram_owners {
        let sent = post_telegram(cfg, &record, &code, &owner).await;
        posts.push(keep_post(
            store,
            &record.id,
            AdapterKind::Telegram,
            &owner,
            sent,
        ));
    }
    Ok(json!({
        "success": true,
        "dry_run": false,
        "approval": record,
        "code": code,
        "posts": posts,
    }))
}

fn keep_post(
    store: &CommsStore,
    approval_id: &str,
    adapter: AdapterKind,
    channel_id: &str,
    sent: CommsResult<String>,
) -> Value {
    let saved = sent.and_then(|message_id| {
        let post = ApprovalPost {
            adapter,
            channel_id: channel_id.to_string(),
            message_id,
        };
        store.add_approval_post(approval_id, &post)?;
        Ok(post.message_id)
    });
    match saved {
        Ok(id) => {
            json!({ "success": true, "adapter": adapter, "channel_id": channel_id, "message_id": id })
        }
        Err(e) => {
            json!({ "success": false, "adapter": adapter, "channel_id": channel_id, "error": e.to_string() })
        }
    }
}

async fn post_discord(
    store: &CommsStore,
    cfg: &CommsConfig,
    limiter: &RateLimiter,
    a: &ApprovalRecord,
    code: &str,
) -> CommsResult<String> {
    let req = NotifyRequest {
        title: format!("Approval requested: {}", a.title),
        body: format!(
            "Action: `{}`\n{}\nTap the check or the cross below, or send `!approve {code}` / `!reject {code}`.",
            a.action, a.details
        ),
        severity: "warning".to_string(),
        topic: "approvals".to_string(),
        repo: String::new(),
        fields: vec![],
        dedupe_key: String::new(),
        channel_id: a.channel_id.clone(),
        dry_run: false,
    };
    let sent = dispatch_notify(store, cfg, limiter, &req).await?;
    let id = sent["message_id"].as_str().unwrap_or_default().to_string();
    // Put both reactions there, so the phone needs one tap instead of the emoji picker.
    // Without them the card still works, so a missing permission is not an error.
    let client = DiscordClient::from_config(cfg)?;
    for emoji in [CHECK, CROSS] {
        let _ = client.add_reaction(&a.channel_id, &id, emoji).await;
    }
    Ok(id)
}

/// In a private Telegram chat the chat id equals the person's user id.
async fn post_telegram(
    cfg: &CommsConfig,
    a: &ApprovalRecord,
    code: &str,
    owner: &str,
) -> CommsResult<String> {
    let approve = format!("appr:y:{}", a.id);
    let reject = format!("appr:n:{}", a.id);
    let sent = TelegramClient::from_config(cfg)?
        .send_with_buttons(
            owner,
            &format!("{}\nCode: {code}", card_text(a)),
            &[("Approve", &approve), ("Reject", &reject)],
        )
        .await?;
    sent.get("message_id")
        .and_then(Value::as_i64)
        .map(|n| n.to_string())
        .ok_or_else(|| CommsError::Http("Telegram did not return a message id".to_string()))
}

fn card_text(a: &ApprovalRecord) -> String {
    let mut text = format!("Approval requested: {}\nAction: {}", a.title, a.action);
    if !a.details.trim().is_empty() {
        text.push('\n');
        text.push_str(a.details.trim());
    }
    text
}

/// Decide an open approval. A second decision is refused, so nobody can flip the first one.
pub async fn resolve(
    store: &CommsStore,
    cfg: &CommsConfig,
    id: &str,
    approved: bool,
    by: &str,
) -> CommsResult<ApprovalRecord> {
    if let Some(record) = store.resolve_approval(id, approved, by)? {
        announce(store, cfg, &record).await;
        return Ok(record);
    }
    Err(match store.get_approval(id)? {
        Some(a) => CommsError::InvalidInput(format!(
            "'{}' was already {} by {}",
            a.title, a.status, a.resolved_by
        )),
        None => CommsError::NotFound(format!("no approval {id}")),
    })
}

/// Show the outcome on every posted card. The decision is already stored, so errors are ignored.
async fn announce(store: &CommsStore, cfg: &CommsConfig, a: &ApprovalRecord) {
    let outcome = format!("{} by {}", a.status.to_uppercase(), a.resolved_by);
    for post in store.list_approval_posts(&a.id).unwrap_or_default() {
        match post.adapter {
            AdapterKind::Discord => {
                if let Ok(client) = DiscordClient::from_config(cfg) {
                    let _ = client
                        .edit_message(&post.channel_id, &post.message_id, &outcome)
                        .await;
                }
            }
            AdapterKind::Telegram => {
                if let Ok(client) = TelegramClient::from_config(cfg) {
                    let text = format!("{}\n\n{outcome}", card_text(a));
                    let _ = client
                        .edit_message_text(&post.channel_id, &post.message_id, &text)
                        .await;
                }
            }
            _ => {}
        }
    }
}

/// The owner's label, or the account id when none was given.
pub fn owner_name(store: &CommsStore, adapter: AdapterKind, user_id: &str) -> String {
    store
        .list_owners()
        .unwrap_or_default()
        .into_iter()
        .find(|o| o.adapter == adapter && o.user_id == user_id && !o.label.is_empty())
        .map(|o| o.label)
        .unwrap_or_else(|| format!("{}:{user_id}", adapter.as_str()))
}

/// A tapped Telegram button. The answer appears as a short message on the phone.
pub async fn handle_button(ctx: IncomingCtx<'_>, press: &ButtonPress) -> CommsResult<Value> {
    let mut parts = press.data.splitn(3, ':');
    let decision = match (parts.next(), parts.next(), parts.next()) {
        (Some("appr"), Some("y"), Some(id)) => Some((true, id)),
        (Some("appr"), Some("n"), Some(id)) => Some((false, id)),
        _ => None,
    };
    let result = match decision {
        None => Err(CommsError::InvalidInput("unknown button".to_string())),
        Some(_) if !is_owner(ctx, AdapterKind::Telegram, &press.user_id) => {
            let _ = ctx.store.increment_counter("reactions_refused", 1.0);
            Err(CommsError::InvalidInput(
                "only an owner account can decide this".to_string(),
            ))
        }
        Some((approved, id)) => {
            let by = owner_name(ctx.store, AdapterKind::Telegram, &press.user_id);
            resolve(ctx.store, ctx.cfg, id, approved, &by).await
        }
    };
    let (note, out) = match result {
        Ok(a) => {
            let note = format!("{}: {}", a.title, a.status);
            (note, json!({ "success": true, "approval": a }))
        }
        Err(e) => {
            let note = match &e {
                CommsError::InvalidInput(m) | CommsError::NotFound(m) => m.clone(),
                other => other.to_string(),
            };
            let out = json!({ "success": false, "code": e.code(), "error": note });
            (note, out)
        }
    };
    let _ = TelegramClient::from_config(ctx.cfg)?
        .answer_button(&press.id, &note)
        .await;
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalCommand {
    Pending,
    Decide { approved: bool, code: String },
}

/// `!pending`, `!approve <code>`, `!reject <code>`.
pub fn parse_command(text: &str) -> Option<ApprovalCommand> {
    let mut words = text.split_whitespace();
    let verb = words.next()?.to_ascii_lowercase();
    let code = words.next().unwrap_or_default().to_ascii_lowercase();
    match verb.as_str() {
        "!pending" => Some(ApprovalCommand::Pending),
        "!approve" => Some(ApprovalCommand::Decide {
            approved: true,
            code,
        }),
        "!reject" => Some(ApprovalCommand::Decide {
            approved: false,
            code,
        }),
        _ => None,
    }
}

/// Run a parsed command. The caller has already checked that `by` is an owner.
pub async fn run_command(
    store: &CommsStore,
    cfg: &CommsConfig,
    cmd: &ApprovalCommand,
    by: &str,
) -> CommsResult<Value> {
    let pending = store.list_approvals(Some("pending"))?;
    let ApprovalCommand::Decide { approved, code } = cmd else {
        let lines: Vec<String> = pending
            .iter()
            .map(|a| format!("{}  {} ({})", short_code(&a.id), a.title, a.action))
            .collect();
        return Ok(json!({ "pending": lines }));
    };
    if code.chars().count() < MIN_CODE {
        return Err(CommsError::InvalidInput(
            "add the code from the card, for example !approve 1a2b3c".to_string(),
        ));
    }
    let hits: Vec<&ApprovalRecord> = pending.iter().filter(|a| a.id.starts_with(code)).collect();
    let [hit] = hits.as_slice() else {
        return Err(CommsError::NotFound(format!(
            "{} open approvals match {code}; send !pending for the list",
            hits.len()
        )));
    };
    let a = resolve(store, cfg, &hit.id, *approved, by).await?;
    Ok(json!({ "title": a.title, "status": a.status }))
}
