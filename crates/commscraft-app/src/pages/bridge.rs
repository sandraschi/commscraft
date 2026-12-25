use commscraft_core::listeners::LIVE_KINDS;
use commscraft_core::AdapterKind;
use serde_json::json;

use crate::live::{describe, Tone};
use crate::skins::{card_frame, Palette};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading(tla!("Bridge & Automation Rules"));
    ui.label(tla!("Mobile DevCraft chat commands (!todo, !claim, !release, !status, !ci) and reaction/routing rules."));
    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.accent), |ui| {
        show_listeners(ui, state, pal);
        ui.separator();
        show_owners(ui, state, pal);
        ui.separator();
        ui.label(egui::RichText::new(tla!("Mobile Command Tester")).strong());
        ui.horizontal(|ui| {
            let lbl = ui.label(tla!("Command:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.mobile_cmd)
                    .hint_text("!status | !ci | !todo fix tests | !claim commscraft"),
            )
            .labelled_by(lbl.id);
            if ui.button(tla!("Run via DevCraft")).clicked() {
                state.spawn_ops(
                    "devcraft_command",
                    "devcraft_command",
                    json!({ "command": state.mobile_cmd }),
                );
            }
        });
    });

    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.ok), |ui| {
        ui.label(egui::RichText::new(tla!("Upsert Automation Rule")).strong());
        ui.horizontal(|ui| {
            let n_lbl = ui.label(tla!("Name:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.rule_name)
                    .hint_text(tla!("Brain reaction -> Memops")),
            )
            .labelled_by(n_lbl.id);
            let t_lbl = ui.label(tla!("Trigger:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.rule_trigger)
                    .hint_text("reaction | keyword | prefix | exact"),
            )
            .labelled_by(t_lbl.id);
        });
        ui.horizontal(|ui| {
            let p_lbl = ui.label(tla!("Pattern:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.rule_pattern)
                    .hint_text("brain | pushpin | bookmark"),
            )
            .labelled_by(p_lbl.id);
            let a_lbl = ui.label(tla!("Action:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.rule_action)
                    .hint_text("notify | memops_distill | devcraft_todo | bookmark"),
            )
            .labelled_by(a_lbl.id);
            if ui.button(tla!("Save Rule")).clicked() {
                state.spawn_ops(
                    "rules_upsert",
                    "rules_upsert",
                    json!({
                        "name": state.rule_name,
                        "adapter": "discord",
                        "trigger_kind": state.rule_trigger,
                        "pattern": state.rule_pattern,
                        "action": state.rule_action,
                        "enabled": true,
                    }),
                );
            }
        });
        ui.separator();
        if state.rules.is_empty() {
            ui.label(tla!("No custom rules stored yet. Default emoji workflows are active: approve/reject, brain (Memops), pushpin (Todo), bookmark."));
        } else {
            for r in &state.rules {
                ui.label(format!(
                    "- [{}] {} ({}: '{}') -> {} ({})",
                    r.adapter.as_str(),
                    r.name,
                    r.trigger_kind,
                    r.pattern,
                    r.action,
                    if r.enabled { "enabled" } else { "disabled" }
                ));
            }
        }
    });

    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.warn), |ui| {
        ui.label(egui::RichText::new(tla!("Scheduled Comms Jobs")).strong());
        ui.horizontal(|ui| {
            let n_lbl = ui.label(tla!("Job Name:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.sched_name)
                    .hint_text(tla!("Morning fleet ping")),
            )
            .labelled_by(n_lbl.id);
            let i_lbl = ui.label(tla!("Every (min):"));
            ui.add(egui::TextEdit::singleline(&mut state.sched_interval).hint_text("60"))
                .labelled_by(i_lbl.id);
        });
        ui.horizontal(|ui| {
            let t_lbl = ui.label(tla!("Target ID:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.sched_target)
                    .hint_text("channel_id or chat_id"),
            )
            .labelled_by(t_lbl.id);
            let p_lbl = ui.label(tla!("Payload:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.sched_payload)
                    .hint_text(tla!("Scheduled message text")),
            )
            .labelled_by(p_lbl.id);
            if ui.button(tla!("Save Job")).clicked() {
                let mins = state.sched_interval.trim().parse::<i64>().unwrap_or(60);
                state.spawn_ops(
                    "schedule_upsert",
                    "schedule_upsert",
                    json!({
                        "name": state.sched_name,
                        "kind": "message",
                        "adapter": "discord",
                        "target_id": state.sched_target,
                        "payload": state.sched_payload,
                        "interval_minutes": mins,
                    }),
                );
            }
            if ui.button(tla!("Run Due (Dry Run)")).clicked() {
                state.spawn_ops(
                    "schedule_run_due",
                    "schedule_run_due",
                    json!({ "dry_run": true }),
                );
            }
        });
        for job in state.scheduled_jobs.clone() {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "- {} [{} -> {}] every {}m (next: {})",
                    job.name,
                    job.adapter.as_str(),
                    job.target_id,
                    job.interval_minutes,
                    job.next_run_at
                ));
                if ui.small_button(tla!("Delete")).clicked() {
                    state.spawn_ops(
                        "schedule_delete",
                        "schedule_delete",
                        json!({ "id": job.id }),
                    );
                }
            });
        }
    });
}

fn show_listeners(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.label(egui::RichText::new(tla!("Live Listeners")).strong());
    for kind in LIVE_KINDS {
        ui.horizontal(|ui| {
            let active = state.live.is_active(kind);
            if ui
                .button(if active { tla!("Stop") } else { tla!("Start") })
                .clicked()
            {
                if active {
                    state.live.stop(kind);
                } else {
                    state.live.start(kind, &state.engine, &state.runtime);
                }
            }
            ui.label(egui::RichText::new(kind.as_str()).strong());
            let (text, tone) = describe(&state.live.status(kind));
            let color = match tone {
                Tone::Good => pal.ok,
                Tone::Warn => pal.warn,
                Tone::Bad => pal.err,
                Tone::Neutral => pal.muted,
            };
            ui.label(egui::RichText::new(text).color(color));
        });
    }
    if ui
        .checkbox(
            &mut state.prefs.autostart_listeners,
            tla!("Start configured listeners when CommsCraft opens"),
        )
        .changed()
    {
        state.save_prefs(ui.ctx().zoom_factor());
    }
    if ui
        .checkbox(
            &mut state.prefs.desktop_notifications,
            tla!("Show a desktop notification for new messages while I am in another window"),
        )
        .changed()
    {
        state.save_prefs(ui.ctx().zoom_factor());
    }
}

/// Which chat accounts are "me". Commands, approvals and reaction workflows from anyone else
/// are refused, so this list is what makes the phone remote work at all.
fn show_owners(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.label(egui::RichText::new(tla!("My Accounts")).strong());
    if state.owners.is_empty() && state.engine.config.owner_ids.is_empty() {
        ui.label(
            egui::RichText::new(
                tla!("None yet. Until you add one, ! commands and reactions from chat are ignored. Send the bot a message, then click This is me."),
            )
            .color(pal.warn),
        );
    }
    for (kind, id) in &state.engine.config.owner_ids {
        ui.label(format!(
            "- {}: {id} (from COMMSCRAFT_OWNER_IDS)",
            kind.as_str()
        ));
    }
    for owner in state.owners.clone() {
        ui.horizontal(|ui| {
            ui.label(format!(
                "- {}: {} {}",
                owner.adapter.as_str(),
                owner.label,
                owner.user_id
            ));
            if ui.small_button(tla!("Remove")).clicked() {
                state.spawn_ops(
                    "owner_remove",
                    "owner_remove",
                    json!({ "adapter": owner.adapter, "user_id": owner.user_id }),
                );
            }
        });
    }

    let mut candidates: Vec<(AdapterKind, String, String)> = Vec::new();
    for m in &state.inbound {
        let known = state
            .owners
            .iter()
            .any(|o| o.adapter == m.adapter && o.user_id == m.author_id)
            || candidates
                .iter()
                .any(|(a, id, _)| *a == m.adapter && *id == m.author_id);
        // Only messages from a live listener carry a verified platform account id.
        if !known && !m.message_id.is_empty() && !m.author_id.is_empty() {
            candidates.push((m.adapter, m.author_id.clone(), m.author_name.clone()));
        }
    }
    for (kind, id, name) in candidates.into_iter().take(5) {
        ui.horizontal(|ui| {
            ui.label(tlf!("Seen on {app}: {name} ({id})", "app" => kind.as_str(), "name" => name, "id" => id));
            if ui.small_button(tla!("This is me")).clicked() {
                state.spawn_ops(
                    "owner_set",
                    "owner_set",
                    json!({ "adapter": kind, "user_id": id, "label": name }),
                );
            }
        });
    }

    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("owner_adapter")
            .selected_text(state.owner_adapter.as_str())
            .show_ui(ui, |ui| {
                for kind in LIVE_KINDS {
                    ui.selectable_value(&mut state.owner_adapter, kind, kind.as_str());
                }
            });
        let lbl = ui.label(tla!("User ID:"));
        ui.add(
            egui::TextEdit::singleline(&mut state.owner_id).hint_text(tla!("numeric account id")),
        )
        .labelled_by(lbl.id);
        if ui.button(tla!("Add")).clicked() && !state.owner_id.trim().is_empty() {
            let id = std::mem::take(&mut state.owner_id);
            state.spawn_ops(
                "owner_set",
                "owner_set",
                json!({ "adapter": state.owner_adapter, "user_id": id }),
            );
        }
    });
}
