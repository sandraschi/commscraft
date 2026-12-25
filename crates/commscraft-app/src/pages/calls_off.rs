//! Calls on systems where the meeting code does not run yet (macOS). See `calls.rs`.

use crate::skins::Palette;
use crate::state::AppState;

#[derive(Default)]
pub struct Calls {}

impl Calls {
    pub fn active(&self) -> bool {
        false
    }

    pub fn pump(&mut self, _ctx: &egui::Context) {}
}

pub fn show(ui: &mut egui::Ui, _state: &mut AppState, pal: Palette) {
    ui.heading(tla!("Calls"));
    ui.label(egui::RichText::new(tla!("Not available on this system yet.")).color(pal.muted));
}
