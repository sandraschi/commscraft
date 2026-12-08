#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

mod brand;
mod chat_dock;
mod help_center;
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
        let engine_arc = Arc::clone(&self.state.engine);
        let rt_arc = Arc::clone(&self.state.runtime);
        self.state.chat.poll(&engine_arc, &rt_arc);

        // Ctrl+K toggles command palette; Ctrl+J toggles Chat Dock; Ctrl+B toggles sidebar; F1 / Ctrl+/ opens shortcuts.
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::K)) {
            self.state.palette_open = !self.state.palette_open;
        }
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::J)) {
            self.state.chat.open = !self.state.chat.open;
        }
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::B)) {
            self.state.show_sidebar = !self.state.show_sidebar;
        }
        if ctx.input(|i| {
            i.key_pressed(egui::Key::F1)
                || ((i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::Slash))
        }) {
            self.state.help_dialog = Some(state::HelpDialog::Shortcuts);
        }
        if self.state.palette_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.state.palette_open = false;
        }

        let pal = palette_for(self.state.skin);

        egui::Panel::top("commscraft_topbar").show(ui, |ui| {
            menu::show_menu_bar(ui, &mut self.state);
            ui.separator();
            ui.horizontal(|ui| {
                brand::draw_brand_mark(ui, 22.0);
                ui.label(
                    egui::RichText::new(format!("CommsCraft v{APP_VERSION}"))
                        .strong()
                        .size(15.5),
                );
                ui.label(egui::RichText::new("/").color(pal.muted));
                ui.label(egui::RichText::new(self.state.page.label()).color(pal.accent));
                ui.separator();
                if ui.button("Command Palette [Ctrl+K]").clicked() {
                    self.state.palette_open = true;
                }
                if ui
                    .selectable_label(self.state.chat.open, "Chat [Ctrl+J]")
                    .clicked()
                {
                    self.state.chat.open = !self.state.chat.open;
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
                    ui.label(
                        egui::RichText::new(self.state.skin.label())
                            .size(12.5)
                            .color(pal.muted),
                    );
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

        if self.state.show_sidebar {
            egui::Panel::left("commscraft_nav")
                .resizable(false)
                .exact_size(214.0)
                .frame(
                    egui::Frame::new()
                        .fill(pal.rail)
                        .stroke(egui::Stroke::new(1.0, pal.border))
                        .inner_margin(egui::Margin::symmetric(10, 10)),
                )
                .show(ui, |ui| {
                    let groups: [(&str, &[Page]); 3] = [
                        (
                            "WORKSPACE",
                            &[
                                Page::Today,
                                Page::Outbox,
                                Page::Fleet,
                                Page::Bridge,
                                Page::AiBiz,
                            ],
                        ),
                        (
                            "CHANNELS",
                            &[Page::Discord, Page::Telegram, Page::Slack, Page::Social],
                        ),
                        ("SYSTEM", &[Page::Settings]),
                    ];
                    for (g_idx, (heading, pages)) in groups.iter().enumerate() {
                        if g_idx > 0 {
                            ui.add_space(8.0);
                        }
                        ui.label(
                            egui::RichText::new(*heading)
                                .size(11.0)
                                .strong()
                                .color(pal.muted),
                        );
                        ui.add_space(2.0);
                        for &page in *pages {
                            let active = self.state.page == page;
                            let fill = if active {
                                pal.accent_soft
                            } else {
                                egui::Color32::TRANSPARENT
                            };
                            let resp = egui::Frame::new()
                                .fill(fill)
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let icon_col = if active { pal.accent } else { pal.muted };
                                        brand::draw_page_icon(ui, page, icon_col);
                                        let txt = egui::RichText::new(page.label())
                                            .color(if active { pal.text } else { pal.muted });
                                        ui.label(if active { txt.strong() } else { txt });
                                    });
                                });
                            let click = ui.interact(
                                resp.response.rect,
                                ui.scope_id().with(("nav_item", page.label())),
                                egui::Sense::click(),
                            );
                            if active {
                                let r = resp.response.rect;
                                let pill = egui::Rect::from_min_max(
                                    r.left_top() + egui::vec2(0.0, 4.0),
                                    egui::pos2(r.left() + 3.0, r.bottom() - 4.0),
                                );
                                ui.painter().rect_filled(
                                    pill,
                                    egui::CornerRadius::same(2),
                                    pal.accent,
                                );
                            }
                            if click.clicked() {
                                self.state.page = page;
                            }
                        }
                    }
                    ui.add_space(12.0);
                    ui.separator();
                    let configured = self.state.adapters.iter().filter(|a| a.configured).count();
                    ui.label(
                        egui::RichText::new(format!(
                            "Adapters: {configured}/{} active",
                            self.state.adapters.len()
                        ))
                        .size(12.0)
                        .color(pal.muted),
                    );
                    ui.label(
                        egui::RichText::new("Zero HTTP sidecars | Email: emailops")
                            .size(11.5)
                            .color(pal.muted),
                    );
                });
        }

        let status_summary = json!({
            "version": APP_VERSION,
            "page": self.state.page.label(),
            "inbox_count": self.state.inbound.len(),
            "outbox_count": self.state.outbox.len(),
            "pending_approvals": self.state.approvals.iter().filter(|a| a.status == "pending").count(),
            "configured_adapters": self.state.adapters.iter().filter(|a| a.configured).map(|a| a.adapter.as_str()).collect::<Vec<_>>(),
        })
        .to_string();
        let selection_summary = json!({
            "active_page": self.state.page.label(),
            "discord_channel": self.state.discord_channel_id,
        })
        .to_string();

        self.state.chat.show(
            ui,
            pal,
            &engine_arc,
            &rt_arc,
            &status_summary,
            &selection_summary,
        );

        egui::CentralPanel::default().show(ui, |ui| {
            match self.state.page {
                Page::Today => pages::today::show(ui, &mut self.state, pal),
                Page::Outbox => pages::outbox::show(ui, &mut self.state, pal),
                Page::Fleet => pages::fleet::show(ui, &mut self.state, pal),
                Page::Bridge => pages::bridge::show(ui, &mut self.state, pal),
                Page::AiBiz => pages::ai_biz::show(ui, &mut self.state, pal),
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
            help_center::show_help_dialog(
                ui,
                &mut self.state.help_dialog,
                &mut self.state.help_tab,
                pal,
            );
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
            .with_icon(Arc::new(brand::window_icon_data()))
            .with_title(format!("CommsCraft v{APP_VERSION}")),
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
            ("brand.rs", include_str!("brand.rs")),
            ("chat_dock.rs", include_str!("chat_dock.rs")),
            ("help_center.rs", include_str!("help_center.rs")),
            ("menu.rs", include_str!("menu.rs")),
            ("skins.rs", include_str!("skins.rs")),
            ("palette.rs", include_str!("palette.rs")),
            ("state.rs", include_str!("state.rs")),
            ("ui_prefs.rs", include_str!("ui_prefs.rs")),
            ("pages/today.rs", include_str!("pages/today.rs")),
            ("pages/outbox.rs", include_str!("pages/outbox.rs")),
            ("pages/fleet.rs", include_str!("pages/fleet.rs")),
            ("pages/bridge.rs", include_str!("pages/bridge.rs")),
            ("pages/ai_biz.rs", include_str!("pages/ai_biz.rs")),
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

        for skin in skins::SkinKind::ALL {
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
                        Page::AiBiz => pages::ai_biz::show(ui, &mut state, pal),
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
        prefs.set_skin_kind(skins::SkinKind::WarmSand);
        assert_eq!(prefs.skin_kind(), skins::SkinKind::WarmSand);
    }

    #[test]
    fn window_icon_is_64x64_rgba_with_opaque_pixels() {
        let icon = brand::window_icon_data();
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        let opaque_pixels = icon
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 0)
            .count();
        assert!(opaque_pixels > 2000);
    }

    #[test]
    fn help_md_contains_all_seven_standard_sections_and_is_ascii() {
        let doc = help_center::HELP_MD_BODY;
        for section in [
            "## 1. Get Started",
            "## 2. Functions",
            "## 3. Usage (GUI, CLI & MCP)",
            "## 4. Tips & Tricks",
            "## 5. Common Pitfalls & Safety",
            "## 6. Planned Extensions",
            "## 7. Other Crafts",
        ] {
            assert!(doc.contains(section), "HELP.md missing section: {section}");
        }
        assert!(
            doc.is_ascii(),
            "HELP.md must be pure ASCII (no em-dashes or smart quotes)"
        );
    }

    #[test]
    fn headless_render_help_center_all_tabs_and_dialogs() {
        let ctx = egui::Context::default();
        let pal = palette_for(skins::SkinKind::SlateDark);
        let mut dialog = Some(state::HelpDialog::HelpCenter);
        let mut tab = help_center::HelpTab::GetStarted;

        for next_tab in help_center::HelpTab::ALL {
            tab = next_tab;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                help_center::show_help_dialog(ui, &mut dialog, &mut tab, pal);
            });
            assert!(!out.shapes.is_empty());
            out.textures_delta.clear();
        }
        for d in [
            state::HelpDialog::Shortcuts,
            state::HelpDialog::Licenses,
            state::HelpDialog::About,
        ] {
            dialog = Some(d);
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                help_center::show_help_dialog(ui, &mut dialog, &mut tab, pal);
            });
            assert!(!out.shapes.is_empty());
            out.textures_delta.clear();
        }
    }
}
