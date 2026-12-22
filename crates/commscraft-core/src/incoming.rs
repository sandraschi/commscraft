//! What happens when a chat platform delivers a message or a reaction.
//!
//! Every live listener converts its platform events into [`IncomingMessage`] or
//! [`IncomingReaction`] and hands them to this module, so the security rules live in one place:
//!
//! - Only an **owner** may run `!` commands, resolve approvals or trigger reaction workflows.
//!   With no owner configured, all of these are refused.
//! - Bot messages are stored but never run commands or rules, which rules out reply loops.
//! - A redelivered message is ignored.

use serde_json::{json, Value};

use crate::adapters::{self, discord::DiscordClient};
use crate::approvals;
use crate::config::CommsConfig;
use crate::devcraft::{execute_mobile_command, parse_mobile_command};
use crate::distiller::{classify_reaction, handle_reaction_trigger, ReactionWorkflow};
use crate::error::{CommsError, CommsResult};
use crate::model::AdapterKind;
use crate::notify::{dispatch_notify, NotifyRequest, RateLimiter};
use crate::rules_engine::{evaluate_rules, parse_action, reaction_alias, RuleAction, RuleMatch};
use crate::sanitize::truncate_chars;
use crate::store::CommsStore;

/// Commands older than this are stored but not run, so a `!release` that waited on the
/// server while CommsCraft was closed does not fire hours later.
pub const MAX_COMMAND_AGE_SECS: i64 = 600;

const MAX_REPLY_CHARS: usize = 1500;

#[derive(Clone, Copy)]
pub struct IncomingCtx<'a> {
    pub store: &'a CommsStore,
    pub cfg: &'a CommsConfig,
    pub limiter: &'a RateLimiter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingMessage {
    pub adapter: AdapterKind,
    pub channel_id: String,
    /// Chat title, where the platform sends one with each message.
    pub channel_name: String,
    pub message_id: String,
    pub author_id: String,
    pub author_name: String,
    pub text: String,
    pub is_bot: bool,
    /// Seconds between sending and delivery; 0 for push platforms.
    pub age_secs: i64,
    /// Sent in a private chat with the bot.
    pub direct: bool,
    /// Account ids this message mentions or replies to.
    pub mentions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingReaction {
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub message_id: String,
    pub user_id: String,
    pub emoji: String,
}

/// Is this chat account the person running CommsCraft? Fails closed.
pub fn is_owner(ctx: IncomingCtx<'_>, adapter: AdapterKind, user_id: &str) -> bool {
    let id = user_id.trim();
    if id.is_empty() {
        return false;
    }
    ctx.cfg
        .owner_ids
        .iter()
        .any(|(a, owner)| *a == adapter && owner == id)
        || ctx.store.has_owner(adapter, id).unwrap_or(false)
}

fn own_id(ctx: IncomingCtx<'_>, adapter: AdapterKind) -> String {
    let key = crate::store::chats::self_id_key(adapter);
    ctx.store
        .get_setting(&key)
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Does this message address the owner: a private message, or a mention of them or the bot?
fn is_for_me(ctx: IncomingCtx<'_>, msg: &IncomingMessage) -> bool {
    let own = own_id(ctx, msg.adapter);
    if is_owner(ctx, msg.adapter, &msg.author_id) || (!own.is_empty() && msg.author_id == own) {
        return false;
    }
    msg.direct
        || msg
            .mentions
            .iter()
            .any(|id| (!own.is_empty() && *id == own) || is_owner(ctx, msg.adapter, id))
}

fn refused(reason: &str) -> Value {
    json!({ "success": false, "code": "not_owner", "error": reason })
}

pub async fn handle_message(
    ctx: IncomingCtx<'_>,
    msg: &IncomingMessage,
    dry_run: bool,
) -> CommsResult<Value> {
    let (entry, is_new) = ctx.store.store_inbound_message(
        msg.adapter,
        &msg.channel_id,
        &msg.message_id,
        &msg.author_id,
        &msg.author_name,
        &msg.text,
        ctx.cfg.retention_days,
    )?;
    if !msg.channel_name.is_empty() {
        let group = msg.adapter.as_str();
        ctx.store
            .upsert_chat(msg.adapter, &msg.channel_id, &msg.channel_name, group, 0)?;
    }
    let mut out = json!({
        "success": true,
        "message_id": msg.message_id,
        "inbound_id": entry.id,
        "duplicate": !is_new,
        "matched_rules": [],
        "rule_actions": [],
        "command": null,
    });
    if is_new && is_for_me(ctx, msg) {
        ctx.store.mark_for_me(entry.id)?;
    }
    if !is_new || msg.is_bot {
        return Ok(out);
    }

    let is_command =
        parse_mobile_command(&msg.text).is_some() || approvals::parse_command(&msg.text).is_some();
    if is_command {
        out["command"] = run_command(ctx, msg, dry_run).await;
        return Ok(out);
    }

    let rules = ctx.store.list_rules()?;
    let matched = evaluate_rules(&rules, msg.adapter, "message", &msg.text);
    let mut actions = Vec::new();
    for rule in &matched {
        actions.push(run_rule(ctx, rule, msg, dry_run).await);
    }
    out["matched_rules"] = json!(matched);
    out["rule_actions"] = json!(actions);
    Ok(out)
}

async fn run_command(ctx: IncomingCtx<'_>, msg: &IncomingMessage, dry_run: bool) -> Value {
    if !is_owner(ctx, msg.adapter, &msg.author_id) {
        let _ = ctx.store.increment_counter("commands_refused", 1.0);
        return refused("only an owner account can run commands");
    }
    if msg.age_secs > MAX_COMMAND_AGE_SECS {
        return json!({ "success": false, "code": "stale", "error": "command is too old to run" });
    }
    if dry_run {
        return json!({ "success": true, "dry_run": true, "parsed": parse_mobile_command(&msg.text) });
    }
    let result = match approvals::parse_command(&msg.text) {
        Some(cmd) => {
            let by = approvals::owner_name(ctx.store, msg.adapter, &msg.author_id);
            approvals::run_command(ctx.store, ctx.cfg, &cmd, &by).await
        }
        None => execute_mobile_command(ctx.cfg, &msg.text).await,
    };
    let reply = match &result {
        Ok(v) => format!("[OK] {}\n{}", msg.text.trim(), summarize(v)),
        Err(e) => format!("[ERR] {}\n{e}", msg.text.trim()),
    };
    let replied = send_tracked(
        ctx.store,
        ctx.cfg,
        msg.adapter,
        &msg.channel_id,
        &truncate_chars(&reply, MAX_REPLY_CHARS),
    )
    .await;
    let mut out = match result {
        Ok(v) => json!({ "success": true, "result": v }),
        Err(e) => json!({ "success": false, "error": e.to_string() }),
    };
    out["replied"] = json!(replied.is_ok());
    if let Err(e) = replied {
        out["reply_error"] = json!(e.to_string());
    }
    out
}

pub async fn handle_reaction(
    ctx: IncomingCtx<'_>,
    r: &IncomingReaction,
    dry_run: bool,
) -> CommsResult<Value> {
    let workflow = classify_reaction(&r.emoji);
    let rules = ctx.store.list_rules()?;
    let mut matched = evaluate_rules(&rules, r.adapter, "reaction", &r.emoji);
    if matched.is_empty() {
        if let Some(alias) = reaction_alias(&r.emoji) {
            matched = evaluate_rules(&rules, r.adapter, "reaction", alias);
        }
    }
    let mut out = json!({
        "success": true,
        "message_id": r.message_id,
        "matched_rules": matched,
        "rule_actions": [],
        "reaction": { "success": true, "workflow": "ignore", "emoji": r.emoji },
    });
    if workflow == ReactionWorkflow::Ignore && matched.is_empty() {
        return Ok(out);
    }
    // The bot puts the check and cross on its own approval cards.
    if !r.user_id.is_empty() && r.user_id == own_id(ctx, r.adapter) {
        return Ok(out);
    }
    if !is_owner(ctx, r.adapter, &r.user_id) {
        let _ = ctx.store.increment_counter("reactions_refused", 1.0);
        out["reaction"] = refused("only an owner account can trigger reaction workflows");
        return Ok(out);
    }

    let is_decision = matches!(
        workflow,
        ReactionWorkflow::Approve | ReactionWorkflow::Reject
    );
    let text = if is_decision {
        String::new()
    } else {
        match reacted_text(ctx, r).await {
            Ok(t) => t,
            Err(_) if dry_run => String::new(),
            Err(e) => {
                out["reaction"] = json!({
                    "success": false,
                    "code": e.code(),
                    "error": format!("cannot read the message you reacted to: {e}"),
                });
                return Ok(out);
            }
        }
    };

    // A custom reaction rule replaces the built-in workflow for that emoji, so one reaction
    // never files the same thing twice. Approve and reject always keep their meaning.
    if !is_decision && !matched.is_empty() {
        let msg = IncomingMessage {
            adapter: r.adapter,
            channel_id: r.channel_id.clone(),
            channel_name: String::new(),
            message_id: r.message_id.clone(),
            author_id: r.user_id.clone(),
            author_name: r.user_id.clone(),
            text,
            is_bot: false,
            age_secs: 0,
            direct: false,
            mentions: Vec::new(),
        };
        let mut actions = Vec::new();
        for rule in &matched {
            actions.push(run_rule(ctx, rule, &msg, dry_run).await);
        }
        out["rule_actions"] = json!(actions);
        return Ok(out);
    }

    out["reaction"] = handle_reaction_trigger(
        ctx.store,
        ctx.cfg,
        r.adapter,
        &r.channel_id,
        &r.message_id,
        &r.emoji,
        &r.user_id,
        &text,
        dry_run,
    )
    .await
    .unwrap_or_else(|e| json!({ "success": false, "code": e.code(), "error": e.to_string() }));
    Ok(out)
}

/// The text a reaction refers to: from the local store, else from the platform.
async fn reacted_text(ctx: IncomingCtx<'_>, r: &IncomingReaction) -> CommsResult<String> {
    if let Some(t) = ctx
        .store
        .find_inbound_text(r.adapter, &r.channel_id, &r.message_id)?
        .filter(|t| !t.trim().is_empty())
    {
        return Ok(t);
    }
    let fetched = match r.adapter {
        AdapterKind::Discord => {
            DiscordClient::from_config(ctx.cfg)?
                .get_message_text(&r.channel_id, &r.message_id)
                .await?
        }
        _ => String::new(),
    };
    if fetched.trim().is_empty() {
        return Err(CommsError::NotFound(format!(
            "message {} has no readable text here",
            r.message_id
        )));
    }
    Ok(fetched)
}

async fn run_rule(
    ctx: IncomingCtx<'_>,
    rule: &RuleMatch,
    msg: &IncomingMessage,
    dry_run: bool,
) -> Value {
    let res = match parse_action(&rule.action) {
        Err(e) => Err(e),
        Ok(RuleAction::Notify { topic }) => {
            let severity = match topic.as_str() {
                "crit" | "critical" => "critical",
                "warn" | "warning" => "warning",
                _ => "info",
            };
            let req = NotifyRequest {
                title: format!("Rule matched: {}", rule.rule_name),
                body: format!(
                    "{} in {}:{}\n{}",
                    msg.author_name,
                    msg.adapter.as_str(),
                    msg.channel_id,
                    truncate_chars(&msg.text, 800)
                ),
                severity: severity.to_string(),
                topic,
                repo: String::new(),
                fields: vec![],
                dedupe_key: String::new(),
                channel_id: String::new(),
                dry_run,
            };
            dispatch_notify(ctx.store, ctx.cfg, ctx.limiter, &req).await
        }
        Ok(RuleAction::Reaction(alias)) => {
            handle_reaction_trigger(
                ctx.store,
                ctx.cfg,
                msg.adapter,
                &msg.channel_id,
                &msg.message_id,
                alias,
                &msg.author_name,
                &msg.text,
                dry_run,
            )
            .await
        }
    };
    if !dry_run {
        let key = if res.is_ok() {
            "rules_fired"
        } else {
            "rules_failed"
        };
        let _ = ctx.store.increment_counter(key, 1.0);
    }
    let outcome = res
        .unwrap_or_else(|e| json!({ "success": false, "code": e.code(), "error": e.to_string() }));
    json!({ "rule": rule.rule_name, "action": rule.action, "outcome": outcome })
}

/// Send through the allowlist and the outbox ledger, like the `send` operation does.
pub async fn send_tracked(
    store: &CommsStore,
    cfg: &CommsConfig,
    adapter: AdapterKind,
    target_id: &str,
    text: &str,
) -> CommsResult<Value> {
    if !store.is_target_allowed(adapter, target_id)? {
        return Err(CommsError::NotAllowed(format!(
            "{}:{target_id} is not in allowlist",
            adapter.as_str()
        )));
    }
    let id = store
        .enqueue_outbox(adapter, target_id, text, None, None)?
        .id;
    match adapters::send_unified(cfg, adapter, target_id, text, None, None).await {
        Ok(resp) => {
            let _ = store.mark_outbox_sent(id);
            let _ = store.increment_counter("messages_sent", 1.0);
            Ok(json!({ "outbox_id": id, "response": resp }))
        }
        Err(e) => {
            let _ = store.mark_outbox_failed(id, &e.to_string());
            Err(e)
        }
    }
}

/// Render a tool result as short plain text that is readable on a phone.
pub fn summarize(v: &Value) -> String {
    fn scalar(v: &Value) -> Option<String> {
        match v {
            Value::String(s) if !s.trim().is_empty() => Some(truncate_chars(s.trim(), 300)),
            Value::Number(n) => Some(n.to_string()),
            Value::Bool(b) => Some(if *b { "yes" } else { "no" }.to_string()),
            _ => None,
        }
    }
    fn item(v: &Value) -> String {
        if let Some(s) = scalar(v) {
            return s;
        }
        v.as_object()
            .map(|o| {
                o.values()
                    .filter_map(scalar)
                    .take(4)
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
            .unwrap_or_default()
    }
    let mut lines = Vec::new();
    match v {
        Value::Object(map) => {
            for (k, val) in map {
                if k == "success" {
                    continue;
                }
                if let Some(s) = scalar(val) {
                    lines.push(format!("{k}: {s}"));
                } else if let Some(arr) = val.as_array() {
                    lines.push(format!("{k}: {}", arr.len()));
                    lines.extend(arr.iter().take(8).map(|i| format!("- {}", item(i))));
                } else if val.is_object() {
                    lines.push(format!("{k}: {}", item(val)));
                }
            }
        }
        Value::Array(arr) => lines.extend(arr.iter().take(12).map(|i| format!("- {}", item(i)))),
        other => lines.extend(scalar(other)),
    }
    if lines.is_empty() {
        "done".to_string()
    } else {
        lines.join("\n")
    }
}
