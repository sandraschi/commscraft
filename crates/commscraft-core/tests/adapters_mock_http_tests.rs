#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::sync::Arc;

use commscraft_core::adapters::discord::{percent_encode_emoji, DiscordClient};
use commscraft_core::adapters::discord_ws::{
    build_heartbeat_payload, build_identify_payload, parse_gateway_frame, GatewayEvent,
    DEFAULT_GATEWAY_INTENTS,
};
use commscraft_core::adapters::slack::SlackClient;
use commscraft_core::adapters::stubs::StubAdapter;
use commscraft_core::adapters::telegram::TelegramClient;
use commscraft_core::model::AdapterKind;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Minimal zero-dep local HTTP mock server for deterministic adapter tests.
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
async fn discord_get_me_and_guilds_and_channels_tree() -> TestResult {
    let base = spawn_mock_http(|_m, path| match path {
        "/users/@me" => (200, json!({"id": "1", "username": "commscraft-bot"}).to_string()),
        "/users/@me/guilds" => (200, json!([{"id": "10", "name": "Fleet"}]).to_string()),
        "/guilds/10/channels" => (
            200,
            json!([
                {"id": "cat1", "name": "Ops", "type": 4, "parent_id": null},
                {"id": "ch1", "name": "alerts", "type": 0, "parent_id": "cat1", "topic": "Fleet alerts"},
                {"id": "ch2", "name": "lobby", "type": 0, "parent_id": null}
            ])
            .to_string(),
        ),
        _ => (404, json!({"message": "not found"}).to_string()),
    })
    .await?;

    let client = DiscordClient::new("test-token", &base)?;
    let me = client.get_me().await?;
    assert_eq!(me["username"], json!("commscraft-bot"));

    let guilds = client.list_guilds().await?;
    assert_eq!(guilds.as_array().map(Vec::len), Some(1));

    let tree = client.channel_tree("10").await?;
    assert_eq!(tree["total"], json!(3));
    assert_eq!(tree["categories"].as_array().map(Vec::len), Some(1));
    assert_eq!(tree["uncategorized"].as_array().map(Vec::len), Some(1));
    Ok(())
}

#[tokio::test]
async fn discord_messages_send_edit_delete_pins_react() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("GET", p) if p.starts_with("/channels/100/messages") => (
            200,
            json!([{"id": "m1", "content": "hi", "timestamp": "2026-12-07T20:00:00Z", "author": {"username": "sandra"}}]).to_string(),
        ),
        ("POST", "/channels/100/messages") => (200, json!({"id": "m2", "content": "sent"}).to_string()),
        ("PATCH", "/channels/100/messages/m2") => (200, json!({"id": "m2", "content": "edited"}).to_string()),
        ("DELETE", "/channels/100/messages/m2") => (204, String::new()),
        ("GET", "/channels/100/pins") => (200, json!([{"id": "m1"}]).to_string()),
        ("PUT", "/channels/100/pins/m1") => (204, String::new()),
        ("DELETE", "/channels/100/pins/m1") => (204, String::new()),
        ("PUT", p) if p.contains("/reactions/") => (204, String::new()),
        _ => (404, json!({"error": "unhandled"}).to_string()),
    })
    .await?;

    let client = DiscordClient::new("test-token", &base)?;
    let msgs = client.get_messages("100", 10).await?;
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].author, "sandra");

    let sent = client.send_message("100", "sent", None).await?;
    assert_eq!(sent["id"], json!("m2"));

    let edited = client.edit_message("100", "m2", "edited").await?;
    assert_eq!(edited["content"], json!("edited"));

    let del = client.delete_message("100", "m2").await?;
    assert_eq!(del["ok"], json!(true));

    assert_eq!(
        client.get_pins("100").await?.as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(client.pin_message("100", "m1").await?["ok"], json!(true));
    assert_eq!(client.unpin_message("100", "m1").await?["ok"], json!(true));
    assert_eq!(
        client.add_reaction("100", "m1", "\u{1F9E0}").await?["ok"],
        json!(true)
    );
    Ok(())
}

#[tokio::test]
async fn discord_threads_forums_roles_moderation_invites_webhooks_audit() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("GET", "/guilds/10/threads/active") => {
            (200, json!({"threads": [{"id": "t1"}]}).to_string())
        }
        ("POST", "/channels/100/messages/m1/threads") => {
            (200, json!({"id": "t2", "name": "Incident"}).to_string())
        }
        ("POST", "/channels/200/threads") => {
            (200, json!({"id": "f1", "name": "Forum Post"}).to_string())
        }
        ("GET", "/guilds/10/roles") => (200, json!([{"id": "r1", "name": "Admin"}]).to_string()),
        ("PUT", "/channels/100/permissions/r1") => (204, String::new()),
        ("PUT", "/guilds/10/bans/u9") => (204, String::new()),
        ("PATCH", "/guilds/10/members/u9") => (200, json!({"user": {"id": "u9"}}).to_string()),
        ("GET", "/guilds/10/invites") => (200, json!([{"code": "abc"}]).to_string()),
        ("GET", "/channels/100/webhooks") => (200, json!([{"id": "w1"}]).to_string()),
        ("GET", p) if p.starts_with("/guilds/10/audit-logs") => {
            (200, json!({"audit_log_entries": []}).to_string())
        }
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let c = DiscordClient::new("tok", &base)?;
    assert!(c.list_active_threads("10").await?["threads"].is_array());
    assert_eq!(
        c.create_thread_from_message("100", "m1", "Incident")
            .await?["id"],
        json!("t2")
    );
    assert_eq!(
        c.create_forum_post("200", "Forum Post", "body").await?["id"],
        json!("f1")
    );
    assert_eq!(c.list_roles("10").await?.as_array().map(Vec::len), Some(1));
    assert_eq!(
        c.set_permission_overwrite("100", "r1", 0, "1024", "0")
            .await?["ok"],
        json!(true)
    );
    assert_eq!(c.ban_member("10", "u9", 0).await?["ok"], json!(true));
    assert_eq!(
        c.timeout_member("10", "u9", None).await?["user"]["id"],
        json!("u9")
    );
    assert_eq!(
        c.list_invites("10").await?.as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        c.list_webhooks("100").await?.as_array().map(Vec::len),
        Some(1)
    );
    assert!(c.get_audit_log("10", 10).await?["audit_log_entries"].is_array());
    Ok(())
}

#[tokio::test]
async fn discord_rate_limit_and_invalid_snowflake() -> TestResult {
    let base = spawn_mock_http(|_, _| (429, json!({"retry_after": 1.5}).to_string())).await?;
    let c = DiscordClient::new("tok", &base)?;
    let err = c.get_me().await;
    assert!(err.is_err());
    if let Err(e) = err {
        assert_eq!(e.code(), "rate_limited");
    }
    let bad = c.list_channels("   ").await;
    assert!(bad.is_err());
    if let Err(e) = bad {
        assert_eq!(e.code(), "invalid_input");
    }
    Ok(())
}

#[test]
fn discord_percent_encode_emoji_handles_utf8_and_custom() {
    assert_eq!(percent_encode_emoji("custom:123"), "custom:123");
    assert_eq!(percent_encode_emoji("\u{1F9E0}"), "%F0%9F%A7%A0");
}

#[test]
fn discord_ws_parses_hello_ready_message_and_reaction() -> TestResult {
    let (seq, hello) = parse_gateway_frame(r#"{"op":10,"d":{"heartbeat_interval":41250}}"#)?;
    assert_eq!(seq, None);
    assert_eq!(
        hello,
        GatewayEvent::Hello {
            heartbeat_interval_ms: 41250
        }
    );

    let (_, ack) = parse_gateway_frame(r#"{"op":11}"#)?;
    assert_eq!(ack, GatewayEvent::HeartbeatAck);

    let (seq, ready) = parse_gateway_frame(
        r#"{"op":0,"s":1,"t":"READY","d":{"session_id":"s1","user":{"username":"bot"}}}"#,
    )?;
    assert_eq!(seq, Some(1));
    assert_eq!(
        ready,
        GatewayEvent::Ready {
            session_id: "s1".to_string(),
            username: "bot".to_string()
        }
    );

    let (_, msg) = parse_gateway_frame(
        r#"{"op":0,"s":2,"t":"MESSAGE_CREATE","d":{"id":"m1","channel_id":"c1","content":"!status","author":{"id":"u1","username":"sandra"}}}"#,
    )?;
    assert_eq!(
        msg,
        GatewayEvent::MessageCreate {
            id: "m1".to_string(),
            channel_id: "c1".to_string(),
            author_id: "u1".to_string(),
            author_name: "sandra".to_string(),
            content: "!status".to_string(),
            is_bot: false,
            direct: true,
            mentions: vec![],
        }
    );

    let (_, react) = parse_gateway_frame(
        r#"{"op":0,"s":3,"t":"MESSAGE_REACTION_ADD","d":{"channel_id":"c1","message_id":"m1","user_id":"u1","emoji":{"name":"brain"}}}"#,
    )?;
    assert_eq!(
        react,
        GatewayEvent::ReactionAdd {
            channel_id: "c1".to_string(),
            message_id: "m1".to_string(),
            user_id: "u1".to_string(),
            emoji: "brain".to_string()
        }
    );

    let id_payload = build_identify_payload("tok", DEFAULT_GATEWAY_INTENTS);
    assert_eq!(id_payload["op"], json!(2));
    assert_eq!(build_heartbeat_payload(Some(7))["d"], json!(7));
    Ok(())
}

#[tokio::test]
async fn telegram_get_me_updates_send_reaction_and_error() -> TestResult {
    let base = spawn_mock_http(|_m, path| match path {
        "/bottg-tok/getMe" => (200, json!({"ok": true, "result": {"username": "comms_bot"}}).to_string()),
        "/bottg-tok/getUpdates" => (
            200,
            json!({"ok": true, "result": [{"update_id": 1, "message": {"message_id": 42, "date": 1700000000, "chat": {"id": 999}, "from": {"username": "sandra"}, "text": "ping"}}]}).to_string(),
        ),
        "/bottg-tok/sendMessage" => (200, json!({"ok": true, "result": {"message_id": 43}}).to_string()),
        "/bottg-tok/setMessageReaction" => (200, json!({"ok": true, "result": true}).to_string()),
        _ => (200, json!({"ok": false, "description": "Bad Request"}).to_string()),
    })
    .await?;

    let c = TelegramClient::new("tg-tok", &base)?;
    assert_eq!(c.get_me().await?["username"], json!("comms_bot"));
    let updates = c.get_updates(None, 10).await?;
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].content, "ping");
    assert_eq!(
        c.send_message("999", "pong", Some(42), Some("Markdown"))
            .await?["message_id"],
        json!(43)
    );
    assert_eq!(c.set_reaction("999", 42, "ok").await?, Value::Bool(true));
    Ok(())
}

#[tokio::test]
async fn slack_web_api_and_webhook_and_error() -> TestResult {
    let base = spawn_mock_http(|_m, path| match path {
        "/auth.test" => (200, json!({"ok": true, "team": "Fleet"}).to_string()),
        "/conversations.list" => (
            200,
            json!({"ok": true, "channels": [{"id": "C1", "name": "general", "topic": {"value": "Ops"}}]}).to_string(),
        ),
        "/conversations.history" => (
            200,
            json!({"ok": true, "messages": [{"ts": "1700.1", "user": "U1", "text": "deploy ok"}]}).to_string(),
        ),
        "/chat.postMessage" => (200, json!({"ok": true, "ts": "1700.2"}).to_string()),
        "/reactions.add" => (200, json!({"ok": true}).to_string()),
        "/webhook" => (200, "ok".to_string()),
        _ => (200, json!({"ok": false, "error": "channel_not_found"}).to_string()),
    })
    .await?;

    let c = SlackClient::new(Some("xoxb-test".to_string()), None, &base)?;
    assert_eq!(c.auth_test().await?["team"], json!("Fleet"));
    assert_eq!(c.list_channels(10).await?.len(), 1);
    let hist = c.conversations_history("C1", 10).await?;
    assert_eq!(hist[0].content, "deploy ok");
    assert_eq!(
        c.send_message("C1", "hello", Some("1700.1")).await?["ts"],
        json!("1700.2")
    );
    assert_eq!(
        c.add_reaction("C1", "1700.1", "rocket").await?["ok"],
        json!(true)
    );

    let wh = SlackClient::new(None, Some(format!("{base}/webhook")), &base)?;
    let wh_res = wh.send_message("ignored", "via webhook", None).await?;
    assert_eq!(wh_res["via"], json!("webhook"));
    Ok(())
}

#[test]
fn stub_adapters_return_explicit_not_implemented() {
    for kind in [
        AdapterKind::Matrix,
        AdapterKind::Bluesky,
        AdapterKind::Mastodon,
        AdapterKind::Teams,
        AdapterKind::WhatsApp,
        AdapterKind::Signal,
    ] {
        let stub = StubAdapter::new(kind);
        let send_err = stub.send("room-1", "hi");
        assert!(send_err.is_err());
        if let Err(e) = send_err {
            assert_eq!(e.code(), "not_implemented");
        }
        let hist_err = stub.fetch_recent("room-1", 10);
        assert!(hist_err.is_err());
        if let Err(e) = hist_err {
            assert_eq!(e.code(), "not_implemented");
        }
    }
}
