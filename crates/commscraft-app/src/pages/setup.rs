//! Connect accounts and choose the local model, without editing a file.

use std::collections::HashMap;

use commscraft_core::secrets::{self, TokenSource, TOKENS};
use egui::RichText;
use serde_json::json;

use crate::skins::{card_frame, Palette};
use crate::state::{AppState, AsyncReply, Page};

#[derive(Default)]
pub struct SetupUi {
    /// Read once per change: asking the credential store on every frame would be slow.
    sources: Option<HashMap<&'static str, TokenSource>>,
    inputs: HashMap<&'static str, String>,
    note: Option<Result<String, String>>,
    models: Vec<String>,
    models_note: Option<String>,
    models_asked: bool,
}

impl AppState {
    pub fn on_setup_reply(&mut self, reply: &AsyncReply) -> bool {
        if reply.tag != "ai_models" {
            return false;
        }
        let p = &reply.payload;
        self.setup.models = serde_json::from_value(p["models"].clone()).unwrap_or_default();
        self.setup.models_note = p["error"].as_str().map(str::to_string);
        true
    }

    fn change_token(&mut self, key: &'static str, label: &str, value: Option<String>) {
        let done = match &value {
            Some(v) => secrets::store(key, v).map(|()| format!("{label} saved.")),
            None => secrets::remove(key).map(|_| format!("{label} removed.")),
        };
        self.setup.sources = None;
        self.setup.note = Some(match done {
            Ok(text) => match self.reload_engine() {
                Ok(()) => Ok(text),
                Err(e) => Err(format!("{text} Restart CommsCraft to use it: {e}")),
            },
            Err(e) => Err(e.to_string()),
        });
    }

    fn choose_model(&mut self, model: &str) {
        let saved = self
            .engine
            .store
            .set_setting(commscraft_core::llm::MODEL_SETTING, model);
        let done = saved.and_then(|()| self.reload_engine());
        self.setup.note = Some(match done {
            Ok(()) => Ok(format!("AI features now use {model}.")),
            Err(e) => Err(e.to_string()),
        });
    }
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    if state.setup.sources.is_none() {
        let all = TOKENS.iter().map(|t| (t.key, secrets::source(t.key)));
        state.setup.sources = Some(all.collect());
    }
    if !state.setup.models_asked {
        state.setup.models_asked = true;
        state.spawn_ops("ai_models", "ai_models", json!({}));
    }

    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.label(RichText::new("Connect accounts").strong());
        ui.label(
            RichText::new(
                "Tokens are kept in your system's credential store, not in a file or the database.",
            )
            .color(pal.muted),
        );
        for t in &TOKENS {
            token_row(ui, state, pal, t);
        }
        match &state.setup.note {
            Some(Ok(text)) => {
                ui.label(RichText::new(text).color(pal.ok));
            }
            Some(Err(text)) => {
                ui.label(RichText::new(text).color(pal.err));
            }
            None => {}
        }
        ui.horizontal(|ui| {
            ui.label("Then send your bot a message and say which account is yours:");
            if ui.button("My Accounts").clicked() {
                state.page = Page::Bridge;
            }
        });
    });
    ui.add_space(8.0);
    card_frame(ui, pal, Some(pal.accent), |ui| model_card(ui, state, pal));
}

fn token_row(ui: &mut egui::Ui, state: &mut AppState, pal: Palette, t: &secrets::Token) {
    let sources = state.setup.sources.as_ref();
    let source = sources
        .and_then(|s| s.get(t.key))
        .copied()
        .unwrap_or(TokenSource::Missing);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(t.label).strong());
        let (text, color) = match source {
            TokenSource::Environment => ("set by the environment or .env", pal.ok),
            TokenSource::Stored => ("saved", pal.ok),
            TokenSource::Missing => ("not set", pal.muted),
        };
        ui.label(RichText::new(text).color(color));
        if source == TokenSource::Stored && ui.small_button("Remove").clicked() {
            state.change_token(t.key, t.label, None);
        }
    });
    if source == TokenSource::Environment {
        return;
    }
    ui.horizontal(|ui| {
        let input = state.setup.inputs.entry(t.key).or_default();
        ui.add(
            egui::TextEdit::singleline(input)
                .password(true)
                .hint_text("paste the token")
                .desired_width(320.0),
        );
        let ready = !input.trim().is_empty();
        let save = ui.add_enabled(ready, egui::Button::new("Save"));
        if save.clicked() {
            let value = std::mem::take(input);
            state.change_token(t.key, t.label, Some(value));
        }
        ui.label(RichText::new(t.help).size(12.5).color(pal.muted));
    });
}

fn model_card(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    let current = state.engine.config.ollama_model.clone();
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("AI model").strong());
        egui::ComboBox::from_id_salt("ai_model")
            .selected_text(&current)
            .width(320.0)
            .show_ui(ui, |ui| {
                for m in &state.setup.models {
                    let cloud = commscraft_core::llm::is_cloud_model(m);
                    let text = if cloud {
                        format!("{m} (cloud)")
                    } else {
                        m.clone()
                    };
                    if ui.selectable_label(*m == current, text).clicked() {
                        picked = Some(m.clone());
                    }
                }
            });
        if ui.button("Reload list").clicked() {
            state.spawn_ops("ai_models", "ai_models", json!({}));
        }
    });
    if let Some(e) = &state.setup.models_note {
        ui.label(RichText::new(e).color(pal.err));
    } else if !state.setup.models.is_empty()
        && !commscraft_core::llm::is_installed(&current, &state.setup.models)
    {
        let text = format!("{current} is not installed, so AI features do not work. Pick another.");
        ui.label(RichText::new(text).color(pal.err));
    }
    if commscraft_core::llm::is_cloud_model(&current) {
        let text = "This model runs in the cloud: summaries send your messages there.";
        ui.label(RichText::new(text).color(pal.warn));
    }
    if let Some(m) = picked {
        state.choose_model(&m);
    }
}
