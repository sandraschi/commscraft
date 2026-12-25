use serde_json::json;

use crate::skins::{card_frame, Palette};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading(tla!("Fleet Notify & DevCraft Control Plane"));
    ui.label(tla!("Universal Fleet Notify Bus, DevCraft morning digest, remote approvals, and Memops distiller."));
    ui.add_space(8.0);

    egui::ScrollArea::vertical()
        .id_salt("fleet_scroll")
        .show(ui, |ui| {
            card_frame(ui, pal, Some(pal.accent), |ui| {
                ui.label(egui::RichText::new(tla!("DevCraft Morning Digest & Fleet Notify")).strong());
                ui.horizontal(|ui| {
                    if ui.button(tla!("DevCraft Status")).clicked() {
                        state.spawn_ops("devcraft_status", "devcraft_status", json!({}));
                    }
                    if ui.button(tla!("Morning Digest (Dry Run)")).clicked() {
                        state.trigger_digest(true);
                    }
                    if ui.button(tla!("Send Morning Digest")).clicked() {
                        state.trigger_digest(false);
                    }
                    if ui.button(tla!("Sync Repo Routes")).clicked() {
                        state.spawn_ops(
                            "devcraft_sync_routes",
                            "devcraft_sync_routes",
                            json!({ "guild_id": state.discord_guild_id }),
                        );
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let lbl = ui.label(tla!("Title:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.notify_title)
                            .hint_text(tla!("Incident or status title")),
                    )
                    .labelled_by(lbl.id);
                    let sev_lbl = ui.label(tla!("Severity:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.notify_severity)
                            .hint_text("info|success|warning|error|critical"),
                    )
                    .labelled_by(sev_lbl.id);
                });
                ui.horizontal(|ui| {
                    let r_lbl = ui.label(tla!("Repo:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.notify_repo)
                            .hint_text(tla!("e.g. commscraft")),
                    )
                    .labelled_by(r_lbl.id);
                    let t_lbl = ui.label(tla!("Topic:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.notify_topic)
                            .hint_text(tla!("e.g. ci, digest, general")),
                    )
                    .labelled_by(t_lbl.id);
                    let d_lbl = ui.label(tla!("Dedupe Key:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.notify_dedupe)
                            .hint_text(tla!("optional thread grouping key")),
                    )
                    .labelled_by(d_lbl.id);
                });
                ui.horizontal(|ui| {
                    let b_lbl = ui.label(tla!("Body:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.notify_body)
                            .hint_text(tla!("Notification body")),
                    )
                    .labelled_by(b_lbl.id);
                    if ui.button(tla!("Notify (Dry Run)")).clicked() {
                        let payload = json!({
                            "title": state.notify_title,
                            "body": state.notify_body,
                            "severity": state.notify_severity,
                            "topic": state.notify_topic,
                            "repo": state.notify_repo,
                            "dedupe_key": state.notify_dedupe,
                            "channel_id": state.notify_channel,
                            "dry_run": true,
                        });
                        state.spawn_ops("notify_dry_run", "notify_send", payload);
                    }
                    if ui.button(tla!("Send Notify")).clicked() {
                        let payload = json!({
                            "title": state.notify_title,
                            "body": state.notify_body,
                            "severity": state.notify_severity,
                            "topic": state.notify_topic,
                            "repo": state.notify_repo,
                            "dedupe_key": state.notify_dedupe,
                            "channel_id": state.notify_channel,
                            "dry_run": false,
                        });
                        state.spawn_ops("notify_send", "notify_send", payload);
                    }
                });
            });

            ui.add_space(8.0);

            card_frame(ui, pal, Some(pal.ok), |ui| {
                ui.label(egui::RichText::new(tla!("Notify Routes (repo:* / topic:* / default)")).strong());
                ui.horizontal(|ui| {
                    let k_lbl = ui.label(tla!("Route Key:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.route_key)
                            .hint_text(tla!("repo:commscraft or topic:ci")),
                    )
                    .labelled_by(k_lbl.id);
                    let c_lbl = ui.label(tla!("Channel ID:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.route_channel)
                            .hint_text(tla!("Discord channel ID")),
                    )
                    .labelled_by(c_lbl.id);
                    let l_lbl = ui.label(tla!("Label:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.route_label).hint_text("#channel"),
                    )
                    .labelled_by(l_lbl.id);
                    if ui.button(tla!("Upsert Route")).clicked() {
                        state.spawn_ops(
                            "notify_route_set",
                            "notify_route_set",
                            json!({
                                "route_key": state.route_key,
                                "channel_id": state.route_channel,
                                "label": state.route_label,
                            }),
                        );
                    }
                });
                for route in &state.routes {
                    ui.label(format!(
                        "- {} -> [{}] {} ({})",
                        route.route_key,
                        route.adapter.as_str(),
                        route.channel_id,
                        route.label
                    ));
                }
            });

            ui.add_space(8.0);

            card_frame(ui, pal, Some(pal.warn), |ui| {
                ui.label(egui::RichText::new(tla!("Remote Approvals Gatekeeper")).strong());
                ui.horizontal(|ui| {
                    let t_lbl = ui.label(tla!("Title:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.approval_title)
                            .hint_text(tla!("Release cut or deploy")),
                    )
                    .labelled_by(t_lbl.id);
                    let a_lbl = ui.label(tla!("Action:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.approval_action)
                            .hint_text(tla!("e.g. publish_v0.1")),
                    )
                    .labelled_by(a_lbl.id);
                    if ui.button(tla!("Ask for approval")).clicked() {
                        state.spawn_ops(
                            "approval_create",
                            "approval_create",
                            json!({
                                "title": state.approval_title,
                                "action": state.approval_action,
                            }),
                        );
                    }
                });
                for app in state.approvals.clone() {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "[{}] {} ({})",
                            app.status.to_uppercase(),
                            app.title,
                            app.action
                        ));
                        if app.status == "pending" {
                            if ui.button(tla!("Approve")).clicked() {
                                state.spawn_ops(
                                    "approval_approve",
                                    "approval_resolve",
                                    json!({ "id": app.id, "approved": true, "resolved_by": "desktop" }),
                                );
                            }
                            if ui.button(tla!("Reject")).clicked() {
                                state.spawn_ops(
                                    "approval_reject",
                                    "approval_resolve",
                                    json!({ "id": app.id, "approved": false, "resolved_by": "desktop" }),
                                );
                            }
                        }
                    });
                }
            });

            ui.add_space(8.0);

            card_frame(ui, pal, Some(pal.accent), |ui| {
                ui.label(egui::RichText::new(tla!("Memops Distiller (Ollama -> :10705)")).strong());
                ui.horizontal(|ui| {
                    let c_lbl = ui.label(tla!("Channel ID:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.distill_channel)
                            .hint_text(tla!("Discord channel ID")),
                    )
                    .labelled_by(c_lbl.id);
                    let t_lbl = ui.label(tla!("Note Title:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.distill_title)
                            .hint_text(tla!("Optional note title")),
                    )
                    .labelled_by(t_lbl.id);
                    if ui.button(tla!("Distill (Dry Run)")).clicked() {
                        state.spawn_ops(
                            "memops_distill_dry",
                            "memops_distill",
                            json!({
                                "adapter": "discord",
                                "channel_id": state.distill_channel,
                                "title": state.distill_title,
                                "dry_run": true,
                            }),
                        );
                    }
                    if ui.button(tla!("Distill to Memops")).clicked() {
                        state.spawn_ops(
                            "memops_distill",
                            "memops_distill",
                            json!({
                                "adapter": "discord",
                                "channel_id": state.distill_channel,
                                "title": state.distill_title,
                                "dry_run": false,
                            }),
                        );
                    }
                });
            });
        });
}
