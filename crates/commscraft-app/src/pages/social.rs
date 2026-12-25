use serde_json::json;

use crate::skins::{card_frame, Palette};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading(tla!("Matrix & Social (Bluesky / Mastodon)"));
    ui.label(tla!("Direct native Rust Tier-1 adapters: Matrix Client-Server v3, AT Protocol (Bluesky), and Mastodon REST v1."));
    ui.add_space(8.0);

    egui::ScrollArea::vertical()
        .id_salt("social_scroll")
        .show(ui, |ui| {
            card_frame(ui, pal, Some(pal.accent), |ui| {
                ui.label(egui::RichText::new(tla!("Matrix Room")).strong());
                ui.horizontal(|ui| {
                    let r_lbl = ui.label(tla!("Room ID:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.matrix_room_id)
                            .hint_text("!roomid:matrix.org"),
                    )
                    .labelled_by(r_lbl.id);
                    if ui.button(tla!("Load Recent")).clicked() {
                        state.spawn_ops(
                            "matrix_recent",
                            "fetch_recent",
                            json!({
                                "adapter": "matrix",
                                "channel_id": state.matrix_room_id,
                                "limit": 20,
                            }),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    let m_lbl = ui.label(tla!("Message:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.matrix_text)
                            .hint_text(tla!("Send message to Matrix room...")),
                    )
                    .labelled_by(m_lbl.id);
                    if ui.button(tla!("Send")).clicked() {
                        state.spawn_ops(
                            "matrix_send",
                            "send",
                            json!({
                                "adapter": "matrix",
                                "target_id": state.matrix_room_id,
                                "text": state.matrix_text,
                            }),
                        );
                    }
                    if ui.button(tla!("Dry Run")).clicked() {
                        state.spawn_ops(
                            "matrix_dry_run",
                            "send",
                            json!({
                                "adapter": "matrix",
                                "target_id": state.matrix_room_id,
                                "text": state.matrix_text,
                                "dry_run": true,
                            }),
                        );
                    }
                });
            });

            ui.add_space(8.0);

            card_frame(ui, pal, Some(pal.ok), |ui| {
                ui.label(egui::RichText::new(tla!("Bluesky (AT Protocol)")).strong());
                ui.horizontal(|ui| {
                    let a_lbl = ui.label(tla!("Actor Handle:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.bsky_actor)
                            .hint_text("me or handle.bsky.social"),
                    )
                    .labelled_by(a_lbl.id);
                    if ui.button(tla!("Load Feed")).clicked() {
                        state.spawn_ops(
                            "bsky_feed",
                            "fetch_recent",
                            json!({
                                "adapter": "bluesky",
                                "channel_id": state.bsky_actor,
                                "limit": 20,
                            }),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    let p_lbl = ui.label(tla!("Post:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.bsky_text)
                            .hint_text(tla!("Compose Bluesky post...")),
                    )
                    .labelled_by(p_lbl.id);
                    if ui.button(tla!("Publish")).clicked() {
                        state.spawn_ops(
                            "bsky_post",
                            "send",
                            json!({
                                "adapter": "bluesky",
                                "target_id": "feed",
                                "text": state.bsky_text,
                            }),
                        );
                    }
                    if ui.button(tla!("Dry Run")).clicked() {
                        state.spawn_ops(
                            "bsky_dry_run",
                            "send",
                            json!({
                                "adapter": "bluesky",
                                "target_id": "feed",
                                "text": state.bsky_text,
                                "dry_run": true,
                            }),
                        );
                    }
                });
            });

            ui.add_space(8.0);

            card_frame(ui, pal, Some(pal.warn), |ui| {
                ui.label(egui::RichText::new(tla!("Mastodon (REST v1)")).strong());
                ui.horizontal(|ui| {
                    let v_lbl = ui.label(tla!("Visibility:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.masto_visibility)
                            .hint_text("public | unlisted | private"),
                    )
                    .labelled_by(v_lbl.id);
                    if ui.button(tla!("Home Timeline")).clicked() {
                        state.spawn_ops(
                            "masto_timeline",
                            "fetch_recent",
                            json!({
                                "adapter": "mastodon",
                                "channel_id": "home",
                                "limit": 20,
                            }),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    let s_lbl = ui.label(tla!("Status:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.masto_text)
                            .hint_text(tla!("Compose Mastodon status...")),
                    )
                    .labelled_by(s_lbl.id);
                    if ui.button(tla!("Post")).clicked() {
                        state.spawn_ops(
                            "masto_post",
                            "send",
                            json!({
                                "adapter": "mastodon",
                                "target_id": "home",
                                "text": state.masto_text,
                                "parse_mode": state.masto_visibility,
                            }),
                        );
                    }
                    if ui.button(tla!("Dry Run")).clicked() {
                        state.spawn_ops(
                            "masto_dry_run",
                            "send",
                            json!({
                                "adapter": "mastodon",
                                "target_id": "home",
                                "text": state.masto_text,
                                "parse_mode": state.masto_visibility,
                                "dry_run": true,
                            }),
                        );
                    }
                });
            });

            ui.add_space(8.0);

            card_frame(ui, pal, Some(pal.accent), |ui| {
                ui.label(
                    egui::RichText::new(tla!("Tier-2 Bridges (Teams / WhatsApp / Signal)"))
                        .strong(),
                );
                ui.horizontal(|ui| {
                    for kind in [
                        commscraft_core::AdapterKind::Teams,
                        commscraft_core::AdapterKind::WhatsApp,
                        commscraft_core::AdapterKind::Signal,
                    ] {
                        ui.selectable_value(&mut state.bridge_adapter, kind, kind.as_str());
                    }
                    if state.bridge_adapter == commscraft_core::AdapterKind::Signal
                        && ui.button(tla!("Receive Signal")).clicked()
                    {
                        state.spawn_ops(
                            "signal_receive",
                            "fetch_recent",
                            json!({ "adapter": "signal", "channel_id": "self", "limit": 20 }),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    let t_lbl = ui.label(tla!("Target:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.bridge_target)
                            .hint_text(tla!("Card title (Teams) or E.164 phone (WhatsApp/Signal)")),
                    )
                    .labelled_by(t_lbl.id);
                });
                ui.horizontal(|ui| {
                    let b_lbl = ui.label(tla!("Message:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.bridge_text)
                            .hint_text(tla!("Message text...")),
                    )
                    .labelled_by(b_lbl.id);
                    if ui.button(tla!("Send")).clicked() {
                        state.spawn_ops(
                            "bridge_send",
                            "send",
                            json!({
                                "adapter": state.bridge_adapter.as_str(),
                                "target_id": state.bridge_target,
                                "text": state.bridge_text,
                            }),
                        );
                    }
                    if ui.button(tla!("Dry Run")).clicked() {
                        state.spawn_ops(
                            "bridge_dry_run",
                            "send",
                            json!({
                                "adapter": state.bridge_adapter.as_str(),
                                "target_id": state.bridge_target,
                                "text": state.bridge_text,
                                "dry_run": true,
                            }),
                        );
                    }
                });
            });
        });
}
