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
use commscraft_core::model::AdapterKind;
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

#[test]
fn fts5_search_finds_inbound_outbox_and_notify_history() -> TestResult {
    let engine = mem_engine()?;
    engine.store.store_inbound(
        AdapterKind::Discord,
        "100",
        "u1",
        "sandra",
        "Vienna quantum deployment succeeded",
        7,
    )?;
    engine.store.enqueue_outbox(
        AdapterKind::Telegram,
        "200",
        "Quantum release notes",
        None,
        None,
    )?;
    engine.store.record_notify_history(
        "ci",
        "commscraft",
        "info",
        "Quantum build green",
        AdapterKind::Discord,
        "100",
        "m1",
        "",
        "",
    )?;

    let hits = engine.store.search_all("quantum", None, 20)?;
    assert_eq!(hits.len(), 3);
    assert!(hits.iter().any(|h| h.source == "inbound"));
    assert!(hits.iter().any(|h| h.source == "outbox"));
    assert!(hits.iter().any(|h| h.source == "notify"));
    Ok(())
}

#[test]
fn fts5_search_filters_by_adapter() -> TestResult {
    let engine = mem_engine()?;
    engine.store.store_inbound(
        AdapterKind::Discord,
        "100",
        "u1",
        "sandra",
        "alpha release",
        7,
    )?;
    engine
        .store
        .store_inbound(AdapterKind::Slack, "C1", "u2", "bob", "alpha release", 7)?;

    let only_slack = engine
        .store
        .search_all("alpha", Some(AdapterKind::Slack), 10)?;
    assert_eq!(only_slack.len(), 1);
    assert_eq!(only_slack[0].adapter, AdapterKind::Slack);
    Ok(())
}

#[test]
fn fts5_search_handles_punctuation_and_rejects_empty() -> TestResult {
    let engine = mem_engine()?;
    engine.store.store_inbound(
        AdapterKind::Discord,
        "100",
        "u1",
        "sandra",
        "check invoice #42!",
        7,
    )?;
    let hits = engine.store.search_all("invoice: #42?!", None, 10)?;
    assert_eq!(hits.len(), 1);

    let err = engine.store.search_all("   ", None, 10);
    assert!(err.is_err());
    Ok(())
}

#[tokio::test]
async fn outbox_retry_replays_failed_entry_against_mock_discord() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("POST", "/channels/100/messages") => (200, json!({"id": "m-retry-1"}).to_string()),
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.discord_token = Some("tok".to_string());
    cfg.discord_api_base = base;
    let engine = CommsEngine::open_in_memory(cfg)?;

    let e = engine
        .store
        .enqueue_outbox(AdapterKind::Discord, "100", "retry me", None, None)?;
    engine.store.mark_outbox_failed(e.id, "temporary 503")?;

    let res = engine
        .dispatch_ops("outbox_retry", &json!({ "id": e.id }))
        .await;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["results"][0]["status"], json!("sent"));

    let updated = engine.store.get_outbox_entry(e.id)?;
    assert_eq!(updated.map(|x| x.status), Some("sent".to_string()));
    Ok(())
}

#[tokio::test]
async fn outbox_retry_dry_run_and_missing_id_error() -> TestResult {
    let engine = mem_engine()?;
    let e = engine
        .store
        .enqueue_outbox(AdapterKind::Slack, "C1", "hi", None, None)?;
    engine.store.mark_outbox_failed(e.id, "timeout")?;

    let dry = engine
        .dispatch_ops("outbox_retry", &json!({ "dry_run": true }))
        .await;
    assert_eq!(dry["success"], json!(true));
    assert_eq!(dry["attempted"], json!(1));

    let missing = engine
        .dispatch_ops("outbox_retry", &json!({ "id": 99999 }))
        .await;
    assert_eq!(missing["success"], json!(false));
    assert_eq!(missing["code"], json!("invalid_input"));
    Ok(())
}

#[tokio::test]
async fn outbox_retry_respects_allowlist() -> TestResult {
    let engine = mem_engine()?;
    engine
        .store
        .upsert_allowlist(AdapterKind::Discord, "111", "#allowed", true)?;
    let e = engine
        .store
        .enqueue_outbox(AdapterKind::Discord, "999", "blocked", None, None)?;
    engine.store.mark_outbox_failed(e.id, "err")?;

    let res = engine
        .dispatch_ops("outbox_retry", &json!({ "id": e.id }))
        .await;
    assert_eq!(res["results"][0]["status"], json!("blocked_by_allowlist"));
    Ok(())
}

#[tokio::test]
async fn broadcast_fans_out_across_discord_telegram_and_slack_mocks() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("POST", "/channels/100/messages") => (200, json!({"id": "dc-1"}).to_string()),
        ("POST", "/bottg-tok/sendMessage") => (
            200,
            json!({"ok": true, "result": {"message_id": 2}}).to_string(),
        ),
        ("POST", "/chat.postMessage") => (200, json!({"ok": true, "ts": "1700.3"}).to_string()),
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.discord_token = Some("dc-tok".to_string());
    cfg.discord_api_base = base.clone();
    cfg.telegram_token = Some("tg-tok".to_string());
    cfg.telegram_api_base = base.clone();
    cfg.slack_bot_token = Some("xoxb-tok".to_string());
    cfg.slack_api_base = base;
    let engine = CommsEngine::open_in_memory(cfg)?;

    let res = engine
        .dispatch_ops(
            "broadcast",
            &json!({
                "text": "v0.7.0 is live!",
                "targets": [
                    {"adapter": "discord", "target_id": "100"},
                    {"adapter": "telegram", "target_id": "999"},
                    {"adapter": "slack", "target_id": "C1"}
                ]
            }),
        )
        .await;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["total"], json!(3));
    assert_eq!(res["succeeded"], json!(3));
    assert_eq!(engine.store.list_outbox(Some("sent"), 10)?.len(), 3);
    Ok(())
}

#[tokio::test]
async fn broadcast_dry_run_and_allowlist_partial_block() -> TestResult {
    let engine = mem_engine()?;
    engine
        .store
        .upsert_allowlist(AdapterKind::Discord, "100", "#ok", true)?;

    let res = engine
        .dispatch_ops(
            "broadcast",
            &json!({
                "text": "test",
                "dry_run": true,
                "targets": [
                    {"adapter": "discord", "target_id": "100"},
                    {"adapter": "discord", "target_id": "999"}
                ]
            }),
        )
        .await;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["succeeded"], json!(1));
    assert_eq!(res["outcomes"][1]["code"], json!("not_allowed"));
    Ok(())
}

#[tokio::test]
async fn broadcast_rejects_empty_targets() -> TestResult {
    let engine = mem_engine()?;
    let res = engine
        .dispatch_ops("broadcast", &json!({ "text": "hi", "targets": [] }))
        .await;
    assert_eq!(res["success"], json!(false));
    assert_eq!(res["code"], json!("invalid_input"));
    Ok(())
}

#[tokio::test]
async fn schedule_upsert_list_and_delete() -> TestResult {
    let engine = mem_engine()?;
    let up = engine
        .dispatch_ops(
            "schedule_upsert",
            &json!({
                "name": "Hourly Ping",
                "adapter": "discord",
                "target_id": "100",
                "payload": "All systems nominal",
                "interval_minutes": 60
            }),
        )
        .await;
    assert_eq!(up["success"], json!(true));
    let id = up["job"]["id"].as_str().unwrap_or("").to_string();
    assert_eq!(
        engine.dispatch_ops("schedule_list", &json!({})).await["count"],
        json!(1)
    );
    let del = engine
        .dispatch_ops("schedule_delete", &json!({ "id": id }))
        .await;
    assert_eq!(del["deleted"], json!(true));
    Ok(())
}

#[tokio::test]
async fn schedule_due_jobs_and_run_due_dry_run() -> TestResult {
    let engine = mem_engine()?;
    let _ = engine
        .dispatch_ops(
            "schedule_upsert",
            &json!({
                "name": "Past Due Job",
                "adapter": "discord",
                "target_id": "100",
                "payload": "hello",
                "interval_minutes": 30,
                "next_run_at": "2020-01-01T00:00:00Z"
            }),
        )
        .await;
    let res = engine
        .dispatch_ops("schedule_run_due", &json!({ "dry_run": true }))
        .await;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["due_count"], json!(1));
    Ok(())
}

#[tokio::test]
async fn schedule_run_due_live_sends_and_advances_next_run() -> TestResult {
    let base = spawn_mock_http(|_, _| (200, json!({"id": "sched-msg-1"}).to_string())).await?;
    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.discord_token = Some("tok".to_string());
    cfg.discord_api_base = base;
    let engine = CommsEngine::open_in_memory(cfg)?;

    let _ = engine
        .dispatch_ops(
            "schedule_upsert",
            &json!({
                "name": "Due Now",
                "adapter": "discord",
                "target_id": "100",
                "payload": "scheduled ping",
                "interval_minutes": 120,
                "next_run_at": "2020-01-01T00:00:00Z"
            }),
        )
        .await;

    let first = engine
        .dispatch_ops("schedule_run_due", &json!({ "dry_run": false }))
        .await;
    assert_eq!(first["due_count"], json!(1));
    assert_eq!(first["results"][0]["outcome"]["success"], json!(true));

    // Second run immediately after should find 0 due jobs because next_run_at advanced!
    let second = engine
        .dispatch_ops("schedule_run_due", &json!({ "dry_run": false }))
        .await;
    assert_eq!(second["due_count"], json!(0));
    Ok(())
}

#[tokio::test]
async fn schedule_notify_kind_dispatches_via_notify_bus() -> TestResult {
    let engine = mem_engine()?;
    let _ = engine
        .dispatch_ops(
            "schedule_upsert",
            &json!({
                "name": "Scheduled Alert",
                "kind": "notify",
                "target_id": "100",
                "payload": "Check backups",
                "interval_minutes": 60,
                "next_run_at": "2020-01-01T00:00:00Z"
            }),
        )
        .await;
    let res = engine
        .dispatch_ops("schedule_run_due", &json!({ "dry_run": true }))
        .await;
    assert_eq!(res["due_count"], json!(1));
    assert_eq!(res["results"][0]["outcome"]["success"], json!(true));
    Ok(())
}

#[tokio::test]
async fn engine_search_op_returns_fts5_hits() -> TestResult {
    let engine = mem_engine()?;
    let _ = engine
        .dispatch_ops(
            "inbox_store",
            &json!({"adapter": "matrix", "channel_id": "!r1:m", "author_name": "sandra", "text": "Deploying commscraft v0.7"}),
        )
        .await;
    let res = engine
        .dispatch_ops("search", &json!({ "query": "commscraft" }))
        .await;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["count"], json!(1));
    Ok(())
}
