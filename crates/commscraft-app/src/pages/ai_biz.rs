use commscraft_core::llm::LlmProvider;
use serde_json::json;

use crate::skins::{card_frame, Palette};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading(tla!("AI Workflows & Craft-Biz Integration"));
    ui.label(
        egui::RichText::new(
            tla!("Local-first LLM workflows (Ollama / LM Studio) and SMBCraft / Craft-Biz event routing."),
        )
        .color(pal.muted),
    );
    ui.add_space(8.0);

    egui::ScrollArea::vertical()
        .id_salt("ai_biz_scroll")
        .show(ui, |ui| {
            card_frame(ui, pal, Some(pal.accent), |ui| {
                ui.label(egui::RichText::new(tla!("Local LLM & Chat Dock Settings")).strong());
                ui.horizontal(|ui| {
                    for prov in [
                        LlmProvider::Ollama,
                        LlmProvider::LmStudio,
                        LlmProvider::OpenAiCompat,
                    ] {
                        if ui
                            .selectable_label(state.chat.settings.provider == prov, prov.label())
                            .clicked()
                        {
                            state.chat.set_provider(prov);
                        }
                    }
                    if ui.button(tla!("Toggle Chat Dock [Ctrl+J]")).clicked() {
                        state.chat.open = !state.chat.open;
                    }
                });
                ui.horizontal(|ui| {
                    let u_lbl = ui.label(tla!("Base URL:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.chat.settings.base_url)
                            .hint_text("http://127.0.0.1:11434/v1"),
                    )
                    .labelled_by(u_lbl.id);
                    let m_lbl = ui.label(tla!("Model:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.chat.settings.model)
                            .hint_text("llama3.2"),
                    )
                    .labelled_by(m_lbl.id);
                });
            });

            ui.add_space(8.0);

            card_frame(ui, pal, Some(pal.ok), |ui| {
                ui.label(egui::RichText::new(tla!("AI Comms Workflows (Local-First)")).strong());
                ui.horizontal(|ui| {
                    if ui.button(tla!("AI Triage Inbox")).clicked() {
                        state.spawn_ops(
                            "ai_triage_inbox",
                            "ai_triage_inbox",
                            json!({ "limit": 20 }),
                        );
                    }
                    if ui.button(tla!("AI Daily Briefing")).clicked() {
                        state.spawn_ops("ai_daily_briefing", "ai_daily_briefing", json!({}));
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let c_lbl = ui.label(tla!("Reply Context:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.ai_reply_context)
                            .hint_text(tla!("Paste message or thread snippet...")),
                    )
                    .labelled_by(c_lbl.id);
                });
                ui.horizontal(|ui| {
                    let i_lbl = ui.label(tla!("Instruction:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.ai_reply_instruction)
                            .hint_text(tla!("e.g. Confirm delivery for Friday")),
                    )
                    .labelled_by(i_lbl.id);
                    let t_lbl = ui.label(tla!("Tone:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.ai_reply_tone)
                            .hint_text("concise | formal | friendly"),
                    )
                    .labelled_by(t_lbl.id);
                    if ui.button(tla!("Draft Reply")).clicked() {
                        state.spawn_ops(
                            "ai_draft_reply",
                            "ai_draft_reply",
                            json!({
                                "context": state.ai_reply_context,
                                "instruction": state.ai_reply_instruction,
                                "tone": state.ai_reply_tone,
                            }),
                        );
                    }
                });
            });

            ui.add_space(8.0);

            card_frame(ui, pal, Some(pal.warn), |ui| {
                ui.label(egui::RichText::new(tla!("Craft-Biz / SMBCraft Bridge")).strong());
                ui.horizontal(|ui| {
                    if ui.button(tla!("SMB Summary")).clicked() {
                        state.spawn_ops("biz_status", "biz_status", json!({}));
                    }
                    if ui.button(tla!("List Invoices")).clicked() {
                        state.spawn_ops("biz_invoices", "biz_invoices", json!({}));
                    }
                    if ui.button(tla!("List SMB Tasks")).clicked() {
                        state.spawn_ops("biz_tasks", "biz_tasks", json!({}));
                    }
                });
                ui.separator();
                ui.label(tla!(
                    "Route Craft-Biz Event -> Universal Fleet Notify Bus (topic:biz):"
                ));
                ui.horizontal(|ui| {
                    let k_lbl = ui.label(tla!("Event Kind:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.biz_event_kind)
                            .hint_text("invoice_overdue | contract_signed | expense_flagged"),
                    )
                    .labelled_by(k_lbl.id);
                    let e_lbl = ui.label(tla!("Entity ID:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.biz_entity_id)
                            .hint_text("INV-2026-042"),
                    )
                    .labelled_by(e_lbl.id);
                });
                ui.horizontal(|ui| {
                    let t_lbl = ui.label(tla!("Title:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.biz_title)
                            .hint_text(tla!("Invoice overdue 14 days")),
                    )
                    .labelled_by(t_lbl.id);
                    let s_lbl = ui.label(tla!("Summary:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.biz_summary)
                            .hint_text("Client Acme GmbH, EUR 1200"),
                    )
                    .labelled_by(s_lbl.id);
                    if ui.button(tla!("Route (Dry Run)")).clicked() {
                        state.spawn_ops(
                            "biz_notify_dry",
                            "biz_notify_event",
                            json!({
                                "event_kind": state.biz_event_kind,
                                "entity_id": state.biz_entity_id,
                                "title": state.biz_title,
                                "body": state.biz_summary,
                                "channel_id": state.notify_channel,
                                "dry_run": true,
                            }),
                        );
                    }
                    if ui.button(tla!("Send Event")).clicked() {
                        state.spawn_ops(
                            "biz_notify_event",
                            "biz_notify_event",
                            json!({
                                "event_kind": state.biz_event_kind,
                                "entity_id": state.biz_entity_id,
                                "title": state.biz_title,
                                "body": state.biz_summary,
                                "channel_id": state.notify_channel,
                                "dry_run": false,
                            }),
                        );
                    }
                });
            });
        });
}
