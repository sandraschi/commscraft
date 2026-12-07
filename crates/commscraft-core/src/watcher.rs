use serde_json::{json, Value};

use crate::adapters::discord_ws::GatewayEvent;
use crate::config::CommsConfig;
use crate::devcraft::{execute_mobile_command, parse_mobile_command};
use crate::distiller::handle_reaction_trigger;
use crate::error::CommsResult;
use crate::model::AdapterKind;
use crate::store::CommsStore;

/// Process a single Discord Gateway event into the WAL SQLite store, mobile command
/// dispatcher, or reaction workflow engine.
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
                "command": command_result,
            }))
        }
        GatewayEvent::ReactionAdd {
            channel_id,
            message_id,
            user_id,
            emoji,
        } => {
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
