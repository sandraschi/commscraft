#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use common::{requests, spawn_http, Log};
use commscraft_core::adapters::discord_ws::parse_gateway_frame;
use commscraft_core::adapters::telegram::{parse_update, ButtonPress, TelegramUpdate};
use commscraft_core::approvals::{handle_button, short_code};
use commscraft_core::incoming::{handle_message, IncomingCtx, IncomingMessage};
use commscraft_core::needs_me::{ci_items, local_items, NeedsKind};
use commscraft_core::watcher::process_gateway_event;
use commscraft_core::{AdapterKind, CommsConfig, CommsEngine};
use serde_json::{json, Value};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const OWNER: &str = "4242";

fn ctx(e: &CommsEngine) -> IncomingCtx<'_> {
    IncomingCtx {
        store: &e.store,
        cfg: &e.config,
        limiter: &e.limiter,
    }
}

/// Telegram owner 4242 and Discord owner 77, both services mocked.
async fn engine() -> Result<(CommsEngine, Log), Box<dyn std::error::Error>> {
    let (base, log) = spawn_http(|path| {
        if path.contains("/bot") {
            (200, json!({ "ok": true, "result": { "message_id": 501 } }))
        } else {
            (200, json!({ "id": "900" }))
        }
    })
    .await?;
    let mut c = CommsConfig::for_test(PathBuf::from(":memory:"));
    c.telegram_token = Some("1:tok".to_string());
    c.telegram_api_base = base.clone();
    c.discord_token = Some("tok".to_string());
    c.discord_api_base = base;
    c.discord_notify_channel_id = Some("100".to_string());
    let e = CommsEngine::open_in_memory(c)?;
    e.store.upsert_owner(AdapterKind::Telegram, OWNER, "Joe")?;
    e.store.upsert_owner(AdapterKind::Discord, "77", "")?;
    Ok((e, log))
}

async fn ask(e: &CommsEngine) -> Value {
    e.dispatch_ops(
        "approval_create",
        &json!({ "title": "Release v1", "action": "git tag", "details": "all green" }),
    )
    .await
}

fn press(user: &str, data: String) -> ButtonPress {
    ButtonPress {
        id: "cb1".to_string(),
        user_id: user.to_string(),
        data,
    }
}

fn telegram(id: &str, author: &str, text: &str) -> IncomingMessage {
    IncomingMessage {
        adapter: AdapterKind::Telegram,
        channel_id: author.to_string(),
        channel_name: String::new(),
        message_id: id.to_string(),
        author_id: author.to_string(),
        author_name: author.to_string(),
        text: text.to_string(),
        is_bot: false,
        age_secs: 0,
        direct: true,
        mentions: vec![],
    }
}

#[tokio::test]
async fn telegram_buttons_decide_once_and_only_for_the_owner() -> TestResult {
    let (e, log) = engine().await?;
    let made = ask(&e).await;
    let id = made["approval"]["id"].as_str().unwrap_or_default();
    assert_eq!(made["posts"].as_array().map(Vec::len), Some(2), "{made}");
    assert_eq!(made["posts"][0]["success"], json!(true), "{made}");
    assert_eq!(made["posts"][1]["message_id"], json!("501"), "{made}");
    let sent = requests(&log);
    let card = sent.iter().find(|r| r.contains("inline_keyboard"));
    assert!(card.is_some_and(|c| c.contains(&format!("appr:y:{id}"))));
    let reactions = sent.iter().filter(|r| r.contains("/reactions/")).count();
    assert_eq!(reactions, 2, "check and cross are ready to tap on Discord");

    let r = handle_button(ctx(&e), &press("666", format!("appr:y:{id}"))).await?;
    assert_eq!(r["success"], json!(false));
    assert_eq!(e.store.list_approvals(Some("pending"))?.len(), 1);

    let r = handle_button(ctx(&e), &press(OWNER, format!("appr:n:{id}"))).await?;
    assert_eq!(r["approval"]["status"], json!("rejected"));
    assert_eq!(r["approval"]["resolved_by"], json!("Joe"));
    let sent = requests(&log);
    let edits = |m: &str| sent.iter().filter(|r| r.contains(m)).count();
    assert_eq!(edits("/editMessageText"), 1);
    assert_eq!(edits("PATCH /channels/100/messages/900"), 1);

    // A late tap on the other button cannot turn the rejection into an approval.
    let r = handle_button(ctx(&e), &press(OWNER, format!("appr:y:{id}"))).await?;
    let error = r["error"].as_str().unwrap_or_default();
    assert!(error.contains("already rejected by Joe"), "{r}");
    let r = e
        .dispatch_ops("approval_resolve", &json!({ "id": id, "approved": true }))
        .await;
    assert_eq!(r["success"], json!(false));
    let r = e.dispatch_ops("approval_get", &json!({ "id": id })).await;
    assert_eq!(r["approval"]["status"], json!("rejected"));
    Ok(())
}

#[tokio::test]
async fn a_dry_run_creates_and_posts_nothing() -> TestResult {
    let (e, log) = engine().await?;
    let r = e
        .dispatch_ops(
            "approval_create",
            &json!({ "title": "x", "action": "y", "dry_run": true }),
        )
        .await;
    assert_eq!(
        r["would_post_to"],
        json!([format!("telegram:{OWNER}"), "discord:100"])
    );
    assert!(e.store.list_approvals(None)?.is_empty());
    assert!(requests(&log).is_empty());
    Ok(())
}

#[tokio::test]
async fn approve_by_code_from_a_phone() -> TestResult {
    let (e, log) = engine().await?;
    let made = ask(&e).await;
    let code = short_code(made["approval"]["id"].as_str().unwrap_or_default());

    let text = format!("!approve {code}");
    let r = handle_message(ctx(&e), &telegram("1", "666", &text), false).await?;
    assert_eq!(r["command"]["code"], json!("not_owner"));
    for bad in ["!approve", "!approve 1", "!approve zzzzzz"] {
        let r = handle_message(ctx(&e), &telegram(bad, OWNER, bad), false).await?;
        assert_eq!(r["command"]["success"], json!(false), "{bad}");
    }
    let r = handle_message(ctx(&e), &telegram("5", OWNER, "!pending"), false).await?;
    let line = r["command"]["result"]["pending"][0].as_str();
    assert!(line.is_some_and(|l| l.starts_with(&code) && l.contains("Release v1")));

    let r = handle_message(ctx(&e), &telegram("6", OWNER, &text), false).await?;
    assert_eq!(r["command"]["result"]["status"], json!("approved"), "{r}");
    assert_eq!(r["command"]["replied"], json!(true));
    assert!(requests(&log).iter().any(|r| r.contains("[OK] !approve")));
    Ok(())
}

#[tokio::test]
async fn an_agent_can_wait_for_the_decision() -> TestResult {
    let e = Arc::new(engine().await?.0);
    let made = ask(&e).await;
    let id = made["approval"]["id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let r = e.dispatch_ops("approval_get", &json!({ "id": id })).await;
    assert_eq!(r["decided"], json!(false));

    let (other, key) = (Arc::clone(&e), id.clone());
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let _ = other.store.resolve_approval(&key, true, "Joe");
    });
    let start = Instant::now();
    let r = e
        .dispatch_ops("approval_get", &json!({ "id": id, "wait_secs": 20 }))
        .await;
    assert_eq!(r["approval"]["status"], json!("approved"));
    assert!(start.elapsed() < Duration::from_secs(5));
    Ok(())
}

fn gateway_message(id: &str, author: &str, extra: Value) -> String {
    let mut d = json!({
        "id": id, "channel_id": "100", "content": "can you look?",
        "author": { "id": author, "username": "Hannes Mockinger" }, "guild_id": "1",
    });
    if let (Some(d), Value::Object(extra)) = (d.as_object_mut(), extra) {
        d.extend(extra);
    }
    json!({ "op": 0, "s": 1, "t": "MESSAGE_CREATE", "d": d }).to_string()
}

#[tokio::test]
async fn mentions_and_direct_messages_wait_until_read() -> TestResult {
    let (e, _log) = engine().await?;
    let mention = |id: &str| json!({ "mentions": [{ "id": id, "username": "x" }] });
    let frames = [
        gateway_message("1", "8", json!({})),
        gateway_message("2", "8", mention("55")),
        gateway_message("3", "8", mention("77")),
        gateway_message("4", "8", json!({ "guild_id": null, "channel_id": "200" })),
        // The owner's own private message to the bot needs nobody.
        gateway_message("5", "77", json!({ "guild_id": null, "channel_id": "201" })),
    ];
    for f in &frames {
        let (_, ev) = parse_gateway_frame(f)?;
        process_gateway_event(ctx(&e), &ev, false).await?;
    }
    let items = local_items(&e.store)?;
    let channels: Vec<&str> = items.iter().map(|i| i.channel_id.as_str()).collect();
    assert_eq!(channels, ["200", "100"]);
    assert!(items.iter().all(|i| i.kind == NeedsKind::Mention));

    e.store.mark_chat_read(AdapterKind::Discord, "200")?;
    assert_eq!(local_items(&e.store)?.len(), 1);
    Ok(())
}

#[test]
fn telegram_updates_carry_buttons_replies_and_private_chats() {
    let update =
        json!({ "callback_query": { "id": "9", "from": { "id": 4242 }, "data": "appr:y:1" } });
    let TelegramUpdate::Button(b) = parse_update(&update, 0) else {
        assert_eq!(update, json!("a button press"));
        return;
    };
    assert_eq!((b.user_id.as_str(), b.data.as_str()), (OWNER, "appr:y:1"));

    let update = json!({ "message": {
        "message_id": 1, "text": "hi", "chat": { "id": 5, "type": "private" },
        "from": { "id": 5, "first_name": "Joe" },
        "reply_to_message": { "from": { "id": 99 } },
        "entities": [{ "type": "text_mention", "user": { "id": 7 } }],
    } });
    let TelegramUpdate::Message(m) = parse_update(&update, 0) else {
        assert_eq!(update, json!("a message"));
        return;
    };
    assert!(m.direct);
    assert_eq!(m.mentions, ["7", "99"]);
}

#[test]
fn ci_failures_collapse_and_old_data_is_flagged() -> TestResult {
    let run = |n: u32, repo: &str| {
        json!({
            "repo": format!("mock/{repo}"), "name": "CI", "head_branch": "main",
            "created_at": format!("2026-12-1{n}T10:00:00Z"), "url": format!("https://example.com/{repo}/{n}"),
        })
    };
    let now: DateTime<Utc> = "2026-12-14T12:00:00Z".parse()?;
    let mut payload = json!({
        "fetched_at": "2026-12-14T10:00:00+00:00",
        "runs": [run(1, "alpha"), run(3, "alpha"), run(2, "alpha"), run(4, "beta")],
    });
    let (items, note) = ci_items(&payload, now);
    assert_eq!(note, None);
    let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(titles, ["beta", "alpha"]);
    assert_eq!(items[1].key, "https://example.com/alpha/3");
    assert!(items[1].detail.contains("3 runs"));

    payload["fetched_at"] = json!("2026-12-10T10:00:00+00:00");
    let (_, note) = ci_items(&payload, now);
    assert!(note.is_some_and(|n| n.contains("may be fixed by now")));
    assert!(ci_items(&json!({}), now).1.is_some());
    Ok(())
}

#[tokio::test]
async fn catch_up_reads_unread_chats_and_leaves_them_unread() -> TestResult {
    let (base, log) = spawn_http(|_| {
        let answer = "Hannes needs the printer fixed.";
        (
            200,
            json!({ "model": "mock", "choices": [{ "message": { "content": answer } }] }),
        )
    })
    .await?;
    let mut c = CommsConfig::for_test(PathBuf::from(":memory:"));
    c.ollama_base_url = base;
    let e = CommsEngine::open_in_memory(c)?;

    let r = e.dispatch_ops("ai_catch_up", &json!({})).await;
    assert_eq!(r["summary"], json!("Nothing unread."));
    assert!(requests(&log).is_empty(), "no model call without messages");

    let s = &e.store;
    s.upsert_chat(AdapterKind::Discord, "100", "general", "Mock Guild", 0)?;
    s.store_inbound(
        AdapterKind::Discord,
        "100",
        "8",
        "Hannes",
        "Drucker kaputt",
        7,
    )?;
    let r = e.dispatch_ops("ai_catch_up", &json!({})).await;
    assert_eq!(
        r["summary"],
        json!("Hannes needs the printer fixed."),
        "{r}"
    );
    assert_eq!((&r["chats"], &r["messages"]), (&json!(1), &json!(1)));
    let sent = requests(&log);
    assert!(sent[0].contains("### general (Discord)") && sent[0].contains("Drucker kaputt"));
    assert_eq!(s.list_chats()?[0].unread, 1);
    Ok(())
}
