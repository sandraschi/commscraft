use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::llm::{chat_complete, ChatMessage, LlmSettings};
use crate::sanitize::normalize_ascii_prose;
use crate::store::CommsStore;

fn settings_from_config(cfg: &CommsConfig) -> LlmSettings {
    LlmSettings::local_ollama(&cfg.ollama_base_url, &cfg.ollama_model)
}

/// AI Workflow 1: Triage recent sanitized inbound messages by urgency and action items.
pub async fn triage_inbox(
    store: &CommsStore,
    cfg: &CommsConfig,
    limit: usize,
) -> CommsResult<Value> {
    let items = store.list_inbound(None, None, limit.clamp(1, 50))?;
    if items.is_empty() {
        return Ok(json!({
            "success": true,
            "message_count": 0,
            "triage": "Inbox is empty; nothing to triage."
        }));
    }
    let transcript: String = items
        .iter()
        .map(|m| {
            format!(
                "- [id={} {} #{}] {}: {}",
                m.id,
                m.adapter.as_str(),
                m.channel_id,
                m.author_name,
                m.text
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let system = "You triage unified comms inbox messages into clean ASCII markdown \
                  (no em-dashes). Group by ## Urgent, ## Needs Reply, ## FYI, and ## Suggested Actions.";
    let resp = chat_complete(
        &settings_from_config(cfg),
        system,
        &[ChatMessage {
            role: "user".to_string(),
            content: format!("Triage these {} messages:\n\n{transcript}", items.len()),
            tool_call_id: None,
        }],
        None,
    )
    .await?;

    Ok(json!({
        "success": true,
        "model": resp.model,
        "message_count": items.len(),
        "triage": normalize_ascii_prose(&resp.content),
    }))
}

/// AI Workflow 2: Draft a tone-controlled reply grounded in context (never auto-sends).
pub async fn draft_reply(
    cfg: &CommsConfig,
    context: &str,
    instruction: &str,
    tone: &str,
) -> CommsResult<Value> {
    if context.trim().is_empty() && instruction.trim().is_empty() {
        return Err(CommsError::InvalidInput(
            "context or instruction is required to draft a reply".to_string(),
        ));
    }
    let chosen_tone = if tone.trim().is_empty() {
        "concise"
    } else {
        tone.trim()
    };
    let system = format!(
        "Draft a single ready-to-send reply in a {chosen_tone} tone. \
         Output clean ASCII text only (no em-dashes, no preamble)."
    );
    let resp = chat_complete(
        &settings_from_config(cfg),
        &system,
        &[ChatMessage {
            role: "user".to_string(),
            content: format!("Context:\n{context}\n\nInstruction:\n{instruction}"),
            tool_call_id: None,
        }],
        None,
    )
    .await?;

    Ok(json!({
        "success": true,
        "model": resp.model,
        "tone": chosen_tone,
        "draft": normalize_ascii_prose(&resp.content),
    }))
}

/// AI Workflow 3: Synthesize inbox, notify history, pending approvals, and optional craft-biz summary
/// into an executive daily briefing.
pub async fn daily_briefing(
    store: &CommsStore,
    cfg: &CommsConfig,
    biz_context: Option<&Value>,
) -> CommsResult<Value> {
    let inbox = store.list_inbound(None, None, 20)?;
    let outbox_failed = store.list_outbox(Some("failed"), 10)?;
    let approvals = store.list_approvals(Some("pending"))?;
    let notifies = store.list_notify_history(15)?;

    let snapshot = json!({
        "inbox_count": inbox.len(),
        "failed_outbox_count": outbox_failed.len(),
        "pending_approvals": approvals,
        "recent_notifies": notifies,
        "craft_biz": biz_context.cloned().unwrap_or(Value::Null),
    });

    let system = "Produce a crisp ASCII executive daily comms briefing with sections: \
                  ## Highlights, ## Pending Approvals, ## Delivery Issues, ## Business & Fleet Follow-Ups. \
                  Never invent numbers not present in the JSON.";
    let resp = chat_complete(
        &settings_from_config(cfg),
        system,
        &[ChatMessage {
            role: "user".to_string(),
            content: serde_json::to_string_pretty(&snapshot)?,
            tool_call_id: None,
        }],
        None,
    )
    .await?;

    Ok(json!({
        "success": true,
        "model": resp.model,
        "briefing": normalize_ascii_prose(&resp.content),
        "counts": {
            "inbox": inbox.len(),
            "failed_outbox": outbox_failed.len(),
            "pending_approvals": approvals.len(),
            "recent_notifies": notifies.len(),
        }
    }))
}
