use serde_json::json;

use crate::skins::{card_frame, Palette};
use crate::state::AppState;

pub fn show_telegram(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading(tla!("Telegram Bot API"));
    ui.label(tla!(
        "Direct native Rust Telegram Bot API (getMe, getUpdates, sendMessage, reactions)."
    ));
    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.horizontal(|ui| {
            let c_lbl = ui.label(tla!("Chat ID:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.tg_chat_id)
                    .hint_text(tla!("Numeric chat_id or @channel")),
            )
            .labelled_by(c_lbl.id);
        });
        ui.horizontal(|ui| {
            let t_lbl = ui.label(tla!("Message:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.tg_text)
                    .hint_text(tla!("Message text to send via Telegram")),
            )
            .labelled_by(t_lbl.id);
            if ui.button(tla!("Send")).clicked() {
                state.spawn_ops(
                    "telegram_send",
                    "send",
                    json!({
                        "adapter": "telegram",
                        "target_id": state.tg_chat_id,
                        "text": state.tg_text,
                    }),
                );
            }
            if ui.button(tla!("Dry Run")).clicked() {
                state.spawn_ops(
                    "telegram_dry_run",
                    "send",
                    json!({
                        "adapter": "telegram",
                        "target_id": state.tg_chat_id,
                        "text": state.tg_text,
                        "dry_run": true,
                    }),
                );
            }
        });
    });
}

pub fn show_slack(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading(tla!("Slack Web API & Webhook"));
    ui.label(tla!("Direct native Rust Slack Web API (chat.postMessage, conversations.history, reactions.add) + webhook fallback."));
    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.horizontal(|ui| {
            let c_lbl = ui.label(tla!("Channel ID:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.slack_channel_id)
                    .hint_text("e.g. C0123456789"),
            )
            .labelled_by(c_lbl.id);
        });
        ui.horizontal(|ui| {
            let t_lbl = ui.label(tla!("Message:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.slack_text)
                    .hint_text(tla!("Message text to post to Slack")),
            )
            .labelled_by(t_lbl.id);
            if ui.button(tla!("Send")).clicked() {
                state.spawn_ops(
                    "slack_send",
                    "send",
                    json!({
                        "adapter": "slack",
                        "target_id": state.slack_channel_id,
                        "text": state.slack_text,
                    }),
                );
            }
            if ui.button(tla!("Dry Run")).clicked() {
                state.spawn_ops(
                    "slack_dry_run",
                    "send",
                    json!({
                        "adapter": "slack",
                        "target_id": state.slack_channel_id,
                        "text": state.slack_text,
                        "dry_run": true,
                    }),
                );
            }
        });
    });
}
