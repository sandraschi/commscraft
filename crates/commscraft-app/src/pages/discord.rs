use serde_json::{json, Value};

use crate::skins::{card_frame, Palette};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading(tla!("Discord Studio (Flagship)"));
    ui.label(tla!("Guilds, channel tree, messages with 1-click Memops/Todo/Bookmark actions, forums/threads, and moderation."));
    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.horizontal(|ui| {
            let g_lbl = ui.label(tla!("Guild ID:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.discord_guild_id)
                    .hint_text("Discord guild snowflake"),
            )
            .labelled_by(g_lbl.id);
            let c_lbl = ui.label(tla!("Channel ID:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.discord_channel_id)
                    .hint_text("Discord channel snowflake"),
            )
            .labelled_by(c_lbl.id);
        });
        ui.horizontal(|ui| {
            if ui.button(tla!("Guilds")).clicked() {
                state.spawn_discord("guilds", "guilds", json!({}));
            }
            if ui.button(tla!("Channel Tree")).clicked() {
                state.spawn_discord(
                    "tree",
                    "tree",
                    json!({ "guild_id": state.discord_guild_id }),
                );
            }
            if ui.button(tla!("Load Messages")).clicked() {
                state.spawn_discord(
                    "discord_messages",
                    "messages",
                    json!({ "channel_id": state.discord_channel_id, "limit": 25 }),
                );
            }
            if ui.button(tla!("Active Threads")).clicked() {
                state.spawn_discord(
                    "threads",
                    "threads",
                    json!({ "guild_id": state.discord_guild_id }),
                );
            }
            if ui.button(tla!("Roles")).clicked() {
                state.spawn_discord(
                    "roles",
                    "roles",
                    json!({ "guild_id": state.discord_guild_id }),
                );
            }
            if ui.button(tla!("Audit Log")).clicked() {
                state.spawn_discord(
                    "audit_log",
                    "audit_log",
                    json!({ "guild_id": state.discord_guild_id, "limit": 15 }),
                );
            }
        });
    });

    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.ok), |ui| {
        ui.horizontal(|ui| {
            let d_lbl = ui.label(tla!("Draft:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.discord_draft)
                    .hint_text(tla!("Message or forum post body...")),
            )
            .labelled_by(d_lbl.id);
            if ui.button(tla!("Send Message")).clicked() {
                state.spawn_discord(
                    "send",
                    "send",
                    json!({
                        "channel_id": state.discord_channel_id,
                        "content": state.discord_draft,
                    }),
                );
            }
        });
        ui.horizontal(|ui| {
            let f_lbl = ui.label(tla!("Forum Title:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.discord_forum_title)
                    .hint_text(tla!("Forum post title")),
            )
            .labelled_by(f_lbl.id);
            if ui.button(tla!("Create Forum Post")).clicked() {
                state.spawn_discord(
                    "forum_post",
                    "forum_post",
                    json!({
                        "channel_id": state.discord_channel_id,
                        "title": state.discord_forum_title,
                        "content": state.discord_draft,
                    }),
                );
            }
            let m_lbl = ui.label(tla!("Mod User ID:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.discord_mod_user_id)
                    .hint_text("User snowflake"),
            )
            .labelled_by(m_lbl.id);
            if ui.button(tla!("Clear Timeout")).clicked() {
                state.spawn_discord(
                    "timeout",
                    "timeout",
                    json!({
                        "guild_id": state.discord_guild_id,
                        "user_id": state.discord_mod_user_id,
                    }),
                );
            }
        });
    });

    ui.add_space(8.0);
    ui.label(egui::RichText::new(tla!("Loaded Messages (1-Click Pills)")).strong());
    egui::ScrollArea::vertical()
        .id_salt("discord_msgs_scroll")
        .max_height(240.0)
        .show(ui, |ui| {
            if state.discord_messages.is_empty() {
                ui.label(tla!(
                    "Click 'Load Messages' to fetch messages for the selected channel."
                ));
                return;
            }
            for msg in state.discord_messages.clone() {
                let id = msg.get("id").and_then(Value::as_str).unwrap_or("");
                let author = msg.get("author").and_then(Value::as_str).unwrap_or("?");
                let content = msg.get("content").and_then(Value::as_str).unwrap_or("");
                card_frame(ui, pal, None, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(author).strong());
                        ui.label(egui::RichText::new(id).color(pal.muted));
                        if ui.small_button("[Memops]").clicked() {
                            state.spawn_ops(
                                "pill_memops",
                                "reaction_trigger",
                                json!({
                                    "adapter": "discord",
                                    "channel_id": state.discord_channel_id,
                                    "message_id": id,
                                    "emoji": "brain",
                                    "user_id": author,
                                    "message_text": content,
                                    "dry_run": false,
                                }),
                            );
                        }
                        if ui.small_button("[Todo]").clicked() {
                            state.spawn_ops(
                                "pill_todo",
                                "reaction_trigger",
                                json!({
                                    "adapter": "discord",
                                    "channel_id": state.discord_channel_id,
                                    "message_id": id,
                                    "emoji": "pushpin",
                                    "user_id": author,
                                    "message_text": content,
                                    "dry_run": false,
                                }),
                            );
                        }
                        if ui.small_button("[Bookmark]").clicked() {
                            state.spawn_ops(
                                "pill_bookmark",
                                "reaction_trigger",
                                json!({
                                    "adapter": "discord",
                                    "channel_id": state.discord_channel_id,
                                    "message_id": id,
                                    "emoji": "bookmark",
                                    "user_id": author,
                                    "message_text": content,
                                    "dry_run": false,
                                }),
                            );
                        }
                    });
                    ui.label(content);
                });
                ui.add_space(4.0);
            }
        });
}
