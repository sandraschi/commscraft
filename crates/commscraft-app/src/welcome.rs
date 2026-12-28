//! The welcome screen: one line of identity, three starter cards, three readiness pills.
//!
//! Follows CRAFT_WELCOME_SCREEN_STANDARD: colours come from the active skin, every pill reports
//! what the app knows right now, and the choice "show on startup" is remembered.

use std::path::PathBuf;

use commscraft_core::APP_VERSION;
use egui::{Color32, CornerRadius, RichText, Stroke, Vec2};

use crate::brand;
use crate::help_center::HelpTab;
use crate::i18n;
use crate::skins::{card_frame, status_dot, Palette};
use crate::state::{AppState, Page};

const HIDE_FLAG: &str = "welcome_hide.flag";

#[derive(Default)]
pub struct Welcome {
    pub open: bool,
    hidden_on_startup: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Connect,
    Chats,
    Call,
    Help,
    Enter,
}

/// What the pills report.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Readiness {
    accounts: usize,
    model: String,
    store_ok: bool,
}

impl Readiness {
    fn of(state: &AppState) -> Self {
        Self {
            accounts: state.adapters.iter().filter(|a| a.configured).count(),
            // The built-in default counts as not chosen: nobody checked that it is there.
            model: state
                .engine
                .store
                .get_setting(commscraft_core::llm::MODEL_SETTING)
                .ok()
                .flatten()
                .or_else(|| std::env::var("OLLAMA_MODEL").ok())
                .unwrap_or_default()
                .trim()
                .to_string(),
            store_ok: state.engine.store.get_setting("welcome_check").is_ok(),
        }
    }

    fn pills(&self) -> [(String, bool); 3] {
        let accounts = if self.accounts == 0 {
            (tla!("No account connected"), false)
        } else {
            let n = i64::try_from(self.accounts).unwrap_or(i64::MAX);
            let one = "{n} account connected";
            (i18n::plural(one, "{n} accounts connected", n), true)
        };
        let model = if self.model.is_empty() {
            (tla!("AI: no model chosen"), false)
        } else {
            (tlf!("AI model: {model}", "model" => &self.model), true)
        };
        let store = if self.store_ok {
            (tla!("Message store open"), true)
        } else {
            (tla!("Message store not readable"), false)
        };
        [accounts, model, store]
    }
}

impl Welcome {
    /// Called once at start of the real window; smoke runs and tests never open it.
    pub fn at_startup(&mut self) {
        self.hidden_on_startup = flag_path().is_some_and(|p| p.exists());
        self.open = !self.hidden_on_startup;
    }

    fn set_show_on_startup(&mut self, show: bool) {
        self.hidden_on_startup = !show;
        let Some(path) = flag_path() else {
            return;
        };
        if show {
            let _ = std::fs::remove_file(path);
        } else {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, b"hide");
        }
    }
}

/// Tests neither read nor write the choice of the person at this computer.
fn flag_path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    commscraft_core::config::app_data_dir().map(|d| d.join(HIDE_FLAG))
}

pub fn show(ctx: &egui::Context, state: &mut AppState, pal: Palette) {
    if !state.welcome.open {
        return;
    }
    let mut action = None;
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        action = Some(Action::Enter);
    }
    let screen = ctx.content_rect();
    let dim = if !state.skin.palette().is_light {
        170
    } else {
        110
    };
    egui::Area::new(egui::Id::unique("commscraft_welcome_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(dim));
        });

    let pills = Readiness::of(state).pills();
    let mut show_again = !state.welcome.hidden_on_startup;
    let shown = egui::Window::new("commscraft_welcome")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(780.0, 440.0))
        .frame(
            egui::Frame::new()
                .corner_radius(10.0)
                .fill(pal.bg)
                .stroke(Stroke::new(1.2, pal.border))
                .inner_margin(egui::Margin::same(26)),
        )
        .show(ctx, |ui| {
            identity(ui, pal);
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(12.0);
            if let Some(a) = cards(ui, pal) {
                action = Some(a);
            }
            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                for (text, ok) in &pills {
                    pill(ui, pal, text, *ok);
                }
            });
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(6.0);
            if let Some(a) = footer(ui, &mut show_again) {
                action = Some(a);
            }
        });
    if let Some(window) = shown {
        ctx.move_to_top(window.response.layer_id);
    }
    if show_again == state.welcome.hidden_on_startup {
        state.welcome.set_show_on_startup(show_again);
    }
    if let Some(action) = action {
        state.welcome.open = false;
        match action {
            Action::Connect => state.page = Page::Settings,
            Action::Chats => state.page = Page::Chats,
            Action::Call => state.page = Page::Calls,
            Action::Help => state.open_help_tab(HelpTab::GetStarted),
            Action::Enter => {}
        }
    }
}

fn identity(ui: &mut egui::Ui, pal: Palette) {
    ui.horizontal(|ui| {
        brand::draw_brand_mark(ui, 60.0, pal);
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(format!("CommsCraft v{APP_VERSION}"))
                    .size(24.0)
                    .strong()
                    .color(pal.text),
            );
            let what =
                tla!("Your chats, notifications and calls in one place, on your own computer.");
            ui.label(RichText::new(what).size(14.5).color(pal.muted));
        });
    });
}

fn cards(ui: &mut egui::Ui, pal: Palette) -> Option<Action> {
    let mut action = None;
    let starters = [
        (
            tla!("1. Connect an account"),
            tla!("Telegram, Discord or Slack. Paste the bot token once; it is kept in your system's credential store."),
            tla!("Connect an account"),
            Action::Connect,
        ),
        (
            tla!("2. Read and reply"),
            tla!("All conversations in one list, with unread counts. Needs a connected account."),
            tla!("Open chats"),
            Action::Chats,
        ),
        (
            tla!("3. Start a call"),
            tla!("Sound, video and screen sharing; others can join in a browser. Needs a meeting server."),
            tla!("Open calls"),
            Action::Call,
        ),
    ];
    ui.columns(3, |cols| {
        for (col, (title, text, button, on_click)) in cols.iter_mut().zip(starters) {
            card_frame(col, pal, Some(pal.accent), |ui| {
                ui.set_min_size(Vec2::new(ui.available_width(), 130.0));
                // Columns stretch their lines; text is easier to read without that.
                ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    ui.label(RichText::new(title).size(15.5).strong().color(pal.text));
                    ui.add_space(4.0);
                    ui.label(RichText::new(text).size(13.0).color(pal.muted));
                    ui.add_space(10.0);
                    if ui.button(button).clicked() {
                        action = Some(on_click);
                    }
                });
            });
        }
    });
    action
}

fn footer(ui: &mut egui::Ui, show_again: &mut bool) -> Option<Action> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.checkbox(show_again, tla!("Show this welcome screen on startup"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(RichText::new(tla!("Enter CommsCraft")).strong())
                .clicked()
            {
                action = Some(Action::Enter);
            }
            if ui.button(tla!("Help")).clicked() {
                action = Some(Action::Help);
            }
        });
    });
    action
}

fn pill(ui: &mut egui::Ui, pal: Palette, text: &str, ok: bool) {
    let color = if ok { pal.ok } else { pal.warn };
    egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, color))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                status_dot(ui, color);
                ui.label(RichText::new(text).size(12.5).color(pal.text));
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pills_say_what_is_missing_and_what_is_there() {
        let mut r = Readiness {
            accounts: 0,
            model: String::new(),
            store_ok: false,
        };
        assert!(r.pills().iter().all(|(_, ok)| !ok));
        r = Readiness {
            accounts: 2,
            model: "gemma3:12b".to_string(),
            store_ok: true,
        };
        let pills = r.pills();
        assert!(pills.iter().all(|(_, ok)| *ok));
        assert!(pills[0].0.contains('2'));
        assert!(pills[1].0.contains("gemma3:12b"));
    }

    #[test]
    fn every_skin_is_readable() {
        use craft_biz_ui::theme::contrast;
        let mut poor = Vec::new();
        for skin in crate::skins::SkinId::ALL {
            let p = crate::skins::palette_for_id(skin);
            for (what, a, b, least) in [
                ("text on card", p.text, p.card, 4.5),
                ("text on page", p.text, p.bg, 4.5),
                ("muted on card", p.muted, p.card, 4.5),
                ("muted on page", p.muted, p.bg, 4.5),
                ("ok on card", p.ok, p.card, 3.0),
                ("warning on card", p.warn, p.card, 3.0),
                ("error on card", p.err, p.card, 3.0),
            ] {
                let c = contrast(a, b);
                if c < least {
                    poor.push(format!("{}: {what} {c:.1}", skin.label()));
                }
            }
        }
        assert!(poor.is_empty(), "{poor:#?}");
    }

    #[test]
    fn it_stays_closed_until_the_window_starts() {
        assert!(!Welcome::default().open);
    }
}
