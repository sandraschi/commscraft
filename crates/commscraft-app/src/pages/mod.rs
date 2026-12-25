pub mod ai_biz;
pub mod bridge;
#[cfg_attr(target_os = "macos", path = "calls_off.rs")]
pub mod calls;
pub mod channels;
pub mod chats;
pub mod chats_view;
pub mod directory;
pub mod discord;
pub mod fleet;
pub mod needs;
pub mod outbox;
pub mod settings;
pub mod setup;
pub mod social;
pub mod today;

use crate::skins::Palette;
use crate::state::{AppState, Page};

/// Draws the page that is open.
pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    match state.page {
        Page::Chats => chats_view::show(ui, state, pal),
        Page::Calls => calls::show(ui, state, pal),
        Page::Needs => needs::show(ui, state, pal),
        Page::Today => today::show(ui, state, pal),
        Page::Outbox => outbox::show(ui, state, pal),
        Page::Fleet => fleet::show(ui, state, pal),
        Page::Bridge => bridge::show(ui, state, pal),
        Page::AiBiz => ai_biz::show(ui, state, pal),
        Page::Discord => discord::show(ui, state, pal),
        Page::Telegram => channels::show_telegram(ui, state, pal),
        Page::Slack => channels::show_slack(ui, state, pal),
        Page::Social => social::show(ui, state, pal),
        Page::Settings => settings::show(ui, state, pal),
    }
}
