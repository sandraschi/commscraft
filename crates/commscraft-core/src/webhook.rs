use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{CommsError, CommsResult};
use crate::model::AdapterKind;
use crate::rules_engine;
use crate::store::CommsStore;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedWebhookMessage {
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub author_id: String,
    pub author_name: String,
    pub text: String,
}

/// Parse an inbound webhook JSON payload from Teams, WhatsApp Cloud API, or a generic relay
/// without opening any localhost HTTP server port.
pub fn parse_webhook_payload(
    source: &str,
    payload: &Value,
) -> CommsResult<Vec<ParsedWebhookMessage>> {
    match source.trim().to_ascii_lowercase().as_str() {
        "teams" => parse_teams_webhook(payload),
        "whatsapp" => parse_whatsapp_webhook(payload),
        "generic" | "relay" => parse_generic_webhook(payload),
        other => Err(CommsError::InvalidInput(format!(
            "unsupported webhook source '{other}' (expected: teams, whatsapp, generic)"
        ))),
    }
}

fn parse_teams_webhook(p: &Value) -> CommsResult<Vec<ParsedWebhookMessage>> {
    let text = p
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| CommsError::InvalidInput("Teams webhook missing non-empty 'text'".into()))?;
    let channel_id = p
        .get("channelId")
        .and_then(Value::as_str)
        .or_else(|| {
            p.get("conversation")
                .and_then(|c| c.get("id"))
                .and_then(Value::as_str)
        })
        .unwrap_or("teams-webhook")
        .to_string();
    let author_id = p
        .get("from")
        .and_then(|f| f.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("teams-user")
        .to_string();
    let author_name = p
        .get("from")
        .and_then(|f| f.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("Teams User")
        .to_string();
    Ok(vec![ParsedWebhookMessage {
        adapter: AdapterKind::Teams,
        channel_id,
        author_id,
        author_name,
        text: text.to_string(),
    }])
}

fn parse_whatsapp_webhook(p: &Value) -> CommsResult<Vec<ParsedWebhookMessage>> {
    let mut out = Vec::new();
    let entries = p
        .get("entry")
        .and_then(Value::as_array)
        .ok_or_else(|| CommsError::InvalidInput("WhatsApp webhook missing 'entry' array".into()))?;
    for entry in entries {
        let Some(changes) = entry.get("changes").and_then(Value::as_array) else {
            continue;
        };
        for change in changes {
            let Some(val) = change.get("value") else {
                continue;
            };
            let channel_id = val
                .get("metadata")
                .and_then(|m| m.get("phone_number_id"))
                .and_then(Value::as_str)
                .unwrap_or("whatsapp-cloud")
                .to_string();
            let mut contact_names = std::collections::HashMap::new();
            if let Some(contacts) = val.get("contacts").and_then(Value::as_array) {
                for c in contacts {
                    if let Some(wa_id) = c.get("wa_id").and_then(Value::as_str) {
                        let name = c
                            .get("profile")
                            .and_then(|pr| pr.get("name"))
                            .and_then(Value::as_str)
                            .unwrap_or(wa_id);
                        contact_names.insert(wa_id.to_string(), name.to_string());
                    }
                }
            }
            let Some(messages) = val.get("messages").and_then(Value::as_array) else {
                continue;
            };
            for msg in messages {
                let author_id = msg
                    .get("from")
                    .and_then(Value::as_str)
                    .unwrap_or("wa-user")
                    .to_string();
                let author_name = contact_names
                    .get(&author_id)
                    .cloned()
                    .unwrap_or_else(|| author_id.clone());
                let text = msg
                    .get("text")
                    .and_then(|t| t.get("body"))
                    .and_then(Value::as_str)
                    .or_else(|| msg.get("caption").and_then(Value::as_str))
                    .map(str::trim)
                    .unwrap_or("");
                if !text.is_empty() {
                    out.push(ParsedWebhookMessage {
                        adapter: AdapterKind::WhatsApp,
                        channel_id: channel_id.clone(),
                        author_id,
                        author_name,
                        text: text.to_string(),
                    });
                }
            }
        }
    }
    if out.is_empty() {
        return Err(CommsError::InvalidInput(
            "WhatsApp webhook contained no text messages".into(),
        ));
    }
    Ok(out)
}

fn parse_generic_webhook(p: &Value) -> CommsResult<Vec<ParsedWebhookMessage>> {
    let adapter: AdapterKind = p
        .get("adapter")
        .and_then(Value::as_str)
        .ok_or_else(|| CommsError::InvalidInput("generic webhook requires 'adapter'".into()))?
        .parse()?;
    let channel_id = p
        .get("channel_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("webhook")
        .to_string();
    let author_id = p
        .get("author_id")
        .and_then(Value::as_str)
        .unwrap_or("webhook-sender")
        .to_string();
    let author_name = p
        .get("author_name")
        .and_then(Value::as_str)
        .unwrap_or(&author_id)
        .to_string();
    let text = p
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            CommsError::InvalidInput("generic webhook missing non-empty 'text'".into())
        })?;
    Ok(vec![ParsedWebhookMessage {
        adapter,
        channel_id,
        author_id,
        author_name,
        text: text.to_string(),
    }])
}

/// Ingest parsed webhook messages into WAL SQLite (+ FTS5), update telemetry,
/// and evaluate active routing rules against each message.
pub fn ingest_webhook(
    store: &CommsStore,
    source: &str,
    payload: &Value,
    retention_days: i64,
    dry_run: bool,
) -> CommsResult<Value> {
    ingest_webhook_verified(
        store,
        source,
        payload,
        None,
        None,
        None,
        retention_days,
        dry_run,
    )
}

/// Ingest webhook messages with optional constant-time HMAC-SHA256 signature verification.
/// If `secret` or `signature` is provided, verification runs and fails closed on mismatch.
#[allow(clippy::too_many_arguments)]
pub fn ingest_webhook_verified(
    store: &CommsStore,
    source: &str,
    payload: &Value,
    raw_body: Option<&str>,
    signature: Option<&str>,
    secret: Option<&str>,
    retention_days: i64,
    dry_run: bool,
) -> CommsResult<Value> {
    let signature_verified = match (signature, secret) {
        (Some(sig), Some(sec)) => {
            let owned_body;
            let body_bytes = match raw_body {
                Some(raw) => raw.as_bytes(),
                None => {
                    owned_body = serde_json::to_string(payload)?;
                    owned_body.as_bytes()
                }
            };
            crate::webhook_sig::verify_webhook_signature(source, body_bytes, sig, sec)?;
            true
        }
        (None, Some(_)) => {
            return Err(CommsError::InvalidInput(
                "webhook signature required when a webhook secret is configured".into(),
            ));
        }
        (Some(_), None) => {
            return Err(CommsError::InvalidInput(
                "webhook signature supplied but no secret was provided or configured in env".into(),
            ));
        }
        (None, None) => false,
    };

    let parsed = parse_webhook_payload(source, payload)?;
    let rules = store.list_rules()?;
    let mut stored_ids = Vec::new();
    let mut rule_matches = Vec::new();

    for msg in &parsed {
        if !dry_run {
            let entry = store.store_inbound(
                msg.adapter,
                &msg.channel_id,
                &msg.author_id,
                &msg.author_name,
                &msg.text,
                retention_days,
            )?;
            // store_inbound already bumps the hourly telemetry bucket.
            let _ = store.increment_counter("webhook_ingested", 1.0);
            stored_ids.push(entry.id);
        }
        let matches = rules_engine::evaluate_rules(&rules, msg.adapter, "message", &msg.text);
        if !matches.is_empty() {
            rule_matches.push(json!({
                "adapter": msg.adapter.as_str(),
                "channel_id": msg.channel_id,
                "author_name": msg.author_name,
                "matches": matches,
            }));
        }
    }

    Ok(json!({
        "success": true,
        "source": source,
        "dry_run": dry_run,
        "signature_verified": signature_verified,
        "parsed_count": parsed.len(),
        "stored_count": stored_ids.len(),
        "stored_ids": stored_ids,
        "rule_matches": rule_matches,
        "messages": parsed,
    }))
}
