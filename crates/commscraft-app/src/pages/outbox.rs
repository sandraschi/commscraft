use commscraft_core::AdapterKind;
use serde_json::json;

use crate::pages::directory::{self, OutboxTab};
use crate::skins::{card_frame, Palette};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading(tla!("Outbox, Contacts & Templates"));
    ui.horizontal(|ui| {
        ui.selectable_value(
            &mut state.dir.tab,
            OutboxTab::Ledger,
            tla!("Outbox & Allowlist"),
        );
        ui.selectable_value(
            &mut state.dir.tab,
            OutboxTab::Contacts,
            tlf!("Contacts ({n})", "n" => state.contacts.len()),
        );
        ui.selectable_value(
            &mut state.dir.tab,
            OutboxTab::Templates,
            tlf!("Templates & Webhooks ({n})", "n" => state.templates.len()),
        );
    });
    ui.add_space(6.0);

    match state.dir.tab {
        OutboxTab::Contacts => {
            directory::show_contacts(ui, state, pal);
            return;
        }
        OutboxTab::Templates => {
            directory::show_templates_and_tools(ui, state, pal);
            return;
        }
        OutboxTab::Ledger => {}
    }

    ui.label(tla!("Durable delivery ledger (pending/sent/failed + platform reason) and per-adapter target allowlist."));
    ui.add_space(6.0);

    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.label(egui::RichText::new(tla!("Add / Update Allowlist Rule")).strong());
        ui.horizontal(|ui| {
            for kind in [
                AdapterKind::Discord,
                AdapterKind::Telegram,
                AdapterKind::Slack,
            ] {
                ui.selectable_value(&mut state.allow_adapter, kind, kind.as_str());
            }
        });
        ui.horizontal(|ui| {
            let t_lbl = ui.label(tla!("Target ID:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.allow_target)
                    .hint_text("channel_id, chat_id, or *"),
            )
            .labelled_by(t_lbl.id);
            let l_lbl = ui.label(tla!("Label:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.allow_label)
                    .hint_text(tla!("e.g. #fleet-ops")),
            )
            .labelled_by(l_lbl.id);
            if ui.button(tla!("Save Rule")).clicked() {
                let adapter = state.allow_adapter.as_str().to_string();
                let target = state.allow_target.clone();
                let label = state.allow_label.clone();
                state.spawn_ops(
                    "allowlist_set",
                    "allowlist_set",
                    json!({ "adapter": adapter, "target_id": target, "label": label, "enabled": true }),
                );
            }
        });

        ui.separator();
        if state.allowlist.is_empty() {
            ui.label(tla!(
                "Allowlist is empty (all configured adapter targets currently permitted)."
            ));
        } else {
            for rule in state.allowlist.clone() {
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "[{}] {} ({}) - {}",
                        rule.adapter.as_str(),
                        rule.target_id,
                        rule.label,
                        if rule.enabled { "enabled" } else { "disabled" }
                    ));
                    if ui.button(tla!("Remove")).clicked() {
                        state.spawn_ops(
                            "allowlist_remove",
                            "allowlist_remove",
                            json!({
                                "adapter": rule.adapter.as_str(),
                                "target_id": rule.target_id,
                            }),
                        );
                    }
                });
            }
        }
    });

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tla!("Outbox Delivery Ledger")).strong());
        if ui.button(tla!("Retry Failed (Dry Run)")).clicked() {
            state.spawn_ops(
                "outbox_retry_dry",
                "outbox_retry",
                json!({ "limit": 10, "dry_run": true }),
            );
        }
        if ui.button(tla!("Retry All Failed")).clicked() {
            state.spawn_ops(
                "outbox_retry",
                "outbox_retry",
                json!({ "limit": 10, "dry_run": false }),
            );
        }
    });
    egui::ScrollArea::vertical()
        .id_salt("outbox_scroll")
        .show(ui, |ui| {
            if state.outbox.is_empty() {
                ui.label(tla!("No outbox entries yet."));
                return;
            }
            for entry in state.outbox.clone() {
                let stripe = match entry.status.as_str() {
                    "sent" => pal.ok,
                    "failed" => pal.err,
                    _ => pal.warn,
                };
                card_frame(ui, pal, Some(stripe), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "#{} [{}] {}",
                                entry.id,
                                entry.adapter.as_str(),
                                entry.status.to_uppercase()
                            ))
                            .strong(),
                        );
                        ui.label(format!("-> {}", entry.target_id));
                        ui.label(egui::RichText::new(&entry.created_at).color(pal.muted));
                        if entry.status == "failed" && ui.small_button(tla!("Retry")).clicked() {
                            state.spawn_ops(
                                "outbox_retry_one",
                                "outbox_retry",
                                json!({ "id": entry.id }),
                            );
                        }
                    });
                    ui.label(&entry.text);
                    if let Some(err) = &entry.error {
                        ui.label(
                            egui::RichText::new(tlf!("Error: {err}", "err" => err)).color(pal.err),
                        );
                    }
                });
                ui.add_space(4.0);
            }
        });
}
