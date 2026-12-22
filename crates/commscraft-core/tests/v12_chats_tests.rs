#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

use std::path::PathBuf;

use commscraft_core::adapters::discord::message_text;
use commscraft_core::chats::slack_time;
use commscraft_core::config::CommsConfig;
use commscraft_core::sanitize::normalize_ascii_prose;
use commscraft_core::store::chats::self_id_key;
use commscraft_core::{AdapterKind, CommsEngine, CommsStore};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type TestResult = Result<(), Box<dyn std::error::Error>>;

async fn spawn_http(handler: fn(&str) -> (u16, Value)) -> Result<String, std::io::Error> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = vec![0u8; 16_384];
            let n = stream.read(&mut buf).await.unwrap_or(0);
            let raw = String::from_utf8_lossy(&buf[..n]).to_string();
            let (status, body) = handler(raw.split_whitespace().nth(1).unwrap_or("/"));
            let body = body.to_string();
            let resp = format!(
                "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
        }
    });
    Ok(format!("http://{addr}"))
}

fn discord(path: &str) -> (u16, Value) {
    match path.split('?').next().unwrap_or(path) {
        "/users/@me" => (200, json!({ "id": "900" })),
        "/users/@me/guilds" => (200, json!([{ "id": "1", "name": "Mock Guild" }])),
        "/guilds/1/channels" => (
            200,
            json!([
                { "id": "10", "name": "Dev", "type": 4, "position": 0 },
                { "id": "12", "name": "builds", "type": 0, "position": 2, "parent_id": "10" },
                { "id": "11", "name": "general", "type": 0, "position": 1, "parent_id": "10" },
                { "id": "13", "name": "Lounge", "type": 2, "position": 3 }
            ]),
        ),
        "/channels/11/messages" => (
            200,
            json!([
                { "id": "502", "content": "on it", "timestamp": "2026-12-22T10:01:00+00:00",
                  "author": { "id": "900", "username": "bot" } },
                { "id": "501", "content": "hi <@900>", "timestamp": "2026-12-22T10:00:00+00:00",
                  "author": { "id": "7", "username": "joe" },
                  "mentions": [{ "id": "900", "username": "bot" }] }
            ]),
        ),
        _ => (403, json!({ "message": "Missing Access" })),
    }
}

async fn engine() -> Result<CommsEngine, Box<dyn std::error::Error>> {
    let mut c = CommsConfig::for_test(PathBuf::from(":memory:"));
    c.discord_token = Some("tok".to_string());
    c.discord_api_base = spawn_http(discord).await?;
    Ok(CommsEngine::open_in_memory(c)?)
}

#[tokio::test]
async fn sync_names_channels_and_history_marks_own_messages() -> TestResult {
    let e = engine().await?;
    let r = e.dispatch_ops("chat_sync", &json!({})).await;
    assert_eq!(r["success"], json!(true), "{r}");

    // Text channels only, in the server's own order, under "guild / category".
    let list = e.dispatch_ops("chat_list", &json!({})).await;
    let names: Vec<_> = list["chats"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| (c["name"].clone(), c["group"].clone()))
        .collect();
    let group = json!("Mock Guild / Dev");
    assert_eq!(
        names,
        vec![(json!("general"), group.clone()), (json!("builds"), group)]
    );

    let h = e
        .dispatch_ops(
            "chat_history",
            &json!({ "adapter": "discord", "channel_id": "11" }),
        )
        .await;
    assert_eq!(h["lines"][0]["text"], json!("hi @bot"));
    assert_eq!(h["lines"][0]["mine"], json!(false));
    assert_eq!(h["lines"][1]["mine"], json!(true));
    assert_eq!(h["offline"], Value::Null);
    Ok(())
}

#[tokio::test]
async fn history_falls_back_to_the_local_copy_and_says_why() -> TestResult {
    let e = engine().await?;
    e.store
        .store_inbound(AdapterKind::Discord, "12", "7", "joe", "saved earlier", 7)?;
    let h = e
        .dispatch_ops(
            "chat_history",
            &json!({ "adapter": "discord", "channel_id": "12" }),
        )
        .await;
    assert_eq!(h["lines"][0]["text"], json!("saved earlier"));
    assert!(h["offline"]
        .as_str()
        .is_some_and(|s| s.contains("Missing Access")));
    Ok(())
}

#[test]
fn unread_counts_skip_own_messages_and_reset_on_read() -> TestResult {
    let s = CommsStore::open_in_memory()?;
    s.set_setting(&self_id_key(AdapterKind::Discord), "900")?;
    for (author, text) in [("7", "one"), ("900", "mine"), ("7", "two")] {
        s.store_inbound(AdapterKind::Discord, "1", author, "x", text, 7)?;
    }
    // Same channel id on another platform is another conversation.
    s.store_inbound(AdapterKind::Telegram, "1", "8", "ann", "hello", 7)?;
    // Bookmarks live in the same table but are not messages.
    s.store_inbound(
        AdapterKind::Discord,
        "1",
        "7",
        "bookmark",
        "[BOOKMARK:1] one",
        7,
    )?;

    let unread = |s: &CommsStore| -> Result<Vec<i64>, commscraft_core::CommsError> {
        Ok(s.list_chats()?.iter().map(|c| c.unread).collect())
    };
    assert_eq!(unread(&s)?, vec![2, 1]);
    assert_eq!(s.list_chats()?[0].last_text, "two");
    // No channel name known: the person is the name.
    assert_eq!(s.list_chats()?[1].name, "ann");

    s.mark_chat_read(AdapterKind::Discord, "1")?;
    assert_eq!(unread(&s)?, vec![0, 1]);
    s.store_inbound(AdapterKind::Discord, "1", "7", "x", "three", 7)?;
    assert_eq!(unread(&s)?, vec![1, 1]);
    assert_eq!(s.local_timeline(AdapterKind::Discord, "1", 2)?.len(), 2);
    Ok(())
}

#[test]
fn local_timeline_includes_what_was_sent_where_the_platform_does_not_echo() -> TestResult {
    let s = CommsStore::open_in_memory()?;
    s.store_inbound(AdapterKind::Telegram, "9", "42", "joe", "ping", 7)?;
    let ok = s.enqueue_outbox(AdapterKind::Telegram, "9", "pong", None, None)?;
    s.mark_outbox_sent(ok.id)?;
    let bad = s.enqueue_outbox(AdapterKind::Telegram, "9", "lost", None, None)?;
    s.mark_outbox_failed(bad.id, "blocked")?;
    let lines = s.local_timeline(AdapterKind::Telegram, "9", 50)?;
    let got: Vec<_> = lines
        .iter()
        .map(|l| (l.text.as_str(), l.mine, l.error.as_deref()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("ping", false, None),
            ("pong", true, None),
            ("lost", true, Some("blocked"))
        ]
    );
    Ok(())
}

#[test]
fn discord_text_covers_embeds_and_files_but_not_link_previews() {
    let m = json!({
        "content": "",
        "embeds": [
            { "type": "rich", "title": "CI failed", "description": "main",
              "fields": [{ "name": "Repo", "value": "commscraft" }] },
            { "type": "article", "title": "preview" }
        ],
        "attachments": [{ "filename": "log.txt" }]
    });
    assert_eq!(
        message_text(&m),
        "CI failed\nmain\nRepo: commscraft\n[file] log.txt"
    );
}

#[test]
fn notes_keep_umlauts_and_japanese() {
    assert_eq!(
        normalize_ascii_prose("B\u{fc}ro \u{2014} \u{65e5}\u{672c}\u{2026}"),
        "B\u{fc}ro - \u{65e5}\u{672c}..."
    );
    assert_eq!(slack_time("1700000000.000100"), "2023-11-14T22:13:20+00:00");
    assert_eq!(slack_time("junk"), "");
}
