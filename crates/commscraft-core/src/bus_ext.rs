use serde_json::{json, Value};

use crate::adapters;
use crate::bus::CommsEngine;
use crate::error::{CommsError, CommsResult};
use crate::model::AdapterKind;
use crate::notify::{self, NotifyRequest};

/// Extended `commscraft_ops` operations (FTS5 search, outbox retry, cross-adapter broadcast,
/// scheduled jobs, AI workflows, and Craft-Biz bridge) kept in a dedicated module so `bus.rs`
/// remains compact (< 600 lines).
pub async fn dispatch_ext(
    engine: &CommsEngine,
    operation: &str,
    p: &Value,
) -> Option<CommsResult<Value>> {
    match operation {
        "search" => Some(op_search(engine, p)),
        "outbox_retry" => Some(op_outbox_retry(engine, p).await),
        "broadcast" => Some(op_broadcast(engine, p).await),
        "schedule_upsert" => Some(op_schedule_upsert(engine, p)),
        "schedule_list" => Some(op_schedule_list(engine)),
        "schedule_delete" => Some(op_schedule_delete(engine, p)),
        "schedule_run_due" => Some(op_schedule_run_due(engine, p).await),
        "migrate_legacy" => Some(op_migrate_legacy(engine, p)),
        "rules_evaluate" => Some(op_rules_evaluate(engine, p)),
        "export_snapshot" => Some(op_export_snapshot(engine, p)),
        "ai_triage_inbox" => {
            let limit = opt_usize(p, "limit", 20);
            Some(crate::ai_workflows::triage_inbox(&engine.store, &engine.config, limit).await)
        }
        "ai_draft_reply" => {
            let context = opt_str(p, "context").unwrap_or_default();
            let instruction = opt_str(p, "instruction").unwrap_or_default();
            let tone = opt_str(p, "tone").unwrap_or_else(|| "concise".to_string());
            Some(
                crate::ai_workflows::draft_reply(&engine.config, &context, &instruction, &tone)
                    .await,
            )
        }
        "ai_daily_briefing" => Some(
            async {
                let biz = crate::biz::run_smbcraft_tool(&engine.config, "smb_summary", &[])
                    .await
                    .ok();
                crate::ai_workflows::daily_briefing(&engine.store, &engine.config, biz.as_ref())
                    .await
            }
            .await,
        ),
        "biz_status" => Some(
            async {
                let res = crate::biz::run_smbcraft_tool(&engine.config, "smb_summary", &[]).await?;
                Ok(json!({ "success": true, "smbcraft": res }))
            }
            .await,
        ),
        "biz_invoices" => Some(
            async {
                let res =
                    crate::biz::run_smbcraft_tool(&engine.config, "smb_list_invoices", &[]).await?;
                Ok(json!({ "success": true, "invoices": res }))
            }
            .await,
        ),
        "biz_tasks" => Some(
            async {
                let res =
                    crate::biz::run_smbcraft_tool(&engine.config, "smb_list_tasks", &[]).await?;
                Ok(json!({ "success": true, "tasks": res }))
            }
            .await,
        ),
        "biz_notify_event" => Some(op_biz_notify(engine, p).await),
        _ => crate::bus_v10::dispatch_v10(engine, operation, p).await,
    }
}

fn op_search(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let query = req_str(p, "query")?;
    let adapter = opt_str(p, "adapter").map(|s| s.parse()).transpose()?;
    let limit = opt_usize(p, "limit", 50);
    let hits = engine.store.search_all(&query, adapter, limit)?;
    Ok(json!({
        "success": true,
        "query": query,
        "count": hits.len(),
        "hits": hits,
    }))
}

async fn op_outbox_retry(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let dry_run = opt_bool(p, "dry_run", false);
    let entries = if let Some(id) = p.get("id").and_then(Value::as_i64) {
        match engine.store.get_outbox_entry(id)? {
            Some(e) => vec![e],
            None => {
                return Err(CommsError::InvalidInput(format!(
                    "outbox entry #{id} not found"
                )))
            }
        }
    } else {
        let limit = opt_usize(p, "limit", 10);
        engine.store.list_outbox(Some("failed"), limit)?
    };

    let mut results = Vec::new();
    for entry in entries {
        if !engine
            .store
            .is_target_allowed(entry.adapter, &entry.target_id)?
        {
            results.push(json!({
                "id": entry.id,
                "status": "blocked_by_allowlist",
            }));
            continue;
        }
        if dry_run {
            results.push(json!({
                "id": entry.id,
                "adapter": entry.adapter,
                "target_id": entry.target_id,
                "dry_run": true,
            }));
            continue;
        }
        match adapters::send_unified(
            &engine.config,
            entry.adapter,
            &entry.target_id,
            &entry.text,
            entry.thread_ts.as_deref(),
            entry.parse_mode.as_deref(),
        )
        .await
        {
            Ok(resp) => {
                let _ = engine.store.mark_outbox_sent(entry.id);
                let _ = engine.store.increment_counter("outbox_retried_ok", 1.0);
                results.push(json!({ "id": entry.id, "status": "sent", "response": resp }));
            }
            Err(err) => {
                let _ = engine.store.mark_outbox_failed(entry.id, &err.to_string());
                results
                    .push(json!({ "id": entry.id, "status": "failed", "error": err.to_string() }));
            }
        }
    }

    Ok(json!({
        "success": true,
        "dry_run": dry_run,
        "attempted": results.len(),
        "results": results,
    }))
}

async fn op_broadcast(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let text = req_str(p, "text")?;
    let dry_run = opt_bool(p, "dry_run", false);
    let targets = p.get("targets").and_then(Value::as_array).ok_or_else(|| {
        CommsError::InvalidInput(
            "broadcast requires 'targets' array of {adapter, target_id}".to_string(),
        )
    })?;
    if targets.is_empty() {
        return Err(CommsError::InvalidInput(
            "broadcast targets array must not be empty".to_string(),
        ));
    }

    let mut outcomes = Vec::new();
    let mut sent_ok = 0_usize;
    for t in targets {
        let adapter: AdapterKind = req_str(t, "adapter")?.parse()?;
        let target_id = req_str(t, "target_id")?;
        if !engine.store.is_target_allowed(adapter, &target_id)? {
            outcomes.push(json!({
                "adapter": adapter,
                "target_id": target_id,
                "success": false,
                "code": "not_allowed",
            }));
            continue;
        }
        let outbox = engine
            .store
            .enqueue_outbox(adapter, &target_id, &text, None, None)?;
        if dry_run {
            sent_ok += 1;
            outcomes.push(json!({
                "adapter": adapter,
                "target_id": target_id,
                "outbox_id": outbox.id,
                "success": true,
                "dry_run": true,
            }));
            continue;
        }
        match adapters::send_unified(&engine.config, adapter, &target_id, &text, None, None).await {
            Ok(resp) => {
                let _ = engine.store.mark_outbox_sent(outbox.id);
                sent_ok += 1;
                outcomes.push(json!({
                    "adapter": adapter,
                    "target_id": target_id,
                    "outbox_id": outbox.id,
                    "success": true,
                    "platform_response": resp,
                }));
            }
            Err(err) => {
                let _ = engine.store.mark_outbox_failed(outbox.id, &err.to_string());
                outcomes.push(json!({
                    "adapter": adapter,
                    "target_id": target_id,
                    "outbox_id": outbox.id,
                    "success": false,
                    "code": err.code(),
                    "error": err.to_string(),
                }));
            }
        }
    }

    Ok(json!({
        "success": true,
        "dry_run": dry_run,
        "total": targets.len(),
        "succeeded": sent_ok,
        "outcomes": outcomes,
    }))
}

fn op_schedule_upsert(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let id = opt_str(p, "id");
    let name = req_str(p, "name")?;
    let kind = opt_str(p, "kind").unwrap_or_else(|| "message".to_string());
    let adapter = opt_str(p, "adapter")
        .map(|s| s.parse())
        .transpose()?
        .unwrap_or(AdapterKind::Discord);
    let target_id = opt_str(p, "target_id")
        .or_else(|| opt_str(p, "channel_id"))
        .unwrap_or_default();
    let payload = opt_str(p, "payload")
        .or_else(|| opt_str(p, "text"))
        .unwrap_or_default();
    let interval_minutes = p
        .get("interval_minutes")
        .and_then(Value::as_i64)
        .unwrap_or(60);
    let next_run_at = opt_str(p, "next_run_at")
        .map(|t| crate::store::live::normalize_utc(&t))
        .transpose()?;
    let enabled = opt_bool(p, "enabled", true);
    let job = engine.store.upsert_scheduled_job(
        id.as_deref(),
        &name,
        &kind,
        adapter,
        &target_id,
        &payload,
        interval_minutes,
        next_run_at.as_deref(),
        enabled,
    )?;
    Ok(json!({ "success": true, "job": job }))
}

fn op_schedule_list(engine: &CommsEngine) -> CommsResult<Value> {
    let jobs = engine.store.list_scheduled_jobs()?;
    Ok(json!({ "success": true, "count": jobs.len(), "jobs": jobs }))
}

fn op_schedule_delete(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let id = req_str(p, "id")?;
    let deleted = engine.store.delete_scheduled_job(&id)?;
    Ok(json!({ "success": true, "deleted": deleted }))
}

async fn op_schedule_run_due(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let dry_run = opt_bool(p, "dry_run", false);
    let due = engine.store.due_scheduled_jobs()?;
    let mut ran = Vec::new();
    for job in due {
        if !dry_run && !engine.store.claim_scheduled_job(&job)? {
            continue;
        }
        let outcome = match job.kind.as_str() {
            "notify" => {
                let req = NotifyRequest {
                    title: job.name.clone(),
                    body: job.payload.clone(),
                    severity: "info".to_string(),
                    topic: "scheduled".to_string(),
                    repo: String::new(),
                    fields: vec![],
                    dedupe_key: String::new(),
                    channel_id: job.target_id.clone(),
                    dry_run,
                };
                notify::dispatch_notify(&engine.store, &engine.config, &engine.limiter, &req)
                    .await
                    .unwrap_or_else(|e| json!({ "success": false, "error": e.to_string() }))
            }
            _ => {
                if dry_run {
                    json!({ "success": true, "dry_run": true, "adapter": job.adapter, "target_id": job.target_id })
                } else {
                    match crate::incoming::send_tracked(
                        &engine.store,
                        &engine.config,
                        job.adapter,
                        &job.target_id,
                        &job.payload,
                    )
                    .await
                    {
                        Ok(r) => json!({ "success": true, "response": r }),
                        Err(e) => json!({ "success": false, "error": e.to_string() }),
                    }
                }
            }
        };
        ran.push(json!({ "job_id": job.id, "name": job.name, "outcome": outcome }));
    }
    Ok(json!({
        "success": true,
        "dry_run": dry_run,
        "due_count": ran.len(),
        "results": ran,
    }))
}

fn op_migrate_legacy(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let dry_run = opt_bool(p, "dry_run", true);
    let (def_dc, def_cm) = crate::migrate::default_legacy_paths();
    let dc = opt_str(p, "discord_db")
        .map(std::path::PathBuf::from)
        .or(def_dc);
    let cm = opt_str(p, "comms_db")
        .map(std::path::PathBuf::from)
        .or(def_cm);
    let report = crate::migrate::migrate_legacy_dbs(
        &engine.store,
        dc.as_deref(),
        cm.as_deref(),
        engine.config.retention_days,
        dry_run,
    )?;
    Ok(json!({ "success": true, "report": report }))
}

fn op_rules_evaluate(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let adapter: AdapterKind = opt_str(p, "adapter")
        .map(|s| s.parse())
        .transpose()?
        .unwrap_or(AdapterKind::Discord);
    let trigger_kind = opt_str(p, "trigger_kind").unwrap_or_else(|| "message".to_string());
    let text = req_str(p, "text")?;
    let rules = engine.store.list_rules()?;
    let matches = crate::rules_engine::evaluate_rules(&rules, adapter, &trigger_kind, &text);
    Ok(json!({
        "success": true,
        "matched_count": matches.len(),
        "matches": matches,
    }))
}

fn op_export_snapshot(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let snapshot = json!({
        "version": crate::APP_VERSION,
        "exported_at": chrono::Utc::now().to_rfc3339(),
        "allowlist": engine.store.list_allowlist(None)?,
        "notify_routes": engine.store.list_notify_routes()?,
        "rules": engine.store.list_rules()?,
        "scheduled_jobs": engine.store.list_scheduled_jobs()?,
        "approvals": engine.store.list_approvals(None)?,
        "contacts": engine.store.list_contacts(None)?,
        "templates": engine.store.list_templates()?,
        "telemetry": engine.store.load_telemetry()?,
    });
    if let Some(out_path) = opt_str(p, "out_path") {
        let path = std::path::PathBuf::from(&out_path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(&path, serde_json::to_string_pretty(&snapshot)?)?;
        return Ok(json!({
            "success": true,
            "written_to": path.display().to_string(),
        }));
    }
    Ok(json!({ "success": true, "snapshot": snapshot }))
}

async fn op_biz_notify(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let event_kind = req_str(p, "event_kind")?;
    let entity_id = opt_str(p, "entity_id").unwrap_or_default();
    let title = req_str(p, "title")?;
    let summary = opt_str(p, "body")
        .or_else(|| opt_str(p, "summary"))
        .unwrap_or_default();
    let channel_id = opt_str(p, "channel_id").unwrap_or_default();
    let dry_run = opt_bool(p, "dry_run", false);
    crate::biz::route_biz_event(
        &engine.store,
        &engine.config,
        &engine.limiter,
        &event_kind,
        &entity_id,
        &title,
        &summary,
        &channel_id,
        dry_run,
    )
    .await
}

fn req_str(p: &Value, key: &str) -> CommsResult<String> {
    p.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| CommsError::InvalidInput(format!("missing required string '{key}'")))
}

fn opt_str(p: &Value, key: &str) -> Option<String> {
    p.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn opt_bool(p: &Value, key: &str, default: bool) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn opt_usize(p: &Value, key: &str, default: usize) -> usize {
    p.get(key)
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(default)
}
