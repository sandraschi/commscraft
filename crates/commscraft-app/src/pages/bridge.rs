use serde_json::json;

use crate::skins::{card_frame, Palette};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading("Bridge & Automation Rules");
    ui.label("Mobile DevCraft chat commands (!todo, !claim, !release, !status, !ci) and reaction/routing rules.");
    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.accent), |ui| {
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
}
