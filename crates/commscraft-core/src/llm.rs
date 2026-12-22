use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{CommsError, CommsResult};
use crate::sanitize::truncate_chars;
use crate::skills::BUNDLED_SKILLS;
use crate::APP_VERSION;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmProvider {
    Ollama,
    LmStudio,
    OpenAiCompat,
}

impl LlmProvider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama (Local)",
            Self::LmStudio => "LM Studio (Local)",
            Self::OpenAiCompat => "OpenAI-Compatible",
        }
    }

    pub fn is_local(self, base_url: &str) -> bool {
        match self {
            Self::Ollama | Self::LmStudio => true,
            Self::OpenAiCompat => {
                let lower = base_url.to_ascii_lowercase();
                lower.contains("127.0.0.1")
                    || lower.contains("localhost")
                    || lower.contains("[::1]")
            }
        }
    }
}

/// Settings key for the model chosen on the settings page; it wins over `OLLAMA_MODEL`.
pub const MODEL_SETTING: &str = "ai_model";

/// Ollama runs models tagged `cloud` on its servers, even through the local address.
pub fn is_cloud_model(model: &str) -> bool {
    model.ends_with(":cloud") || model.ends_with("-cloud")
}

/// Ollama lists `name:latest` for a model that is asked for as `name`.
pub fn is_installed(model: &str, installed: &[String]) -> bool {
    installed
        .iter()
        .any(|m| m == model || m.strip_suffix(":latest") == Some(model))
}

/// Chat models offered by the configured server, by name.
pub async fn list_models(base_url: &str) -> CommsResult<Vec<String>> {
    let base = base_url.trim().trim_end_matches('/');
    let base = base.strip_suffix("/v1").unwrap_or(base);
    let client = Client::builder().timeout(Duration::from_secs(10)).build()?;
    let resp = client.get(format!("{base}/v1/models")).send().await?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        return Err(CommsError::Http(format!("model list: HTTP {status}")));
    }
    let list: Value = resp.json().await?;
    let mut names: Vec<String> = list["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str())
        .filter(|id| !id.contains("embed"))
        .map(str::to_string)
        .collect();
    names.sort();
    Ok(names)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmSettings {
    pub provider: LlmProvider,
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
}

impl LlmSettings {
    pub fn local_ollama(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            provider: LlmProvider::Ollama,
            base_url: base_url.into(),
            model: model.into(),
            api_key: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCallRequest {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatTurnResponse {
    pub content: String,
    pub tool_calls: Vec<ToolCallRequest>,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrepromptBreakdown {
    pub full_text: String,
    pub estimated_tokens: usize,
    pub parts: Vec<(String, usize)>,
    pub truncated: bool,
}

/// Assemble the 6-part chat preprompt per CRAFT_SKILLS_AND_CHAT_STANDARD section 3.2:
/// 1. Header -> 2. Skills -> 3. Tool catalogue -> 4. Live status -> 5. Selection -> 6. User extra.
pub fn build_chat_preprompt(
    live_status_json: &str,
    selection_json: &str,
    user_extra: &str,
    max_chars: usize,
) -> PrepromptBreakdown {
    let today = Utc::now().format("%Y-%m-%d").to_string();
    let header = format!(
        "You are the in-app assistant for commscraft v{APP_VERSION}. Today is {today} (UTC).\n\
         Rules:\n\
         - Answer from the provided context and tool results.\n\
         - Say clearly when you do not know.\n\
         - Never invent tool names, channel IDs, dates, or counts.\n\
         - Quote the tool result you relied on.\n\
         - Changing data or sending external messages requires calling a tool, which the user will confirm.\n\
         - Use clean ASCII prose (no em-dashes)."
    );

    let skills_block: String = BUNDLED_SKILLS
        .iter()
        .map(|s| format!("### Skill: {}\n{}", s.name, s.body))
        .collect::<Vec<_>>()
        .join("\n\n");

    let catalogue = "Tools available:\n\
         - commscraft_ops: unified non-email comms (status, adapters, send, fetch_recent, inbox, outbox, allowlist, notify bus, devcraft bridge, craft-biz bridge, AI workflows, approvals, memops).\n\
         - commscraft_discord: deep Discord REST v10 operations (guilds, channels, tree, messages, pins, threads, forums, roles, moderation, audit log).\n\
         - commscraft_skill_read: list or read bundled commscraft skills.";

    let status_cap = truncate_chars(live_status_json, 4_000);
    let sel_cap = truncate_chars(selection_json, 4_000);
    let extra_cap = truncate_chars(user_extra, 2_000);

    let raw_parts = vec![
        ("Header".to_string(), header),
        ("Skills".to_string(), truncate_chars(&skills_block, 40_000)),
        ("Tool Catalogue".to_string(), catalogue.to_string()),
        (
            "Live Status".to_string(),
            format!("## Live Status\n{status_cap}"),
        ),
        (
            "Selection".to_string(),
            format!("## Current Selection\n{sel_cap}"),
        ),
        ("User Instructions".to_string(), extra_cap),
    ];

    let mut full = String::new();
    let mut parts_tokens = Vec::new();
    let mut truncated = false;
    let budget = max_chars.max(2_000);

    for (label, text) in raw_parts {
        if text.trim().is_empty() {
            continue;
        }
        let remaining = budget.saturating_sub(full.len());
        if remaining == 0 {
            truncated = true;
            parts_tokens.push((label, 0));
            continue;
        }
        let piece = if text.len() > remaining {
            truncated = true;
            format!(
                "{}\n[truncated]",
                truncate_chars(&text, remaining.saturating_sub(14))
            )
        } else {
            text
        };
        let tok = piece.len() / 4;
        parts_tokens.push((label, tok));
        if !full.is_empty() {
            full.push_str("\n\n");
        }
        full.push_str(&piece);
    }

    let estimated_tokens = full.len() / 4;
    PrepromptBreakdown {
        full_text: full,
        estimated_tokens,
        parts: parts_tokens,
        truncated,
    }
}

/// Classify whether a tool call is strictly read-only (runs automatically)
/// or mutating/external (must show an explicit "Allow once" / "Deny" confirm card).
pub fn is_read_only_call(tool_name: &str, args: &Value) -> bool {
    match tool_name {
        "commscraft_skill_read" => true,
        "commscraft_ops" | "commscraft.ops" => {
            let op = args.get("operation").and_then(Value::as_str).unwrap_or("");
            let dry_run = args
                .get("dry_run")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if dry_run && honours_dry_run(op) {
                return true;
            }
            // With a path these write or read files the person did not pick.
            if args.get("out_path").is_some() {
                return false;
            }
            matches!(
                op,
                "status"
                    | "adapters"
                    | "fetch_recent"
                    | "inbox_list"
                    | "outbox_list"
                    | "allowlist_list"
                    | "notify_route_list"
                    | "notify_history"
                    | "devcraft_status"
                    | "approval_list"
                    | "rules_list"
                    | "rules_evaluate"
                    | "export_snapshot"
                    | "search"
                    | "schedule_list"
                    | "biz_status"
                    | "biz_invoices"
                    | "biz_tasks"
                    | "ai_triage_inbox"
                    | "ai_draft_reply"
                    | "ai_daily_briefing"
                    | "contact_list"
                    | "contact_resolve"
                    | "template_list"
                    | "template_render"
                    | "owner_list"
                    | "chat_list"
                    | "chat_history"
                    | "needs_me"
                    | "approval_get"
                    | "ai_catch_up"
                    | "ai_models"
            )
        }
        "commscraft_discord" | "commscraft.discord" => {
            let op = args.get("operation").and_then(Value::as_str).unwrap_or("");
            matches!(
                op,
                "me" | "guilds"
                    | "channels"
                    | "tree"
                    | "messages"
                    | "pins"
                    | "threads"
                    | "roles"
                    | "invites"
                    | "webhooks"
                    | "audit_log"
            )
        }
        _ => false,
    }
}

/// Operations whose `dry_run` really prevents every side effect. Any other operation ignores
/// the flag, so a model must not be able to skip the confirm card by adding it.
fn honours_dry_run(op: &str) -> bool {
    matches!(
        op,
        "send"
            | "notify_send"
            | "broadcast"
            | "outbox_retry"
            | "schedule_run_due"
            | "template_send"
            | "import_snapshot"
            | "migrate_legacy"
            | "ingest_webhook"
            | "memops_distill"
            | "devcraft_digest"
            | "reaction_trigger"
            | "biz_notify_event"
            | "approval_create"
    )
}

/// Native OpenAI-compatible / Ollama chat completion call with optional tool definitions.
/// Errors are always returned as `Err(...)` -- never invents fallback assistant prose.
pub async fn chat_complete(
    settings: &LlmSettings,
    system_prompt: &str,
    history: &[ChatMessage],
    tools_schema: Option<&[Value]>,
) -> CommsResult<ChatTurnResponse> {
    if settings.model.trim().is_empty() {
        return Err(CommsError::NotConfigured(
            "no LLM model selected; set OLLAMA_MODEL or configure model in Settings".to_string(),
        ));
    }
    if settings.base_url.trim().is_empty() {
        return Err(CommsError::NotConfigured(
            "LLM base URL is empty; configure Ollama or LM Studio endpoint".to_string(),
        ));
    }

    let mut messages = vec![json!({ "role": "system", "content": system_prompt })];
    for m in history {
        let mut obj = json!({ "role": m.role, "content": m.content });
        if let Some(id) = &m.tool_call_id {
            obj["tool_call_id"] = json!(id);
        }
        messages.push(obj);
    }

    let base = settings.base_url.trim().trim_end_matches('/');
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else if base.ends_with("/v1") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    };

    let mut body = json!({
        "model": settings.model.trim(),
        "messages": messages,
        "stream": false,
        "temperature": 0.2,
    });
    if let Some(tools) = tools_schema {
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools.to_vec());
        }
    }

    // Loading a large model from disk takes a while before the first answer.
    let client = Client::builder()
        .timeout(Duration::from_secs(120))
        .build()?;
    let mut req = client.post(&url).json(&body);
    if let Some(key) = settings.api_key.as_deref() {
        if !key.trim().is_empty() {
            req = req.header("Authorization", format!("Bearer {}", key.trim()));
        }
    }

    let resp = req.send().await?;
    let status = resp.status();
    let raw = resp.text().await?;
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(CommsError::NotConfigured(format!(
            "the AI model '{}' is not available at {base}; choose another under Adapters & Settings",
            settings.model.trim()
        )));
    }
    if !status.is_success() {
        return Err(CommsError::Http(format!(
            "LLM HTTP {} from {url}: {}",
            status.as_u16(),
            truncate_chars(&raw, 300)
        )));
    }

    let parsed: Value = serde_json::from_str(&raw)?;
    let msg = parsed
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|c| c.get("message"))
        .ok_or_else(|| CommsError::Serde("LLM response missing choices[0].message".to_string()))?;

    let content = msg
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    let mut tool_calls = Vec::new();
    if let Some(arr) = msg.get("tool_calls").and_then(Value::as_array) {
        for tc in arr {
            let id = tc
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("call_0")
                .to_string();
            let func = tc.get("function").unwrap_or(&Value::Null);
            let name = func
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let args_val = match func.get("arguments") {
                Some(Value::String(s)) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
                Some(other) => other.clone(),
                None => json!({}),
            };
            if !name.is_empty() {
                tool_calls.push(ToolCallRequest {
                    id,
                    name,
                    arguments: args_val,
                });
            }
        }
    }

    if content.is_empty() && tool_calls.is_empty() {
        return Err(CommsError::Http(
            "LLM returned empty content and no tool calls".to_string(),
        ));
    }

    Ok(ChatTurnResponse {
        content,
        tool_calls,
        model: settings.model.clone(),
    })
}

/// OpenAI-format tool definitions exposed to the in-app chat model.
pub fn chat_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "commscraft_ops",
                "description": "Run a commscraft_ops operation (status, adapters, inbox_list, outbox_list, send, notify_send, devcraft_status, biz_status, biz_invoices, ai_triage_inbox, etc.)",
                "parameters": {
                    "type": "object",
                    "required": ["operation"],
                    "properties": {
                        "operation": { "type": "string" },
                        "adapter": { "type": "string" },
                        "target_id": { "type": "string" },
                        "channel_id": { "type": "string" },
                        "text": { "type": "string" },
                        "title": { "type": "string" },
                        "body": { "type": "string" },
                        "dry_run": { "type": "boolean" }
                    }
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "commscraft_discord",
                "description": "Run a deep Discord REST v10 operation (guilds, channels, tree, messages, send, roles, threads, audit_log)",
                "parameters": {
                    "type": "object",
                    "required": ["operation"],
                    "properties": {
                        "operation": { "type": "string" },
                        "guild_id": { "type": "string" },
                        "channel_id": { "type": "string" },
                        "content": { "type": "string" },
                        "limit": { "type": "integer" }
                    }
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "commscraft_skill_read",
                "description": "List or read bundled commscraft skills",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" }
                    }
                }
            }
        }),
    ]
}
