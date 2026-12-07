use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::process::Command;

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, NotifyField};
use crate::notify::{dispatch_notify, NotifyRequest, RateLimiter};
use crate::store::CommsStore;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MobileCommand {
    Todo { text: String },
    Claim { repo: String },
    Release { repo: String },
    Status,
    Ci,
}

/// Parse mobile chat commands (`!todo`, `!claim`, `!release`, `!status`, `!ci`).
pub fn parse_mobile_command(input: &str) -> Option<MobileCommand> {
    let trimmed = input.trim();
    if !trimmed.starts_with('!') {
        return None;
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let verb = parts.next()?.to_ascii_lowercase();
    let rest = parts.next().unwrap_or("").trim().to_string();
    match verb.as_str() {
        "!todo" if !rest.is_empty() => Some(MobileCommand::Todo { text: rest }),
        "!claim" if !rest.is_empty() => Some(MobileCommand::Claim { repo: rest }),
        "!release" if !rest.is_empty() => Some(MobileCommand::Release { repo: rest }),
        "!status" => Some(MobileCommand::Status),
        "!ci" => Some(MobileCommand::Ci),
        _ => None,
    }
}

/// Execute `devcraft-mcp.exe tool <tool_name> [args...]` and parse stdout JSON.
pub async fn run_devcraft_tool(
    cfg: &CommsConfig,
    tool_name: &str,
    extra_args: &[String],
) -> CommsResult<Value> {
    let bin = cfg.devcraft_bin.as_deref().ok_or_else(|| {
        CommsError::NotConfigured(
            "devcraft-mcp executable not found; set DEVCRAFT_MCP_BIN".to_string(),
        )
    })?;
    run_devcraft_binary(bin, tool_name, extra_args).await
}

pub async fn run_devcraft_binary(
    bin: &Path,
    tool_name: &str,
    extra_args: &[String],
) -> CommsResult<Value> {
    let mut cmd = Command::new(bin);
    cmd.arg("tool").arg(tool_name).args(extra_args);
    let output = tokio::time::timeout(Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| {
            CommsError::Subprocess(format!("devcraft-mcp tool {tool_name} timed out after 15s"))
        })?
        .map_err(|e| CommsError::Subprocess(format!("failed to spawn devcraft-mcp: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        let msg = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("devcraft-mcp exited with {}", output.status)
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

/// Build a morning digest NotifyRequest from a DevCraft `devcraft_status` payload.
pub fn build_morning_digest_request(
    status_payload: &Value,
    channel_id: &str,
    dry_run: bool,
) -> NotifyRequest {
    let num = |k: &str| status_payload.get(k).and_then(Value::as_i64).unwrap_or(0);
    let stale_claims = num("stale_claims");
    let digest_stale = status_payload
        .get("digest_stale")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let version = status_payload
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("?");
    let root = status_payload
        .get("root")
        .and_then(Value::as_str)
        .unwrap_or("");
    let digest_age = status_payload
        .get("digest_age_hours")
        .map(Value::to_string)
        .unwrap_or_else(|| "?".to_string());

    let fields = vec![
        NotifyField {
            name: "Crafts".to_string(),
            value: num("crafts").to_string(),
            inline: true,
        },
        NotifyField {
            name: "Dirty Worktrees".to_string(),
            value: num("dirty_worktrees").to_string(),
            inline: true,
        },
        NotifyField {
            name: "Open Todos".to_string(),
            value: num("todos_open").to_string(),
            inline: true,
        },
        NotifyField {
            name: "Claims (Stale)".to_string(),
            value: format!("{} ({stale_claims})", num("claims")),
            inline: true,
        },
        NotifyField {
            name: "Open Issues / PRs".to_string(),
            value: format!("{} / {}", num("open_issues"), num("open_prs")),
            inline: true,
        },
        NotifyField {
            name: "Digest Age".to_string(),
            value: format!(
                "{digest_age}h ({})",
                if digest_stale { "stale" } else { "fresh" }
            ),
            inline: true,
        },
    ];

    let severity = if digest_stale || stale_claims > 0 {
        "warning"
    } else {
        "info"
    };

    NotifyRequest {
        title: "DevCraft Morning Fleet Digest".to_string(),
        body: format!(
            "DevCraft v{version} workspace `{root}`. Sync drift: {} | Stale PRs: {}.",
            num("sync_drift"),
            num("stale_prs")
        ),
        severity: severity.to_string(),
        topic: "digest".to_string(),
        repo: String::new(),
        fields,
        dedupe_key: String::new(),
        channel_id: channel_id.to_string(),
        dry_run,
    }
}

/// Dispatch a mobile `!` command through DevCraft.
pub async fn execute_mobile_command(cfg: &CommsConfig, raw: &str) -> CommsResult<Value> {
    let cmd = parse_mobile_command(raw)
        .ok_or_else(|| CommsError::InvalidInput(format!("unrecognized mobile command: '{raw}'")))?;
    match cmd {
        MobileCommand::Status => run_devcraft_tool(cfg, "devcraft_status", &[]).await,
        MobileCommand::Ci => run_devcraft_tool(cfg, "devcraft_ci_failures", &[]).await,
        MobileCommand::Todo { text } => {
            run_devcraft_tool(cfg, "devcraft_todo_add", &["--text".to_string(), text]).await
        }
        MobileCommand::Claim { repo } => {
            run_devcraft_tool(cfg, "devcraft_claim", &["--repo".to_string(), repo]).await
        }
        MobileCommand::Release { repo } => {
            run_devcraft_tool(cfg, "devcraft_release", &["--repo".to_string(), repo]).await
        }
    }
}

/// Route a list of CI failure items through the notify bus with deterministic `dedupe_key`.
pub async fn route_ci_failures(
    store: &CommsStore,
    cfg: &CommsConfig,
    limiter: &RateLimiter,
    failures: &[Value],
    channel_id: &str,
    dry_run: bool,
) -> CommsResult<Vec<Value>> {
    let mut results = Vec::new();
    for item in failures {
        let repo = item
            .get("repo")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let workflow = item.get("workflow").and_then(Value::as_str).unwrap_or("ci");
        let branch = item.get("branch").and_then(Value::as_str).unwrap_or("main");
        let url = item.get("url").and_then(Value::as_str).unwrap_or("");
        let dedupe_key = format!("ci:{repo}:{workflow}:{branch}");
        let req = NotifyRequest {
            title: format!("CI Failed: {repo} ({workflow})"),
            body: format!("Branch `{branch}` failed. {url}"),
            severity: "error".to_string(),
            topic: "ci".to_string(),
            repo: repo.to_string(),
            fields: vec![
                NotifyField {
                    name: "Repo".to_string(),
                    value: repo.to_string(),
                    inline: true,
                },
                NotifyField {
                    name: "Branch".to_string(),
                    value: branch.to_string(),
                    inline: true,
                },
            ],
            dedupe_key,
            channel_id: channel_id.to_string(),
            dry_run,
        };
        results.push(dispatch_notify(store, cfg, limiter, &req).await?);
    }
    Ok(results)
}

/// Create a phone-in-the-loop approval record and optionally post a card to `#approvals`.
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
    let target_ch = if !channel_id.trim().is_empty() {
        channel_id.trim().to_string()
    } else {
        cfg.discord_approvals_channel_id
            .clone()
            .or_else(|| cfg.discord_notify_channel_id.clone())
            .unwrap_or_default()
    };

    let mut message_id = String::new();
    if !dry_run && !target_ch.is_empty() && cfg.discord_token.is_some() {
        let req = NotifyRequest {
            title: format!("Approval Requested: {title}"),
            body: format!("Action: `{action}`\n{details}\nReact check to approve or X to reject."),
            severity: "warning".to_string(),
            topic: "approvals".to_string(),
            repo: String::new(),
            fields: vec![],
            dedupe_key: String::new(),
            channel_id: target_ch.clone(),
            dry_run: false,
        };
        if let Ok(dispatched) = dispatch_notify(store, cfg, limiter, &req).await {
            message_id = dispatched
                .get("message_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
        }
    }

    let record = store.create_approval(
        title,
        action,
        details,
        AdapterKind::Discord,
        &target_ch,
        &message_id,
    )?;
    Ok(json!({
        "success": true,
        "dry_run": dry_run,
        "approval": record,
    }))
}

/// Auto-map local fleet repo directories to matching Discord guild channels (`#repo`, `#repo-<name>`).
pub async fn sync_repo_channel_routes(
    store: &CommsStore,
    cfg: &CommsConfig,
    guild_id: &str,
    repos_root: &Path,
) -> CommsResult<Value> {
    if !repos_root.is_dir() {
        return Err(CommsError::InvalidInput(format!(
            "repos_root '{}' is not a directory",
            repos_root.display()
        )));
    }
    let mut repo_names = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(repos_root)? {
        let entry = entry?;
        if entry.path().is_dir() {
            if let Some(name) = entry.file_name().to_str() {
                let lower = name.trim().to_ascii_lowercase();
                if !lower.is_empty() && !lower.starts_with('.') && !lower.starts_with('_') {
                    repo_names.insert(lower);
                }
            }
        }
    }

    let client = crate::adapters::discord::DiscordClient::from_config(cfg)?;
    let channels = client.list_channels(guild_id).await?;
    let mut matched = Vec::new();

    for ch in channels {
        if ch.kind != "text" && ch.kind != "announcement" && ch.kind != "forum" {
            continue;
        }
        let cname = ch.name.trim().to_ascii_lowercase();
        let candidate = cname.strip_prefix("repo-").unwrap_or(&cname);
        if repo_names.contains(candidate) {
            let key = format!("repo:{candidate}");
            let route = store.upsert_notify_route(
                &key,
                AdapterKind::Discord,
                &ch.id,
                &format!("#{cname}"),
            )?;
            matched.push(route);
        }
    }

    Ok(json!({
        "success": true,
        "guild_id": guild_id,
        "repos_scanned": repo_names.len(),
        "matched_count": matched.len(),
        "routes": matched,
    }))
}
