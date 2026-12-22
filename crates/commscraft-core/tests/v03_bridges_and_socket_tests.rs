#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::path::PathBuf;
use std::sync::Arc;

use commscraft_core::adapters::signal::SignalClient;
use commscraft_core::adapters::slack_ws::{
    build_socket_ack, open_socket_mode_url, parse_socket_frame, SlackSocketEvent,
};
use commscraft_core::adapters::teams::TeamsClient;
use commscraft_core::adapters::whatsapp::WhatsAppClient;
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

#[tokio::test]
async fn teams_webhook_send_and_http_error() -> TestResult {
    let base = spawn_mock_http(|_m, path| match path {
        "/ok" => (202, "1".to_string()),
        _ => (500, "internal error".to_string()),
    })
    .await?;

    let c = TeamsClient::new(format!("{base}/ok"))?;
    let res = c.send_message("Alert", "Deploy complete").await?;
    assert_eq!(res["ok"], json!(true));
    assert_eq!(res["status"], json!(202));

    let bad = TeamsClient::new(format!("{base}/fail"))?;
    let err = bad.send_message("Alert", "fail").await;
    assert!(err.is_err());
    if let Err(e) = err {
        assert_eq!(e.code(), "http_error");
    }
    Ok(())
}

#[tokio::test]
async fn teams_unified_send_and_honest_fetch_not_implemented() -> TestResult {
    let base = spawn_mock_http(|_, _| (200, "1".to_string())).await?;
    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.teams_webhook_url = Some(format!("{base}/hook"));
    let engine = CommsEngine::open_in_memory(cfg)?;

    let sent = engine
        .dispatch_ops(
            "send",
            &json!({"adapter": "teams", "target_id": "Fleet Notice", "text": "All green"}),
        )
        .await;
    assert_eq!(sent["success"], json!(true));

    let fetched = engine
        .dispatch_ops("fetch_recent", &json!({"adapter": "teams"}))
        .await;
    assert_eq!(fetched["success"], json!(false));
    assert_eq!(fetched["code"], json!("not_implemented"));
    Ok(())
}

#[tokio::test]
async fn whatsapp_cloud_api_send_rate_limit_and_invalid_recipient() -> TestResult {
    let base = spawn_mock_http(|_m, path| match path {
        "/12345/messages" => (
            200,
            json!({"messaging_product": "whatsapp", "messages": [{"id": "wamid.1"}]}).to_string(),
        ),
        "/99999/messages" => (429, json!({"error": "rate limit"}).to_string()),
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let c = WhatsAppClient::new(&base, "12345", "wa-tok")?;
    let res = c.send_text("+43660123456", "hello wa").await?;
    assert_eq!(res["messages"][0]["id"], json!("wamid.1"));

    let bad_phone = c.send_text("   ", "hi").await;
    assert!(bad_phone.is_err());
    if let Err(e) = bad_phone {
        assert_eq!(e.code(), "invalid_input");
    }

    let rl = WhatsAppClient::new(&base, "99999", "wa-tok")?;
    let err = rl.send_text("+43660123456", "hi").await;
    assert!(err.is_err());
    if let Err(e) = err {
        assert_eq!(e.code(), "rate_limited");
    }
    Ok(())
}

#[tokio::test]
async fn whatsapp_unified_send_and_honest_fetch_not_implemented() -> TestResult {
    let base =
        spawn_mock_http(|_, _| (200, json!({"messages": [{"id": "wamid.9"}]}).to_string())).await?;
    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.whatsapp_api_base = base;
    cfg.whatsapp_phone_number_id = Some("12345".to_string());
    cfg.whatsapp_access_token = Some("tok".to_string());
    let engine = CommsEngine::open_in_memory(cfg)?;

    let sent = engine
        .dispatch_ops(
            "send",
            &json!({"adapter": "whatsapp", "target_id": "+43660123456", "text": "ping"}),
        )
        .await;
    assert_eq!(sent["success"], json!(true));

    let fetched = engine
        .dispatch_ops("fetch_recent", &json!({"adapter": "whatsapp"}))
        .await;
    assert_eq!(fetched["code"], json!("not_implemented"));
    Ok(())
}

#[tokio::test]
async fn signal_send_and_receive_and_unified_engine() -> TestResult {
    let base = spawn_mock_http(|method, path| match (method, path) {
        ("POST", "/v2/send") => (201, json!({"timestamp": 1700000001}).to_string()),
        ("GET", "/v1/receive/+43111111") => (
            200,
            json!([
                {"envelope": {"sourceNumber": "+43222222", "timestamp": 1700000002, "dataMessage": {"message": "hello signal"}}},
                {"envelope": {"sourceNumber": "+43222222", "timestamp": 1700000003}}
            ])
            .to_string(),
        ),
        _ => (404, json!({}).to_string()),
    })
    .await?;

    let c = SignalClient::new(&base, "+43111111")?;
    assert_eq!(
        c.send_message("+43222222", "hi").await?["timestamp"],
        json!(1700000001)
    );
    let msgs = c.receive(10).await?;
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].content, "hello signal");
    assert_eq!(msgs[0].author, "+43222222");

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.signal_rest_url = Some(base);
    cfg.signal_sender_number = Some("+43111111".to_string());
    let engine = CommsEngine::open_in_memory(cfg)?;

    let sent = engine
        .dispatch_ops(
            "send",
            &json!({"adapter": "signal", "target_id": "+43222222", "text": "via bus"}),
        )
        .await;
    assert_eq!(sent["success"], json!(true));

    let fetched = engine
        .dispatch_ops("fetch_recent", &json!({"adapter": "signal", "limit": 5}))
        .await;
    assert_eq!(fetched["count"], json!(1));
    Ok(())
}

#[tokio::test]
async fn slack_socket_mode_open_url_and_error() -> TestResult {
    let base = spawn_mock_http(|_m, path| match path {
        "/apps.connections.open" => (
            200,
            json!({"ok": true, "url": "wss://wss-primary.slack.com/link/?ticket=abc"}).to_string(),
        ),
        _ => (
            200,
            json!({"ok": false, "error": "invalid_auth"}).to_string(),
        ),
    })
    .await?;

    let url = open_socket_mode_url(&base, "xapp-test").await?;
    assert!(url.starts_with("wss://"));

    let empty = open_socket_mode_url(&base, "   ").await;
    assert!(empty.is_err());
    if let Err(e) = empty {
        assert_eq!(e.code(), "not_configured");
    }
    Ok(())
}

#[test]
fn slack_socket_mode_parses_hello_message_reaction_disconnect_and_ack() -> TestResult {
    let (id, hello) = parse_socket_frame(r#"{"type":"hello"}"#)?;
    assert!(id.is_none());
    assert_eq!(hello, SlackSocketEvent::Hello);

    let (_, disc) = parse_socket_frame(r#"{"type":"disconnect","reason":"refresh_requested"}"#)?;
    assert_eq!(
        disc,
        SlackSocketEvent::Disconnect {
            reason: "refresh_requested".to_string()
        }
    );

    let (eid, msg) = parse_socket_frame(
        r#"{"envelope_id":"env-1","type":"events_api","payload":{"event":{"type":"message","channel":"C1","user":"U1","text":"hi","ts":"1700.1"}}}"#,
    )?;
    assert_eq!(eid.as_deref(), Some("env-1"));
    assert_eq!(
        msg,
        SlackSocketEvent::Message {
            envelope_id: "env-1".to_string(),
            channel_id: "C1".to_string(),
            user_id: "U1".to_string(),
            text: "hi".to_string(),
            ts: "1700.1".to_string(),
            is_bot: false,
        }
    );

    let (_, react) = parse_socket_frame(
        r#"{"envelope_id":"env-2","type":"events_api","payload":{"event":{"type":"reaction_added","user":"U1","reaction":"brain","item":{"channel":"C1","ts":"1700.1"}}}}"#,
    )?;
    assert_eq!(
        react,
        SlackSocketEvent::ReactionAdded {
            envelope_id: "env-2".to_string(),
            channel_id: "C1".to_string(),
            item_ts: "1700.1".to_string(),
            user_id: "U1".to_string(),
            reaction: "brain".to_string()
        }
    );

    assert_eq!(build_socket_ack("env-1")["envelope_id"], json!("env-1"));
    Ok(())
}
