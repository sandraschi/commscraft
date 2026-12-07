use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::process::Command;

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::NotifyField;
use crate::notify::{dispatch_notify, NotifyRequest, RateLimiter};
use crate::store::CommsStore;

/// Resolve local `smbcraft-mcp.exe` (craft-biz cockpit CLI) without any sibling crate path deps.
pub fn resolve_smbcraft_bin(explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(raw) = explicit {
        let p = PathBuf::from(raw.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let candidates = [
        PathBuf::from(r"D:\Dev\repos\smbcraft\target\release\smbcraft-mcp.exe"),
        std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("Programs")
            .join("SMBCraft")
            .join("smbcraft-mcp.exe"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

/// Execute `smbcraft-mcp.exe tool <tool_name> [args...]` and return parsed JSON.
pub async fn run_smbcraft_tool(
    cfg: &CommsConfig,
    tool_name: &str,
    extra_args: &[String],
) -> CommsResult<Value> {
    let bin = cfg.smbcraft_bin.as_deref().ok_or_else(|| {
        CommsError::NotConfigured(
            "smbcraft-mcp executable not found; set SMBCRAFT_MCP_BIN or build smbcraft".to_string(),
        )
    })?;
    run_smbcraft_binary(bin, tool_name, extra_args).await
}

pub async fn run_smbcraft_binary(
    bin: &Path,
    tool_name: &str,
    extra_args: &[String],
) -> CommsResult<Value> {
    let mut cmd = Command::new(bin);
    cmd.arg("tool").arg(tool_name).args(extra_args);
    let output = tokio::time::timeout(Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| {
            CommsError::Subprocess(format!("smbcraft-mcp tool {tool_name} timed out after 15s"))
        })?
        .map_err(|e| CommsError::Subprocess(format!("failed to spawn smbcraft-mcp: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        let msg = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("smbcraft-mcp exited with {}", output.status)
        };
        return Err(CommsError::Subprocess(msg));
    }
    if stdout.is_empty() {
        return Ok(json!({}));
    }
    match serde_json::from_str::<Value>(&stdout) {
        Ok(parsed) => Ok(parsed),
        Err(_) => Ok(json!({ "raw": stdout })),
    }
}

/// Route a structured `craft-biz` / `smbcraft` business event through the Universal Fleet Notify Bus.
#[allow(clippy::too_many_arguments)]
pub async fn route_biz_event(
    store: &CommsStore,
    cfg: &CommsConfig,
    limiter: &RateLimiter,
    event_kind: &str,
    entity_id: &str,
    title: &str,
    summary: &str,
    channel_id: &str,
    dry_run: bool,
) -> CommsResult<Value> {
    if event_kind.trim().is_empty() || title.trim().is_empty() {
        return Err(CommsError::InvalidInput(
            "event_kind and title are required for biz_notify_event".to_string(),
        ));
    }
    let severity = match event_kind.trim().to_ascii_lowercase().as_str() {
        "invoice_overdue" | "expense_flagged" => "warning",
        "payment_failed" | "compliance_alert" => "error",
        "invoice_paid" | "contract_signed" => "success",
        _ => "info",
    };
    let dedupe_key = if entity_id.trim().is_empty() {
        String::new()
    } else {
        format!(
            "biz:{}:{}",
            event_kind.trim().to_ascii_lowercase(),
            entity_id.trim()
        )
    };
    let req = NotifyRequest {
        title: format!("[Craft-Biz] {title}"),
        body: summary.to_string(),
        severity: severity.to_string(),
        topic: "biz".to_string(),
        repo: "smbcraft".to_string(),
        fields: vec![
            NotifyField {
                name: "Event".to_string(),
                value: event_kind.to_string(),
                inline: true,
            },
            NotifyField {
                name: "Entity".to_string(),
                value: if entity_id.trim().is_empty() {
                    "-".to_string()
                } else {
                    entity_id.to_string()
                },
                inline: true,
            },
        ],
        dedupe_key,
        channel_id: channel_id.to_string(),
        dry_run,
    };
    dispatch_notify(store, cfg, limiter, &req).await
}

/// Format a polite, ASCII-clean client invoice reminder draft from an invoice JSON object.
pub fn build_invoice_reminder_draft(invoice: &Value) -> String {
    let number = invoice
        .get("number")
        .or_else(|| invoice.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("INV-?");
    let client = invoice
        .get("client_name")
        .or_else(|| invoice.get("client"))
        .and_then(Value::as_str)
        .unwrap_or("Client");
    let amount = invoice
        .get("total")
        .or_else(|| invoice.get("amount"))
        .map(Value::to_string)
        .unwrap_or_else(|| "?".to_string());
    let due = invoice
        .get("due_date")
        .and_then(Value::as_str)
        .unwrap_or("overdue");
    format!(
        "Hello {client}, friendly reminder regarding invoice {number} (amount {amount}, due {due}). \
         Please let us know if you need a copy or have already arranged payment. Thank you!"
    )
}
