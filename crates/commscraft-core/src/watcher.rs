use serde_json::{json, Value};

use crate::adapters::discord_ws::GatewayEvent;
use crate::adapters::slack_ws::SlackSocketEvent;
use crate::config::CommsConfig;
use crate::devcraft::{execute_mobile_command, parse_mobile_command};
use crate::distiller::handle_reaction_trigger;
use crate::error::CommsResult;
use crate::model::AdapterKind;
use crate::rules_engine::evaluate_rules;
use crate::store::CommsStore;

/// Process a single Discord Gateway event into the WAL SQLite store, rule evaluator,
/// mobile command dispatcher, or reaction workflow engine.
pub async fn process_gateway_event(
    store: &CommsStore,
    cfg: &CommsConfig,
    event: &GatewayEvent,
    dry_run: bool,
) -> CommsResult<Value> {
    match event {
        GatewayEvent::MessageCreate {
            id,
            channel_id,
            author_id,
            author_name,
            content,
        } => {
            let entry = store.store_inbound(
                AdapterKind::Discord,
                channel_id,
                author_id,
                author_name,
                content,
                cfg.retention_days,
            )?;
            let rules = store.list_rules().unwrap_or_default();
            let matched_rules = evaluate_rules(&rules, AdapterKind::Discord, "message", content);
            let mut command_result = Value::Null;
            if let Some(parsed) = parse_mobile_command(content) {
                if dry_run {
                    command_result = json!({ "dry_run": true, "parsed": parsed });
                } else {
                    command_result = match execute_mobile_command(cfg, content).await {
                        Ok(val) => json!({ "success": true, "result": val }),
                        Err(err) => json!({ "success": false, "error": err.to_string() }),
                    };
                }
            }
            Ok(json!({
                "success": true,
                "event": "message_create",
                "message_id": id,
                "inbound_id": entry.id,
                "matched_rules": matched_rules,
                "command": command_result,
            }))
        }
        GatewayEvent::ReactionAdd {
            channel_id,
            message_id,
            user_id,
            emoji,
        } => {
            let rules = store.list_rules().unwrap_or_default();
            let matched_rules = evaluate_rules(&rules, AdapterKind::Discord, "reaction", emoji);
            let res = handle_reaction_trigger(
                store,
                cfg,
                AdapterKind::Discord,
                channel_id,
                message_id,
                emoji,
                user_id,
                "",
                dry_run,
            )
            .await?;
            Ok(json!({
                "success": true,
                "event": "reaction_add",
                "matched_rules": matched_rules,
                "reaction": res,
            }))
        }
        other => Ok(json!({
            "success": true,
            "event": "ignored",
            "detail": other,
        })),
    }
}

/// Process a single Slack Socket Mode event into the WAL SQLite store, rule evaluator,
/// mobile command dispatcher, or reaction workflow engine.
pub async fn process_slack_socket_event(
    store: &CommsStore,
    cfg: &CommsConfig,
    event: &SlackSocketEvent,
    dry_run: bool,
) -> CommsResult<Value> {
    match event {
        SlackSocketEvent::Message {
            channel_id,
            user_id,
            text,
            ts,
            ..
        } => {
            let entry = store.store_inbound(
                AdapterKind::Slack,
                channel_id,
                user_id,
                user_id,
                text,
                cfg.retention_days,
            )?;
            let rules = store.list_rules().unwrap_or_default();
            let matched_rules = evaluate_rules(&rules, AdapterKind::Slack, "message", text);
            let mut command_result = Value::Null;
            if let Some(parsed) = parse_mobile_command(text) {
                if dry_run {
                    command_result = json!({ "dry_run": true, "parsed": parsed });
                } else {
                    command_result = match execute_mobile_command(cfg, text).await {
                        Ok(val) => json!({ "success": true, "result": val }),
                        Err(err) => json!({ "success": false, "error": err.to_string() }),
                    };
                }
            }
            Ok(json!({
                "success": true,
                "event": "slack_message",
                "ts": ts,
                "inbound_id": entry.id,
                "matched_rules": matched_rules,
                "command": command_result,
            }))
        }
        SlackSocketEvent::ReactionAdded {
            channel_id,
            item_ts,
            user_id,
            reaction,
            ..
        } => {
            let res = handle_reaction_trigger(
                store,
                cfg,
                AdapterKind::Slack,
                channel_id,
                item_ts,
                reaction,
                user_id,
                "",
                dry_run,
            )
            .await?;
            Ok(json!({
                "success": true,
                "event": "slack_reaction",
                "reaction": res,
            }))
        }
        other => Ok(json!({
            "success": true,
            "event": "ignored",
            "detail": other,
        })),
    }
}
