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
use commscraft_core::devcraft::{
    build_morning_digest_request, create_approval_card, parse_mobile_command, route_ci_failures,
    MobileCommand,
};
use commscraft_core::distiller::{
    classify_reaction, distill_messages_to_memops, format_transcript, handle_reaction_trigger,
    ReactionWorkflow,
};
use commscraft_core::model::{AdapterKind, Message};
use commscraft_core::notify::{
    build_notify_embed, dispatch_notify, resolve_notify_target, severity_meta, NotifyRequest,
    RateLimiter,
};
use commscraft_core::store::CommsStore;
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

#[test]
fn notify_route_resolution_priority() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.discord_notify_channel_id = Some("env-ch".to_string());

    let (r, src) = resolve_notify_target(&store, &cfg, "", "", "")?;
    assert_eq!(r, Some((AdapterKind::Discord, "env-ch".to_string())));
    assert_eq!(src, "env:DISCORD_NOTIFY_CHANNEL_ID");

    store.upsert_notify_route("default", AdapterKind::Discord, "def-ch", "default")?;
    let (r, src) = resolve_notify_target(&store, &cfg, "", "", "")?;
    assert_eq!(r, Some((AdapterKind::Discord, "def-ch".to_string())));
    assert_eq!(src, "default");

    store.upsert_notify_route("topic:ci", AdapterKind::Discord, "ci-ch", "ci")?;
    let (r, src) = resolve_notify_target(&store, &cfg, "", "", "ci")?;
    assert_eq!(r, Some((AdapterKind::Discord, "ci-ch".to_string())));
    assert_eq!(src, "topic:ci");

    store.upsert_notify_route("repo:commscraft", AdapterKind::Discord, "repo-ch", "repo")?;
    let (r, src) = resolve_notify_target(&store, &cfg, "", "commscraft", "ci")?;
    assert_eq!(r, Some((AdapterKind::Discord, "repo-ch".to_string())));
    assert_eq!(src, "repo:commscraft");

    let (r, src) = resolve_notify_target(&store, &cfg, "exp-ch", "commscraft", "ci")?;
    assert_eq!(r, Some((AdapterKind::Discord, "exp-ch".to_string())));
    assert_eq!(src, "explicit");
    Ok(())
}

#[test]
fn notify_embed_and_severity_styling() {
    assert_eq!(severity_meta("critical"), ("[CRIT]", 0xDC2626));
    assert_eq!(severity_meta("success"), ("[OK]", 0x22C55E));
    let req = NotifyRequest {
        title: "Build \u{2014} OK".to_string(),
        body: "All checks green".to_string(),
        severity: "success".to_string(),
        topic: "ci".to_string(),
        repo: "commscraft".to_string(),
        fields: vec![],
        dedupe_key: String::new(),
        channel_id: "123".to_string(),
        dry_run: true,
    };
    let embed = build_notify_embed(&req);
    assert_eq!(embed["title"], json!("[OK] Build - OK"));
    assert_eq!(embed["color"], json!(0x22C55E));
    assert_eq!(embed["footer"]["text"], json!("repo:commscraft | topic:ci"));
}

#[test]
fn rate_limiter_enforces_minute_cap() -> TestResult {
    let limiter = RateLimiter::default();
    limiter.check_and_record("ch1", 2)?;
    limiter.check_and_record("ch1", 2)?;
    let blocked = limiter.check_and_record("ch1", 2);
    assert!(blocked.is_err());
    if let Err(e) = blocked {
        assert_eq!(e.code(), "rate_limited");
    }
    limiter.check_and_record("ch2", 2)?;
    Ok(())
}

#[tokio::test]
async fn notify_dispatch_dedupe_creates_and_reuses_thread() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("POST", "/channels/100/messages") => (200, json!({"id": "msg-1"}).to_string()),
        ("POST", "/channels/100/messages/msg-1/threads") => {
            (200, json!({"id": "thread-1"}).to_string())
        }
        ("POST", "/channels/thread-1/messages") => (200, json!({"id": "msg-2"}).to_string()),
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let store = CommsStore::open_in_memory()?;
    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.discord_token = Some("tok".to_string());
    cfg.discord_api_base = base;
    let limiter = RateLimiter::default();

    let req = NotifyRequest {
        title: "CI Red".to_string(),
        body: "clippy failed".to_string(),
        severity: "error".to_string(),
        topic: "ci".to_string(),
        repo: "commscraft".to_string(),
        fields: vec![],
        dedupe_key: "ci:commscraft:main".to_string(),
        channel_id: "100".to_string(),
        dry_run: false,
    };

    let first = dispatch_notify(&store, &cfg, &limiter, &req).await?;
    assert_eq!(first["thread_id"], json!("thread-1"));
    assert_eq!(first["message_id"], json!("msg-1"));

    let second = dispatch_notify(&store, &cfg, &limiter, &req).await?;
    assert_eq!(second["thread_id"], json!("thread-1"));
    assert_eq!(second["message_id"], json!("msg-2"));

    let rec = store.get_notify_thread("ci:commscraft:main")?;
    assert!(rec.is_some());
    if let Some(r) = rec {
        assert_eq!(r.hit_count, 2);
    }
    Ok(())
}

#[test]
fn mobile_command_parser_covers_all_verbs() {
    assert_eq!(
        parse_mobile_command("!todo fix clippy"),
        Some(MobileCommand::Todo {
            text: "fix clippy".to_string()
        })
    );
    assert_eq!(
        parse_mobile_command("!claim commscraft"),
        Some(MobileCommand::Claim {
            repo: "commscraft".to_string()
        })
    );
    assert_eq!(
        parse_mobile_command("!release commscraft"),
        Some(MobileCommand::Release {
            repo: "commscraft".to_string()
        })
    );
    assert_eq!(parse_mobile_command("!status"), Some(MobileCommand::Status));
    assert_eq!(parse_mobile_command("!ci"), Some(MobileCommand::Ci));
    assert_eq!(parse_mobile_command("!todo   "), None);
    assert_eq!(parse_mobile_command("hello"), None);
}

#[test]
fn morning_digest_builder_sets_severity_from_staleness() {
    let healthy = json!({"crafts": 12, "dirty_worktrees": 1, "todos_open": 3, "claims": 1, "stale_claims": 0, "digest_stale": false});
    let req1 = build_morning_digest_request(&healthy, "100", true);
    assert_eq!(req1.severity, "info");
    assert_eq!(req1.fields.len(), 6);

    let stale = json!({"crafts": 12, "stale_claims": 2, "digest_stale": true});
    let req2 = build_morning_digest_request(&stale, "100", true);
    assert_eq!(req2.severity, "warning");
}

#[tokio::test]
async fn route_ci_failures_dry_run_dedupes() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    let limiter = RateLimiter::default();
    let failures = vec![
        json!({"repo": "commscraft", "workflow": "ci", "branch": "main", "url": "https://example.com/1"}),
    ];
    let res = route_ci_failures(&store, &cfg, &limiter, &failures, "100", true).await?;
    assert_eq!(res.len(), 1);
    assert_eq!(res[0]["dedupe_key"], json!("ci:commscraft:ci:main"));
    Ok(())
}

#[tokio::test]
async fn approval_card_creation_and_reaction_resolution() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    let limiter = RateLimiter::default();
    let created = create_approval_card(
        &store,
        &cfg,
        &limiter,
        "Ship v0.1",
        "publish",
        "All 60 tests green",
        "100",
        false,
    )
    .await?;
    assert_eq!(created["success"], json!(true));
    let id = created["approval"]["id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(!id.is_empty());

    // Simulate a pending approval with message_id resolved by check reaction
    let rec = store.create_approval("Deploy", "deploy", "", AdapterKind::Discord, "100", "m-77")?;
    let react_res = handle_reaction_trigger(
        &store,
        &cfg,
        AdapterKind::Discord,
        "100",
        "m-77",
        "\u{2705}",
        "sandra",
        "Deploy",
        false,
    )
    .await?;
    assert_eq!(react_res["workflow"], json!("approve"));
    assert_eq!(react_res["approval"]["id"], json!(rec.id));
    assert_eq!(react_res["approval"]["status"], json!("approved"));
    Ok(())
}

#[test]
fn reaction_classifier_handles_unicode_and_aliases() {
    assert_eq!(classify_reaction("\u{2705}"), ReactionWorkflow::Approve);
    assert_eq!(classify_reaction("approve"), ReactionWorkflow::Approve);
    assert_eq!(classify_reaction("\u{274C}"), ReactionWorkflow::Reject);
    assert_eq!(classify_reaction("reject"), ReactionWorkflow::Reject);
    assert_eq!(
        classify_reaction("\u{1F9E0}"),
        ReactionWorkflow::DistillMemops
    );
    assert_eq!(classify_reaction("brain"), ReactionWorkflow::DistillMemops);
    assert_eq!(
        classify_reaction("\u{1F4CC}"),
        ReactionWorkflow::CreateDevcraftTodo
    );
    assert_eq!(
        classify_reaction("pushpin"),
        ReactionWorkflow::CreateDevcraftTodo
    );
    assert_eq!(classify_reaction("\u{1F516}"), ReactionWorkflow::Bookmark);
    assert_eq!(classify_reaction("bookmark"), ReactionWorkflow::Bookmark);
    assert_eq!(classify_reaction("wave"), ReactionWorkflow::Ignore);
}

#[tokio::test]
async fn memops_distiller_uses_ollama_and_posts_to_memops() -> TestResult {
    let base = spawn_mock_http(|_m, path| match path {
        "/v1/chat/completions" => (
            200,
            json!({"choices": [{"message": {"content": "## Summary\nClean summary \u{2014} ready."}}]}).to_string(),
        ),
        "/api/v1/main/knowledge/entities" => (201, json!({"permalink": "comms/distill-1"}).to_string()),
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.ollama_base_url = format!("{base}/v1");
    cfg.memops_url = base;

    let msgs = vec![Message {
        id: "m1".to_string(),
        adapter: AdapterKind::Discord,
        channel_id: "100".to_string(),
        author: "sandra".to_string(),
        content: "We approved commscraft v0.1.".to_string(),
        timestamp: "2026-12-07T20:00:00Z".to_string(),
        thread_id: None,
    }];
    assert!(format_transcript(&msgs).contains("sandra"));

    let res = distill_messages_to_memops(
        &cfg,
        "discord:100",
        "CommsCraft Kickoff",
        "comms",
        &["commscraft".to_string()],
        &msgs,
        false,
    )
    .await?;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["used_llm"], json!(true));
    assert_eq!(
        res["memops_response"]["permalink"],
        json!("comms/distill-1")
    );
    Ok(())
}

#[tokio::test]
async fn memops_distiller_falls_back_when_ollama_offline() -> TestResult {
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    let msgs = vec![Message {
        id: "m1".to_string(),
        adapter: AdapterKind::Discord,
        channel_id: "100".to_string(),
        author: "sandra".to_string(),
        content: "Fallback test".to_string(),
        timestamp: "2026-12-07T20:00:00Z".to_string(),
        thread_id: None,
    }];
    let res = distill_messages_to_memops(&cfg, "discord:100", "Offline", "comms", &[], &msgs, true)
        .await?;
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["used_llm"], json!(false));
    assert_eq!(res["dry_run"], json!(true));
    Ok(())
}

#[tokio::test]
async fn reaction_trigger_bookmark_and_todo_dry_run() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));

    let bm = handle_reaction_trigger(
        &store,
        &cfg,
        AdapterKind::Discord,
        "100",
        "m-5",
        "bookmark",
        "sandra",
        "Remember this link",
        false,
    )
    .await?;
    assert_eq!(bm["workflow"], json!("bookmark"));
    assert_eq!(store.list_inbound(None, None, 10)?.len(), 1);

    let td = handle_reaction_trigger(
        &store,
        &cfg,
        AdapterKind::Discord,
        "100",
        "m-6",
        "pushpin",
        "sandra",
        "Write release notes",
        true,
    )
    .await?;
    assert_eq!(td["workflow"], json!("create_devcraft_todo"));
    assert_eq!(td["dry_run"], json!(true));
    Ok(())
}

#[tokio::test]
async fn engine_dispatch_ops_round_trips_store_and_allowlist() -> TestResult {
    let engine = CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))?;
    let st = engine.dispatch_ops("status", &json!({})).await;
    assert_eq!(st["success"], json!(true));
    assert_eq!(st["adapters"].as_array().map(Vec::len), Some(9));

    let set_al = engine
        .dispatch_ops(
            "allowlist_set",
            &json!({"adapter": "discord", "target_id": "100", "label": "#ops"}),
        )
        .await;
    assert_eq!(set_al["success"], json!(true));

    let blocked = engine
        .dispatch_ops(
            "send",
            &json!({"adapter": "discord", "target_id": "999", "text": "nope", "dry_run": true}),
        )
        .await;
    assert_eq!(blocked["success"], json!(false));
    assert_eq!(blocked["code"], json!("not_allowed"));

    let allowed = engine
        .dispatch_ops(
            "send",
            &json!({"adapter": "discord", "target_id": "100", "text": "ok", "dry_run": true}),
        )
        .await;
    assert_eq!(allowed["success"], json!(true));
    assert_eq!(allowed["dry_run"], json!(true));

    let unknown = engine.dispatch_ops("bogus_op", &json!({})).await;
    assert_eq!(unknown["success"], json!(false));
    assert_eq!(unknown["code"], json!("invalid_input"));
    Ok(())
}

#[tokio::test]
async fn engine_dispatch_discord_reports_not_configured_cleanly() -> TestResult {
    let engine = CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))?;
    let res = engine.dispatch_discord("guilds", &json!({})).await;
    assert_eq!(res["success"], json!(false));
    assert_eq!(res["code"], json!("not_configured"));
    Ok(())
}
