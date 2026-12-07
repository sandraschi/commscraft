use crate::skins::{card_frame, Palette};
use crate::state::{AppState, Page};

pub fn show_command_palette(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    if !state.palette_open {
        return;
    }
    egui::Window::new("Command Palette (Ctrl+K)")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 64.0))
        .fixed_size(egui::vec2(460.0, 320.0))
        .show(ui.ctx(), |ui| {
            let lbl = ui.label("Filter commands or pages:");
            let resp = ui
                .add(
                    egui::TextEdit::singleline(&mut state.palette_query)
                        .hint_text("Type page or action (e.g. discord, digest, refresh)..."),
                )
                .labelled_by(lbl.id);
            resp.request_focus();
            ui.separator();

            let q = state.palette_query.trim().to_ascii_lowercase();
            card_frame(ui, pal, Some(pal.accent), |ui| {
                for &page in Page::ALL.iter() {
                    let label = format!("Go to: {}", page.label());
                    if (q.is_empty() || label.to_ascii_lowercase().contains(&q))
                        && ui.selectable_label(state.page == page, label).clicked()
                    {
                        state.page = page;
                        state.palette_open = false;
                        state.palette_query.clear();
                    }
                }
                ui.separator();
                if (q.is_empty() || "refresh status".contains(&q))
                    && ui.button("Action: Refresh Status & Store").clicked()
                {
                    state.refresh_local();
                    state.palette_open = false;
                    state.palette_query.clear();
                }
                if (q.is_empty() || "morning digest".contains(&q))
                    && ui
                        .button("Action: Dry-Run DevCraft Morning Digest")
                        .clicked()
                {
                    state.trigger_digest(true);
                    state.palette_open = false;
                    state.palette_query.clear();
                }
                if ui.button("Close [Esc]").clicked() {
                    state.palette_open = false;
                }
            });
        });
}
