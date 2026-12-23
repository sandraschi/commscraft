use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use commscraft_core::adapters::matrix::{MatrixClient, MatrixSyncEvent};
use commscraft_core::chats;
use commscraft_core::listeners::{run_listener, ListenerState, StatusBoard};
use commscraft_core::{AdapterKind, CommsConfig, CommsEngine};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_mock_matrix(
    handler: impl Fn(String, String) -> (u16, String) + Send + Sync + 'static,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap_or_else(|e| unreachable!("bind failed: {e}"));
    let addr = listener
        .local_addr()
        .unwrap_or_else(|e| unreachable!("local_addr failed: {e}"));
    let handler = Arc::new(handler);
    let handle = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let h = Arc::clone(&handler);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = req.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("GET").to_string();
                let path = parts.next().unwrap_or("/").to_string();
                let (code, body) = h(method, path);
                let resp = format!(
                    "HTTP/1.1 {code} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    (format!("http://{addr}"), handle)
}

#[tokio::test]
async fn matrix_sync_parses_next_batch_room_names_messages_and_reactions() {
    let (base, handle) = spawn_mock_matrix(|_m, path| {
        if path.starts_with("/_matrix/client/v3/sync") {
            let body = json!({
                "next_batch": "s72595_4483_1934",
                "rooms": {
                    "join": {
                        "!ops:example.org": {
                            "state": {
                                "events": [
                                    { "type": "m.room.name", "content": { "name": "Fleet Ops" } }
                                ]
                            },
                            "timeline": {
                                "events": [
                                    {
                                        "type": "m.room.message",
                                        "event_id": "$ev1",
                                        "sender": "@sandra:example.org",
                                        "unsigned": { "age": 3000 },
                                        "content": {
                                            "msgtype": "m.text",
                                            "body": "hello matrix",
                                            "m.mentions": { "user_ids": ["@bot:example.org"] }
                                        }
                                    },
                                    {
                                        "type": "m.reaction",
                                        "event_id": "$ev2",
                                        "sender": "@sandra:example.org",
                                        "content": {
                                            "m.relates_to": {
                                                "rel_type": "m.annotation",
                                                "event_id": "$ev1",
                                                "key": "ok"
                                            }
                                        }
                                    }
                                ]
                            }
                        }
                    }
                }
            });
            (200, body.to_string())
        } else {
            (404, json!({ "errcode": "M_NOT_FOUND" }).to_string())
        }
    })
    .await;

    let client =
        MatrixClient::new(&base, "tok_test").unwrap_or_else(|e| unreachable!("client failed: {e}"));
    let batch = client
        .sync_once(None, 1000, "@bot:example.org")
        .await
        .unwrap_or_else(|e| unreachable!("sync failed: {e}"));
    handle.abort();

    assert_eq!(batch.next_batch, "s72595_4483_1934");
    assert_eq!(
        batch.room_names,
        vec![("!ops:example.org".to_string(), "Fleet Ops".to_string())]
    );
    assert_eq!(batch.events.len(), 2);
    match &batch.events[0] {
        MatrixSyncEvent::Message(m) => {
            assert_eq!(m.channel_name, "Fleet Ops");
            assert_eq!(m.author_id, "@sandra:example.org");
            assert_eq!(m.text, "hello matrix");
            assert!(!m.is_bot);
            assert_eq!(m.age_secs, 3);
            assert_eq!(m.mentions, vec!["@bot:example.org".to_string()]);
        }
        other => unreachable!("expected message event, got {other:?}"),
    }
    match &batch.events[1] {
        MatrixSyncEvent::Reaction(r) => {
            assert_eq!(r.message_id, "$ev1");
            assert_eq!(r.emoji, "ok");
        }
        other => unreachable!("expected reaction event, got {other:?}"),
    }
}

#[tokio::test]
async fn matrix_chats_sync_and_history_mark_own_messages() {
    let (base, handle) = spawn_mock_matrix(|_m, path| {
        if path == "/_matrix/client/v3/account/whoami" {
            (200, json!({ "user_id": "@bot:example.org" }).to_string())
        } else if path == "/_matrix/client/v3/joined_rooms" {
            (
                200,
                json!({ "joined_rooms": ["!ops:example.org"] }).to_string(),
            )
        } else if path.contains("/state/m.room.name") {
            (200, json!({ "name": "Ops Room" }).to_string())
        } else if path.contains("/messages?") {
            (
                200,
                json!({
                    "chunk": [
                        {
                            "type": "m.room.message",
                            "event_id": "$e2",
                            "sender": "@bot:example.org",
                            "origin_server_ts": 1700000002000_i64,
                            "content": { "msgtype": "m.text", "body": "reply from bot" }
                        },
                        {
                            "type": "m.room.message",
                            "event_id": "$e1",
                            "sender": "@sandra:example.org",
                            "origin_server_ts": 1700000001000_i64,
                            "content": { "msgtype": "m.text", "body": "status?" }
                        }
                    ]
                })
                .to_string(),
            )
        } else {
            (404, json!({}).to_string())
        }
    })
    .await;

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.matrix_homeserver = Some(base);
    cfg.matrix_access_token = Some("tok_test".to_string());
    let engine =
        CommsEngine::open_in_memory(cfg).unwrap_or_else(|e| unreachable!("engine failed: {e}"));

    let count = chats::sync(&engine, AdapterKind::Matrix)
        .await
        .unwrap_or_else(|e| unreachable!("sync failed: {e}"));
    assert_eq!(count, 1);

    let list = engine
        .store
        .list_chats()
        .unwrap_or_else(|e| unreachable!("list_chats failed: {e}"));
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Ops Room");
    assert_eq!(list[0].group, "Matrix");

    let (lines, offline) = chats::history(&engine, AdapterKind::Matrix, "!ops:example.org", 10)
        .await
        .unwrap_or_else(|e| unreachable!("history failed: {e}"));
    handle.abort();

    assert!(offline.is_none());
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].text, "status?");
    assert!(!lines[0].mine);
    assert_eq!(lines[1].text, "reply from bot");
    assert!(lines[1].mine);
}

#[tokio::test]
async fn matrix_upload_and_send_media_respects_allowlist_and_dry_run() {
    let (base, handle) = spawn_mock_matrix(|method, path| {
        if method == "POST" && path.starts_with("/_matrix/media/v3/upload") {
            (
                200,
                json!({ "content_uri": "mxc://example.org/abc123" }).to_string(),
            )
        } else if method == "PUT" && path.contains("/send/m.room.message/") {
            (200, json!({ "event_id": "$media_ev1" }).to_string())
        } else {
            (404, json!({}).to_string())
        }
    })
    .await;

    let tmp = std::env::temp_dir().join(format!("commscraft_test_{}.png", uuid::Uuid::new_v4()));
    let _ = std::fs::write(&tmp, b"\x89PNG\r\n\x1a\nfake");

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.matrix_homeserver = Some(base);
    cfg.matrix_access_token = Some("tok_test".to_string());
    let engine =
        CommsEngine::open_in_memory(cfg).unwrap_or_else(|e| unreachable!("engine failed: {e}"));

    // Allowlist gate blocks unlisted room
    let _ = engine
        .store
        .upsert_allowlist(AdapterKind::Matrix, "!allowed:example.org", "ok", true);
    let blocked = engine
        .dispatch_ops(
            "matrix_upload_send",
            &json!({
                "room_id": "!other:example.org",
                "file_path": tmp.display().to_string(),
            }),
        )
        .await;
    assert_eq!(blocked["success"], false);
    assert_eq!(blocked["code"], "not_allowed");

    // Dry run returns metadata without calling server
    let dry = engine
        .dispatch_ops(
            "matrix_upload_send",
            &json!({
                "room_id": "!allowed:example.org",
                "file_path": tmp.display().to_string(),
                "caption": "Build graph",
                "dry_run": true,
            }),
        )
        .await;
    assert_eq!(dry["success"], true);
    assert_eq!(dry["msgtype"], "m.image");
    assert_eq!(dry["content_type"], "image/png");

    // Live upload + send against mock Matrix server
    let live = engine
        .dispatch_ops(
            "matrix_upload_send",
            &json!({
                "room_id": "!allowed:example.org",
                "file_path": tmp.display().to_string(),
                "caption": "Build graph",
            }),
        )
        .await;
    handle.abort();
    let _ = std::fs::remove_file(&tmp);

    assert_eq!(live["success"], true);
    assert_eq!(live["content_uri"], "mxc://example.org/abc123");
    assert_eq!(live["response"]["event_id"], "$media_ev1");
}

#[tokio::test]
async fn matrix_listener_stores_messages_and_persists_sync_token() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls_c = Arc::clone(&calls);
    let (base, handle) = spawn_mock_matrix(move |_m, path| {
        if path == "/_matrix/client/v3/account/whoami" {
            (200, json!({ "user_id": "@bot:example.org" }).to_string())
        } else if path.starts_with("/_matrix/client/v3/sync") {
            let n = calls_c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if n == 0 {
                (
                    200,
                    json!({
                        "next_batch": "batch_tok_42",
                        "rooms": {
                            "join": {
                                "!room:example.org": {
                                    "state": { "events": [{ "type": "m.room.name", "content": { "name": "Dev Room" } }] },
                                    "timeline": {
                                        "events": [{
                                            "type": "m.room.message",
                                            "event_id": "$m1",
                                            "sender": "@sandra:example.org",
                                            "content": { "msgtype": "m.text", "body": "ping from matrix" }
                                        }]
                                    }
                                }
                            }
                        }
                    })
                    .to_string(),
                )
            } else {
                // Subsequent polls return empty batch until aborted
                std::thread::sleep(Duration::from_millis(80));
                (200, json!({ "next_batch": "batch_tok_42" }).to_string())
            }
        } else {
            (404, json!({}).to_string())
        }
    })
    .await;

    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.matrix_homeserver = Some(base);
    cfg.matrix_access_token = Some("tok_test".to_string());
    let engine = Arc::new(
        CommsEngine::open_in_memory(cfg).unwrap_or_else(|e| unreachable!("engine failed: {e}")),
    );
    let board = StatusBoard::default();
    let task = tokio::spawn(run_listener(
        Arc::clone(&engine),
        AdapterKind::Matrix,
        board.clone(),
        Arc::new(|| {}),
    ));

    for _ in 0..40 {
        if board.get(AdapterKind::Matrix).events >= 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    task.abort();
    handle.abort();

    let st = board.get(AdapterKind::Matrix);
    assert_eq!(st.state, ListenerState::Connected);
    assert!(st.events >= 1);
    let saved_tok = engine
        .store
        .get_setting("matrix_sync_next_batch")
        .unwrap_or_else(|e| unreachable!("setting failed: {e}"));
    assert_eq!(saved_tok.as_deref(), Some("batch_tok_42"));
    let inbound = engine
        .store
        .list_inbound(Some(AdapterKind::Matrix), None, 10)
        .unwrap_or_else(|e| unreachable!("inbound failed: {e}"));
    assert_eq!(inbound.len(), 1);
    assert_eq!(inbound[0].text, "ping from matrix");
}
