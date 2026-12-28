//! The welcome screen, the languages and the skins through real widgets.

use egui_kittest::kittest::{NodeT as _, Queryable as _};

use crate::chats_tests::{harness, state, TestResult};
use crate::i18n;
use crate::skins::SkinId;
use crate::state::Page;

#[test]
fn a_card_closes_the_welcome_screen_and_opens_its_page() -> TestResult {
    for (button, page) in [
        ("Connect an account", Page::Settings),
        ("Open chats", Page::Chats),
        ("Open calls", Page::Calls),
        ("Enter CommsCraft", Page::Today),
    ] {
        let mut s = state(50)?;
        s.page = Page::Today;
        s.welcome.open = true;
        let mut h = harness(s, SkinId::BattleConsole);
        h.run_steps(3);
        h.get_by_label(button).click();
        h.run_steps(3);
        assert!(!h.state().welcome.open, "{button}");
        assert_eq!(h.state().page, page, "{button}");
    }
    Ok(())
}

#[test]
fn escape_closes_the_welcome_screen() -> TestResult {
    let mut s = state(50)?;
    s.welcome.open = true;
    let mut h = harness(s, SkinId::DaylightStudio);
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().welcome.open);
    Ok(())
}

#[test]
fn every_page_draws_in_every_language() -> TestResult {
    for (code, _) in i18n::OFFERED {
        i18n::set(code);
        let mut s = state(50)?;
        s.welcome.open = true;
        let mut h = harness(s, SkinId::DaylightStudio);
        h.run_steps(2);
        h.get_by_label(&i18n::text("Enter CommsCraft")).click();
        for page in Page::ALL {
            h.state_mut().page = page;
            h.run_steps(2);
        }
    }
    Ok(())
}

#[test]
fn no_text_is_left_in_english() -> TestResult {
    i18n::set(i18n::PSEUDO);
    let mut h = harness(state(50)?, SkinId::BattleConsole);
    let mut plain = std::collections::BTreeSet::new();
    // The Calls page is MeetCraft's own and has its own texts.
    for page in Page::ALL.into_iter().filter(|p| *p != Page::Calls) {
        h.state_mut().page = page;
        h.run_steps(3);
        for node in h.root().children_recursive() {
            let data = node.accesskit_node();
            for text in [
                data.label(),
                data.value(),
                data.placeholder().map(Into::into),
            ]
            .into_iter()
            .flatten()
            {
                if text.chars().any(|c| c.is_ascii_alphabetic())
                    && !text.contains(['~', '['])
                    && !is_name_or_sample(&text)
                {
                    plain.insert(text);
                }
            }
        }
    }
    assert!(plain.is_empty(), "{plain:#?}");
    Ok(())
}

/// Names, ids, sample values and texts that come from the core stay as they are.
fn is_name_or_sample(text: &str) -> bool {
    let names = [
        "Ollama (Local)",
        "LM Studio (Local)",
        "OpenAI-Compatible",
        "Joe Mocky",
        "Hannes Mockinger",
        "Client Acme GmbH, EUR 1200",
        "Discord channel snowflake",
        "Discord guild snowflake",
        "User snowflake",
        "are you there?",
        "Joe: are you there?",
        "Resize panel",
        "channel_id or chat_id",
        "channel_id, chat_id, or *",
    ];
    let one_word = !text.contains(' ');
    // "http error": what the core says when no local model server is running.
    let from_core = text.starts_with("http error: ")
        || text.starts_with("Set ") && text.ends_with(".env")
        || text.starts_with("No token yet")
        || text.starts_with("DevCraft was not found")
        || text.starts_with("Bot API (");
    let sample = text.starts_with("e.g. ") || text.contains("T") && text.ends_with("+00:00");
    let skin = SkinId::ALL.iter().any(|s| s.label() == text);
    let decor = craft_biz_ui::skins::CardDecorStyle::ALL
        .iter()
        .any(|d| d.label() == text);
    let backdrop = craft_biz_ui::skins::BackdropStyle::ALL
        .iter()
        .any(|b| b.label() == text);
    let suite_ui = matches!(
        text,
        "Cockpit Skin & Visuals (DJCraft Engine)"
            | "Choose a studio palette and card frame style. Daylight Studio keeps >= 7:1 contrast."
            | "Picking a palette also applies its recommended frame and backdrop."
            | "Card frame:"
            | "Backdrop (DJCraft underlay):"
            | "Backdrop intensity:"
            | "Animate backdrop" | "EN English"
    );
    let known_word =
        one_word && !["Save", "Remove", "Refresh", "Start", "Stop", "Off", "Sync"].contains(&text);
    names.contains(&text)
        || known_word
        || from_core
        || sample
        || skin
        || decor
        || backdrop
        || suite_ui
}
