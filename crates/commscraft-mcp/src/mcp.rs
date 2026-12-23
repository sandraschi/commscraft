use std::io::{BufRead, Write};

use commscraft_core::{CommsEngine, APP_VERSION};
use serde_json::{json, Value};

/// Newest MCP revision this server speaks.
pub const MCP_PROTOCOL_VERSION: &str = "2026-07-28";

/// Revisions this server can answer in (BUG-098). On `initialize` the client's requested
/// version is echoed when listed, else [`MCP_PROTOCOL_VERSION`].
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    MCP_PROTOCOL_VERSION,
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

pub fn negotiate_protocol(params: Option<&Value>) -> &'static str {
    let asked = params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(Value::as_str);
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .find(|v| Some(*v) == asked)
        .unwrap_or(MCP_PROTOCOL_VERSION)
}

/// Pure-function MCP `tools/list` schema for the two portmanteau tools.
pub fn tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "commscraft_ops",
                "description": "Unified non-email communications cockpit: status, adapters, send, inbox (list/store/prune), outbox, allowlist, Universal Fleet Notify Bus, DevCraft bridge (status/digest/mobile commands), remote approvals, Memops distiller, emoji reaction triggers, automation rules, contacts directory, message templates, snapshot export/import, and inbound webhook ingestion.",
                "inputSchema": {
                    "type": "object",
                    "required": ["operation"],
                    "properties": {
                        "operation": {
                            "type": "string",
                            "enum": [
                                "status",
                                "adapters",
                                "send",
                                "fetch_recent",
                                "inbox_store",
                                "inbox_list",
                                "inbox_prune",
                                "outbox_list",
                                "outbox_retry",
                                "broadcast",
                                "search",
                                "schedule_upsert",
                                "schedule_list",
                                "schedule_delete",
                                "schedule_run_due",
                                "allowlist_list",
                                "allowlist_set",
                                "allowlist_remove",
                                "notify_send",
                                "notify_route_set",
                                "notify_route_list",
                                "notify_history",
                                "devcraft_status",
                                "devcraft_digest",
                                "devcraft_command",
                                "devcraft_sync_routes",
                                "approval_create",
                                "approval_list",
                                "approval_resolve",
                                "memops_distill",
                                "reaction_trigger",
                                "rules_list",
                                "rules_upsert",
                                "rules_evaluate",
                                "migrate_legacy",
                                "export_snapshot",
                                "ai_triage_inbox",
                                "ai_draft_reply",
                                "ai_daily_briefing",
                                "biz_status",
                                "biz_invoices",
                                "biz_tasks",
                                "biz_notify_event",
                                "contact_upsert",
                                "contact_list",
                                "contact_delete",
                                "contact_resolve",
                                "template_upsert",
                                "template_list",
                                "template_delete",
                                "template_render",
                                "template_send",
                                "import_snapshot",
                                "ingest_webhook",
                                "matrix_upload_send",
                                "owner_list",
                                "owner_set",
                                "owner_remove",
                                "chat_list",
                                "chat_sync",
                                "chat_history",
                                "chat_mark_read",
                                "needs_me",
                                "needs_me_hide",
                                "approval_get",
                                "ai_catch_up",
                                "ai_models"
                            ]
                        },
                        "adapter": { "type": "string" },
                        "target_id": { "type": "string" },
                        "channel_id": { "type": "string" },
                        "guild_id": { "type": "string" },
                        "repos_root": { "type": "string" },
                        "text": { "type": "string" },
                        "title": { "type": "string" },
                        "body": { "type": "string" },
                        "severity": { "type": "string" },
                        "topic": { "type": "string" },
                        "repo": { "type": "string" },
                        "dedupe_key": { "type": "string" },
                        "route_key": { "type": "string" },
                        "label": { "type": "string" },
                        "command": { "type": "string" },
                        "id": { "type": "string" },
                        "action": { "type": "string" },
                        "details": { "type": "string" },
                        "approved": { "type": "boolean" },
                        "resolved_by": { "type": "string" },
                        "folder": { "type": "string" },
                        "message_id": { "type": "string" },
                        "emoji": { "type": "string" },
                        "user_id": { "type": "string" },
                        "message_text": { "type": "string" },
                        "status": { "type": "string" },
                        "limit": { "type": "integer" },
                        "enabled": { "type": "boolean" },
                        "dry_run": { "type": "boolean" },
                        "context": { "type": "string" },
                        "instruction": { "type": "string" },
                        "tone": { "type": "string" },
                        "event_kind": { "type": "string" },
                        "entity_id": { "type": "string" },
                        "query": { "type": "string" },
                        "targets": { "type": "array" },
                        "interval_minutes": { "type": "integer" },
                        "next_run_at": { "type": "string" },
                        "discord_db": { "type": "string" },
                        "comms_db": { "type": "string" },
                        "out_path": { "type": "string" },
                        "in_path": { "type": "string" },
                        "snapshot": { "type": "object" },
                        "name": { "type": "string" },
                        "display_name": { "type": "string" },
                        "tags": { "type": "array", "items": { "type": "string" } },
                        "tag": { "type": "string" },
                        "notes": { "type": "string" },
                        "preferred_adapter": { "type": "string" },
                        "preferred_target": { "type": "string" },
                        "handles": { "type": "object" },
                        "description": { "type": "string" },
                        "vars": { "type": "object" },
                        "strict": { "type": "boolean" },
                        "source": { "type": "string" },
                        "payload": { "type": "object" },
                        "raw_body": { "type": "string" },
                        "signature": { "type": "string" },
                        "secret": { "type": "string" },
                        "room_id": { "type": "string" },
                        "file_path": { "type": "string" },
                        "content_type": { "type": "string" },
                        "caption": { "type": "string" },
                        "key": { "type": "string" },
                        "wait_secs": { "type": "integer" }
                    }
                }
            },
            {
                "name": "commscraft_discord",
                "description": "Deep Discord operations: bot identity, guilds, channels, channel tree, messages (read/send/edit/delete), pins, reactions, threads, forum posts, roles, permission overwrites, bans, timeouts, invites, webhooks, and audit logs.",
                "inputSchema": {
                    "type": "object",
                    "required": ["operation"],
                    "properties": {
                        "operation": {
                            "type": "string",
                            "enum": [
                                "me",
                                "guilds",
                                "channels",
                                "tree",
                                "messages",
                                "send",
                                "edit",
                                "delete",
                                "pins",
                                "pin",
                                "unpin",
                                "react",
                                "threads",
                                "create_thread",
                                "forum_post",
                                "roles",
                                "permission_overwrite",
                                "ban",
                                "timeout",
                                "invites",
                                "webhooks",
                                "audit_log"
                            ]
                        },
                        "guild_id": { "type": "string" },
                        "channel_id": { "type": "string" },
                        "message_id": { "type": "string" },
                        "user_id": { "type": "string" },
                        "overwrite_id": { "type": "string" },
                        "overwrite_type": { "type": "integer" },
                        "allow": { "type": "string" },
                        "deny": { "type": "string" },
                        "content": { "type": "string" },
                        "title": { "type": "string" },
                        "name": { "type": "string" },
                        "emoji": { "type": "string" },
                        "until_iso": { "type": "string" },
                        "delete_message_seconds": { "type": "integer" },
                        "limit": { "type": "integer" }
                    }
                }
            },
            {
                "name": "commscraft_skill_read",
                "description": "List bundled commscraft skills (no name) or read one skill body by name.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" }
                    }
                }
            }
        ]
    })
}

/// Pure-function MCP `tools/call` dispatcher.
pub async fn call_tool(engine: &CommsEngine, name: &str, args: &Value) -> Value {
    let op = args
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("status");
    match name {
        // An agent must not be able to sign a decision with the owner's name.
        "commscraft_ops" | "commscraft.ops" if op == "approval_resolve" => {
            let mut args = args.clone();
            args["resolved_by"] = json!("agent (MCP or CLI)");
            engine.dispatch_ops(op, &args).await
        }
        "commscraft_ops" | "commscraft.ops" => engine.dispatch_ops(op, args).await,
        "commscraft_discord" | "commscraft.discord" => engine.dispatch_discord(op, args).await,
        "commscraft_skill_read" => {
            if let Some(skill_name) = args
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                match commscraft_core::skills::get_skill(skill_name) {
                    Some(s) => json!({
                        "success": true,
                        "name": s.name,
                        "uri": s.uri,
                        "body": s.body
                    }),
                    None => json!({
                        "success": false,
                        "code": "invalid_input",
                        "error": format!("unknown skill '{skill_name}'")
                    }),
                }
            } else {
                json!({
                    "success": true,
                    "skills": commscraft_core::skills::BUNDLED_SKILLS
                        .iter()
                        .map(|s| json!({ "name": s.name, "uri": s.uri, "description": s.description }))
                        .collect::<Vec<_>>()
                })
            }
        }
        other => json!({
            "success": false,
            "code": "unknown_tool",
            "error": format!("unknown tool '{other}'; expected 'commscraft_ops', 'commscraft_discord', or 'commscraft_skill_read'")
        }),
    }
}

/// Handle a single JSON-RPC 2.0 request line. Returns `None` for notifications.
pub async fn handle_jsonrpc_message(engine: &CommsEngine, msg: &Value) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let id = msg.get("id").cloned();

    // Notifications (no id) get no response.
    if method.starts_with("notifications/") || id.is_none() {
        return None;
    }

    let req_id = id.unwrap_or(Value::Null);
    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "protocolVersion": negotiate_protocol(msg.get("params")),
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false }
                },
                "serverInfo": {
                    "name": "commscraft-mcp",
                    "version": APP_VERSION
                }
            }
        })),
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {}
        })),
        "resources/list" => {
            let items: Vec<Value> = commscraft_core::skills::BUNDLED_SKILLS
                .iter()
                .map(|s| {
                    json!({
                        "uri": s.uri,
                        "name": s.name,
                        "description": s.description,
                        "mimeType": "text/markdown"
                    })
                })
                .collect();
            Some(json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": { "resources": items }
            }))
        }
        "resources/read" => {
            let uri = msg
                .get("params")
                .and_then(|p| p.get("uri"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if let Some(skill) = commscraft_core::skills::get_skill(uri) {
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "contents": [{
                            "uri": skill.uri,
                            "mimeType": "text/markdown",
                            "text": skill.body
                        }]
                    }
                }))
            } else {
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {
                        "code": -32002,
                        "message": format!("Resource not found: {uri}")
                    }
                }))
            }
        }
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": tools_list()
        })),
        "tools/call" => {
            let params = msg.get("params").unwrap_or(&Value::Null);
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").unwrap_or(&Value::Null);
            let payload = call_tool(engine, tool_name, args).await;
            let is_error = payload.get("success").and_then(Value::as_bool) == Some(false);
            let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| {
                "{\"success\":false,\"error\":\"serialization error\"}".to_string()
            });
            Some(json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "content": [{ "type": "text", "text": text }],
                    "isError": is_error
                }
            }))
        }
        other => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {other}")
            }
        })),
    }
}

/// Run the line-delimited MCP 2024-11-05 stdio server.
/// Stdout is 100% pure JSON-RPC; diagnostics go strictly to stderr.
pub async fn run_mcp_stdio(engine: &CommsEngine) -> Result<(), String> {
    eprintln!("commscraft-mcp v{APP_VERSION} ready on stdio (MCP {MCP_PROTOCOL_VERSION})");
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    for line_res in stdin.lock().lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(err) => {
                eprintln!("commscraft-mcp stdin read error: {err}");
                break;
            }
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                });
                let _ = writeln!(out, "{err_resp}");
                let _ = out.flush();
                continue;
            }
        };
        if let Some(resp) = handle_jsonrpc_message(engine, &parsed).await {
            if let Err(err) = writeln!(out, "{resp}") {
                eprintln!("commscraft-mcp stdout write error: {err}");
                break;
            }
            let _ = out.flush();
        }
    }
    Ok(())
}
