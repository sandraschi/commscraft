//! Drives the messenger through the real widgets, without a window.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use commscraft_core::{AdapterKind, CommsConfig, CommsEngine};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use serde_json::json;

use crate::pages;
use crate::skins::{palette_from_skin, SkinId};
use crate::state::{AppState, AsyncReply, Page};

pub type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Telegram mock on a plain thread; accepts every call.
fn telegram_mock(status: u16) -> std::io::Result<String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = [0u8; 8192];
            let _ = stream.read(&mut buf);
            let body = r#"{"ok":true,"result":{"message_id":1}}"#;
            let _ = stream.write_all(
                format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            );
        }
    });
    Ok(format!("http://{addr}"))
}

const MOCK_JOE: &str = "Joe Mocky";
const MOCK_HANNES: &str = "Hannes Mockinger";

pub fn state(status: u16) -> Result<AppState, Box<dyn std::error::Error>> {
    let mut cfg = CommsConfig::for_test(PathBuf::from(":memory:"));
    cfg.telegram_token = Some("1:tok".to_string());
    cfg.telegram_api_base = telegram_mock(status)?;
    let engine = CommsEngine::open_in_memory(cfg)?;
    let s = &engine.store;
    s.upsert_chat(AdapterKind::Telegram, "9", "Joe Mocky", "telegram", 0)?;
    s.store_inbound(AdapterKind::Telegram, "9", "42", "Joe", "are you there?", 7)?;
    s.upsert_chat(
        AdapterKind::Telegram,
        "8",
        "Hannes Mockinger",
        "telegram",
        0,
    )?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    Ok(AppState::new(Arc::new(engine), Arc::new(rt)))
}

pub fn harness(mut state: AppState, skin: SkinId) -> Harness<'static, AppState> {
    state.skin.select(skin);
    let mut fonts = false;
    Harness::builder()
        .with_size(egui::vec2(1100.0, 720.0))
        .build_ui_state(
            move |ui, s: &mut AppState| {
                // The window gets this from eframe; the harness has no system fonts of its own.
                if !std::mem::replace(&mut fonts, true) {
                    ui.ctx().add_font_provider(Arc::new(
                        egui_system_font_provider::SystemFontProvider::new(),
                    ));
                }
                s.skin.apply_to_ctx(ui.ctx());
                let pal = palette_from_skin(&s.skin.palette());
                s.poll_replies(true);
                pages::show(ui, s, pal);
                crate::welcome::show(ui.ctx(), s, pal);
            },
            state,
        )
}

fn settle(h: &mut Harness<'_, AppState>, done: impl Fn(&AppState) -> bool) -> bool {
    for _ in 0..200 {
        h.run_steps(2);
        if done(h.state()) {
            h.run_steps(2);
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn open_a_chat_read_it_and_reply_with_enter() -> TestResult {
    let mut h = harness(state(200)?, SkinId::BattleConsole);
    h.run_steps(3);
    assert_eq!(h.state().chats.unread(), 1);

    h.get_by_label(&row_of(MOCK_JOE)).click();
    assert!(settle(&mut h, |s| s.chats.lines.len() == 1));
    assert_eq!(h.state().chats.unread(), 0, "opening a chat marks it read");

    let input = h.get_by_role(egui::Role::MultilineTextInput);
    input.focus();
    h.run_steps(2);
    h.get_by_role(egui::Role::MultilineTextInput)
        .type_text("yes, right here");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    assert!(
        settle(&mut h, |s| s.chats.lines.len() == 2),
        "reply appears"
    );
    let line = &h.state().chats.lines[1];
    assert_eq!((line.text.as_str(), line.mine), ("yes, right here", true));
    Ok(())
}

#[test]
fn a_failed_send_keeps_the_text_and_explains() -> TestResult {
    let mut h = harness(state(500)?, SkinId::DaylightStudio);
    h.run_steps(3);
    h.get_by_label(&row_of(MOCK_HANNES)).click();
    h.run_steps(3);
    h.get_by_role(egui::Role::MultilineTextInput).focus();
    h.run_steps(2);
    h.get_by_role(egui::Role::MultilineTextInput)
        .type_text("important");
    h.run_steps(2);
    h.get_by_label("Send").click();
    assert!(settle(&mut h, |s| s
        .chats
        .problem_text()
        .contains("Not sent")));
    assert_eq!(h.state().chats.open_draft(), "important");
    Ok(())
}

#[test]
fn live_messages_append_once_and_stay_unread_while_unfocused() -> TestResult {
    let mut s = state(200)?;
    s.open_chat(AdapterKind::Telegram, "8");
    for _ in 0..2 {
        s.engine.store.store_inbound_message(
            AdapterKind::Telegram,
            "8",
            "77",
            "5",
            "Hannes",
            "new",
            7,
        )?;
        s.on_live_messages(false);
    }
    s.refresh_chats();
    assert_eq!(s.chats.lines.len(), 1);
    assert_eq!(s.chats.unread(), 2);
    s.on_live_messages(true);
    assert_eq!(s.chats.unread(), 1);

    let new = s.engine.store.inbound_since(0, 10)?;
    let (title, body) = crate::desktop::compose(&s.engine, &new).unwrap_or_default();
    assert_eq!(title, "Hannes in Hannes Mockinger");
    assert_eq!(body, "new\n+1 more");
    Ok(())
}

fn add_waiting_items(s: &AppState) -> TestResult {
    let store = &s.engine.store;
    store.create_approval(
        "Release commscraft 0.11",
        "just release",
        "All tests green on three systems.",
        AdapterKind::Discord,
        "",
        "",
    )?;
    let text = "Can you check the printer order before noon?";
    let m = store.store_inbound(AdapterKind::Telegram, "8", "8", "Hannes Mockinger", text, 7)?;
    store.mark_for_me(m.id)?;
    Ok(())
}

#[test]
fn needs_me_approves_and_opens_the_mentioned_chat() -> TestResult {
    let mut s = state(200)?;
    s.page = Page::Needs;
    add_waiting_items(&s)?;
    s.refresh_local();
    let mut h = harness(s, SkinId::BattleConsole);
    h.run_steps(3);
    assert_eq!(h.state().needs.count(), 2);

    h.get_by_label("Approve").click();
    assert!(settle(&mut h, |s| s.needs.count() == 1));
    let list = h.state().engine.store.list_approvals(None)?;
    assert_eq!(
        (list[0].status.as_str(), list[0].resolved_by.as_str()),
        ("approved", "desktop")
    );

    h.get_by_label("Open chat").click();
    assert!(settle(&mut h, |s| s.page == Page::Chats
        && s.chats.lines.len() == 1));
    assert_eq!(h.state().needs.count(), 0, "reading the chat settles it");
    Ok(())
}

/// Renders the README screenshots with mock data. Needs a GPU:
/// `cargo test -p commscraft-app screenshots -- --ignored`
#[test]
#[ignore = "needs a wgpu device; writes docs/screenshots"]
fn screenshots() -> TestResult {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/screenshots");
    std::fs::create_dir_all(&dir)?;
    for (skin, name) in [
        (SkinId::BattleConsole, "chats-dark.png"),
        (SkinId::DaylightStudio, "chats-light.png"),
    ] {
        let s = state(200)?;
        let store = &s.engine.store;
        let dev = "Mock Guild / Dev";
        for (i, (id, chan)) in [("11", "general"), ("12", "builds"), ("13", "releases")]
            .iter()
            .enumerate()
        {
            store.upsert_chat(AdapterKind::Discord, id, chan, dev, i as i64)?;
        }
        store.set_setting("self_id:discord", "900")?;
        for (chan, author, name, text) in [
            ("11", "7", "Joe Mocky", "Morning! Did the nightly build pass?"),
            ("11", "7", "Joe Mocky", "I still see a red macOS job from yesterday."),
            ("11", "900", "CommsCraft", "Windows and Linux passed. macOS was cancelled by the runner, not by a failure."),
            ("11", "8", "Hannes Mockinger", "Log is here: https://example.com/run/42 if you want the details."),
            ("11", "8", "Hannes Mockinger", "Drucker im B\u{fc}ro geht wieder.\n\u{304a}\u{306f}\u{3088}\u{3046}\u{3054}\u{3056}\u{3044}\u{307e}\u{3059}\u{ff01}"),
            ("12", "9", "GitHub", "CI failed: commscraft (main)"),
            ("12", "9", "GitHub", "CI passed: commscraft (main)"),
        ] {
            store.store_inbound(AdapterKind::Discord, chan, author, name, text, 7)?;
        }
        let mut h = harness(s, skin);
        h.run_steps(2);
        h.state_mut().open_chat(AdapterKind::Discord, "11");
        assert!(settle(&mut h, |s| s.chats.lines.len() == 5));
        for a in &mut h.state_mut().adapters {
            a.configured = true;
        }
        h.run_steps(3);
        h.render()?.save(dir.join(name))?;

        let s = h.state_mut();
        add_waiting_items(s)?;
        s.on_needs_reply(&AsyncReply {
            tag: "needs_me".to_string(),
            payload: json!({
                "success": true,
                "ci_note": "CI results are from 22 Dec 13:00 and may be fixed by now. Refresh the fleet in DevCraft for current ones.",
                "ci": [{
                    "kind": "ci", "key": "https://example.com/run/42", "title": "mock-repo",
                    "detail": "CI failed on main (3 runs)", "at": "2026-12-22T09:00:00Z",
                    "adapter": null, "channel_id": "",
                }],
            }),
        });
        s.on_needs_reply(&AsyncReply {
            tag: "needs_catch_up".to_string(),
            payload: json!({
                "success": true,
                "summary": "Hannes needs an answer about the printer order before noon.\nBuilds: the failed run on main was fixed.",
            }),
        });
        s.page = Page::Needs;
        h.run_steps(3);
        h.render()?
            .save(dir.join(name.replace("chats", "needs-me")))?;

        let s = h.state_mut();
        s.on_setup_reply(&AsyncReply {
            tag: "ai_models".to_string(),
            payload: json!({ "success": true, "models": ["mock-chat:12b"] }),
        });
        s.page = Page::Settings;
        h.run_steps(3);
        // Shows which tokens this machine has, so it is for looking at only.
        let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        h.render()?
            .save(target.join(name.replace("chats", "settings")))?;

        // Settings are left out: they show which tokens this machine has.
        for (page, file) in [(Page::Calls, "calls"), (Page::Today, "welcome")] {
            let s = h.state_mut();
            s.page = page;
            s.welcome.open = file == "welcome";
            h.run_steps(3);
            h.render()?.save(dir.join(name.replace("chats", file)))?;
        }
        for (code, _) in &crate::i18n::OFFERED[1..] {
            crate::i18n::set(code);
            h.state_mut().welcome.open = true;
            h.run_steps(3);
            let file = name.replace("chats", &format!("welcome-{code}"));
            h.render()?.save(target.join(file))?;
            h.state_mut().welcome.open = false;
            h.run_steps(3);
            let file = name.replace("chats", &format!("today-{code}"));
            h.render()?.save(target.join(file))?;
        }
        crate::i18n::set("en");
    }
    Ok(())
}

fn row_of(name: &str) -> String {
    format!("Open {name}")
}
