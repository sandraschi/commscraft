use commscraft_core::{skills, APP_VERSION};
use serde_json::json;

use crate::skins::{apply_skin, SkinKind};
use crate::state::{AppState, HelpDialog, Page};

/// Universal Craft top menu bar: File | Edit | View | Comms | Help (5-item Help suite).
pub fn show_menu_bar(ui: &mut egui::Ui, state: &mut AppState) {
    let ctx = ui.ctx().clone();
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
            if ui.button("Refresh Store & Health").clicked() {
                state.refresh_local();
                ui.close();
            }
            if ui.button("Inspect Status JSON").clicked() {
                state.spawn_ops("status", "status", json!({}));
                ui.close();
            }
            ui.separator();
            if ui.button("Quit").clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                ui.close();
            }
        });

        ui.menu_button("Edit", |ui| {
            if ui.button("Clear Last Response").clicked() {
                state.last_json.clear();
                ui.close();
            }
            if ui.button("Prune Expired Inbox").clicked() {
                state.spawn_ops("inbox_prune", "inbox_prune", json!({}));
                ui.close();
            }
        });

        ui.menu_button("View", |ui| {
            for skin in SkinKind::ALL {
                if ui
                    .selectable_label(state.skin == skin, format!("Theme: {}", skin.label()))
                    .clicked()
                {
                    state.skin = skin;
                    apply_skin(&ctx, skin);
                    state.save_prefs(ctx.zoom_factor());
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Zoom In (Ctrl+Wheel Up)").clicked() {
                let next = (ctx.zoom_factor() * 1.1).clamp(0.6, 2.5);
                ctx.set_zoom_factor(next);
                state.save_prefs(next);
                ui.close();
            }
            if ui.button("Zoom Out (Ctrl+Wheel Down)").clicked() {
                let next = (ctx.zoom_factor() / 1.1).clamp(0.6, 2.5);
                ctx.set_zoom_factor(next);
                state.save_prefs(next);
                ui.close();
            }
            if ui.button("Reset Zoom (100%)").clicked() {
                ctx.set_zoom_factor(1.0);
                state.save_prefs(1.0);
                ui.close();
            }
            ui.separator();
            for page in Page::ALL {
                if ui
                    .selectable_label(state.page == page, page.label())
                    .clicked()
                {
                    state.page = page;
                    ui.close();
                }
            }
        });

        ui.menu_button("Comms", |ui| {
            if ui.button("Morning Digest (Dry Run)").clicked() {
                state.trigger_digest(true);
                ui.close();
            }
            if ui.button("Sync Repo Routes").clicked() {
                state.spawn_ops(
                    "devcraft_sync_routes",
                    "devcraft_sync_routes",
                    json!({ "guild_id": state.discord_guild_id }),
                );
                ui.close();
            }
            if ui.button("AI Triage Inbox").clicked() {
                state.spawn_ops("ai_triage_inbox", "ai_triage_inbox", json!({ "limit": 20 }));
                ui.close();
            }
        });

        ui.menu_button("Window", |ui| {
            if ui
                .selectable_label(state.chat.open, "Chat Dock  [Ctrl+J]")
                .clicked()
            {
                state.chat.open = !state.chat.open;
                ui.close();
            }
        });

        ui.menu_button("Help", |ui| {
            if ui.button("Command Palette...  [Ctrl+K]").clicked() {
                state.palette_open = true;
                ui.close();
            }
            if ui.button("Keyboard Shortcuts...").clicked() {
                state.help_dialog = Some(HelpDialog::Shortcuts);
                ui.close();
            }
            if ui.button("Bundled Skill & Docs...").clicked() {
                state.help_dialog = Some(HelpDialog::SkillDocs);
                ui.close();
            }
            if ui.button("Licenses & Notices...").clicked() {
                state.help_dialog = Some(HelpDialog::Licenses);
                ui.close();
            }
            ui.separator();
            if ui.button("About CommsCraft").clicked() {
                state.help_dialog = Some(HelpDialog::About);
                ui.close();
            }
        });
    });
}

/// Non-modal popup windows for the 5-item Help suite.
pub fn show_help_dialog(ui: &mut egui::Ui, state: &mut AppState) {
    let Some(kind) = state.help_dialog else {
        return;
    };
    let mut open = true;
    let title = match kind {
        HelpDialog::Shortcuts => "Keyboard Shortcuts",
        HelpDialog::SkillDocs => "Bundled Skill & Docs (skill://commscraft)",
        HelpDialog::Licenses => "Licenses & Notices",
        HelpDialog::About => "About CommsCraft",
    };
    egui::Window::new(title)
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size(egui::vec2(520.0, 360.0))
        .show(ui.ctx(), |ui| match kind {
            HelpDialog::Shortcuts => {
                ui.label("Ctrl + K : Toggle Command Palette");
                ui.label("Ctrl + J : Toggle In-App Chat Dock");
                ui.label("Esc : Close Command Palette");
                ui.label("Ctrl + MouseWheel : Global UI Zoom (60% - 250%)");
                ui.label("Click zoom pill in topbar : Reset zoom to 100%");
            }
            HelpDialog::SkillDocs => {
                let body = skills::get_skill("commscraft")
                    .map(|s| s.body)
                    .unwrap_or("No bundled skill found.");
                egui::ScrollArea::vertical()
                    .id_salt("skill_doc_scroll")
                    .show(ui, |ui| {
                        ui.monospace(body);
                    });
            }
            HelpDialog::Licenses => {
                ui.label("commscraft is dual-licensed under MIT OR Apache-2.0.");
                ui.label("Built with Pure-Rust ArtCraft stack: egui/eframe, tokio, reqwest (rustls), tokio-tungstenite, rusqlite (bundled SQLite), clap, serde.");
            }
            HelpDialog::About => {
                ui.heading(format!("commscraft v{APP_VERSION}"));
                ui.label("Pure-Rust ArtCraft unified non-email communications cockpit and MCP server.");
                ui.label("Zero localhost HTTP sidecar ports. Email stays in emailops.");
            }
        });
    if !open {
        state.help_dialog = None;
    }
}
