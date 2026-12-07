use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::adapters::discord::DiscordClient;
use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, NotifyField};
use crate::sanitize::{normalize_ascii_prose, truncate_chars};
use crate::store::CommsStore;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotifyRequest {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default = "default_severity")]
    pub severity: String,
    #[serde(default = "default_topic")]
    pub topic: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub fields: Vec<NotifyField>,
    #[serde(default)]
    pub dedupe_key: String,
    #[serde(default)]
    pub channel_id: String,
    #[serde(default)]
    pub dry_run: bool,
}

fn default_severity() -> String {
    "info".to_string()
}

fn default_topic() -> String {
    "general".to_string()
}

#[derive(Debug, Default)]
pub struct RateLimiter {
    window: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl RateLimiter {
    pub fn check_and_record(&self, key: &str, max_per_minute: usize) -> CommsResult<()> {
        let now = Instant::now();
        let mut guard = self
            .window
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let q = guard.entry(key.to_string()).or_default();
        while let Some(front) = q.front() {
            if now.duration_since(*front) > Duration::from_secs(60) {
                q.pop_front();
            } else {
                break;
            }
        }
        if q.len() >= max_per_minute {
            return Err(CommsError::RateLimited(format!(
                "notify rate limit exceeded ({max_per_minute}/min) for target '{key}'"
            )));
        }
        q.push_back(now);
        Ok(())
    }
}

pub fn severity_meta(severity: &str) -> (&'static str, u32) {
    match severity.trim().to_ascii_lowercase().as_str() {
        "success" | "ok" => ("[OK]", 0x22C55E),
        "warning" | "warn" => ("[WARN]", 0xF59E0B),
        "error" | "err" => ("[ERR]", 0xEF4444),
        "critical" | "crit" => ("[CRIT]", 0xDC2626),
        _ => ("[INFO]", 0x6366F1),
    }
}

/// Priority: explicit channel_id > repo:<repo> > topic:<topic> > default > env DISCORD_NOTIFY_CHANNEL_ID
pub fn resolve_notify_target(
    store: &CommsStore,
    cfg: &CommsConfig,
    channel_id: &str,
    repo: &str,
    topic: &str,
) -> CommsResult<(Option<(AdapterKind, String)>, String)> {
    if !channel_id.trim().is_empty() {
        return Ok((
            Some((AdapterKind::Discord, channel_id.trim().to_string())),
            "explicit".to_string(),
        ));
    }
    if !repo.trim().is_empty() {
        let key = format!("repo:{}", repo.trim().to_ascii_lowercase());
        if let Some(route) = store.get_notify_route(&key)? {
            return Ok((Some((route.adapter, route.channel_id)), key));
        }
    }
    if !topic.trim().is_empty() {
        let key = format!("topic:{}", topic.trim().to_ascii_lowercase());
        if let Some(route) = store.get_notify_route(&key)? {
            return Ok((Some((route.adapter, route.channel_id)), key));
        }
    }
    if let Some(route) = store.get_notify_route("default")? {
        return Ok((
            Some((route.adapter, route.channel_id)),
            "default".to_string(),
        ));
    }
    if let Some(env_ch) = cfg.discord_notify_channel_id.as_deref() {
        if !env_ch.trim().is_empty() {
            return Ok((
                Some((AdapterKind::Discord, env_ch.trim().to_string())),
                "env:DISCORD_NOTIFY_CHANNEL_ID".to_string(),
            ));
        }
    }
    Ok((None, "unresolved".to_string()))
}

pub fn build_notify_embed(req: &NotifyRequest) -> Value {
    let (tag, color) = severity_meta(&req.severity);
    let clean_title = normalize_ascii_prose(&req.title);
    let title = truncate_chars(&format!("{tag} {clean_title}"), 256);
    let mut footer_parts = Vec::new();
    if !req.repo.trim().is_empty() {
        footer_parts.push(format!("repo:{}", req.repo.trim()));
    }
    if !req.topic.trim().is_empty() {
        footer_parts.push(format!("topic:{}", req.topic.trim()));
    }
    let footer_text = if footer_parts.is_empty() {
        "commscraft fleet notify".to_string()
    } else {
        footer_parts.join(" | ")
    };

    let mut embed = json!({
        "title": title,
        "color": color,
        "timestamp": Utc::now().to_rfc3339(),
        "footer": { "text": footer_text },
    });
    if !req.body.trim().is_empty() {
        embed["description"] = json!(truncate_chars(&normalize_ascii_prose(&req.body), 4000));
    }
    if !req.fields.is_empty() {
        let mapped: Vec<Value> = req
            .fields
            .iter()
            .take(25)
            .map(|f| {
                json!({
                    "name": truncate_chars(&normalize_ascii_prose(&f.name), 256),
                    "value": truncate_chars(&normalize_ascii_prose(&f.value), 1024),
                    "inline": f.inline,
                })
            })
            .collect();
        embed["fields"] = Value::Array(mapped);
    }
    embed
}

pub async fn dispatch_notify(
    store: &CommsStore,
    cfg: &CommsConfig,
    limiter: &RateLimiter,
    req: &NotifyRequest,
) -> CommsResult<Value> {
    let (resolved, route_source) =
        resolve_notify_target(store, cfg, &req.channel_id, &req.repo, &req.topic)?;
    let Some((adapter, target_channel)) = resolved else {
        return Err(CommsError::NotConfigured(format!(
            "no notify route resolved (source={route_source}); configure a route or set DISCORD_NOTIFY_CHANNEL_ID"
        )));
    };

    if !store.is_target_allowed(adapter, &target_channel)? {
        return Err(CommsError::NotAllowed(format!(
            "{}:{} blocked by allowlist",
            adapter.as_str(),
            target_channel
        )));
    }

    let embed = build_notify_embed(req);
    if req.dry_run {
        return Ok(json!({
            "success": true,
            "dry_run": true,
            "adapter": adapter,
            "channel_id": target_channel,
            "route_source": route_source,
            "dedupe_key": req.dedupe_key,
            "embed": embed,
        }));
    }

    limiter.check_and_record(&target_channel, 20)?;

    let mut target_post_channel = target_channel.clone();
    let mut existing_thread_id = String::new();
    let dedupe = req.dedupe_key.trim();
    if !dedupe.is_empty() {
        if let Some(existing) = store.get_notify_thread(dedupe)? {
            existing_thread_id = existing.thread_id.clone();
            if !existing.thread_id.is_empty() {
                target_post_channel = existing.thread_id;
            }
        }
    }

    let (message_id, thread_id) = match adapter {
        AdapterKind::Discord => {
            let client = DiscordClient::from_config(cfg)?;
            let sent = client
                .send_message(&target_post_channel, "", Some(embed.clone()))
                .await?;
            let msg_id = sent
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let mut tid = existing_thread_id;
            if !dedupe.is_empty() && tid.is_empty() && !msg_id.is_empty() {
                let thread_name = truncate_chars(&normalize_ascii_prose(&req.title), 90);
                if let Ok(th) = client
                    .create_thread_from_message(&target_channel, &msg_id, &thread_name)
                    .await
                {
                    tid = th
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                }
            }
            (msg_id, tid)
        }
        other => {
            let text = format!(
                "{} {}\n{}",
                severity_meta(&req.severity).0,
                normalize_ascii_prose(&req.title),
                normalize_ascii_prose(&req.body)
            );
            let sent =
                crate::adapters::send_unified(cfg, other, &target_channel, &text, None, None)
                    .await?;
            let msg_id = sent
                .get("ts")
                .or_else(|| sent.get("message_id"))
                .map(Value::to_string)
                .unwrap_or_default();
            (msg_id, String::new())
        }
    };

    if !dedupe.is_empty() {
        let _ = store.upsert_notify_thread(
            dedupe,
            adapter,
            &target_channel,
            &thread_id,
            &message_id,
            &req.title,
        )?;
    }

    let history_id = store.record_notify_history(
        &req.topic,
        &req.repo,
        &req.severity,
        &req.title,
        adapter,
        &target_channel,
        &message_id,
        &thread_id,
        dedupe,
    )?;
    let _ = store.increment_counter("notify_sent", 1.0);

    Ok(json!({
        "success": true,
        "history_id": history_id,
        "adapter": adapter,
        "channel_id": target_channel,
        "message_id": message_id,
        "thread_id": thread_id,
        "route_source": route_source,
        "dedupe_key": dedupe,
    }))
}
