use commscraft_core::{skills, APP_VERSION};

use crate::skins::{card_frame, Palette};
use crate::state::HelpDialog;

pub const HELP_MD_BODY: &str = include_str!("../../../HELP.md");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpTab {
    GetStarted,
    Functions,
    Usage,
    Tips,
    Pitfalls,
    Planned,
    OtherCrafts,
    Skills,
    FullDoc,
}

impl HelpTab {
    pub const ALL: [Self; 9] = [
        Self::GetStarted,
        Self::Functions,
        Self::Usage,
        Self::Tips,
        Self::Pitfalls,
        Self::Planned,
        Self::OtherCrafts,
        Self::Skills,
        Self::FullDoc,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::GetStarted => "Get Started",
            Self::Functions => "Functions",
            Self::Usage => "Usage",
            Self::Tips => "Tips & Tricks",
            Self::Pitfalls => "Pitfalls & Safety",
            Self::Planned => "Planned Extensions",
            Self::OtherCrafts => "Other Crafts",
            Self::Skills => "Skills",
            Self::FullDoc => "HELP.md",
        }
    }
}

/// Extract a `## N. Heading` section from `HELP.md` cleanly (falls back to full doc).
pub fn extract_help_section(prefix: &str) -> String {
    let mut collecting = false;
    let mut lines = Vec::new();
    for line in HELP_MD_BODY.lines() {
        if line.starts_with("## ") {
            if collecting {
                break;
            }
            if line.starts_with(prefix) {
                collecting = true;
            }
        }
        if collecting {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        HELP_MD_BODY.to_string()
    } else {
        lines.join("\n")
    }
}

/// Render non-modal Help Center, Shortcuts, Licenses, and About windows.
pub fn show_help_dialog(
    ui: &mut egui::Ui,
    dialog: &mut Option<HelpDialog>,
    active_tab: &mut HelpTab,
    pal: Palette,
) {
    let Some(kind) = *dialog else {
        return;
    };
    let mut open = true;
    match kind {
        HelpDialog::HelpCenter => {
            egui::Window::new(
                tlf!("CommsCraft Help Center (v{version})", "version" => APP_VERSION),
            )
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size(egui::vec2(720.0, 520.0))
            .show(ui.ctx(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    for tab in HelpTab::ALL {
                        ui.selectable_value(active_tab, tab, crate::i18n::text(tab.label()));
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("help_center_scroll")
                    .show(ui, |ui| {
                        card_frame(ui, pal, Some(pal.accent), |ui| {
                            let content = match *active_tab {
                                HelpTab::GetStarted => extract_help_section("## 1. Get Started"),
                                HelpTab::Functions => extract_help_section("## 2. Functions"),
                                HelpTab::Usage => extract_help_section("## 3. Usage"),
                                HelpTab::Tips => extract_help_section("## 4. Tips"),
                                HelpTab::Pitfalls => extract_help_section("## 5. Common Pitfalls"),
                                HelpTab::Planned => {
                                    extract_help_section("## 6. Planned Extensions")
                                }
                                HelpTab::OtherCrafts => extract_help_section("## 7. Other Crafts"),
                                HelpTab::Skills => skills::get_skill("commscraft")
                                    .map(|s| s.body.to_string())
                                    .unwrap_or_else(|| "No bundled skill found.".to_string()),
                                HelpTab::FullDoc => HELP_MD_BODY.to_string(),
                            };
                            ui.monospace(content);
                        });
                    });
            });
        }
        HelpDialog::Shortcuts => {
            egui::Window::new(tla!("Keyboard Shortcuts"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size(egui::vec2(460.0, 260.0))
                .show(ui.ctx(), |ui| {
                    card_frame(ui, pal, Some(pal.accent), |ui| {
                        ui.label(tla!("Ctrl + K : Toggle Command Palette"));
                        ui.label(tla!("Ctrl + J : Toggle In-App Chat Dock"));
                        ui.label(tla!("Ctrl + B : Show / Hide Sidebar Rail"));
                        ui.label(tla!("F1 or Ctrl + / : Keyboard Shortcuts"));
                        ui.label(tla!("Ctrl + , : Settings"));
                        ui.label(tla!("Esc : Close Command Palette"));
                        ui.label(tla!("Ctrl + MouseWheel : Global UI Zoom (60% - 250%)"));
                        ui.label(tla!("Click zoom pill in topbar : Reset zoom to 100%"));
                    });
                });
        }
        HelpDialog::Licenses => {
            egui::Window::new(tla!("Licenses & Notices"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size(egui::vec2(520.0, 280.0))
                .show(ui.ctx(), |ui| {
                    card_frame(ui, pal, Some(pal.ok), |ui| {
                        ui.label(tla!("commscraft is dual-licensed under MIT OR Apache-2.0."));
                        ui.label(tla!("Safety posture: #![forbid(unsafe_code)] + zero-panic clippy deny gates."));
                        ui.separator();
                        ui.label(tla!("Calls: MeetCraft by Andre Tregear, yaya.tech (MIT OR Apache-2.0), see ATTRIBUTION.md."));
                        ui.separator();
                        ui.label(tla!("Direct Pure-Rust stack:"));
                        ui.label("- egui / eframe 0.37 (MIT OR Apache-2.0)");
                        ui.label("- tokio, reqwest (rustls), tokio-tungstenite (MIT)");
                        ui.label("- rusqlite 0.43 with bundled SQLite + FTS5 (MIT / Public Domain)");
                        ui.label("- clap, serde, serde_json, chrono, uuid, thiserror (MIT OR Apache-2.0)");
                    });
                });
        }
        HelpDialog::About => {
            egui::Window::new(tla!("About CommsCraft"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_size(egui::vec2(440.0, 220.0))
                .show(ui.ctx(), |ui| {
                    card_frame(ui, pal, Some(pal.accent), |ui| {
                        ui.heading(format!("CommsCraft v{APP_VERSION}"));
                        ui.label(tla!("Pure-Rust ArtCraft unified non-email communications cockpit & MCP server."));
                        ui.label(tla!("100% Safe Rust (#![forbid(unsafe_code)]), zero localhost HTTP sidecars."));
                        ui.label(tla!("Repository: https://github.com/sandraschi/commscraft"));
                        ui.label(tla!("Email remains separate in emailops / email-mcp."));
                    });
                });
        }
    }
    if !open {
        *dialog = None;
    }
}
