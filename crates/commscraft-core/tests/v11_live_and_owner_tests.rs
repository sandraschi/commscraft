#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use commscraft_core::adapters::discord_ws::close_error;
use commscraft_core::adapters::telegram::{parse_update, TelegramClient, TelegramUpdate};
use commscraft_core::config::{parse_owner_ids, CommsConfig};
use commscraft_core::incoming::{
    handle_message, handle_reaction, summarize, IncomingCtx, IncomingMessage, IncomingReaction,
};
use commscraft_core::listeners::{backoff_secs, run_listener, ListenerState, StatusBoard};
use commscraft_core::llm::is_read_only_call;
use commscraft_core::{AdapterKind, CommsEngine, CommsStore};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::protocol::{frame::coding::CloseCode, CloseFrame};
use tokio_tungstenite::tungstenite::Message as WsMessage;

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Log = Arc<Mutex<Vec<String>>>;

/// Mock HTTP server that records every raw request.
async fn spawn_http(
    handler: impl Fn(&str) -> (u16, Value) + Send + Sync + 'static,
) -> Result<(String, Log), std::io::Error> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let log: Log = Arc::default();
    let seen = Arc::clone(&log);
    let handler = Arc::new(handler);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let (seen, handler) = (Arc::clone(&seen), Arc::clone(&handler));
            tokio::spawn(async move {
                let mut raw = Vec::new();
                let mut buf = vec![0u8; 16_384];
                while let Ok(n) = stream.read(&mut buf).await {
                    raw.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&raw).to_string();
                    let done = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let want = head
                            .lines()
                            .filter_map(|l| l.split_once(':'))
                            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                            .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        body.len() >= want
                    });
                    if done || n == 0 {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&raw).to_string();
                let path = text.split_whitespace().nth(1).unwrap_or("/").to_string();
                seen.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(text);
                let (status, body) = handler(&path);
                let body = body.to_string();
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    Ok((format!("http://{addr}"), log))
}

fn requests(log: &Log) -> Vec<String> {
    log.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn cfg() -> CommsConfig {
    CommsConfig::for_test(PathBuf::from(":memory:"))
}

fn ctx(e: &CommsEngine) -> IncomingCtx<'_> {
    IncomingCtx {
        store: &e.store,
        cfg: &e.config,
        limiter: &e.limiter,
    }
}

fn message(id: &str, author: &str, text: &str) -> IncomingMessage {
    IncomingMessage {
        adapter: AdapterKind::Discord,
        channel_id: "100".to_string(),
        channel_name: String::new(),
        message_id: id.to_string(),
        author_id: author.to_string(),
        author_name: author.to_string(),
        text: text.to_string(),
        is_bot: false,
        age_secs: 0,
    }
}

fn reaction(message_id: &str, user: &str, emoji: &str) -> IncomingReaction {
    IncomingReaction {
        adapter: AdapterKind::Discord,
        channel_id: "100".to_string(),
        message_id: message_id.to_string(),
        user_id: user.to_string(),
        emoji: emoji.to_string(),
    }
}

/// Engine whose Discord REST calls hit a mock that accepts everything.
async fn discord_engine() -> Result<(CommsEngine, Log), Box<dyn std::error::Error>> {
    let (base, log) =
        spawn_http(|_| (200, json!({ "id": "900", "content": "from discord" }))).await?;
    let mut c = cfg();
    c.discord_token = Some("tok".to_string());
    c.discord_api_base = base;
    c.discord_notify_channel_id = Some("100".to_string());
    Ok((CommsEngine::open_in_memory(c)?, log))
}

#[tokio::test]
async fn strangers_cannot_run_commands_and_owners_get_an_answer() -> TestResult {
    let (e, log) = discord_engine().await?;

    // Nobody is an owner yet: refused, and the bot stays silent.
    let r = handle_message(ctx(&e), &message("1", "7", "!release commscraft"), false).await?;
    assert_eq!(r["command"]["code"], json!("not_owner"));
    e.store.upsert_owner(AdapterKind::Discord, "42", "me")?;
    let r = handle_message(ctx(&e), &message("2", "7", "!todo evil"), false).await?;
    assert_eq!(r["command"]["code"], json!("not_owner"));
    // The same id on another platform is a different person.
    let mut tg = message("3", "42", "!todo evil");
    tg.adapter = AdapterKind::Telegram;
    let r = handle_message(ctx(&e), &tg, false).await?;
    assert_eq!(r["command"]["code"], json!("not_owner"));
    assert!(requests(&log).is_empty());

    // The owner's command runs (DevCraft is absent here, so it reports that) and is answered.
    let r = handle_message(ctx(&e), &message("4", "42", "!status"), false).await?;
    assert_eq!(r["command"]["replied"], json!(true), "{r}");
    let sent = requests(&log);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].contains("[ERR] !status"), "{}", sent[0]);

    let mut old = message("5", "42", "!status");
    old.age_secs = 3600;
    let r = handle_message(ctx(&e), &old, false).await?;
    assert_eq!(r["command"]["code"], json!("stale"));
    Ok(())
}

#[tokio::test]
async fn only_owner_reactions_resolve_approvals() -> TestResult {
    let e = CommsEngine::open_in_memory(cfg())?;
    e.store.upsert_owner(AdapterKind::Discord, "42", "")?;
    e.store
        .create_approval("Release", "tag", "", AdapterKind::Discord, "100", "55")?;

    let r = handle_reaction(ctx(&e), &reaction("55", "7", "\u{2705}"), false).await?;
    assert_eq!(r["reaction"]["code"], json!("not_owner"));
    assert_eq!(e.store.list_approvals(Some("pending"))?.len(), 1);

    let r = handle_reaction(ctx(&e), &reaction("55", "42", "\u{2705}"), true).await?;
    assert_eq!(r["reaction"]["dry_run"], json!(true));
    assert_eq!(e.store.list_approvals(Some("pending"))?.len(), 1);

    let r = handle_reaction(ctx(&e), &reaction("55", "42", "\u{2705}"), false).await?;
    assert_eq!(r["reaction"]["approval"]["status"], json!("approved"));
    Ok(())
}

#[tokio::test]
async fn matched_rules_act_and_bots_or_repeats_do_not() -> TestResult {
    let (e, log) = discord_engine().await?;
    e.store.upsert_rule(
        None,
        "Outage",
        AdapterKind::Discord,
        "keyword",
        "outage",
        "notify_crit",
        true,
    )?;

    let r = handle_message(ctx(&e), &message("1", "7", "OUTAGE in prod"), false).await?;
    assert_eq!(
        r["rule_actions"][0]["outcome"]["success"],
        json!(true),
        "{r}"
    );
    assert_eq!(requests(&log).len(), 1);

    // Redelivery after a reconnect.
    let r = handle_message(ctx(&e), &message("1", "7", "OUTAGE in prod"), false).await?;
    assert_eq!(r["duplicate"], json!(true));
    // The bot's own notification contains the keyword; acting on it would loop forever.
    let mut own = message("2", "9", "Rule matched: Outage");
    own.is_bot = true;
    handle_message(ctx(&e), &own, false).await?;
    assert_eq!(requests(&log).len(), 1);
    assert_eq!(e.store.list_inbound(None, None, 10)?.len(), 2);

    let bad = e
        .dispatch_ops(
            "rules_upsert",
            &json!({ "name": "x", "trigger_kind": "keyword", "pattern": "y", "action": "launch" }),
        )
        .await;
    assert_eq!(bad["code"], json!("invalid_input"));
    Ok(())
}

#[tokio::test]
async fn reactions_use_the_text_of_the_message() -> TestResult {
    let (e, _log) = discord_engine().await?;
    e.store.upsert_owner(AdapterKind::Discord, "42", "")?;
    handle_message(ctx(&e), &message("10", "7", "remember the milk"), false).await?;
    handle_reaction(ctx(&e), &reaction("10", "42", "\u{1F516}"), false).await?;
    // Not stored locally: fetched from Discord.
    handle_reaction(ctx(&e), &reaction("11", "42", "\u{1F516}"), false).await?;
    let texts: Vec<String> = e
        .store
        .list_inbound(None, None, 10)?
        .into_iter()
        .map(|m| m.text)
        .collect();
    assert!(
        texts
            .iter()
            .any(|t| t.contains("[BOOKMARK:10] remember the milk")),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.contains("[BOOKMARK:11] from discord")),
        "{texts:?}"
    );
    Ok(())
}

#[tokio::test]
async fn schedule_respects_allowlist_records_outbox_and_claims_once() -> TestResult {
    let (e, log) = discord_engine().await?;
    let job = json!({ "name": "ping", "target_id": "100", "payload": "hi", "next_run_at": "2020-01-01T01:00:00+01:00" });
    let up = e.dispatch_ops("schedule_upsert", &job).await;
    assert_eq!(up["job"]["next_run_at"], json!("2020-01-01T00:00:00+00:00"));

    let due = e.store.due_scheduled_jobs()?;
    assert!(e.store.claim_scheduled_job(&due[0])?);
    assert!(
        !e.store.claim_scheduled_job(&due[0])?,
        "second process must lose"
    );

    e.dispatch_ops("schedule_upsert", &job).await;
    e.store
        .upsert_allowlist(AdapterKind::Discord, "999", "", true)?;
    let r = e.dispatch_ops("schedule_run_due", &json!({})).await;
    assert_eq!(r["results"][0]["outcome"]["success"], json!(false));
    assert!(requests(&log).is_empty());

    e.store
        .upsert_allowlist(AdapterKind::Discord, "100", "", true)?;
    e.dispatch_ops("schedule_upsert", &job).await;
    e.dispatch_ops("schedule_run_due", &json!({})).await;
    assert_eq!(e.store.list_outbox(Some("sent"), 10)?.len(), 1);

    let bad = e
        .dispatch_ops(
            "schedule_upsert",
            &json!({ "name": "x", "next_run_at": "tomorrow" }),
        )
        .await;
    assert_eq!(bad["code"], json!("invalid_input"));
    Ok(())
}

#[test]
fn dry_run_does_not_skip_the_confirm_card_for_ops_that_ignore_it() {
    for op in [
        "approval_resolve",
        "allowlist_set",
        "devcraft_command",
        "owner_set",
        "rules_upsert",
    ] {
        let args = json!({ "operation": op, "dry_run": true });
        assert!(!is_read_only_call("commscraft_ops", &args), "{op}");
    }
    assert!(is_read_only_call(
        "commscraft_ops",
        &json!({ "operation": "broadcast", "dry_run": true })
    ));
    assert!(!is_read_only_call(
        "commscraft_ops",
        &json!({ "operation": "export_snapshot", "out_path": "x.json" })
    ));
}

#[tokio::test]
async fn telegram_errors_never_contain_the_token() -> TestResult {
    let client = TelegramClient::new("123:SECRET", "http://127.0.0.1:1")?;
    let err = client.get_me().await.err().map(|e| e.to_string());
    assert!(
        err.as_deref().is_some_and(|e| !e.contains("SECRET")),
        "{err:?}"
    );
    Ok(())
}

#[test]
fn telegram_updates_parse_numeric_ids_and_new_reactions() {
    let up = parse_update(
        &json!({ "message": { "message_id": 5, "date": 1000, "text": "hi",
            "chat": { "id": -77 }, "from": { "id": 42, "username": "joe" } } }),
        1090,
    );
    let TelegramUpdate::Message(m) = up else {
        assert_eq!(up, TelegramUpdate::Other, "expected a message");
        return;
    };
    assert_eq!((m.channel_id.as_str(), m.author_id.as_str()), ("-77", "42"));
    assert_eq!(m.age_secs, 90);

    let up = parse_update(
        &json!({ "message_reaction": { "message_id": 5, "chat": { "id": 1 }, "user": { "id": 42 },
            "old_reaction": [{ "type": "emoji", "emoji": "a" }],
            "new_reaction": [{ "type": "emoji", "emoji": "a" }, { "type": "emoji", "emoji": "b" }] } }),
        0,
    );
    assert!(matches!(up, TelegramUpdate::Reactions(v) if v.len() == 1 && v[0].emoji == "b"));
}

#[test]
fn old_databases_gain_message_ids_without_losing_rows() -> TestResult {
    let path =
        std::env::temp_dir().join(format!("commscraft-old-{}.sqlite3", uuid::Uuid::new_v4()));
    {
        let conn = rusqlite::Connection::open(&path)?;
        conn.execute_batch(
            "CREATE TABLE inbound (id INTEGER PRIMARY KEY AUTOINCREMENT, adapter TEXT NOT NULL,
               channel_id TEXT NOT NULL, author_id TEXT NOT NULL, author_name TEXT NOT NULL DEFAULT '',
               text TEXT NOT NULL, received_at TEXT NOT NULL, expires_at TEXT NOT NULL);
             INSERT INTO inbound(adapter, channel_id, author_id, text, received_at, expires_at)
               VALUES ('discord','1','2','a','t','t'), ('discord','1','2','b','t','t');",
        )?;
    }
    for _ in 0..2 {
        let store = CommsStore::open(&path)?;
        assert_eq!(store.list_inbound(None, None, 10)?.len(), 2);
    }
    let _ = std::fs::remove_file(&path);
    Ok(())
}

#[test]
fn helpers_behave() {
    assert_eq!(
        parse_owner_ids("discord:1, telegram:2,bogus:3,slack:"),
        vec![
            (AdapterKind::Discord, "1".to_string()),
            (AdapterKind::Telegram, "2".to_string())
        ]
    );
    assert_eq!(
        (backoff_secs(0), backoff_secs(3), backoff_secs(50)),
        (1, 8, 300)
    );
    assert_eq!(close_error(Some(4004)).code(), "not_configured");
    assert_eq!(close_error(Some(1006)).code(), "ws_error");
    let s =
        summarize(&json!({ "success": true, "open": 3, "items": [{ "repo": "x", "ok": false }] }));
    assert!(s.contains("open: 3") && s.contains("- no | x"), "{s}");
}

async fn wait_for(
    board: &StatusBoard,
    kind: AdapterKind,
    want: impl Fn(&ListenerState) -> bool,
) -> bool {
    for _ in 0..200 {
        if want(&board.get(kind).state) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    false
}

/// A local Gateway: first connection drops after one message, the second delivers the same
/// message again plus a new one, the third rejects the token.
#[tokio::test]
async fn discord_listener_reconnects_deduplicates_and_reports_a_bad_token() -> TestResult {
    let server = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("ws://{}", server.local_addr()?);
    tokio::spawn(async move {
        for round in 0..3 {
            let Ok((stream, _)) = server.accept().await else {
                return;
            };
            let Ok(mut ws) = tokio_tungstenite::accept_async(stream).await else {
                return;
            };
            let hello = json!({ "op": 10, "d": { "heartbeat_interval": 41250 } });
            let _ = ws.send(WsMessage::Text(hello.to_string().into())).await;
            // Wait for IDENTIFY.
            while let Some(Ok(m)) = ws.next().await {
                if m.to_text().is_ok_and(|t| t.contains("\"op\":2")) {
                    break;
                }
            }
            if round == 2 {
                let _ = ws
                    .close(Some(CloseFrame {
                        code: CloseCode::from(4004),
                        reason: "Authentication failed".into(),
                    }))
                    .await;
                while let Some(Ok(_)) = ws.next().await {}
                return;
            }
            let mut frames = vec![
                json!({ "op": 0, "s": 1, "t": "READY", "d": { "session_id": "s", "user": { "username": "bot" } } }),
            ];
            for id in 1..=(round + 1) {
                frames.push(json!({ "op": 0, "s": 2, "t": "MESSAGE_CREATE", "d": {
                    "id": id.to_string(), "channel_id": "100", "content": format!("msg {id}"),
                    "author": { "id": "7", "username": "joe" } } }));
            }
            for f in frames {
                let _ = ws.send(WsMessage::Text(f.to_string().into())).await;
            }
            let _ = ws.close(None).await;
            // Drain until the client hangs up, as a real server does.
            while let Some(Ok(_)) = ws.next().await {}
        }
    });

    let mut c = cfg();
    c.discord_token = Some("tok".to_string());
    c.discord_gateway_url = url;
    let engine = Arc::new(CommsEngine::open_in_memory(c)?);
    let board = StatusBoard::default();
    let task = tokio::spawn(run_listener(
        Arc::clone(&engine),
        AdapterKind::Discord,
        board.clone(),
        Arc::new(|| {}),
    ));
    let failed = wait_for(
        &board,
        AdapterKind::Discord,
        |s| matches!(s, ListenerState::Failed { error } if error.contains("token")),
    )
    .await;
    assert!(failed, "{:?}", board.get(AdapterKind::Discord));
    task.await?;
    let status = board.get(AdapterKind::Discord);
    assert_eq!((status.reconnects, status.events), (2, 3));
    assert_eq!(engine.store.list_inbound(None, None, 10)?.len(), 2);
    Ok(())
}

#[tokio::test]
async fn telegram_listener_stores_messages_and_resumes_from_its_offset() -> TestResult {
    let (base, log) = spawn_http(|path| {
        if path.ends_with("/getMe") {
            return (200, json!({ "ok": true, "result": { "id": 1 } }));
        }
        (
            200,
            json!({ "ok": true, "result": [{ "update_id": 70, "message": {
            "message_id": 5, "date": 0, "text": "hello", "chat": { "id": 9 },
            "from": { "id": 42, "first_name": "Joe" } } }] }),
        )
    })
    .await?;
    let mut c = cfg();
    c.telegram_token = Some("1:tok".to_string());
    c.telegram_api_base = base;
    let engine = Arc::new(CommsEngine::open_in_memory(c)?);
    let board = StatusBoard::default();
    let task = tokio::spawn(run_listener(
        Arc::clone(&engine),
        AdapterKind::Telegram,
        board.clone(),
        Arc::new(|| {}),
    ));
    assert!(
        wait_for(&board, AdapterKind::Telegram, |s| *s
            == ListenerState::Connected)
        .await
    );
    for _ in 0..200 {
        if requests(&log).len() >= 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    task.abort();
    assert_eq!(engine.store.list_inbound(None, None, 10)?.len(), 1);
    assert_eq!(
        engine
            .store
            .get_setting("telegram_update_offset")?
            .as_deref(),
        Some("71")
    );
    assert!(requests(&log)[2].contains("\"offset\":71"));
    Ok(())
}
