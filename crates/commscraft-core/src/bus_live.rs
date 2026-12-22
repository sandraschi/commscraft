use serde_json::{json, Value};

use crate::bus::CommsEngine;
use crate::error::{CommsError, CommsResult};
use crate::model::AdapterKind;

/// v0.11.0 owner accounts: who may run commands and resolve approvals from chat.
pub fn dispatch_live(
    engine: &CommsEngine,
    operation: &str,
    p: &Value,
) -> Option<CommsResult<Value>> {
    match operation {
        "owner_list" => Some(engine.store.list_owners().map(|items| {
            let from_env: Vec<Value> = engine
                .config
                .owner_ids
                .iter()
                .map(|(a, id)| json!({ "adapter": a, "user_id": id }))
                .collect();
            json!({ "success": true, "count": items.len() + from_env.len(), "owners": items, "from_env": from_env })
        })),
        "owner_set" => Some(owner_args(p).and_then(|(adapter, id)| {
            let label = p.get("label").and_then(Value::as_str).unwrap_or_default();
            let owner = engine.store.upsert_owner(adapter, &id, label)?;
            Ok(json!({ "success": true, "owner": owner }))
        })),
        "owner_remove" => Some(owner_args(p).and_then(|(adapter, id)| {
            let removed = engine.store.remove_owner(adapter, &id)?;
            Ok(json!({ "success": true, "removed": removed }))
        })),
        _ => None,
    }
}

fn owner_args(p: &Value) -> CommsResult<(AdapterKind, String)> {
    let get = |key: &str| {
        p.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| CommsError::InvalidInput(format!("missing required string '{key}'")))
    };
    Ok((get("adapter")?.parse()?, get("user_id")?.to_string()))
}
