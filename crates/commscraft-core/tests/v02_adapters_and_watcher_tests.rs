#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::path::PathBuf;
use std::sync::Arc;

use commscraft_core::adapters::bluesky::BlueskyClient;
use commscraft_core::adapters::discord_ws::{
    parse_gateway_frame, reconnect_backoff_secs, GatewayEvent,
};
use commscraft_core::adapters::mastodon::MastodonClient;
use commscraft_core::adapters::matrix::MatrixClient;
use commscraft_core::config::CommsConfig;
use commscraft_core::devcraft::sync_repo_channel_routes;
use commscraft_core::incoming::IncomingCtx;
use commscraft_core::model::AdapterKind;
use commscraft_core::notify::RateLimiter;
use commscraft_core::store::CommsStore;
use commscraft_core::watcher::process_gateway_event;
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

#[tokio::test]
async fn matrix_whoami_rooms_send_reaction_and_messages() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("GET", "/_matrix/client/v3/account/whoami") => {
            (200, json!({"user_id": "@sandra:matrix.org"}).to_string())
        }
        ("GET", "/_matrix/client/v3/joined_rooms") => {
            (200, json!({"joined_rooms": ["!r1:matrix.org"]}).to_string())
        }
        ("PUT", p) if p.contains("/send/m.room.message/") => {
            (200, json!({"event_id": "$ev1"}).to_string())
        }
        ("PUT", p) if p.contains("/send/m.reaction/") => {
            (200, json!({"event_id": "$ev2"}).to_string())
        }
        ("GET", p) if p.contains("/messages?") => (
            200,
            json!({
                "chunk": [
                    {"type": "m.room.message", "event_id": "$ev1", "sender": "@sandra:matrix.org", "origin_server_ts": 1700000, "content": {"body": "hello matrix"}},
                    {"type": "m.room.member", "event_id": "$m1"}
                ]
            })
            .to_string(),
        ),
        _ => (404, json!({"errcode": "M_NOT_FOUND"}).to_string()),
    })
    .await?;

    let c = MatrixClient::new(&base, "m-tok")?;
    assert_eq!(c.whoami().await?["user_id"], json!("@sandra:matrix.org"));
    assert_eq!(c.joined_rooms().await?, vec!["!r1:matrix.org".to_string()]);
    assert_eq!(
        c.send_message("!r1:matrix.org", "hi").await?["event_id"],
        json!("$ev1")
    );
    assert_eq!(
        c.send_reaction("!r1:matrix.org", "$ev1", "ok").await?["event_id"],
        json!("$ev2")
    );
    let msgs = c.room_messages("!r1:matrix.org", 10).await?;
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].content, "hello matrix");
    Ok(())
}

#[tokio::test]
async fn matrix_rate_limit_and_invalid_room() -> TestResult {
    let base =
        spawn_mock_http(|_, _| (429, json!({"errcode": "M_LIMIT_EXCEEDED"}).to_string())).await?;
    let c = MatrixClient::new(&base, "tok")?;
    let err = c.whoami().await;
    assert!(err.is_err());
    if let Err(e) = err {
        assert_eq!(e.code(), "rate_limited");
    }
    let bad = c.send_message("   ", "hi").await;
    assert!(bad.is_err());
    if let Err(e) = bad {
        assert_eq!(e.code(), "invalid_input");
    }
    Ok(())
}

#[tokio::test]
async fn matrix_unified_engine_send_and_fetch_recent() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("PUT", p) if p.contains("/send/m.room.message/") => {
            (200, json!({"event_id": "$ev9"}).to_string())
        }
        ("GET", p) if p.contains("/messages?") => (
            200,
            json!({"chunk": [{"type": "m.room.message", "event_id": "$ev9", "sender": "@bot:m", "origin_server_ts": 1, "content": {"body": "via bus"}}]}).to_string(),
        ),
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.matrix_homeserver = Some(base);
    cfg.matrix_access_token = Some("tok".to_string());
    let engine = CommsEngine::open_in_memory(cfg)?;

    let sent = engine
        .dispatch_ops(
            "send",
            &json!({"adapter": "matrix", "target_id": "!r1:m", "text": "via bus"}),
        )
        .await;
    assert_eq!(sent["success"], json!(true));
    let fetched = engine
        .dispatch_ops(
            "fetch_recent",
            &json!({"adapter": "matrix", "channel_id": "!r1:m", "limit": 5}),
        )
        .await;
    assert_eq!(fetched["count"], json!(1));
    Ok(())
}

#[tokio::test]
async fn bluesky_session_post_feed_and_notifications() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("POST", "/xrpc/com.atproto.server.createSession") => (
            200,
            json!({"did": "did:plc:abc", "accessJwt": "jwt-1", "handle": "sandra.bsky.social"}).to_string(),
        ),
        ("POST", "/xrpc/com.atproto.repo.createRecord") => {
            (200, json!({"uri": "at://did:plc:abc/app.bsky.feed.post/1", "cid": "cid1"}).to_string())
        }
        ("GET", p) if p.starts_with("/xrpc/app.bsky.feed.getAuthorFeed") => (
            200,
            json!({"feed": [{"post": {"uri": "at://1", "author": {"handle": "sandra.bsky.social"}, "record": {"text": "hello bsky", "createdAt": "2026-12-07T20:00:00Z"}}}]}).to_string(),
        ),
        ("GET", p) if p.starts_with("/xrpc/app.bsky.notification.listNotifications") => {
            (200, json!({"notifications": [{"reason": "like"}]}).to_string())
        }
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let c = BlueskyClient::new(&base, "sandra.bsky.social", "app-pw")?;
    let sess = c.create_session().await?;
    assert_eq!(sess.did, "did:plc:abc");
    assert!(c.create_post("hello bsky").await?["uri"].is_string());
    let feed = c.get_author_feed("me", 10).await?;
    assert_eq!(feed.len(), 1);
    assert_eq!(feed[0].content, "hello bsky");
    assert_eq!(
        c.list_notifications(5).await?["notifications"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    Ok(())
}

#[tokio::test]
async fn bluesky_unified_engine_send_and_fetch_recent() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("POST", "/xrpc/com.atproto.server.createSession") => {
            (200, json!({"did": "did:plc:1", "accessJwt": "jwt", "handle": "h.bsky"}).to_string())
        }
        ("POST", "/xrpc/com.atproto.repo.createRecord") => {
            (200, json!({"uri": "at://post/1"}).to_string())
        }
        ("GET", p) if p.starts_with("/xrpc/app.bsky.feed.getAuthorFeed") => (
            200,
            json!({"feed": [{"post": {"uri": "at://1", "author": {"handle": "h.bsky"}, "record": {"text": "post1", "createdAt": "2026-12-07T20:00:00Z"}}}]}).to_string(),
        ),
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.bluesky_pds_url = base;
    cfg.bluesky_handle = Some("h.bsky".to_string());
    cfg.bluesky_app_password = Some("pw".to_string());
    let engine = CommsEngine::open_in_memory(cfg)?;

    let sent = engine
        .dispatch_ops(
            "send",
            &json!({"adapter": "bluesky", "target_id": "feed", "text": "post1"}),
        )
        .await;
    assert_eq!(sent["success"], json!(true));
    let fetched = engine
        .dispatch_ops(
            "fetch_recent",
            &json!({"adapter": "bluesky", "channel_id": "me", "limit": 5}),
        )
        .await;
    assert_eq!(fetched["count"], json!(1));
    Ok(())
}

#[tokio::test]
async fn mastodon_verify_post_timeline_notifications_and_favourite() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("GET", "/api/v1/accounts/verify_credentials") => {
            (200, json!({"acct": "sandra", "id": "42"}).to_string())
        }
        ("POST", "/api/v1/statuses") => (200, json!({"id": "st-1", "content": "hi"}).to_string()),
        ("GET", p) if p.starts_with("/api/v1/timelines/home") => (
            200,
            json!([{"id": "st-1", "content": "<p>hi masto</p>", "created_at": "2026-12-07T20:00:00Z", "account": {"acct": "sandra"}}]).to_string(),
        ),
        ("GET", p) if p.starts_with("/api/v1/notifications") => {
            (200, json!([{"id": "n-1", "type": "mention"}]).to_string())
        }
        ("POST", "/api/v1/statuses/st-1/favourite") => {
            (200, json!({"id": "st-1", "favourited": true}).to_string())
        }
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let c = MastodonClient::new(&base, "masto-tok")?;
    assert_eq!(c.verify_credentials().await?["acct"], json!("sandra"));
    assert_eq!(
        c.post_status("hi", Some("unlisted"), None).await?["id"],
        json!("st-1")
    );
    let tl = c.home_timeline(10).await?;
    assert_eq!(tl.len(), 1);
    assert_eq!(tl[0].author, "sandra");
    assert_eq!(c.notifications(5).await?.as_array().map(Vec::len), Some(1));
    assert_eq!(c.favourite("st-1").await?["favourited"], json!(true));
    Ok(())
}

#[tokio::test]
async fn mastodon_unified_engine_send_and_fetch_recent() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("POST", "/api/v1/statuses") => (200, json!({"id": "st-9"}).to_string()),
        ("GET", p) if p.starts_with("/api/v1/timelines/home") => (
            200,
            json!([{"id": "st-9", "content": "toot", "created_at": "2026-12-07T20:00:00Z", "account": {"acct": "sandra"}}]).to_string(),
        ),
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.mastodon_instance_url = Some(base);
    cfg.mastodon_access_token = Some("tok".to_string());
    let engine = CommsEngine::open_in_memory(cfg)?;

    let sent = engine
        .dispatch_ops(
            "send",
            &json!({"adapter": "mastodon", "target_id": "home", "text": "toot"}),
        )
        .await;
    assert_eq!(sent["success"], json!(true));
    let fetched = engine
        .dispatch_ops(
            "fetch_recent",
            &json!({"adapter": "mastodon", "channel_id": "home", "limit": 5}),
        )
        .await;
    assert_eq!(fetched["count"], json!(1));
    Ok(())
}

#[test]
fn discord_ws_reconnect_invalid_session_and_backoff() -> TestResult {
    let (_, rec) = parse_gateway_frame(r#"{"op":7,"d":null}"#)?;
    assert_eq!(rec, GatewayEvent::Reconnect);

    let (_, inv) = parse_gateway_frame(r#"{"op":9,"d":true}"#)?;
    assert_eq!(inv, GatewayEvent::InvalidSession { resumable: true });

    assert_eq!(reconnect_backoff_secs(0), 1);
    assert_eq!(reconnect_backoff_secs(1), 2);
    assert_eq!(reconnect_backoff_secs(2), 4);
    assert_eq!(reconnect_backoff_secs(5), 30);
    assert_eq!(reconnect_backoff_secs(99), 30);
    Ok(())
}

#[tokio::test]
async fn watcher_processes_message_create_and_mobile_command() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    let ev = GatewayEvent::MessageCreate {
        id: "m-10".to_string(),
        channel_id: "c-10".to_string(),
        author_id: "u-1".to_string(),
        author_name: "sandra".to_string(),
        content: "!todo ship v0.2".to_string(),
        is_bot: false,
        direct: false,
        mentions: vec![],
    };
    store.upsert_owner(AdapterKind::Discord, "u-1", "")?;
    let limiter = RateLimiter::default();
    let ctx = IncomingCtx {
        store: &store,
        cfg: &cfg,
        limiter: &limiter,
    };
    let res = process_gateway_event(ctx, &ev, true).await?;
    assert_eq!(res["event"], json!("message_create"));
    assert_eq!(res["command"]["dry_run"], json!(true));
    assert_eq!(
        store
            .list_inbound(Some(AdapterKind::Discord), None, 10)?
            .len(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn watcher_processes_reaction_add_approval_and_ignores_heartbeat() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    let rec = store.create_approval("Release", "tag", "", AdapterKind::Discord, "c1", "m-55")?;

    let ev = GatewayEvent::ReactionAdd {
        channel_id: "c1".to_string(),
        message_id: "m-55".to_string(),
        user_id: "sandra".to_string(),
        emoji: "\u{2705}".to_string(),
    };
    store.upsert_owner(AdapterKind::Discord, "sandra", "")?;
    let limiter = RateLimiter::default();
    let ctx = IncomingCtx {
        store: &store,
        cfg: &cfg,
        limiter: &limiter,
    };
    let res = process_gateway_event(ctx, &ev, false).await?;
    assert_eq!(res["event"], json!("reaction_add"));
    assert_eq!(res["reaction"]["approval"]["id"], json!(rec.id));
    assert_eq!(res["reaction"]["approval"]["status"], json!("approved"));

    let ign = process_gateway_event(ctx, &GatewayEvent::HeartbeatAck, true).await?;
    assert_eq!(ign["event"], json!("ignored"));
    Ok(())
}

#[tokio::test]
async fn devcraft_sync_repo_channel_routes_matches_dirs_and_channels() -> TestResult {
    let base = spawn_mock_http(|_m, path| match path {
        "/guilds/10/channels" => (
            200,
            json!([
                {"id": "ch-1", "name": "commscraft", "type": 0},
                {"id": "ch-2", "name": "repo-devcraft", "type": 0},
                {"id": "ch-3", "name": "general", "type": 0},
                {"id": "ch-4", "name": "commscraft-voice", "type": 2}
            ])
            .to_string(),
        ),
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let tmp_root = std::env::temp_dir().join(format!("commscraft-repos-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(tmp_root.join("commscraft"))?;
    std::fs::create_dir_all(tmp_root.join("devcraft"))?;
    std::fs::create_dir_all(tmp_root.join("_archive"))?;

    let store = CommsStore::open_in_memory()?;
    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.discord_token = Some("tok".to_string());
    cfg.discord_api_base = base;

    let res = sync_repo_channel_routes(&store, &cfg, "10", &tmp_root).await?;
    let _ = std::fs::remove_dir_all(&tmp_root);

    assert_eq!(res["success"], json!(true));
    assert_eq!(res["repos_scanned"], json!(2));
    assert_eq!(res["matched_count"], json!(2));
    assert_eq!(
        store
            .get_notify_route("repo:commscraft")?
            .map(|r| r.channel_id),
        Some("ch-1".to_string())
    );
    assert_eq!(
        store
            .get_notify_route("repo:devcraft")?
            .map(|r| r.channel_id),
        Some("ch-2".to_string())
    );
    Ok(())
}

#[tokio::test]
async fn devcraft_sync_repo_channel_routes_rejects_missing_dir() -> TestResult {
    let store = CommsStore::open_in_memory()?;
    let cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    let err = sync_repo_channel_routes(
        &store,
        &cfg,
        "10",
        &std::env::temp_dir().join("commscraft-does-not-exist-99999"),
    )
    .await;
    assert!(err.is_err());
    if let Err(e) = err {
        assert_eq!(e.code(), "invalid_input");
    }
    Ok(())
}
