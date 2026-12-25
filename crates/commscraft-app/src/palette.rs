use crate::skins::{card_frame, Palette};
use crate::state::{AppState, Page};

pub fn show_command_palette(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    if !state.palette_open {
        return;
    }
    egui::Window::new(tla!("Command Palette (Ctrl+K)"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 64.0))
        .fixed_size(egui::vec2(460.0, 320.0))
        .show(ui.ctx(), |ui| {
            let lbl = ui.label(tla!("Filter commands or pages:"));
            let resp = ui
                .add(
                    egui::TextEdit::singleline(&mut state.palette_query).hint_text(tla!(
                        "Type page or action (e.g. discord, digest, refresh)..."
                    )),
                )
                .labelled_by(lbl.id);
            resp.request_focus();
            ui.separator();

            let q = state.palette_query.trim().to_ascii_lowercase();
            card_frame(ui, pal, Some(pal.accent), |ui| {
                for &page in Page::ALL.iter() {
                    let label = tlf!("Go to: {page}", "page" => page.title());
                    if (q.is_empty() || label.to_ascii_lowercase().contains(&q))
                        && ui.selectable_label(state.page == page, label).clicked()
                    {
                        state.page = page;
                        state.palette_open = false;
                        state.palette_query.clear();
                    }
                }
                if (q.is_empty() || "welcome screen".contains(&q))
                    && ui.button(tla!("Action: Show the Welcome Screen")).clicked()
                {
                    state.welcome.open = true;
                    state.palette_open = false;
                    state.palette_query.clear();
                }
                ui.separator();
                if (q.is_empty() || "refresh status".contains(&q))
                    && ui.button(tla!("Action: Refresh Status & Store")).clicked()
                {
                    state.refresh_local();
                    state.palette_open = false;
                    state.palette_query.clear();
                }
                if (q.is_empty() || "morning digest".contains(&q))
                    && ui
                        .button(tla!("Action: Dry-Run DevCraft Morning Digest"))
                        .clicked()
                {
                    state.trigger_digest(true);
                    state.palette_open = false;
                    state.palette_query.clear();
                }
                if ui.button(tla!("Close [Esc]")).clicked() {
                    state.palette_open = false;
                }
            });
        });
}
