use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, Message};
use crate::sanitize::{normalize_ascii_prose, truncate_chars};
use crate::store::CommsStore;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReactionWorkflow {
    Approve,
    Reject,
    DistillMemops,
    CreateDevcraftTodo,
    Bookmark,
    Ignore,
}

/// Map an emoji reaction (Unicode or ASCII alias) to a deterministic workflow action.
pub fn classify_reaction(emoji: &str) -> ReactionWorkflow {
    let e = emoji.trim();
    match e {
        "\u{2705}" | "white_check_mark" | "approve" | "ok" => ReactionWorkflow::Approve,
        "\u{274C}" | "x" | "reject" => ReactionWorkflow::Reject,
        "\u{1F9E0}" | "brain" | "memops" => ReactionWorkflow::DistillMemops,
        "\u{1F4CC}" | "pushpin" | "todo" => ReactionWorkflow::CreateDevcraftTodo,
        "\u{1F516}" | "bookmark" => ReactionWorkflow::Bookmark,
        _ => ReactionWorkflow::Ignore,
    }
}

/// Format messages into a clean ASCII transcript for summarization or fallback.
pub fn format_transcript(messages: &[Message]) -> String {
    let mut lines = Vec::new();
    for m in messages {
        let content = normalize_ascii_prose(m.content.trim());
        if !content.is_empty() {
            let author = normalize_ascii_prose(&m.author);
            lines.push(format!("- **{author}**: {content}"));
        }
    }
    if lines.is_empty() {
        "(empty messages)".to_string()
    } else {
        lines.join("\n")
    }
}

/// Summarize a transcript via local Ollama OpenAI-compatible API; falls back cleanly to raw transcript if offline.
pub async fn summarize_with_ollama(
    cfg: &CommsConfig,
    title: &str,
    transcript: &str,
) -> (String, bool) {
    let today = Utc::now().format("%Y-%m-%d").to_string();
    let clipped = truncate_chars(transcript, 12_000);
    let prompt = format!(
        "Today is {today}. Summarize this discussion titled '{title}' into clean ASCII markdown \
         (no em-dashes, no smart quotes). Include sections: ## Summary, ## Decisions, ## Action Items.\n\n{clipped}"
    );
    let url = format!(
        "{}/chat/completions",
        cfg.ollama_base_url.trim_end_matches('/')
    );
    if let Ok(client) = Client::builder().timeout(Duration::from_secs(20)).build() {
        if let Ok(resp) = client
            .post(&url)
            .json(&json!({
                "model": cfg.ollama_model,
                "messages": [{ "role": "user", "content": prompt }],
                "temperature": 0.2
            }))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    if let Some(content) = v
                        .get("choices")
                        .and_then(Value::as_array)
                        .and_then(|arr| arr.first())
                        .and_then(|c| c.get("message"))
                        .and_then(|m| m.get("content"))
                        .and_then(Value::as_str)
                    {
                        let normalized = normalize_ascii_prose(content.trim());
                        if !normalized.is_empty() {
                            return (normalized, true);
                        }
                    }
                }
            }
        }
    }
    (format!("## Raw Transcript ({title})\n\n{clipped}"), false)
}

/// Distill a list of messages into a Memops note (`POST /api/v1/main/knowledge/entities`).
pub async fn distill_messages_to_memops(
    cfg: &CommsConfig,
    source_label: &str,
    title: &str,
    folder: &str,
    tags: &[String],
    messages: &[Message],
    dry_run: bool,
) -> CommsResult<Value> {
    if messages.is_empty() {
        return Err(CommsError::InvalidInput(
            "no messages supplied to distill".to_string(),
        ));
    }
    let stamp = Utc::now().format("%Y-%m-%d").to_string();
    let note_title = if title.trim().is_empty() {
        normalize_ascii_prose(&format!("Comms Distill {source_label} ({stamp})"))
    } else {
        normalize_ascii_prose(title.trim())
    };
    let transcript = format_transcript(messages);
    let (summary_md, used_llm) = summarize_with_ollama(cfg, &note_title, &transcript).await;
    let body_md = format!(
        "# {note_title}\n\n- Source: `{source_label}`\n- Messages: {}\n- Date: {stamp}\n\n{summary_md}\n",
        messages.len()
    );
    let final_tags = if tags.is_empty() {
        vec!["commscraft".to_string(), "distilled".to_string()]
    } else {
        tags.to_vec()
    };
    let payload = json!({
        "title": note_title,
        "folder": if folder.trim().is_empty() { "comms" } else { folder.trim() },
        "entity_type": "note",
        "content": body_md,
        "entity_metadata": { "tags": final_tags },
    });

    if dry_run {
        return Ok(json!({
            "success": true,
            "dry_run": true,
            "used_llm": used_llm,
            "message_count": messages.len(),
            "payload": payload,
        }));
    }

    let client = Client::builder().timeout(Duration::from_secs(15)).build()?;
    let endpoint = format!(
        "{}/api/v1/main/knowledge/entities",
        cfg.memops_url.trim_end_matches('/')
    );
    let resp = client.post(&endpoint).json(&payload).send().await?;
    let status = resp.status();
    let text = resp.text().await?;
    if !status.is_success() {
        return Err(CommsError::Http(format!(
            "Memops HTTP {}: {}",
            status.as_u16(),
            truncate_chars(&text, 300)
        )));
    }
    let memops_response: Value =
        serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }));
    Ok(json!({
        "success": true,
        "used_llm": used_llm,
        "message_count": messages.len(),
        "title": note_title,
        "memops_response": memops_response,
    }))
}

/// Dispatch an emoji reaction event against local store / approvals / Memops / DevCraft.
#[allow(clippy::too_many_arguments)]
pub async fn handle_reaction_trigger(
    store: &CommsStore,
    cfg: &CommsConfig,
    adapter: AdapterKind,
    channel_id: &str,
    message_id: &str,
    emoji: &str,
    user_id: &str,
    message_text: &str,
    dry_run: bool,
) -> CommsResult<Value> {
    let workflow = classify_reaction(emoji);
    let _ = store.increment_counter("reaction_triggers", 1.0);
    match workflow {
        ReactionWorkflow::Approve | ReactionWorkflow::Reject => {
            let approved = workflow == ReactionWorkflow::Approve;
            let pending = store.list_approvals(Some("pending"))?;
            if let Some(found) = pending.into_iter().find(|a| {
                !message_id.is_empty() && a.adapter == adapter && a.message_id == message_id
            }) {
                if dry_run {
                    return Ok(json!({
                        "success": true,
                        "dry_run": true,
                        "workflow": if approved { "approve" } else { "reject" },
                        "approval": found,
                    }));
                }
                let updated = store.resolve_approval(&found.id, approved, user_id)?;
                return Ok(json!({
                    "success": true,
                    "workflow": if approved { "approve" } else { "reject" },
                    "approval": updated,
                }));
            }
            Ok(json!({
                "success": true,
                "workflow": if approved { "approve" } else { "reject" },
                "note": "no matching pending approval for message_id",
            }))
        }
        ReactionWorkflow::DistillMemops => {
            let msg = Message {
                id: message_id.to_string(),
                adapter,
                channel_id: channel_id.to_string(),
                author: user_id.to_string(),
                content: message_text.to_string(),
                timestamp: Utc::now().to_rfc3339(),
                thread_id: None,
            };
            distill_messages_to_memops(
                cfg,
                &format!("{}:{}", adapter.as_str(), channel_id),
                &format!("Reaction Distill {message_id}"),
                "comms",
                &["commscraft".to_string(), "reaction".to_string()],
                &[msg],
                dry_run,
            )
            .await
        }
        ReactionWorkflow::CreateDevcraftTodo => {
            let todo_text = format!("[{}:{}] {}", adapter.as_str(), channel_id, message_text);
            if dry_run {
                return Ok(json!({
                    "success": true,
                    "dry_run": true,
                    "workflow": "create_devcraft_todo",
                    "todo_text": todo_text,
                }));
            }
            let res = crate::devcraft::run_devcraft_tool(
                cfg,
                "devcraft_todo_add",
                &["--text".to_string(), todo_text.clone()],
            )
            .await?;
            Ok(json!({
                "success": true,
                "workflow": "create_devcraft_todo",
                "todo_text": todo_text,
                "devcraft": res,
            }))
        }
        ReactionWorkflow::Bookmark => {
            if dry_run {
                return Ok(json!({ "success": true, "dry_run": true, "workflow": "bookmark" }));
            }
            let entry = store.store_inbound(
                adapter,
                channel_id,
                user_id,
                "bookmark",
                &format!("[BOOKMARK:{message_id}] {message_text}"),
                30,
            )?;
            Ok(json!({
                "success": true,
                "workflow": "bookmark",
                "inbound_id": entry.id,
            }))
        }
        ReactionWorkflow::Ignore => Ok(json!({
            "success": true,
            "workflow": "ignore",
            "emoji": emoji,
        })),
    }
}
