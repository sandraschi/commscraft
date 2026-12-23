use serde_json::{json, Map, Value};

use crate::adapters;
use crate::bus::CommsEngine;
use crate::error::{CommsError, CommsResult};
use crate::model::AdapterKind;
use crate::templates;
use crate::webhook;

/// v0.10.0 `commscraft_ops` operations:
/// - Unified contacts directory (`contact_upsert`, `contact_list`, `contact_delete`, `contact_resolve`)
/// - Reusable message templates (`template_upsert`, `template_list`, `template_delete`, `template_render`, `template_send`)
/// - Snapshot import/restore (`import_snapshot`)
/// - Inbound webhook/relay ingestion (`ingest_webhook`)
pub async fn dispatch_v10(
    engine: &CommsEngine,
    operation: &str,
    p: &Value,
) -> Option<CommsResult<Value>> {
    match operation {
        "contact_upsert" => Some(op_contact_upsert(engine, p)),
        "contact_list" => Some(op_contact_list(engine, p)),
        "contact_delete" => Some(op_contact_delete(engine, p)),
        "contact_resolve" => Some(op_contact_resolve(engine, p)),
        "template_upsert" => Some(op_template_upsert(engine, p)),
        "template_list" => Some(op_template_list(engine)),
        "template_delete" => Some(op_template_delete(engine, p)),
        "template_render" => Some(op_template_render(engine, p)),
        "template_send" => Some(op_template_send(engine, p).await),
        "import_snapshot" => Some(op_import_snapshot(engine, p)),
        "ingest_webhook" => Some(op_ingest_webhook(engine, p)),
        "matrix_upload_send" => Some(op_matrix_upload_send(engine, p).await),
        _ => match crate::bus_live::dispatch_live(engine, operation, p) {
            Some(res) => Some(res),
            None => match crate::chats::dispatch_chats(engine, operation, p).await {
                Some(res) => Some(res),
                None => crate::needs_me::dispatch(engine, operation, p).await,
            },
        },
    }
}

fn op_contact_upsert(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let id = req_str(p, "id")?;
    let display_name = req_str(p, "display_name")
        .or_else(|_| req_str(p, "name"))
        .map_err(|_| {
            CommsError::InvalidInput("missing required 'display_name' or 'name'".into())
        })?;
    let tags: Vec<String> = p
        .get("tags")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .or_else(|| {
            opt_str(p, "tags").map(|s| {
                s.split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
                    .collect()
            })
        })
        .unwrap_or_default();
    let notes = opt_str(p, "notes").unwrap_or_default();
    let preferred_adapter = opt_str(p, "preferred_adapter").unwrap_or_default();
    let preferred_target = opt_str(p, "preferred_target").unwrap_or_default();
    let handles = p
        .get("handles")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let rec = engine.store.upsert_contact(
        &id,
        &display_name,
        &tags,
        &notes,
        &preferred_adapter,
        &preferred_target,
        &handles,
    )?;
    Ok(json!({ "success": true, "contact": rec }))
}

fn op_contact_list(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let tag = opt_str(p, "tag");
    let contacts = engine.store.list_contacts(tag.as_deref())?;
    Ok(json!({ "success": true, "count": contacts.len(), "contacts": contacts }))
}

fn op_contact_delete(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let id = req_str(p, "id")?;
    let deleted = engine.store.delete_contact(&id)?;
    Ok(json!({ "success": true, "deleted": deleted, "id": id }))
}

fn op_contact_resolve(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let query = req_str(p, "query")?;
    let adapter = opt_str(p, "adapter");
    let matches = engine.store.resolve_contact(adapter.as_deref(), &query)?;
    Ok(json!({ "success": true, "count": matches.len(), "matches": matches }))
}

fn op_template_upsert(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let id = req_str(p, "id")?;
    let name = opt_str(p, "name").unwrap_or_else(|| id.clone());
    let default_adapter: AdapterKind = opt_str(p, "adapter")
        .map(|s| s.parse())
        .transpose()?
        .unwrap_or(AdapterKind::Discord);
    let body = req_str(p, "body")?;
    let description = opt_str(p, "description").unwrap_or_default();
    let vars = templates::extract_vars(&body);
    let rec = engine
        .store
        .upsert_template(&id, &name, default_adapter, &body, &description)?;
    Ok(json!({ "success": true, "template": rec, "variables": vars }))
}

fn op_template_list(engine: &CommsEngine) -> CommsResult<Value> {
    let items = engine.store.list_templates()?;
    let enriched: Vec<Value> = items
        .iter()
        .map(|t| {
            json!({
                "id": t.id,
                "name": t.name,
                "default_adapter": t.default_adapter,
                "body": t.body,
                "description": t.description,
                "variables": templates::extract_vars(&t.body),
                "updated_at": t.updated_at,
            })
        })
        .collect();
    Ok(json!({ "success": true, "count": enriched.len(), "templates": enriched }))
}

fn op_template_delete(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let id = req_str(p, "id")?;
    let deleted = engine.store.delete_template(&id)?;
    Ok(json!({ "success": true, "deleted": deleted, "id": id }))
}

fn op_template_render(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let id = req_str(p, "id")?;
    let tpl = engine
        .store
        .get_template(&id)?
        .ok_or_else(|| CommsError::NotFound(format!("template '{id}' not found")))?;
    let vars = p
        .get("vars")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let strict = opt_bool(p, "strict", true);
    let (rendered, missing) = templates::render_template(&tpl.body, &vars, strict)?;
    Ok(json!({
        "success": true,
        "id": tpl.id,
        "default_adapter": tpl.default_adapter,
        "rendered": rendered,
        "missing": missing,
    }))
}

async fn op_template_send(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let id = req_str(p, "id")?;
    let tpl = engine
        .store
        .get_template(&id)?
        .ok_or_else(|| CommsError::NotFound(format!("template '{id}' not found")))?;
    let adapter: AdapterKind = opt_str(p, "adapter")
        .map(|s| s.parse())
        .transpose()?
        .unwrap_or(tpl.default_adapter);
    let target_id = req_str(p, "target_id").or_else(|_| req_str(p, "channel_id"))?;
    let vars = p
        .get("vars")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let dry_run = opt_bool(p, "dry_run", false);
    let (rendered, _) = templates::render_template(&tpl.body, &vars, true)?;

    if !engine.store.is_target_allowed(adapter, &target_id)? {
        return Err(CommsError::NotAllowed(format!(
            "{}:{target_id} is not in allowlist",
            adapter.as_str()
        )));
    }
    if dry_run {
        return Ok(json!({
            "success": true,
            "dry_run": true,
            "template_id": tpl.id,
            "adapter": adapter.as_str(),
            "target_id": target_id,
            "rendered": rendered,
        }));
    }

    let outbox_id = engine
        .store
        .enqueue_outbox(adapter, &target_id, &rendered, None, None)?
        .id;
    match adapters::send_unified(&engine.config, adapter, &target_id, &rendered, None, None).await {
        Ok(resp) => {
            let _ = engine.store.mark_outbox_sent(outbox_id);
            let _ = engine.store.increment_counter("messages_sent", 1.0);
            Ok(json!({
                "success": true,
                "outbox_id": outbox_id,
                "template_id": tpl.id,
                "adapter": adapter.as_str(),
                "target_id": target_id,
                "rendered": rendered,
                "response": resp,
            }))
        }
        Err(e) => {
            let _ = engine.store.mark_outbox_failed(outbox_id, &e.to_string());
            Err(e)
        }
    }
}

fn op_import_snapshot(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let dry_run = opt_bool(p, "dry_run", true);
    let snap: Value = if let Some(obj) = p.get("snapshot").filter(|v| v.is_object()) {
        obj.clone()
    } else if let Some(in_path) = opt_str(p, "in_path") {
        let raw = std::fs::read_to_string(&in_path)?;
        serde_json::from_str(&raw)?
    } else {
        return Err(CommsError::InvalidInput(
            "import_snapshot requires either 'snapshot' JSON object or 'in_path' file path".into(),
        ));
    };

    let mut counts = Map::new();
    let mut n_allow = 0usize;
    if let Some(items) = snap.get("allowlist").and_then(Value::as_array) {
        for item in items {
            let Some(adapter_s) = item.get("adapter").and_then(Value::as_str) else {
                continue;
            };
            let Some(target_id) = item.get("target_id").and_then(Value::as_str) else {
                continue;
            };
            let Ok(adapter) = adapter_s.parse::<AdapterKind>() else {
                continue;
            };
            let label = item.get("label").and_then(Value::as_str).unwrap_or("");
            let enabled = item.get("enabled").and_then(Value::as_bool).unwrap_or(true);
            if !dry_run {
                engine
                    .store
                    .upsert_allowlist(adapter, target_id, label, enabled)?;
            }
            n_allow += 1;
        }
    }
    counts.insert("allowlist".into(), json!(n_allow));

    let mut n_routes = 0usize;
    if let Some(items) = snap.get("notify_routes").and_then(Value::as_array) {
        for item in items {
            let Some(key) = item.get("route_key").and_then(Value::as_str) else {
                continue;
            };
            let Some(chan) = item.get("channel_id").and_then(Value::as_str) else {
                continue;
            };
            let adapter: AdapterKind = item
                .get("adapter")
                .and_then(Value::as_str)
                .and_then(|s| s.parse().ok())
                .unwrap_or(AdapterKind::Discord);
            let label = item.get("label").and_then(Value::as_str).unwrap_or("");
            if !dry_run {
                engine
                    .store
                    .upsert_notify_route(key, adapter, chan, label)?;
            }
            n_routes += 1;
        }
    }
    counts.insert("notify_routes".into(), json!(n_routes));

    let mut n_rules = 0usize;
    if let Some(items) = snap.get("rules").and_then(Value::as_array) {
        for item in items {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            let name = item.get("name").and_then(Value::as_str).unwrap_or(id);
            let adapter: AdapterKind = item
                .get("adapter")
                .and_then(Value::as_str)
                .and_then(|s| s.parse().ok())
                .unwrap_or(AdapterKind::Discord);
            let trigger_kind = item
                .get("trigger_kind")
                .and_then(Value::as_str)
                .unwrap_or("message");
            let pattern = item.get("pattern").and_then(Value::as_str).unwrap_or("");
            let action = item
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or("notify");
            let enabled = item.get("enabled").and_then(Value::as_bool).unwrap_or(true);
            if !dry_run {
                engine.store.upsert_rule(
                    Some(id),
                    name,
                    adapter,
                    trigger_kind,
                    pattern,
                    action,
                    enabled,
                )?;
            }
            n_rules += 1;
        }
    }
    counts.insert("rules".into(), json!(n_rules));

    let mut n_contacts = 0usize;
    if let Some(items) = snap.get("contacts").and_then(Value::as_array) {
        for item in items {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            let display_name = item
                .get("display_name")
                .and_then(Value::as_str)
                .unwrap_or(id);
            let tags: Vec<String> = item
                .get("tags")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let notes = item.get("notes").and_then(Value::as_str).unwrap_or("");
            let pref_adapter = item
                .get("preferred_adapter")
                .and_then(Value::as_str)
                .unwrap_or("");
            let pref_target = item
                .get("preferred_target")
                .and_then(Value::as_str)
                .unwrap_or("");
            let handles = item
                .get("handles")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            if !dry_run {
                engine.store.upsert_contact(
                    id,
                    display_name,
                    &tags,
                    notes,
                    pref_adapter,
                    pref_target,
                    &handles,
                )?;
            }
            n_contacts += 1;
        }
    }
    counts.insert("contacts".into(), json!(n_contacts));

    let mut n_templates = 0usize;
    if let Some(items) = snap.get("templates").and_then(Value::as_array) {
        for item in items {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            let name = item.get("name").and_then(Value::as_str).unwrap_or(id);
            let default_adapter: AdapterKind = item
                .get("default_adapter")
                .and_then(Value::as_str)
                .and_then(|s| s.parse().ok())
                .unwrap_or(AdapterKind::Discord);
            let body = item.get("body").and_then(Value::as_str).unwrap_or("");
            let desc = item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !dry_run {
                engine
                    .store
                    .upsert_template(id, name, default_adapter, body, desc)?;
            }
            n_templates += 1;
        }
    }
    counts.insert("templates".into(), json!(n_templates));

    Ok(json!({
        "success": true,
        "dry_run": dry_run,
        "imported": counts,
        "not_imported": ["scheduled_jobs", "approvals", "telemetry"],
    }))
}

fn op_ingest_webhook(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let source = opt_str(p, "source")
        .or_else(|| opt_str(p, "adapter"))
        .unwrap_or_else(|| "generic".to_string());
    let raw_body = opt_str(p, "raw_body");
    let parsed_from_raw: Option<Value> = match &raw_body {
        Some(raw) if p.get("payload").is_none() => Some(serde_json::from_str(raw)?),
        _ => None,
    };
    let payload = p
        .get("payload")
        .or(parsed_from_raw.as_ref())
        .ok_or_else(|| {
            CommsError::InvalidInput(
                "ingest_webhook requires 'payload' JSON or 'raw_body' string".into(),
            )
        })?;
    let signature = opt_str(p, "signature");
    let env_secret_key = match source.trim().to_ascii_lowercase().as_str() {
        "whatsapp" => "WHATSAPP_APP_SECRET",
        "teams" => "TEAMS_WEBHOOK_SECRET",
        _ => "COMMSCRAFT_WEBHOOK_SECRET",
    };
    let secret = opt_str(p, "secret").or_else(|| {
        std::env::var(env_secret_key)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    });
    let dry_run = opt_bool(p, "dry_run", false);
    webhook::ingest_webhook_verified(
        &engine.store,
        &source,
        payload,
        raw_body.as_deref(),
        signature.as_deref(),
        secret.as_deref(),
        engine.config.retention_days,
        dry_run,
    )
}

async fn op_matrix_upload_send(engine: &CommsEngine, p: &Value) -> CommsResult<Value> {
    let room_id = req_str(p, "room_id").or_else(|_| req_str(p, "channel_id"))?;
    let file_path = req_str(p, "file_path")?;
    let dry_run = opt_bool(p, "dry_run", false);

    if !engine
        .store
        .is_target_allowed(AdapterKind::Matrix, &room_id)?
    {
        return Err(CommsError::NotAllowed(format!(
            "target '{room_id}' is blocked by the matrix allowlist"
        )));
    }
    let path = std::path::PathBuf::from(&file_path);
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("attachment")
        .to_string();
    let bytes = std::fs::read(&path)?;
    let size = bytes.len();
    let content_type =
        opt_str(p, "content_type").unwrap_or_else(|| guess_mime_type(&filename).to_string());
    let msgtype = if content_type.starts_with("image/") {
        "m.image"
    } else if content_type.starts_with("audio/") {
        "m.audio"
    } else if content_type.starts_with("video/") {
        "m.video"
    } else {
        "m.file"
    };
    let body = opt_str(p, "caption")
        .or_else(|| opt_str(p, "body"))
        .unwrap_or_else(|| filename.clone());

    if dry_run {
        return Ok(json!({
            "success": true,
            "dry_run": true,
            "room_id": room_id,
            "filename": filename,
            "content_type": content_type,
            "msgtype": msgtype,
            "size_bytes": size,
            "body": body,
        }));
    }

    let outbox_id = engine
        .store
        .enqueue_outbox(
            AdapterKind::Matrix,
            &room_id,
            &format!("[{msgtype}] {body} ({size} bytes)"),
            None,
            None,
        )?
        .id;
    let client = crate::adapters::matrix::MatrixClient::from_config(&engine.config)?;
    match client.upload_media(&filename, &content_type, bytes).await {
        Ok(uri) => match client
            .send_media_message(&room_id, msgtype, &body, &uri, &content_type, size)
            .await
        {
            Ok(resp) => {
                engine.store.mark_outbox_sent(outbox_id)?;
                Ok(json!({
                    "success": true,
                    "outbox_id": outbox_id,
                    "room_id": room_id,
                    "content_uri": uri,
                    "msgtype": msgtype,
                    "size_bytes": size,
                    "response": resp,
                }))
            }
            Err(e) => {
                let _ = engine.store.mark_outbox_failed(outbox_id, &e.to_string());
                Err(e)
            }
        },
        Err(e) => {
            let _ = engine.store.mark_outbox_failed(outbox_id, &e.to_string());
            Err(e)
        }
    }
}

fn guess_mime_type(filename: &str) -> &'static str {
    match filename
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("pdf") => "application/pdf",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("mp4") => "video/mp4",
        Some("txt" | "md" | "log") => "text/plain",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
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
