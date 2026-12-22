//! "Needs me": everything waiting for the owner in one list. Open approvals, unread mentions
//! and direct messages come from the local store, failed CI runs from DevCraft.

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai_workflows;
use crate::approvals::short_code;
use crate::bus::CommsEngine;
use crate::devcraft::run_devcraft_tool;
use crate::error::{CommsError, CommsResult};
use crate::model::AdapterKind;
use crate::store::CommsStore;

const MAX_MENTIONS: usize = 50;
/// CI results older than this are shown with a warning.
const CI_STALE_HOURS: i64 = 6;
/// Kept below the usual timeout of MCP clients.
const MAX_WAIT_SECS: u64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedsKind {
    Approval,
    Mention,
    Ci,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeedsItem {
    pub kind: NeedsKind,
    /// Approval id, inbound message id or CI run address; also used to hide a CI item.
    pub key: String,
    pub title: String,
    pub detail: String,
    /// RFC 3339.
    pub at: String,
    /// The conversation to open, for mentions.
    pub adapter: Option<AdapterKind>,
    pub channel_id: String,
}

/// Open approvals and unread mentions. Reads only the local store.
pub fn local_items(store: &CommsStore) -> CommsResult<Vec<NeedsItem>> {
    let mut out: Vec<NeedsItem> = store
        .list_approvals(Some("pending"))?
        .into_iter()
        .map(|a| NeedsItem {
            kind: NeedsKind::Approval,
            title: a.title,
            detail: format!("{}\n{}\nCode {}", a.action, a.details, short_code(&a.id))
                .replace("\n\n", "\n"),
            at: a.created_at,
            adapter: None,
            channel_id: String::new(),
            key: a.id,
        })
        .collect();
    let chats = store.list_chats()?;
    for m in store.unread_for_me(MAX_MENTIONS)? {
        let chat = chats
            .iter()
            .find(|c| c.adapter == m.adapter && c.channel_id == m.channel_id)
            .map(|c| c.name.as_str())
            .filter(|n| !n.is_empty() && *n != m.author_name);
        out.push(NeedsItem {
            kind: NeedsKind::Mention,
            key: m.id.to_string(),
            title: match chat {
                Some(chat) => format!("{} in {chat}", m.author_name),
                None => m.author_name.clone(),
            },
            detail: m.text,
            at: m.received_at,
            adapter: Some(m.adapter),
            channel_id: m.channel_id,
        });
    }
    Ok(out)
}

/// The latest failure per repo, workflow and branch, plus a note when the data is old.
///
/// DevCraft lists every failed run it saw at its last fleet scan, so ten red runs of one
/// workflow would otherwise look like ten problems.
pub fn ci_items(payload: &Value, now: DateTime<Utc>) -> (Vec<NeedsItem>, Option<String>) {
    let field = |run: &Value, key: &str| run[key].as_str().unwrap_or_default().to_string();
    let mut latest: BTreeMap<(String, String, String), (NeedsItem, usize)> = BTreeMap::new();
    for run in payload["runs"].as_array().into_iter().flatten() {
        let (repo, name, branch) = (
            field(run, "repo"),
            field(run, "name"),
            field(run, "head_branch"),
        );
        let item = NeedsItem {
            kind: NeedsKind::Ci,
            key: field(run, "url"),
            title: repo.rsplit('/').next().unwrap_or_default().to_string(),
            detail: format!("{name} failed on {branch}"),
            at: field(run, "created_at"),
            adapter: None,
            channel_id: String::new(),
        };
        latest
            .entry((repo, name, branch))
            .and_modify(|(shown, n)| {
                *n += 1;
                if item.at > shown.at {
                    *shown = item.clone();
                }
            })
            .or_insert((item, 1));
    }
    let mut items: Vec<NeedsItem> = latest
        .into_values()
        .map(|(mut item, n)| {
            if n > 1 {
                item.detail = format!("{} ({n} runs)", item.detail);
            }
            item
        })
        .collect();
    items.sort_by(|a, b| b.at.cmp(&a.at));

    let note = match DateTime::parse_from_rfc3339(&field(payload, "fetched_at")) {
        Ok(t) if (now - t.with_timezone(&Utc)).num_hours() < CI_STALE_HOURS => None,
        Ok(t) => Some(format!(
            "CI results are from {} and may be fixed by now. Refresh the fleet in DevCraft for current ones.",
            t.with_timezone(&Local).format("%d %b %H:%M")
        )),
        Err(_) => Some("DevCraft has no CI results yet. Refresh the fleet there.".to_string()),
    };
    (items, note)
}

fn hidden_key(key: &str) -> String {
    format!("needs_me_done:{key}")
}

/// CI failures the owner has not hidden. Never fails: a problem becomes the note.
pub async fn ci(engine: &CommsEngine) -> (Vec<NeedsItem>, Option<String>) {
    match run_devcraft_tool(&engine.config, "devcraft_ci_failures", &[]).await {
        Ok(payload) => {
            let (mut items, note) = ci_items(&payload, Utc::now());
            items.retain(|i| {
                let hidden = engine.store.get_setting(&hidden_key(&i.key));
                !matches!(hidden, Ok(Some(_)))
            });
            (items, note)
        }
        Err(CommsError::NotConfigured(_)) => (
            Vec::new(),
            Some("DevCraft was not found, so failed CI runs are not listed.".to_string()),
        ),
        Err(e) => (Vec::new(), Some(format!("CI results unavailable: {e}"))),
    }
}

pub async fn dispatch(
    engine: &CommsEngine,
    operation: &str,
    p: &Value,
) -> Option<CommsResult<Value>> {
    match operation {
        "needs_me" => Some(op_needs_me(engine).await),
        "needs_me_hide" => Some(req(p, "key").and_then(|key| {
            let at = Utc::now().to_rfc3339();
            engine.store.set_setting(&hidden_key(key), &at)?;
            Ok(json!({ "success": true }))
        })),
        "approval_get" => Some(op_approval_get(engine, p).await),
        "ai_catch_up" => Some(ai_workflows::catch_up(&engine.store, &engine.config).await),
        "ai_models" => Some(
            crate::llm::list_models(&engine.config.ollama_base_url)
                .await
                .map(|m| json!({ "success": true, "current": engine.config.ollama_model, "models": m })),
        ),
        _ => None,
    }
}

async fn op_needs_me(engine: &CommsEngine) -> CommsResult<Value> {
    let local = local_items(&engine.store)?;
    let (ci, ci_note) = ci(engine).await;
    Ok(json!({
        "success": true,
        "count": local.len() + ci.len(),
        "items": local,
        "ci": ci,
        "ci_note": ci_note,
    }))
}

/// One approval, optionally waiting for the decision, so an agent can ask and then block.
async fn op_approval_get(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let id = req(p, "id")?;
    let wait = p["wait_secs"].as_u64().unwrap_or(0).min(MAX_WAIT_SECS);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(wait);
    loop {
        let a = engine
            .store
            .get_approval(id)?
            .ok_or_else(|| CommsError::NotFound(format!("no approval {id}")))?;
        let decided = a.status != "pending";
        if decided || tokio::time::Instant::now() >= deadline {
            return Ok(json!({ "success": true, "decided": decided, "approval": a }));
        }
        // The decision may be made by another process, so the shared database is polled.
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

fn req<'a>(p: &'a Value, key: &str) -> CommsResult<&'a str> {
    p[key]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| CommsError::InvalidInput(format!("missing required string '{key}'")))
}
