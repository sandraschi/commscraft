#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::path::PathBuf;

use commscraft_core::adapters::discord_ws::GatewayEvent;
use commscraft_core::adapters::slack_ws::SlackSocketEvent;
use commscraft_core::config::CommsConfig;
use commscraft_core::incoming::IncomingCtx;
use commscraft_core::migrate::migrate_legacy_dbs;
use commscraft_core::model::AdapterKind;
use commscraft_core::notify::RateLimiter;
use commscraft_core::rules_engine::evaluate_rules;
use commscraft_core::store::CommsStore;
use commscraft_core::watcher::{process_gateway_event, process_slack_socket_event};
use commscraft_core::CommsEngine;
use rusqlite::Connection;
use serde_json::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn mem_engine() -> Result<CommsEngine, commscraft_core::CommsError> {
    CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))
}

fn create_legacy_fixture_dbs() -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("commscraft-mig-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir)?;
    let dc_path = dir.join("discord_mcp.db");
    let cm_path = dir.join("comms.db");

    let dc = Connection::open(&dc_path)?;
    dc.execute_batch(
        "CREATE TABLE notify_routes (route_key TEXT PRIMARY KEY, channel_id TEXT, label TEXT, updated_at TEXT);
         INSERT INTO notify_routes VALUES ('repo:devcraft', '111', '#devcraft', '2026-12-01');
         CREATE TABLE notify_threads (dedupe_key TEXT PRIMARY KEY, channel_id TEXT, thread_id TEXT, message_id TEXT, hit_count INT, last_title TEXT, updated_at TEXT);
         INSERT INTO notify_threads VALUES ('ci:x', '111', 'th1', 'm1', 2, 'CI Fail', '2026-12-01');
         CREATE TABLE devcraft_approvals (id TEXT PRIMARY KEY, title TEXT, action TEXT, details TEXT, channel_id TEXT, message_id TEXT, status TEXT, resolved_by TEXT, created_at TEXT, resolved_at TEXT);
         INSERT INTO devcraft_approvals VALUES ('a1', 'Ship', 'release', 'ok', '111', 'm2', 'pending', '', '2026-12-01', '');",
    )?;
    drop(dc);

    let cm = Connection::open(&cm_path)?;
    cm.execute_batch(
        "CREATE TABLE inbound (id INTEGER PRIMARY KEY AUTOINCREMENT, channel TEXT, chat_id TEXT, from_id TEXT, text TEXT, received_at TEXT, expires_at TEXT);
         INSERT INTO inbound(channel, chat_id, from_id, text, received_at, expires_at) VALUES ('telegram', '500', 'u1', 'legacy tg msg', '2026-12-01', '2026-12-08');
         CREATE TABLE outbox (id INTEGER PRIMARY KEY AUTOINCREMENT, channel TEXT, chat_id TEXT, text TEXT, status TEXT, created_at TEXT, sent_at TEXT, error TEXT);
         INSERT INTO outbox(channel, chat_id, text, status, created_at, sent_at, error) VALUES ('slack', 'C1', 'legacy outbox', 'failed', '2026-12-01', '2026-12-01', 'rate_limited');",
    )?;
    drop(cm);
    Ok((dc_path, cm_path))
}

#[test]
fn migrate_legacy_imports_discord_and_comms_sqlite_read_only() -> TestResult {
    let (dc_path, cm_path) = create_legacy_fixture_dbs()?;
    let target = CommsStore::open_in_memory()?;

    let report = migrate_legacy_dbs(&target, Some(&dc_path), Some(&cm_path), 7, false)?;
    if let Some(parent) = dc_path.parent() {
        let _ = std::fs::remove_dir_all(parent);
    }

    assert_eq!(report.routes_imported, 1);
    assert_eq!(report.threads_imported, 1);
    assert_eq!(report.approvals_imported, 1);
    assert_eq!(report.inbound_imported, 1);
    assert_eq!(report.outbox_imported, 1);
    assert_eq!(target.list_notify_routes()?.len(), 1);
    assert_eq!(target.list_approvals(Some("pending"))?.len(), 1);
    assert_eq!(target.list_inbound(None, None, 10)?.len(), 1);
    assert_eq!(target.list_outbox(Some("failed"), 10)?.len(), 1);
    Ok(())
}

#[test]
fn migrate_legacy_dry_run_counts_without_mutating_target() -> TestResult {
    let (dc_path, cm_path) = create_legacy_fixture_dbs()?;
    let target = CommsStore::open_in_memory()?;

    let report = migrate_legacy_dbs(&target, Some(&dc_path), Some(&cm_path), 7, true)?;
    if let Some(parent) = dc_path.parent() {
        let _ = std::fs::remove_dir_all(parent);
    }

    assert!(report.dry_run);
    assert_eq!(report.routes_imported, 1);
    assert_eq!(target.list_notify_routes()?.len(), 0);
    assert_eq!(target.list_inbound(None, None, 10)?.len(), 0);
    Ok(())
}

#[test]
fn migrate_legacy_handles_missing_dbs_cleanly() -> TestResult {
    let target = CommsStore::open_in_memory()?;
    let report = migrate_legacy_dbs(&target, None, None, 7, true)?;
    assert_eq!(report.routes_imported, 0);
    assert_eq!(report.inbound_imported, 0);
    Ok(())
}

#[test]
fn rules_evaluate_keyword_prefix_exact_and_reaction() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    store.upsert_rule(
        None,
        "Invoice Keyword",
        AdapterKind::Discord,
        "keyword",
        "invoice",
        "biz_notify",
        true,
    )?;
    store.upsert_rule(
        None,
        "Urgent Prefix",
        AdapterKind::Discord,
        "prefix",
        "urgent:",
        "notify_crit",
        true,
    )?;
    store.upsert_rule(
        None,
        "Exact Ping",
        AdapterKind::Discord,
        "exact",
        "ping",
        "auto_reply",
        true,
    )?;
    store.upsert_rule(
        None,
        "Brain React",
        AdapterKind::Discord,
        "reaction",
        "brain",
        "memops_distill",
        true,
    )?;

    let rules = store.list_rules()?;
    assert_eq!(
        evaluate_rules(
            &rules,
            AdapterKind::Discord,
            "message",
            "URGENT: Invoice #9"
        )
        .len(),
        2
    );
    assert_eq!(
        evaluate_rules(&rules, AdapterKind::Discord, "message", "ping").len(),
        1
    );
    assert_eq!(
        evaluate_rules(&rules, AdapterKind::Discord, "reaction", "brain").len(),
        1
    );
    Ok(())
}

#[test]
fn rules_evaluate_ignores_disabled_and_other_adapters() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    store.upsert_rule(
        None,
        "Disabled",
        AdapterKind::Discord,
        "keyword",
        "deploy",
        "notify",
        false,
    )?;
    store.upsert_rule(
        None,
        "Slack Only",
        AdapterKind::Slack,
        "keyword",
        "deploy",
        "notify",
        true,
    )?;
    let rules = store.list_rules()?;
    assert!(evaluate_rules(&rules, AdapterKind::Discord, "message", "deploy now").is_empty());
    assert_eq!(
        evaluate_rules(&rules, AdapterKind::Slack, "message", "deploy now").len(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn watcher_discord_message_evaluates_rules() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    store.upsert_rule(
        None,
        "CI Keyword",
        AdapterKind::Discord,
        "keyword",
        "broken",
        "notify_ci",
        true,
    )?;
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    let ev = GatewayEvent::MessageCreate {
        id: "m1".to_string(),
        channel_id: "100".to_string(),
        author_id: "u1".to_string(),
        author_name: "sandra".to_string(),
        content: "build is broken".to_string(),
        is_bot: false,
        direct: false,
        mentions: vec![],
    };
    let limiter = RateLimiter::default();
    let ctx = IncomingCtx {
        store: &store,
        cfg: &cfg,
        limiter: &limiter,
    };
    let res = process_gateway_event(ctx, &ev, true).await?;
    assert_eq!(res["matched_rules"].as_array().map(Vec::len), Some(1));
    Ok(())
}

#[tokio::test]
async fn watcher_slack_socket_message_stores_inbound_and_matches_rules() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    store.upsert_rule(
        None,
        "Slack Alert",
        AdapterKind::Slack,
        "keyword",
        "outage",
        "notify_crit",
        true,
    )?;
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    let ev = SlackSocketEvent::Message {
        envelope_id: "env-1".to_string(),
        channel_id: "C1".to_string(),
        user_id: "U1".to_string(),
        text: "production outage detected".to_string(),
        ts: "1700.1".to_string(),
        is_bot: false,
    };
    let limiter = RateLimiter::default();
    let ctx = IncomingCtx {
        store: &store,
        cfg: &cfg,
        limiter: &limiter,
    };
    let res = process_slack_socket_event(ctx, &ev, true).await?;
    assert_eq!(res["event"], json!("slack_message"));
    assert_eq!(res["matched_rules"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        store
            .list_inbound(Some(AdapterKind::Slack), None, 10)?
            .len(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn watcher_slack_socket_reaction_and_ignore_hello() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    let react = SlackSocketEvent::ReactionAdded {
        envelope_id: "env-2".to_string(),
        channel_id: "C1".to_string(),
        item_ts: "1700.1".to_string(),
        user_id: "U1".to_string(),
        reaction: "bookmark".to_string(),
    };
    store.upsert_owner(AdapterKind::Slack, "U1", "")?;
    let limiter = RateLimiter::default();
    let ctx = IncomingCtx {
        store: &store,
        cfg: &cfg,
        limiter: &limiter,
    };
    let res = process_slack_socket_event(ctx, &react, true).await?;
    assert_eq!(res["event"], json!("slack_reaction"));
    assert_eq!(res["reaction"]["workflow"], json!("bookmark"));

    let ign = process_slack_socket_event(ctx, &SlackSocketEvent::Hello, true).await?;
    assert_eq!(ign["event"], json!("ignored"));
    Ok(())
}

#[tokio::test]
async fn export_snapshot_returns_json_and_writes_to_file() -> TestResult {
    let engine = mem_engine()?;
    engine
        .store
        .upsert_notify_route("default", AdapterKind::Discord, "100", "#ops")?;
    let inline = engine.dispatch_ops("export_snapshot", &json!({})).await;
    assert_eq!(inline["success"], json!(true));
    assert_eq!(
        inline["snapshot"]["notify_routes"].as_array().map(Vec::len),
        Some(1)
    );

    let out_file =
        std::env::temp_dir().join(format!("commscraft-snap-{}.json", uuid::Uuid::new_v4()));
    let written = engine
        .dispatch_ops(
            "export_snapshot",
            &json!({ "out_path": out_file.to_string_lossy() }),
        )
        .await;
    assert_eq!(written["success"], json!(true));
    let body = std::fs::read_to_string(&out_file)?;
    let _ = std::fs::remove_file(&out_file);
    assert!(body.contains("notify_routes"));
    Ok(())
}

#[tokio::test]
async fn engine_rules_evaluate_and_migrate_legacy_ops() -> TestResult {
    let engine = mem_engine()?;
    let _ = engine
        .dispatch_ops(
            "rules_upsert",
            &json!({
                "name": "Deploy Rule",
                "adapter": "discord",
                "trigger_kind": "keyword",
                "pattern": "deploy",
                "action": "bookmark"
            }),
        )
        .await;
    let eval = engine
        .dispatch_ops(
            "rules_evaluate",
            &json!({ "adapter": "discord", "text": "deploy v0.9" }),
        )
        .await;
    assert_eq!(eval["matched_count"], json!(1));

    let mig = engine
        .dispatch_ops(
            "migrate_legacy",
            &json!({ "dry_run": true, "discord_db": "D:/nonexistent-1.db", "comms_db": "D:/nonexistent-2.db" }),
        )
        .await;
    assert_eq!(mig["success"], json!(true));
    assert_eq!(mig["report"]["routes_imported"], json!(0));
    Ok(())
}
