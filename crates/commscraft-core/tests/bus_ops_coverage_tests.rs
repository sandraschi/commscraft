#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::path::PathBuf;
use std::sync::Arc;

use commscraft_core::config::CommsConfig;
use commscraft_core::CommsEngine;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type TestResult = Result<(), Box<dyn std::error::Error>>;

async fn spawn_mock_http(
    handler: impl Fn(&str, &str) -> (u16, String) + Send + Sync + 'static,
) -> Result<String, std::io::Error> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let handler = Arc::new(handler);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let h = Arc::clone(&handler);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16_384];
                if let Ok(n) = stream.read(&mut buf).await {
                    let raw = String::from_utf8_lossy(&buf[..n]);
                    let first_line = raw.lines().next().unwrap_or("");
                    let mut parts = first_line.split_whitespace();
                    let method = parts.next().unwrap_or("GET");
                    let path = parts.next().unwrap_or("/");
                    let (status, body) = h(method, path);
                    let resp = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                }
            });
        }
    });
    Ok(format!("http://{addr}"))
}

fn mem_engine() -> Result<CommsEngine, commscraft_core::CommsError> {
    CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))
}

#[tokio::test]
async fn ops_adapters_lists_all_nine_honestly() -> TestResult {
    let engine = mem_engine()?;
    let res = engine.dispatch_ops("adapters", &json!({})).await;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["adapters"].as_array().map(Vec::len), Some(9));
    Ok(())
}

#[tokio::test]
async fn ops_inbox_store_list_and_prune() -> TestResult {
    let engine = mem_engine()?;
    let stored = engine
        .dispatch_ops(
            "inbox_store",
            &json!({"adapter": "slack", "channel_id": "C1", "author_name": "sandra", "text": "hello"}),
        )
        .await;
    assert_eq!(stored["success"], json!(true));

    let listed = engine
        .dispatch_ops("inbox_list", &json!({"adapter": "slack", "limit": 10}))
        .await;
    assert_eq!(listed["count"], json!(1));

    let pruned = engine.dispatch_ops("inbox_prune", &json!({})).await;
    assert_eq!(pruned["success"], json!(true));
    assert_eq!(pruned["deleted"], json!(0));
    Ok(())
}

#[tokio::test]
async fn ops_outbox_list_after_dry_run_send() -> TestResult {
    let engine = mem_engine()?;
    let _ = engine
        .dispatch_ops(
            "send",
            &json!({"adapter": "telegram", "target_id": "99", "text": "hi", "dry_run": true}),
        )
        .await;
    let outbox = engine
        .dispatch_ops("outbox_list", &json!({"status": "pending"}))
        .await;
    assert_eq!(outbox["count"], json!(1));
    Ok(())
}

#[tokio::test]
async fn ops_allowlist_set_list_remove() -> TestResult {
    let engine = mem_engine()?;
    let _ = engine
        .dispatch_ops(
            "allowlist_set",
            &json!({"adapter": "slack", "target_id": "C9", "label": "#eng"}),
        )
        .await;
    let list = engine
        .dispatch_ops("allowlist_list", &json!({"adapter": "slack"}))
        .await;
    assert_eq!(list["count"], json!(1));
    let rem = engine
        .dispatch_ops(
            "allowlist_remove",
            &json!({"adapter": "slack", "target_id": "C9"}),
        )
        .await;
    assert_eq!(rem["removed"], json!(true));
    Ok(())
}

#[tokio::test]
async fn ops_notify_routes_and_dry_run_notify() -> TestResult {
    let engine = mem_engine()?;
    let _ = engine
        .dispatch_ops(
            "notify_route_set",
            &json!({"route_key": "repo:commscraft", "channel_id": "555", "label": "#comms"}),
        )
        .await;
    let routes = engine.dispatch_ops("notify_route_list", &json!({})).await;
    assert_eq!(routes["count"], json!(1));

    let sent = engine
        .dispatch_ops(
            "notify_send",
            &json!({"title": "Hello", "repo": "commscraft", "dry_run": true}),
        )
        .await;
    assert_eq!(sent["success"], json!(true));
    assert_eq!(sent["channel_id"], json!("555"));
    assert_eq!(sent["route_source"], json!("repo:commscraft"));
    Ok(())
}

#[tokio::test]
async fn ops_notify_history_initially_empty() -> TestResult {
    let engine = mem_engine()?;
    let hist = engine.dispatch_ops("notify_history", &json!({})).await;
    assert_eq!(hist["success"], json!(true));
    assert_eq!(hist["count"], json!(0));
    Ok(())
}

#[tokio::test]
async fn ops_approval_create_list_resolve_cycle() -> TestResult {
    let engine = mem_engine()?;
    let created = engine
        .dispatch_ops(
            "approval_create",
            &json!({"title": "Cut release", "action": "tag", "dry_run": true}),
        )
        .await;
    assert_eq!(created["success"], json!(true));
    let id = created["approval"]["id"].as_str().unwrap_or("");
    let pending = engine
        .dispatch_ops("approval_list", &json!({"status": "pending"}))
        .await;
    assert_eq!(pending["count"], json!(1));

    let resolved = engine
        .dispatch_ops(
            "approval_resolve",
            &json!({"id": id, "approved": false, "resolved_by": "sandra"}),
        )
        .await;
    assert_eq!(resolved["approval"]["status"], json!("rejected"));
    Ok(())
}

#[tokio::test]
async fn ops_rules_upsert_and_list() -> TestResult {
    let engine = mem_engine()?;
    let up = engine
        .dispatch_ops(
            "rules_upsert",
            &json!({
                "name": "Pin -> Todo",
                "adapter": "discord",
                "trigger_kind": "reaction",
                "pattern": "pushpin",
                "action": "devcraft_todo"
            }),
        )
        .await;
    assert_eq!(up["success"], json!(true));
    let list = engine.dispatch_ops("rules_list", &json!({})).await;
    assert_eq!(list["count"], json!(1));
    Ok(())
}

#[tokio::test]
async fn ops_memops_distill_with_inline_messages_dry_run() -> TestResult {
    let engine = mem_engine()?;
    let res = engine
        .dispatch_ops(
            "memops_distill",
            &json!({
                "adapter": "discord",
                "channel_id": "100",
                "title": "Inline Note",
                "dry_run": true,
                "messages": [{
                    "id": "1",
                    "adapter": "discord",
                    "channel_id": "100",
                    "author": "sandra",
                    "content": "Ship it",
                    "timestamp": "2026-12-07T20:00:00Z",
                    "thread_id": null
                }]
            }),
        )
        .await;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["dry_run"], json!(true));
    assert_eq!(res["message_count"], json!(1));
    Ok(())
}

#[tokio::test]
async fn ops_reaction_trigger_ignore_unknown_emoji() -> TestResult {
    let engine = mem_engine()?;
    let res = engine
        .dispatch_ops(
            "reaction_trigger",
            &json!({
                "adapter": "discord",
                "channel_id": "100",
                "message_id": "1",
                "emoji": "sparkles",
                "dry_run": true
            }),
        )
        .await;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["workflow"], json!("ignore"));
    Ok(())
}

#[tokio::test]
async fn ops_send_to_unconfigured_adapter_records_failed_outbox() -> TestResult {
    let engine = mem_engine()?;
    let res = engine
        .dispatch_ops(
            "send",
            &json!({"adapter": "signal", "target_id": "+43123456", "text": "hello"}),
        )
        .await;
    assert_eq!(res["success"], json!(false));
    assert_eq!(res["code"], json!("not_configured"));

    let failed = engine
        .dispatch_ops("outbox_list", &json!({"status": "failed"}))
        .await;
    assert_eq!(failed["count"], json!(1));
    Ok(())
}

#[tokio::test]
async fn ops_devcraft_command_rejects_non_bang_input() -> TestResult {
    let engine = mem_engine()?;
    let res = engine
        .dispatch_ops("devcraft_command", &json!({"command": "not a command"}))
        .await;
    assert_eq!(res["success"], json!(false));
    assert_eq!(res["code"], json!("invalid_input"));
    Ok(())
}

#[tokio::test]
async fn discord_dispatch_routes_all_major_ops_against_mock() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("GET", "/users/@me") => (200, json!({"id": "1", "username": "bot"}).to_string()),
        ("GET", "/users/@me/guilds") => (200, json!([{"id": "10"}]).to_string()),
        ("GET", "/guilds/10/channels") => (
            200,
            json!([{"id": "100", "name": "ops", "type": 0}]).to_string(),
        ),
        ("GET", p) if p.starts_with("/channels/100/messages") => (200, json!([]).to_string()),
        ("POST", "/channels/100/messages") => (200, json!({"id": "m1"}).to_string()),
        ("GET", "/guilds/10/roles") => (200, json!([]).to_string()),
        ("GET", p) if p.starts_with("/guilds/10/audit-logs") => {
            (200, json!({"audit_log_entries": []}).to_string())
        }
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.discord_token = Some("tok".to_string());
    cfg.discord_guild_id = Some("10".to_string());
    cfg.discord_api_base = base;
    let engine = CommsEngine::open_in_memory(cfg)?;

    assert_eq!(
        engine.dispatch_discord("me", &json!({})).await["success"],
        json!(true)
    );
    assert_eq!(
        engine.dispatch_discord("guilds", &json!({})).await["success"],
        json!(true)
    );
    assert_eq!(
        engine.dispatch_discord("channels", &json!({})).await["success"],
        json!(true)
    );
    assert_eq!(
        engine.dispatch_discord("tree", &json!({})).await["success"],
        json!(true)
    );
    assert_eq!(
        engine
            .dispatch_discord("messages", &json!({"channel_id": "100"}))
            .await["success"],
        json!(true)
    );
    assert_eq!(
        engine
            .dispatch_discord("send", &json!({"channel_id": "100", "content": "hi"}))
            .await["success"],
        json!(true)
    );
    assert_eq!(
        engine.dispatch_discord("roles", &json!({})).await["success"],
        json!(true)
    );
    assert_eq!(
        engine.dispatch_discord("audit_log", &json!({})).await["success"],
        json!(true)
    );
    assert_eq!(
        engine.dispatch_discord("unknown_op", &json!({})).await["code"],
        json!("invalid_input")
    );
    Ok(())
}
