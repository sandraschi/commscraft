use commscraft_core::AdapterKind;
use serde_json::{json, Map, Value};

use crate::skins::{card_frame, Palette};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutboxTab {
    #[default]
    Ledger,
    Contacts,
    Templates,
}

#[derive(Debug, Clone)]
pub struct DirectoryUiState {
    pub tab: OutboxTab,
    // Contacts form
    pub contact_id: String,
    pub contact_name: String,
    pub contact_tags: String,
    pub contact_pref_adapter: String,
    pub contact_pref_target: String,
    pub contact_handles_csv: String,
    pub contact_query: String,
    // Templates form
    pub tpl_id: String,
    pub tpl_name: String,
    pub tpl_adapter: AdapterKind,
    pub tpl_body: String,
    pub tpl_desc: String,
    pub tpl_send_id: String,
    pub tpl_send_target: String,
    pub tpl_send_vars: String,
    // Snapshot import & Webhook relay
    pub snapshot_in_path: String,
    pub webhook_source: String,
    pub webhook_raw_body: String,
    pub webhook_signature: String,
    pub webhook_secret: String,
}

impl Default for DirectoryUiState {
    fn default() -> Self {
        Self {
            tab: OutboxTab::Ledger,
            contact_id: String::new(),
            contact_name: String::new(),
            contact_tags: String::new(),
            contact_pref_adapter: "discord".to_string(),
            contact_pref_target: String::new(),
            contact_handles_csv: String::new(),
            contact_query: String::new(),
            tpl_id: String::new(),
            tpl_name: String::new(),
            tpl_adapter: AdapterKind::Discord,
            tpl_body: "Release {{repo}} {{version}} is live.".to_string(),
            tpl_desc: String::new(),
            tpl_send_id: String::new(),
            tpl_send_target: String::new(),
            tpl_send_vars: "{\"repo\":\"commscraft\",\"version\":\"0.10.0\"}".to_string(),
            snapshot_in_path: String::new(),
            webhook_source: "teams".to_string(),
            webhook_raw_body: "{\"text\":\"Build green\",\"from\":{\"id\":\"u1\",\"name\":\"CI\"}}"
                .to_string(),
            webhook_signature: String::new(),
            webhook_secret: String::new(),
        }
    }
}

pub fn show_contacts(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.label(egui::RichText::new(tla!("Add / Update Unified Contact")).strong());
        ui.horizontal(|ui| {
            let l1 = ui.label("ID:");
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.contact_id)
                    .desired_width(120.0)
                    .hint_text("sandra"),
            )
            .labelled_by(l1.id);
            let l2 = ui.label(tla!("Name:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.contact_name)
                    .desired_width(160.0)
                    .hint_text("Sandra Schipal"),
            )
            .labelled_by(l2.id);
            let l3 = ui.label(tla!("Tags:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.contact_tags)
                    .desired_width(140.0)
                    .hint_text("vip, team"),
            )
            .labelled_by(l3.id);
        });
        ui.horizontal(|ui| {
            let l4 = ui.label(tla!("Handles (adapter=handle, ...):"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.contact_handles_csv)
                    .desired_width(280.0)
                    .hint_text("discord=sandraschi, slack=U12345"),
            )
            .labelled_by(l4.id);
            if ui.button(tla!("Save Contact")).clicked() {
                let handles = parse_handles_csv(&state.dir.contact_handles_csv);
                let tags: Vec<String> = state
                    .dir
                    .contact_tags
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                state.spawn_ops(
                    "contact_upsert",
                    "contact_upsert",
                    json!({
                        "id": state.dir.contact_id,
                        "display_name": state.dir.contact_name,
                        "tags": tags,
                        "preferred_adapter": state.dir.contact_pref_adapter,
                        "preferred_target": state.dir.contact_pref_target,
                        "handles": handles,
                    }),
                );
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            let lq = ui.label(tla!("Resolve:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.contact_query)
                    .desired_width(220.0)
                    .hint_text(tla!("name, id, or handle")),
            )
            .labelled_by(lq.id);
            if ui.button(tla!("Search Directory")).clicked() {
                let q = state.dir.contact_query.clone();
                state.spawn_ops("contact_resolve", "contact_resolve", json!({ "query": q }));
            }
        });
    });

    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(tlf!("Stored Contacts ({n})", "n" => state.contacts.len())).strong(),
    );
    egui::ScrollArea::vertical()
        .id_salt("contacts_scroll")
        .show(ui, |ui| {
            if state.contacts.is_empty() {
                ui.label(tla!("No unified contacts stored yet."));
                return;
            }
            for c in state.contacts.clone() {
                card_frame(ui, pal, None, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{} ({})", c.display_name, c.id)).strong(),
                        );
                        if !c.tags.is_empty() {
                            ui.label(
                                egui::RichText::new(format!("[{}]", c.tags.join(", ")))
                                    .color(pal.accent),
                            );
                        }
                        if ui.small_button(tla!("Delete")).clicked() {
                            state.spawn_ops(
                                "contact_delete",
                                "contact_delete",
                                json!({ "id": c.id }),
                            );
                        }
                    });
                    if !c.handles.is_empty() {
                        let summary: Vec<String> = c
                            .handles
                            .iter()
                            .map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or("")))
                            .collect();
                        ui.label(egui::RichText::new(summary.join(" | ")).color(pal.muted));
                    }
                });
                ui.add_space(4.0);
            }
        });
}

pub fn show_templates_and_tools(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.label(egui::RichText::new(tla!("Reusable Message Templates ({{var}})")).strong());
        ui.horizontal(|ui| {
            let l1 = ui.label("ID:");
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.tpl_id)
                    .desired_width(120.0)
                    .hint_text("release_note"),
            )
            .labelled_by(l1.id);
            let l2 = ui.label(tla!("Name:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.tpl_name)
                    .desired_width(150.0)
                    .hint_text(tla!("Release Note")),
            )
            .labelled_by(l2.id);
            for kind in [
                AdapterKind::Discord,
                AdapterKind::Slack,
                AdapterKind::Telegram,
            ] {
                ui.selectable_value(&mut state.dir.tpl_adapter, kind, kind.as_str());
            }
        });
        ui.horizontal(|ui| {
            let lb = ui.label(tla!("Body:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.tpl_body)
                    .desired_width(360.0)
                    .hint_text("Release {{repo}} {{version}}"),
            )
            .labelled_by(lb.id);
            if ui.button(tla!("Save Template")).clicked() {
                state.spawn_ops(
                    "template_upsert",
                    "template_upsert",
                    json!({
                        "id": state.dir.tpl_id,
                        "name": state.dir.tpl_name,
                        "adapter": state.dir.tpl_adapter.as_str(),
                        "body": state.dir.tpl_body,
                        "description": state.dir.tpl_desc,
                    }),
                );
            }
        });

        ui.separator();
        ui.label(egui::RichText::new(tla!("Quick Render & Dispatch")).strong());
        ui.horizontal(|ui| {
            let ls = ui.label(tla!("Template ID:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.tpl_send_id)
                    .desired_width(120.0)
                    .hint_text("release_note"),
            )
            .labelled_by(ls.id);
            let lt = ui.label(tla!("Target:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.tpl_send_target)
                    .desired_width(140.0)
                    .hint_text("channel_id"),
            )
            .labelled_by(lt.id);
        });
        ui.horizontal(|ui| {
            let lv = ui.label(tla!("Vars JSON:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.tpl_send_vars)
                    .desired_width(320.0)
                    .hint_text("{\"repo\":\"commscraft\"}"),
            )
            .labelled_by(lv.id);
            let vars_val: Value =
                serde_json::from_str(&state.dir.tpl_send_vars).unwrap_or_else(|_| json!({}));
            if ui.button(tla!("Preview")).clicked() {
                state.spawn_ops(
                    "template_render",
                    "template_render",
                    json!({ "id": state.dir.tpl_send_id, "vars": vars_val }),
                );
            }
            if ui.button(tla!("Dry Run Send")).clicked() {
                state.spawn_ops(
                    "template_send_dry",
                    "template_send",
                    json!({
                        "id": state.dir.tpl_send_id,
                        "target_id": state.dir.tpl_send_target,
                        "vars": vars_val,
                        "dry_run": true,
                    }),
                );
            }
            if ui.button(tla!("Send")).clicked() {
                state.spawn_ops(
                    "template_send",
                    "template_send",
                    json!({
                        "id": state.dir.tpl_send_id,
                        "target_id": state.dir.tpl_send_target,
                        "vars": vars_val,
                        "dry_run": false,
                    }),
                );
            }
        });
    });

    ui.add_space(6.0);
    for tpl in state.templates.clone() {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{} [{}]: {}",
                    tpl.id,
                    tpl.default_adapter.as_str(),
                    tpl.body
                ))
                .color(pal.muted),
            );
            if ui.small_button("Use").clicked() {
                state.dir.tpl_send_id = tpl.id.clone();
            }
            if ui.small_button(tla!("Delete")).clicked() {
                state.spawn_ops(
                    "template_delete",
                    "template_delete",
                    json!({ "id": tpl.id }),
                );
            }
        });
    }

    ui.add_space(8.0);
    card_frame(ui, pal, None, |ui| {
        ui.label(egui::RichText::new(tla!("Snapshot Import & Inbound Webhook Relay")).strong());
        ui.horizontal(|ui| {
            let lp = ui.label(tla!("Snapshot JSON path:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.snapshot_in_path)
                    .desired_width(280.0)
                    .hint_text("path/to/snapshot.json"),
            )
            .labelled_by(lp.id);
            if ui.button(tla!("Import Dry Run")).clicked() {
                state.spawn_ops(
                    "import_snapshot_dry",
                    "import_snapshot",
                    json!({ "in_path": state.dir.snapshot_in_path, "dry_run": true }),
                );
            }
            if ui.button(tla!("Import Apply")).clicked() {
                state.spawn_ops(
                    "import_snapshot",
                    "import_snapshot",
                    json!({ "in_path": state.dir.snapshot_in_path, "dry_run": false }),
                );
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            for src in ["teams", "whatsapp", "generic"] {
                ui.selectable_value(&mut state.dir.webhook_source, src.to_string(), src);
            }
            let ls = ui.label(tla!("Sig:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.webhook_signature)
                    .desired_width(150.0)
                    .hint_text("sha256=... or HMAC ..."),
            )
            .labelled_by(ls.id);
            let lsec = ui.label(tla!("Secret:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.webhook_secret)
                    .password(true)
                    .desired_width(120.0),
            )
            .labelled_by(lsec.id);
        });
        ui.horizontal(|ui| {
            let lr = ui.label(tla!("Raw JSON:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.dir.webhook_raw_body).desired_width(340.0),
            )
            .labelled_by(lr.id);
            if ui.button(tla!("Ingest (Dry Run)")).clicked() {
                let mut args = json!({
                    "source": state.dir.webhook_source,
                    "raw_body": state.dir.webhook_raw_body,
                    "dry_run": true,
                });
                if !state.dir.webhook_signature.trim().is_empty() {
                    args["signature"] = json!(state.dir.webhook_signature.trim());
                }
                if !state.dir.webhook_secret.trim().is_empty() {
                    args["secret"] = json!(state.dir.webhook_secret.trim());
                }
                state.spawn_ops("ingest_webhook_dry", "ingest_webhook", args);
            }
        });
    });
}

fn parse_handles_csv(raw: &str) -> Map<String, Value> {
    let mut map = Map::new();
    for pair in raw.split(',') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let v = v.trim();
        if !k.is_empty() && !v.is_empty() {
            map.insert(k.to_string(), json!(v));
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use commscraft_core::{CommsConfig, CommsEngine};

    use super::*;
    use crate::skins::{palette_for_id, SkinId};

    #[test]
    fn headless_render_contacts_and_templates_tabs() {
        let rt = Arc::new(
            tokio::runtime::Runtime::new()
                .unwrap_or_else(|e| unreachable!("tokio runtime failed: {e}")),
        );
        let engine = Arc::new(
            CommsEngine::open_in_memory(CommsConfig::for_test(std::path::PathBuf::from(
                ":memory:",
            )))
            .unwrap_or_else(|e| unreachable!("engine failed: {e}")),
        );
        let mut state = AppState::new(engine, rt);
        let ctx = egui::Context::default();
        let pal = palette_for_id(SkinId::BattleConsole);

        for tab in [OutboxTab::Ledger, OutboxTab::Contacts, OutboxTab::Templates] {
            state.dir.tab = tab;
            let mut full = ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    crate::pages::outbox::show(ui, &mut state, pal);
                });
            });
            full.textures_delta.clear();
        }
    }
}
