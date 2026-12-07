use serde_json::{json, Value};

use crate::adapters;
use crate::adapters::discord::DiscordClient;
use crate::config::CommsConfig;
use crate::devcraft;
use crate::distiller;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, Message};
use crate::notify::{self, NotifyRequest, RateLimiter};
use crate::store::CommsStore;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Central in-process engine shared by L2 (`commscraft-mcp`) and L3 (`commscraft-app`).
pub struct CommsEngine {
    pub config: CommsConfig,
    pub store: CommsStore,
    pub limiter: RateLimiter,
}

impl CommsEngine {
    pub fn open(config: CommsConfig) -> CommsResult<Self> {
        let store = CommsStore::open(&config.db_path)?;
        Ok(Self {
            config,
            store,
            limiter: RateLimiter::default(),
        })
    }

    pub fn open_in_memory(config: CommsConfig) -> CommsResult<Self> {
        let store = CommsStore::open_in_memory()?;
        Ok(Self {
            config,
            store,
            limiter: RateLimiter::default(),
        })
    }

    /// Dispatch `commscraft_ops` portmanteau operation.
    /// Never panics: encodes errors into `{"success": false, "code": ..., "error": ...}`.
    pub async fn dispatch_ops(&self, operation: &str, params: &Value) -> Value {
        match self.dispatch_ops_inner(operation, params).await {
            Ok(val) => val,
            Err(err) => json!({
                "success": false,
                "code": err.code(),
                "error": err.to_string(),
            }),
        }
    }

    /// Dispatch `commscraft_discord` portmanteau operation.
    pub async fn dispatch_discord(&self, operation: &str, params: &Value) -> Value {
        match self.dispatch_discord_inner(operation, params).await {
            Ok(val) => val,
            Err(err) => json!({
                "success": false,
                "code": err.code(),
                "error": err.to_string(),
            }),
        }
    }

    async fn dispatch_ops_inner(&self, operation: &str, p: &Value) -> CommsResult<Value> {
        match operation {
            "status" => {
                let adapters = adapters::list_adapter_health(&self.config);
                let telemetry = self.store.load_telemetry()?;
                let pending_approvals = self.store.list_approvals(Some("pending"))?.len();
                let routes = self.store.list_notify_routes()?.len();
                Ok(json!({
                    "success": true,
                    "version": APP_VERSION,
                    "db_path": self.config.db_path.to_string_lossy(),
                    "retention_days": self.config.retention_days,
                    "devcraft_bin": self.config.devcraft_bin.as_ref().map(|b| b.to_string_lossy().to_string()),
                    "memops_url": self.config.memops_url,
                    "pending_approvals": pending_approvals,
                    "notify_routes": routes,
                    "adapters": adapters,
                    "telemetry": telemetry,
                }))
            }
            "adapters" => Ok(json!({
                "success": true,
                "adapters": adapters::list_adapter_health(&self.config),
            })),
            "fetch_recent" => {
                let adapter: AdapterKind = req_str(p, "adapter")?.parse()?;
                let channel_id = opt_str(p, "channel_id").unwrap_or_default();
                let limit = opt_usize(p, "limit", 25);
                let msgs =
                    adapters::fetch_recent(&self.config, adapter, &channel_id, limit).await?;
                Ok(
                    json!({ "success": true, "adapter": adapter, "count": msgs.len(), "messages": msgs }),
                )
            }
            "send" => {
                let adapter: AdapterKind = req_str(p, "adapter")?.parse()?;
                let target_id = req_str(p, "target_id")?;
                let text = req_str(p, "text")?;
                let thread_ts = opt_str(p, "thread_ts");
                let parse_mode = opt_str(p, "parse_mode");
                let dry_run = opt_bool(p, "dry_run", false);

                if !self.store.is_target_allowed(adapter, &target_id)? {
                    return Err(CommsError::NotAllowed(format!(
                        "{}:{target_id} is not in allowlist",
                        adapter.as_str()
                    )));
                }
                let outbox = self.store.enqueue_outbox(
                    adapter,
                    &target_id,
                    &text,
                    thread_ts.as_deref(),
                    parse_mode.as_deref(),
                )?;
                if dry_run {
                    return Ok(json!({
                        "success": true,
                        "dry_run": true,
                        "outbox": outbox,
                    }));
                }
                match adapters::send_unified(
                    &self.config,
                    adapter,
                    &target_id,
                    &text,
                    thread_ts.as_deref(),
                    parse_mode.as_deref(),
                )
                .await
                {
                    Ok(resp) => {
                        let _ = self.store.mark_outbox_sent(outbox.id);
                        let _ = self.store.increment_counter("messages_sent", 1.0);
                        Ok(json!({
                            "success": true,
                            "outbox_id": outbox.id,
                            "adapter": adapter,
                            "platform_response": resp,
                        }))
                    }
                    Err(err) => {
                        let _ = self.store.mark_outbox_failed(outbox.id, &err.to_string());
                        Err(err)
                    }
                }
            }
            "inbox_store" => {
                let adapter: AdapterKind = req_str(p, "adapter")?.parse()?;
                let channel_id = req_str(p, "channel_id")?;
                let author_id = opt_str(p, "author_id").unwrap_or_else(|| "unknown".to_string());
                let author_name = opt_str(p, "author_name").unwrap_or_else(|| author_id.clone());
                let text = req_str(p, "text")?;
                let entry = self.store.store_inbound(
                    adapter,
                    &channel_id,
                    &author_id,
                    &author_name,
                    &text,
                    self.config.retention_days,
                )?;
                Ok(json!({ "success": true, "entry": entry }))
            }
            "inbox_list" => {
                let adapter = opt_str(p, "adapter").map(|s| s.parse()).transpose()?;
                let channel_id = opt_str(p, "channel_id");
                let limit = opt_usize(p, "limit", 50);
                let items = self
                    .store
                    .list_inbound(adapter, channel_id.as_deref(), limit)?;
                Ok(json!({ "success": true, "count": items.len(), "items": items }))
            }
            "inbox_prune" => {
                let deleted = self.store.prune_expired_inbound()?;
                Ok(json!({ "success": true, "deleted": deleted }))
            }
            "outbox_list" => {
                let status = opt_str(p, "status");
                let limit = opt_usize(p, "limit", 50);
                let items = self.store.list_outbox(status.as_deref(), limit)?;
                Ok(json!({ "success": true, "count": items.len(), "items": items }))
            }
            "allowlist_list" => {
                let adapter = opt_str(p, "adapter").map(|s| s.parse()).transpose()?;
                let items = self.store.list_allowlist(adapter)?;
                Ok(json!({ "success": true, "count": items.len(), "items": items }))
            }
            "allowlist_set" => {
                let adapter: AdapterKind = req_str(p, "adapter")?.parse()?;
                let target_id = req_str(p, "target_id")?;
                let label = opt_str(p, "label").unwrap_or_default();
                let enabled = opt_bool(p, "enabled", true);
                let rule = self
                    .store
                    .upsert_allowlist(adapter, &target_id, &label, enabled)?;
                Ok(json!({ "success": true, "rule": rule }))
            }
            "allowlist_remove" => {
                let adapter: AdapterKind = req_str(p, "adapter")?.parse()?;
                let target_id = req_str(p, "target_id")?;
                let removed = self.store.remove_allowlist(adapter, &target_id)?;
                Ok(json!({ "success": true, "removed": removed }))
            }
            "notify_send" => {
                let req: NotifyRequest = serde_json::from_value(p.clone())?;
                notify::dispatch_notify(&self.store, &self.config, &self.limiter, &req).await
            }
            "notify_route_set" => {
                let route_key = req_str(p, "route_key")?;
                let adapter = opt_str(p, "adapter")
                    .map(|s| s.parse())
                    .transpose()?
                    .unwrap_or(AdapterKind::Discord);
                let channel_id = req_str(p, "channel_id")?;
                let label = opt_str(p, "label").unwrap_or_default();
                let route =
                    self.store
                        .upsert_notify_route(&route_key, adapter, &channel_id, &label)?;
                Ok(json!({ "success": true, "route": route }))
            }
            "notify_route_list" => {
                let routes = self.store.list_notify_routes()?;
                Ok(json!({ "success": true, "count": routes.len(), "routes": routes }))
            }
            "notify_history" => {
                let limit = opt_usize(p, "limit", 50);
                let items = self.store.list_notify_history(limit)?;
                Ok(json!({ "success": true, "count": items.len(), "items": items }))
            }
            "devcraft_status" => {
                let res = devcraft::run_devcraft_tool(&self.config, "devcraft_status", &[]).await?;
                Ok(json!({ "success": true, "devcraft": res }))
            }
            "devcraft_digest" => {
                let channel_id = opt_str(p, "channel_id").unwrap_or_default();
                let dry_run = opt_bool(p, "dry_run", false);
                let status =
                    devcraft::run_devcraft_tool(&self.config, "devcraft_status", &[]).await?;
                let req = devcraft::build_morning_digest_request(&status, &channel_id, dry_run);
                notify::dispatch_notify(&self.store, &self.config, &self.limiter, &req).await
            }
            "devcraft_command" => {
                let raw = req_str(p, "command")?;
                let res = devcraft::execute_mobile_command(&self.config, &raw).await?;
                Ok(json!({ "success": true, "result": res }))
            }
            "devcraft_sync_routes" => {
                let guild_id = req_guild(p, &self.config)?;
                let root = opt_str(p, "repos_root")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| std::path::PathBuf::from(r"D:\Dev\repos"));
                devcraft::sync_repo_channel_routes(&self.store, &self.config, &guild_id, &root)
                    .await
            }
            "approval_create" => {
                let title = req_str(p, "title")?;
                let action = req_str(p, "action")?;
                let details = opt_str(p, "details").unwrap_or_default();
                let channel_id = opt_str(p, "channel_id").unwrap_or_default();
                let dry_run = opt_bool(p, "dry_run", false);
                devcraft::create_approval_card(
                    &self.store,
                    &self.config,
                    &self.limiter,
                    &title,
                    &action,
                    &details,
                    &channel_id,
                    dry_run,
                )
                .await
            }
            "approval_list" => {
                let status = opt_str(p, "status");
                let items = self.store.list_approvals(status.as_deref())?;
                Ok(json!({ "success": true, "count": items.len(), "items": items }))
            }
            "approval_resolve" => {
                let id = req_str(p, "id")?;
                let approved = opt_bool(p, "approved", true);
                let resolved_by =
                    opt_str(p, "resolved_by").unwrap_or_else(|| "operator".to_string());
                let rec = self.store.resolve_approval(&id, approved, &resolved_by)?;
                Ok(json!({ "success": true, "approval": rec }))
            }
            "memops_distill" => {
                let adapter = opt_str(p, "adapter")
                    .map(|s| s.parse())
                    .transpose()?
                    .unwrap_or(AdapterKind::Discord);
                let channel_id = req_str(p, "channel_id")?;
                let title = opt_str(p, "title").unwrap_or_default();
                let folder = opt_str(p, "folder").unwrap_or_else(|| "comms".to_string());
                let limit = opt_usize(p, "limit", 30);
                let dry_run = opt_bool(p, "dry_run", false);
                let tags: Vec<String> = p
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();

                let msgs: Vec<Message> = if let Some(inline) = p.get("messages") {
                    serde_json::from_value(inline.clone())?
                } else {
                    adapters::fetch_recent(&self.config, adapter, &channel_id, limit).await?
                };
                distiller::distill_messages_to_memops(
                    &self.config,
                    &format!("{}:{channel_id}", adapter.as_str()),
                    &title,
                    &folder,
                    &tags,
                    &msgs,
                    dry_run,
                )
                .await
            }
            "reaction_trigger" => {
                let adapter = opt_str(p, "adapter")
                    .map(|s| s.parse())
                    .transpose()?
                    .unwrap_or(AdapterKind::Discord);
                let channel_id = req_str(p, "channel_id")?;
                let message_id = req_str(p, "message_id")?;
                let emoji = req_str(p, "emoji")?;
                let user_id = opt_str(p, "user_id").unwrap_or_else(|| "user".to_string());
                let message_text = opt_str(p, "message_text").unwrap_or_default();
                let dry_run = opt_bool(p, "dry_run", false);
                distiller::handle_reaction_trigger(
                    &self.store,
                    &self.config,
                    adapter,
                    &channel_id,
                    &message_id,
                    &emoji,
                    &user_id,
                    &message_text,
                    dry_run,
                )
                .await
            }
            "rules_list" => {
                let items = self.store.list_rules()?;
                Ok(json!({ "success": true, "count": items.len(), "items": items }))
            }
            "rules_upsert" => {
                let id = opt_str(p, "id");
                let name = req_str(p, "name")?;
                let adapter = opt_str(p, "adapter")
                    .map(|s| s.parse())
                    .transpose()?
                    .unwrap_or(AdapterKind::Discord);
                let trigger_kind = req_str(p, "trigger_kind")?;
                let pattern = req_str(p, "pattern")?;
                let action = req_str(p, "action")?;
                let enabled = opt_bool(p, "enabled", true);
                let rule = self.store.upsert_rule(
                    id.as_deref(),
                    &name,
                    adapter,
                    &trigger_kind,
                    &pattern,
                    &action,
                    enabled,
                )?;
                Ok(json!({ "success": true, "rule": rule }))
            }
            "ai_triage_inbox" => {
                let limit = opt_usize(p, "limit", 20);
                crate::ai_workflows::triage_inbox(&self.store, &self.config, limit).await
            }
            "ai_draft_reply" => {
                let context = opt_str(p, "context").unwrap_or_default();
                let instruction = opt_str(p, "instruction").unwrap_or_default();
                let tone = opt_str(p, "tone").unwrap_or_else(|| "concise".to_string());
                crate::ai_workflows::draft_reply(&self.config, &context, &instruction, &tone).await
            }
            "ai_daily_briefing" => {
                let biz = crate::biz::run_smbcraft_tool(&self.config, "smb_summary", &[])
                    .await
                    .ok();
                crate::ai_workflows::daily_briefing(&self.store, &self.config, biz.as_ref()).await
            }
            "biz_status" => {
                let res = crate::biz::run_smbcraft_tool(&self.config, "smb_summary", &[]).await?;
                Ok(json!({ "success": true, "smbcraft": res }))
            }
            "biz_invoices" => {
                let res =
                    crate::biz::run_smbcraft_tool(&self.config, "smb_list_invoices", &[]).await?;
                Ok(json!({ "success": true, "invoices": res }))
            }
            "biz_tasks" => {
                let res =
                    crate::biz::run_smbcraft_tool(&self.config, "smb_list_tasks", &[]).await?;
                Ok(json!({ "success": true, "tasks": res }))
            }
            "biz_notify_event" => {
                let event_kind = req_str(p, "event_kind")?;
                let entity_id = opt_str(p, "entity_id").unwrap_or_default();
                let title = req_str(p, "title")?;
                let summary = opt_str(p, "body")
                    .or_else(|| opt_str(p, "summary"))
                    .unwrap_or_default();
                let channel_id = opt_str(p, "channel_id").unwrap_or_default();
                let dry_run = opt_bool(p, "dry_run", false);
                crate::biz::route_biz_event(
                    &self.store,
                    &self.config,
                    &self.limiter,
                    &event_kind,
                    &entity_id,
                    &title,
                    &summary,
                    &channel_id,
                    dry_run,
                )
                .await
            }
            other => Err(CommsError::InvalidInput(format!(
                "unknown commscraft_ops operation '{other}'"
            ))),
        }
    }

    async fn dispatch_discord_inner(&self, operation: &str, p: &Value) -> CommsResult<Value> {
        let client = DiscordClient::from_config(&self.config)?;
        match operation {
            "me" => Ok(json!({ "success": true, "user": client.get_me().await? })),
            "guilds" => Ok(json!({ "success": true, "guilds": client.list_guilds().await? })),
            "channels" => {
                let guild_id = req_guild(p, &self.config)?;
                let channels = client.list_channels(&guild_id).await?;
                Ok(json!({ "success": true, "count": channels.len(), "channels": channels }))
            }
            "tree" => {
                let guild_id = req_guild(p, &self.config)?;
                Ok(json!({ "success": true, "tree": client.channel_tree(&guild_id).await? }))
            }
            "messages" => {
                let channel_id = req_str(p, "channel_id")?;
                let limit = opt_usize(p, "limit", 25);
                let msgs = client.get_messages(&channel_id, limit).await?;
                Ok(json!({ "success": true, "count": msgs.len(), "messages": msgs }))
            }
            "send" => {
                let channel_id = req_str(p, "channel_id")?;
                let content = req_str(p, "content")?;
                let res = client.send_message(&channel_id, &content, None).await?;
                Ok(json!({ "success": true, "message": res }))
            }
            "edit" => {
                let channel_id = req_str(p, "channel_id")?;
                let message_id = req_str(p, "message_id")?;
                let content = req_str(p, "content")?;
                let res = client
                    .edit_message(&channel_id, &message_id, &content)
                    .await?;
                Ok(json!({ "success": true, "message": res }))
            }
            "delete" => {
                let channel_id = req_str(p, "channel_id")?;
                let message_id = req_str(p, "message_id")?;
                let res = client.delete_message(&channel_id, &message_id).await?;
                Ok(json!({ "success": true, "result": res }))
            }
            "pins" => {
                let channel_id = req_str(p, "channel_id")?;
                Ok(json!({ "success": true, "pins": client.get_pins(&channel_id).await? }))
            }
            "pin" => {
                let channel_id = req_str(p, "channel_id")?;
                let message_id = req_str(p, "message_id")?;
                Ok(
                    json!({ "success": true, "result": client.pin_message(&channel_id, &message_id).await? }),
                )
            }
            "unpin" => {
                let channel_id = req_str(p, "channel_id")?;
                let message_id = req_str(p, "message_id")?;
                Ok(
                    json!({ "success": true, "result": client.unpin_message(&channel_id, &message_id).await? }),
                )
            }
            "react" => {
                let channel_id = req_str(p, "channel_id")?;
                let message_id = req_str(p, "message_id")?;
                let emoji = req_str(p, "emoji")?;
                Ok(
                    json!({ "success": true, "result": client.add_reaction(&channel_id, &message_id, &emoji).await? }),
                )
            }
            "threads" => {
                let guild_id = req_guild(p, &self.config)?;
                Ok(
                    json!({ "success": true, "threads": client.list_active_threads(&guild_id).await? }),
                )
            }
            "create_thread" => {
                let channel_id = req_str(p, "channel_id")?;
                let message_id = req_str(p, "message_id")?;
                let name = req_str(p, "name")?;
                Ok(
                    json!({ "success": true, "thread": client.create_thread_from_message(&channel_id, &message_id, &name).await? }),
                )
            }
            "forum_post" => {
                let channel_id = req_str(p, "channel_id")?;
                let title = req_str(p, "title")?;
                let content = req_str(p, "content")?;
                Ok(
                    json!({ "success": true, "thread": client.create_forum_post(&channel_id, &title, &content).await? }),
                )
            }
            "roles" => {
                let guild_id = req_guild(p, &self.config)?;
                Ok(json!({ "success": true, "roles": client.list_roles(&guild_id).await? }))
            }
            "permission_overwrite" => {
                let channel_id = req_str(p, "channel_id")?;
                let overwrite_id = req_str(p, "overwrite_id")?;
                let overwrite_type =
                    u8::try_from(p.get("overwrite_type").and_then(Value::as_u64).unwrap_or(0))
                        .unwrap_or(0);
                let allow = opt_str(p, "allow").unwrap_or_else(|| "0".to_string());
                let deny = opt_str(p, "deny").unwrap_or_else(|| "0".to_string());
                Ok(json!({
                    "success": true,
                    "result": client.set_permission_overwrite(&channel_id, &overwrite_id, overwrite_type, &allow, &deny).await?
                }))
            }
            "ban" => {
                let guild_id = req_guild(p, &self.config)?;
                let user_id = req_str(p, "user_id")?;
                let delete_secs = u32::try_from(
                    p.get("delete_message_seconds")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                )
                .unwrap_or(0);
                Ok(
                    json!({ "success": true, "result": client.ban_member(&guild_id, &user_id, delete_secs).await? }),
                )
            }
            "timeout" => {
                let guild_id = req_guild(p, &self.config)?;
                let user_id = req_str(p, "user_id")?;
                let until_iso = opt_str(p, "until_iso");
                Ok(
                    json!({ "success": true, "result": client.timeout_member(&guild_id, &user_id, until_iso.as_deref()).await? }),
                )
            }
            "invites" => {
                let guild_id = req_guild(p, &self.config)?;
                Ok(json!({ "success": true, "invites": client.list_invites(&guild_id).await? }))
            }
            "webhooks" => {
                let channel_id = req_str(p, "channel_id")?;
                Ok(json!({ "success": true, "webhooks": client.list_webhooks(&channel_id).await? }))
            }
            "audit_log" => {
                let guild_id = req_guild(p, &self.config)?;
                let limit = opt_usize(p, "limit", 25);
                Ok(
                    json!({ "success": true, "audit_log": client.get_audit_log(&guild_id, limit).await? }),
                )
            }
            other => Err(CommsError::InvalidInput(format!(
                "unknown commscraft_discord operation '{other}'"
            ))),
        }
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

fn opt_usize(p: &Value, key: &str, default: usize) -> usize {
    p.get(key)
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(default)
}

fn req_guild(p: &Value, cfg: &CommsConfig) -> CommsResult<String> {
    opt_str(p, "guild_id")
        .or_else(|| cfg.discord_guild_id.clone())
        .ok_or_else(|| {
            CommsError::InvalidInput("guild_id is required (or set DISCORD_GUILD_ID)".to_string())
        })
}
