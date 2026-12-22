use crate::brand::adapter_pill;
use crate::skins::{apply_skin, card_frame, status_dot, Palette, SkinKind};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading("Adapters & Settings");
    ui.add_space(8.0);
    egui::ScrollArea::vertical()
        .id_salt("settings_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            super::setup::show(ui, state, pal);
            ui.add_space(8.0);
            show_rest(ui, state, pal);
        });
}

fn show_rest(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.label(egui::RichText::new("Appearance & Zoom").strong());
        ui.horizontal(|ui| {
            for skin in SkinKind::ALL {
                if ui
                    .selectable_label(state.skin == skin, skin.label())
                    .clicked()
                {
                    state.skin = skin;
                    apply_skin(ui.ctx(), skin);
                }
            }
            ui.separator();
            let zoom_pct = (ui.ctx().zoom_factor() * 100.0).round() as i32;
            ui.label(format!("Zoom: {zoom_pct}% (Ctrl + MouseWheel)"));
            if ui.button("Reset 100%").clicked() {
                ui.ctx().set_zoom_factor(1.0);
            }
        });
    });

    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.ok), |ui| {
        ui.label(egui::RichText::new("Adapter Capability & Credential Matrix").strong());
        ui.add_space(4.0);
        for h in &state.adapters {
            ui.horizontal(|ui| {
                let dot_color = if h.configured {
                    pal.ok
                } else if h.status == "Implemented" {
                    pal.warn
                } else {
                    pal.muted
                };
                status_dot(ui, dot_color);
                adapter_pill(ui, h.adapter);
                ui.label(format!("[{} | {}]", h.tier, h.status));
                ui.label(egui::RichText::new(&h.detail).color(pal.muted));
            });
        }
    });

    ui.add_space(8.0);

    card_frame(ui, pal, None, |ui| {
        ui.label(egui::RichText::new("Local Store & Integrations").strong());
        ui.label(format!(
            "SQLite WAL DB: {}",
            state.engine.config.db_path.display()
        ));
        ui.label(format!(
            "Inbound TTL: {} days",
            state.engine.config.retention_days
        ));
        ui.label(format!(
            "Memops REST URL: {}",
            state.engine.config.memops_url
        ));
        ui.label(format!(
            "Ollama LLM: {} ({})",
            state.engine.config.ollama_base_url, state.engine.config.ollama_model
        ));
        ui.label(format!(
            "DevCraft Binary: {}",
            state
                .engine
                .config
                .devcraft_bin
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "(not found - set DEVCRAFT_MCP_BIN)".to_string())
        ));
    });
}
