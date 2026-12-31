#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

#[macro_use]
mod i18n;

mod brand;
mod chat_dock;
mod desktop;
mod help_center;
mod live;
mod menu;
mod pages;
mod palette;
mod skins;
mod state;
mod ui_prefs;
mod welcome;

use std::process::ExitCode;
use std::sync::Arc;

use commscraft_core::{CommsConfig, CommsEngine, APP_VERSION};
use craft_biz_ui::i18n::locale_selector;
use serde_json::json;

use crate::skins::{handle_zoom, palette_from_skin};
use crate::state::{AppState, Page};

struct CommsCraftApp {
    state: AppState,
    initialized: bool,
}

impl CommsCraftApp {
    fn new(
        engine: Arc<CommsEngine>,
        runtime: Arc<tokio::runtime::Runtime>,
        ctx: egui::Context,
    ) -> Self {
        craft_biz_ui::theme::install_fonts(&ctx);
        let mut state = AppState::new(engine, runtime);
        state.go_live(ctx);
        let initial_lang = if state.prefs.language.is_empty() {
            state.locale.locale.code().to_string()
        } else {
            state.prefs.language.clone()
        };
        i18n::set_active(&initial_lang);
        state.welcome.at_startup();
        Self {
            state,
            initialized: false,
        }
    }
}

impl eframe::App for CommsCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        i18n::set_active(self.state.locale.locale.code());
        self.state.skin.apply_to_ctx(&ctx);
        if !self.initialized {
            ctx.set_zoom_factor(self.state.prefs.zoom_factor);
            self.initialized = true;
        }
        handle_zoom(&ctx);
        let focused = ctx.input(|i| i.focused);
        self.state.poll_replies(focused);
        self.state.calls.pump(&ctx);
        let engine_arc = Arc::clone(&self.state.engine);
        let rt_arc = Arc::clone(&self.state.runtime);
        self.state.chat.poll(&engine_arc, &rt_arc);
        if self.state.skin.backdrop.animated() {
            ctx.request_repaint();
        }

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
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Comma)) {
            self.state.page = Page::Settings;
        }
        if self.state.palette_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.state.palette_open = false;
        }

        let skin_pal = self.state.skin.palette();
        let pal = palette_from_skin(&skin_pal);
        let time_sec = ctx.input(|i| i.time) as f32;

        egui::Panel::top("commscraft_topbar").show(ui, |ui| {
            menu::show_menu_bar(ui, &mut self.state);
            ui.separator();
            ui.horizontal(|ui| {
                brand::draw_brand_mark(ui, 22.0, pal);
                ui.label(
                    egui::RichText::new(format!("CommsCraft v{APP_VERSION}"))
                        .strong()
                        .size(15.5),
                );
                ui.label(egui::RichText::new("/").color(pal.muted));
                ui.label(egui::RichText::new(self.state.page.title()).color(pal.accent));
                ui.separator();
                if ui.button(tla!("Command Palette [Ctrl+K]")).clicked() {
                    self.state.palette_open = true;
                }
                if ui
                    .selectable_label(self.state.chat.open, tla!("Chat [Ctrl+J]"))
                    .clicked()
                {
                    self.state.chat.open = !self.state.chat.open;
                }
                if ui.button(tla!("Refresh")).clicked() {
                    self.state.refresh_local();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if locale_selector(ui, "commscraft_top_locale", &mut self.state.locale.locale) {
                        let code = self.state.locale.locale.code();
                        self.state.choose_language(code);
                    }
                    skins::skin_toolbar_controls(ui, &mut self.state.skin);
                    let zoom_pct = (ctx.zoom_factor() * 100.0).round() as i32;
                    if ui
                        .button(format!("{zoom_pct}%"))
                        .on_hover_text(tla!("Click to reset zoom to 100%"))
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
                        egui::RichText::new(tlf!("Inbox: {inbox} | Outbox: {outbox} | Approvals: {approvals}", "inbox" => self.state.inbound.len(), "outbox" => self.state.outbox.len(), "approvals" => self.state.approvals.len()))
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
                        ("Messages", &[Page::Chats, Page::Calls, Page::Needs]),
                        (
                            "Admin",
                            &[
                                Page::Today,
                                Page::Outbox,
                                Page::Fleet,
                                Page::Bridge,
                                Page::AiBiz,
                                Page::Settings,
                            ],
                        ),
                        (
                            "Platform tools",
                            &[Page::Discord, Page::Telegram, Page::Slack, Page::Social],
                        ),
                    ];
                    for (g_idx, (heading, pages)) in groups.iter().enumerate() {
                        if g_idx > 0 {
                            ui.add_space(8.0);
                        }
                        ui.label(
                            egui::RichText::new(i18n::text(heading).to_uppercase())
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
                                        let waiting = match page {
                                            Page::Chats => self.state.chats.unread(),
                                            Page::Needs => self.state.needs.count() as i64,
                                            _ => 0,
                                        };
                                        let label =
                                            if page == Page::Calls && self.state.calls.active() {
                                                tlf!("{page} (on)", "page" => page.title())
                                            } else if waiting > 0 {
                                                format!("{} ({waiting})", page.title())
                                            } else {
                                                page.title()
                                            };
                                        let txt = egui::RichText::new(label).color(if active {
                                            pal.text
                                        } else {
                                            pal.muted
                                        });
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
                        egui::RichText::new(tlf!("Adapters: {configured}/{all} active", "configured" => configured, "all" => self.state.adapters.len()))
                        .size(12.0)
                        .color(pal.muted),
                    );
                    ui.label(
                        egui::RichText::new(tla!("Zero HTTP sidecars | Email: emailops"))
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

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                skins::paint_backdrop(
                    ui,
                    &skin_pal,
                    self.state.skin.backdrop,
                    time_sec,
                    0.35,
                    self.state.skin.backdrop_intensity,
                );
                egui::Frame::NONE
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        pages::show(ui, &mut self.state, pal);

                        let is_admin =
                            !matches!(self.state.page, Page::Chats | Page::Calls | Page::Needs);
                        if is_admin && !self.state.last_json.is_empty() {
                            ui.separator();
                            ui.collapsing(tla!("Last Response JSON"), |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("last_json_scroll")
                                    .max_height(140.0)
                                    .show(ui, |ui| {
                                        ui.monospace(&self.state.last_json);
                                    });
                            });
                        }

                        palette::show_command_palette(ui, &mut self.state, pal);
                        welcome::show(ui.ctx(), &mut self.state, pal);
                        help_center::show_help_dialog(
                            ui,
                            &mut self.state.help_dialog,
                            &mut self.state.help_tab,
                            pal,
                        );
                    });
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
        Box::new(move |cc| {
            Ok(Box::new(CommsCraftApp::new(
                engine,
                runtime,
                cc.egui_ctx.clone(),
            )))
        }),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("eframe launch failed: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod chats_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod welcome_tests;
