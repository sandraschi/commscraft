use serde_json::json;

use crate::skins::{card_frame, Palette};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading("Bridge & Automation Rules");
    ui.label("Mobile DevCraft chat commands (!todo, !claim, !release, !status, !ci) and reaction/routing rules.");
    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Live Discord Gateway Watcher").strong());
            let running = state.watcher_handle.is_some();
            let btn_label = if running {
                "Stop Gateway Watcher"
            } else {
                "Start Gateway Watcher"
            };
            if ui.button(btn_label).clicked() {
                state.toggle_gateway_watcher();
            }
            ui.label(
                egui::RichText::new(if running {
                    "[RUNNING] streaming MESSAGE_CREATE + REACTION_ADD"
                } else {
                    "[STOPPED] click to stream live Discord events into WAL SQLite"
                })
                .color(if running { pal.ok } else { pal.muted }),
            );
        });
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Live Slack Socket Mode Watcher").strong());
            let slack_running = state.slack_watcher_handle.is_some();
            if ui
                .button(if slack_running {
                    "Stop Slack Watcher"
                } else {
                    "Start Slack Watcher"
                })
                .clicked()
            {
                state.toggle_slack_watcher();
            }
            ui.label(
                egui::RichText::new(if slack_running {
                    "[RUNNING] streaming Slack events_api"
                } else {
                    "[STOPPED] requires SLACK_APP_TOKEN (xapp-...)"
                })
                .color(if slack_running { pal.ok } else { pal.muted }),
            );
        });
        ui.separator();
        ui.label(egui::RichText::new("Mobile Command Tester").strong());
        ui.horizontal(|ui| {
            let lbl = ui.label("Command:");
            ui.add(
                egui::TextEdit::singleline(&mut state.mobile_cmd)
                    .hint_text("!status | !ci | !todo fix tests | !claim commscraft"),
            )
            .labelled_by(lbl.id);
            if ui.button("Run via DevCraft").clicked() {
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
        ui.label(egui::RichText::new("Upsert Automation Rule").strong());
        ui.horizontal(|ui| {
            let n_lbl = ui.label("Name:");
            ui.add(
                egui::TextEdit::singleline(&mut state.rule_name)
                    .hint_text("Brain reaction -> Memops"),
            )
            .labelled_by(n_lbl.id);
            let t_lbl = ui.label("Trigger:");
            ui.add(
                egui::TextEdit::singleline(&mut state.rule_trigger)
                    .hint_text("reaction | keyword | schedule"),
            )
            .labelled_by(t_lbl.id);
        });
        ui.horizontal(|ui| {
            let p_lbl = ui.label("Pattern:");
            ui.add(
                egui::TextEdit::singleline(&mut state.rule_pattern)
                    .hint_text("brain | pushpin | bookmark"),
            )
            .labelled_by(p_lbl.id);
            let a_lbl = ui.label("Action:");
            ui.add(
                egui::TextEdit::singleline(&mut state.rule_action)
                    .hint_text("memops_distill | devcraft_todo | bookmark"),
            )
            .labelled_by(a_lbl.id);
            if ui.button("Save Rule").clicked() {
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
            ui.label("No custom rules stored yet. Default emoji workflows are active: approve/reject, brain (Memops), pushpin (Todo), bookmark.");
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
        ui.label(egui::RichText::new("Scheduled Comms Jobs").strong());
        ui.horizontal(|ui| {
            let n_lbl = ui.label("Job Name:");
            ui.add(
                egui::TextEdit::singleline(&mut state.sched_name).hint_text("Morning fleet ping"),
            )
            .labelled_by(n_lbl.id);
            let i_lbl = ui.label("Every (min):");
            ui.add(egui::TextEdit::singleline(&mut state.sched_interval).hint_text("60"))
                .labelled_by(i_lbl.id);
        });
        ui.horizontal(|ui| {
            let t_lbl = ui.label("Target ID:");
            ui.add(
                egui::TextEdit::singleline(&mut state.sched_target)
                    .hint_text("channel_id or chat_id"),
            )
            .labelled_by(t_lbl.id);
            let p_lbl = ui.label("Payload:");
            ui.add(
                egui::TextEdit::singleline(&mut state.sched_payload)
                    .hint_text("Scheduled message text"),
            )
            .labelled_by(p_lbl.id);
            if ui.button("Save Job").clicked() {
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
            if ui.button("Run Due (Dry Run)").clicked() {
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
                if ui.small_button("Delete").clicked() {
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
