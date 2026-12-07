#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

mod menu;
mod pages;
mod palette;
mod skins;
mod state;
mod ui_prefs;

use std::process::ExitCode;
use std::sync::Arc;

use commscraft_core::{CommsConfig, CommsEngine, APP_VERSION};
use serde_json::json;

use crate::skins::{apply_skin, handle_zoom, palette_for, theme_toggle_button};
use crate::state::{AppState, Page};

struct CommsCraftApp {
    state: AppState,
    initialized: bool,
}

impl CommsCraftApp {
    fn new(engine: Arc<CommsEngine>, runtime: Arc<tokio::runtime::Runtime>) -> Self {
        Self {
            state: AppState::new(engine, runtime),
            initialized: false,
        }
    }
}

impl eframe::App for CommsCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.initialized {
            apply_skin(&ctx, self.state.skin);
            ctx.set_zoom_factor(self.state.prefs.zoom_factor);
            self.initialized = true;
        }
        handle_zoom(&ctx);
        self.state.poll_replies();

        // Ctrl+K toggles command palette; Esc closes it.
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::K)) {
            self.state.palette_open = !self.state.palette_open;
        }
        if self.state.palette_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.state.palette_open = false;
        }

        let pal = palette_for(self.state.skin);

        egui::Panel::top("commscraft_topbar").show(ui, |ui| {
            menu::show_menu_bar(ui, &mut self.state);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("commscraft v{APP_VERSION}")).strong());
                ui.separator();
                if ui.button("Command Palette [Ctrl+K]").clicked() {
                    self.state.palette_open = true;
                }
                if ui.button("Refresh").clicked() {
                    self.state.refresh_local();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme_toggle_button(ui, &mut self.state.skin) {
                        self.state.save_prefs(ctx.zoom_factor());
                    }
                    let zoom_pct = (ctx.zoom_factor() * 100.0).round() as i32;
                    if ui
                        .button(format!("{zoom_pct}%"))
                        .on_hover_text("Click to reset zoom to 100%")
                        .clicked()
                    {
                        ctx.set_zoom_factor(1.0);
                        self.state.save_prefs(1.0);
                    }
                });
            });
        });

        egui::Panel::bottom("commscraft_statusbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.state.status_line);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Inbox: {} | Outbox: {} | Approvals: {}",
                            self.state.inbound.len(),
                            self.state.outbox.len(),
                            self.state.approvals.len()
                        ))
                        .color(pal.muted),
                    );
                });
            });
        });

        egui::Panel::left("commscraft_nav")
            .resizable(false)
            .exact_size(196.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                for page in Page::ALL {
                    if ui
                        .selectable_label(self.state.page == page, page.label())
                        .clicked()
                    {
                        self.state.page = page;
                    }
                }
                ui.separator();
                ui.label(egui::RichText::new("Zero HTTP sidecars").color(pal.muted));
                ui.label(egui::RichText::new("Email: emailops").color(pal.muted));
            });

        egui::CentralPanel::default().show(ui, |ui| {
            match self.state.page {
                Page::Today => pages::today::show(ui, &mut self.state, pal),
                Page::Outbox => pages::outbox::show(ui, &mut self.state, pal),
                Page::Fleet => pages::fleet::show(ui, &mut self.state, pal),
                Page::Bridge => pages::bridge::show(ui, &mut self.state, pal),
                Page::Discord => pages::discord::show(ui, &mut self.state, pal),
                Page::Telegram => pages::channels::show_telegram(ui, &mut self.state, pal),
                Page::Slack => pages::channels::show_slack(ui, &mut self.state, pal),
                Page::Social => pages::social::show(ui, &mut self.state, pal),
                Page::Settings => pages::settings::show(ui, &mut self.state, pal),
            }

            if !self.state.last_json.is_empty() {
                ui.separator();
                ui.collapsing("Last Response JSON", |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("last_json_scroll")
                        .max_height(140.0)
                        .show(ui, |ui| {
                            ui.monospace(&self.state.last_json);
                        });
                });
            }

            palette::show_command_palette(ui, &mut self.state, pal);
            menu::show_help_dialog(ui, &mut self.state);
        });
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let smoke = args.iter().any(|a| a == "--smoke");

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => Arc::new(rt),
        Err(err) => {
            eprintln!("failed to create tokio runtime: {err}");
            return ExitCode::FAILURE;
        }
    };

    let cfg = CommsConfig::load();
    let engine = match CommsEngine::open(cfg) {
        Ok(e) => Arc::new(e),
        Err(err) => {
            eprintln!("failed to open commscraft engine: {err}");
            return ExitCode::FAILURE;
        }
    };

    if smoke {
        let status = runtime.block_on(engine.dispatch_ops("status", &json!({})));
        let ok = status.get("success").and_then(serde_json::Value::as_bool) == Some(true);
        println!(
            "commscraft-app smoke: ok={ok} version={APP_VERSION} pages={}",
            Page::ALL.len()
        );
        return if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([920.0, 620.0])
            .with_title(format!("commscraft v{APP_VERSION}")),
        ..Default::default()
    };

    match eframe::run_native(
        "commscraft",
        options,
        Box::new(move |_cc| Ok(Box::new(CommsCraftApp::new(engine, runtime)))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("eframe launch failed: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Tofu glyph guard: ensure UI source files contain only pure ASCII (zero broken Unicode boxes).
    #[test]
    fn glyph_allowlist_no_tofu_chars_in_ui_sources() {
        let files = [
            ("main.rs", include_str!("main.rs")),
            ("menu.rs", include_str!("menu.rs")),
            ("skins.rs", include_str!("skins.rs")),
            ("palette.rs", include_str!("palette.rs")),
            ("state.rs", include_str!("state.rs")),
            ("ui_prefs.rs", include_str!("ui_prefs.rs")),
            ("pages/today.rs", include_str!("pages/today.rs")),
            ("pages/outbox.rs", include_str!("pages/outbox.rs")),
            ("pages/fleet.rs", include_str!("pages/fleet.rs")),
            ("pages/bridge.rs", include_str!("pages/bridge.rs")),
            ("pages/discord.rs", include_str!("pages/discord.rs")),
            ("pages/channels.rs", include_str!("pages/channels.rs")),
            ("pages/social.rs", include_str!("pages/social.rs")),
            ("pages/settings.rs", include_str!("pages/settings.rs")),
        ];
        for (name, src) in files {
            for (line_idx, line) in src.lines().enumerate() {
                for ch in line.chars() {
                    assert!(
                        ch.is_ascii(),
                        "non-ASCII glyph U+{:04X} found in {name}:{}",
                        ch as u32,
                        line_idx + 1
                    );
                }
            }
        }
    }

    #[test]
    fn in_process_parity_matches_l1_dispatch() {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        let Ok(engine) =
            CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))
        else {
            return;
        };
        let res = rt.block_on(engine.dispatch_ops("status", &json!({})));
        assert_eq!(res["success"], json!(true));
        assert_eq!(res["version"], json!(APP_VERSION));
    }

    #[test]
    fn light_and_dark_skins_have_high_contrast() {
        for skin in skins::SkinKind::ALL {
            let p = palette_for(skin);
            let bg_luma = (u32::from(p.bg.r()) + u32::from(p.bg.g()) + u32::from(p.bg.b())) / 3;
            let txt_luma =
                (u32::from(p.text.r()) + u32::from(p.text.g()) + u32::from(p.text.b())) / 3;
            let diff = bg_luma.abs_diff(txt_luma);
            assert!(
                diff >= 180,
                "skin {:?} contrast too low: bg={bg_luma} text={txt_luma}",
                skin
            );
        }
    }

    #[test]
    fn headless_render_all_nine_pages_dark_and_light() {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        let Ok(engine) =
            CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))
        else {
            return;
        };
        let _ = engine.store.store_inbound(
            commscraft_core::AdapterKind::Discord,
            "100",
            "u1",
            "sandra",
            "hello telemetry",
            7,
        );
        let mut state = AppState::new(Arc::new(engine), Arc::new(rt));
        let ctx = egui::Context::default();

        for skin in [skins::SkinKind::SlateDark, skins::SkinKind::CrispLight] {
            state.skin = skin;
            apply_skin(&ctx, skin);
            let pal = palette_for(skin);
            for page in Page::ALL {
                state.page = page;
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 820.0),
                    )),
                    ..Default::default()
                };
                let mut full_output = ctx.run_ui(input, |ui| {
                    egui::Panel::top("t").show(ui, |ui| menu::show_menu_bar(ui, &mut state));
                    egui::CentralPanel::default().show(ui, |ui| match state.page {
                        Page::Today => pages::today::show(ui, &mut state, pal),
                        Page::Outbox => pages::outbox::show(ui, &mut state, pal),
                        Page::Fleet => pages::fleet::show(ui, &mut state, pal),
                        Page::Bridge => pages::bridge::show(ui, &mut state, pal),
                        Page::Discord => pages::discord::show(ui, &mut state, pal),
                        Page::Telegram => pages::channels::show_telegram(ui, &mut state, pal),
                        Page::Slack => pages::channels::show_slack(ui, &mut state, pal),
                        Page::Social => pages::social::show(ui, &mut state, pal),
                        Page::Settings => pages::settings::show(ui, &mut state, pal),
                    });
                });
                assert!(!full_output.shapes.is_empty());
                full_output.textures_delta.clear();
            }
        }
    }

    #[test]
    fn ui_prefs_skin_mapping_and_defaults() {
        let mut prefs = ui_prefs::UiPrefs::default();
        assert_eq!(prefs.skin_kind(), skins::SkinKind::SlateDark);
        prefs.set_skin_kind(skins::SkinKind::CrispLight);
        assert_eq!(prefs.skin_kind(), skins::SkinKind::CrispLight);
        prefs.set_skin_kind(skins::SkinKind::MidnightIndigo);
        assert_eq!(prefs.skin_kind(), skins::SkinKind::MidnightIndigo);
    }
}
