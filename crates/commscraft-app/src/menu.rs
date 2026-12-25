use serde_json::json;

use crate::help_center::HelpTab;
use crate::pages::directory::OutboxTab;
use crate::skins::{apply_skin, SkinKind};
use crate::state::{AppState, HelpDialog, Page};

/// SOTA `switch_on_hover` per CRAFT_MENU_BAR_STANDARD section 3.1:
/// while any top menu popup is open, hovering another top menu title switches immediately.
fn switch_on_hover(ctx: &egui::Context, titles: &[egui::Response]) {
    let is_open =
        |t: &egui::Response| egui::Popup::is_id_open(ctx, egui::Popup::default_response_id(t));
    if !titles.iter().any(is_open) {
        return;
    }
    if let Some(title) = titles
        .iter()
        .find(|t| t.hovered() && !t.clicked() && !is_open(t))
    {
        egui::Popup::open_id(ctx, egui::Popup::default_response_id(title));
    }
}

/// Universal Craft top menu bar: File | Edit | View | Comms | Window | Help (10-item Help suite).
pub fn show_menu_bar(ui: &mut egui::Ui, state: &mut AppState) {
    let ctx = ui.ctx().clone();
    egui::MenuBar::new().ui(ui, |ui| {
        let mut titles = Vec::with_capacity(6);

        let r_file = ui.menu_button(tla!("File"), |ui| {
            if ui.button(tla!("Refresh Store & Health")).clicked() {
                state.refresh_local();
                ui.close();
            }
            if ui.button(tla!("Inspect Status JSON")).clicked() {
                state.spawn_ops("status", "status", json!({}));
                ui.close();
            }
            if ui.button(tla!("Export Snapshot JSON")).clicked() {
                state.spawn_ops("export_snapshot", "export_snapshot", json!({}));
                ui.close();
            }
            if ui.button(tla!("Import Snapshot JSON...")).clicked() {
                state.page = Page::Outbox;
                state.dir.tab = OutboxTab::Templates;
                ui.close();
            }
            if ui.button(tla!("Migrate Legacy DBs (Dry Run)")).clicked() {
                state.spawn_ops(
                    "migrate_legacy_dry",
                    "migrate_legacy",
                    json!({ "dry_run": true }),
                );
                ui.close();
            }
            ui.separator();
            if ui.button(tla!("Quit")).clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                ui.close();
            }
        });
        titles.push(r_file.response);

        let r_edit = ui.menu_button(tla!("Edit"), |ui| {
            if ui.button(tla!("Clear Last Response")).clicked() {
                state.last_json.clear();
                ui.close();
            }
            if ui.button(tla!("Prune Expired Inbox")).clicked() {
                state.spawn_ops("inbox_prune", "inbox_prune", json!({}));
                ui.close();
            }
            ui.separator();
            if ui.button(tla!("Preferences...  [Ctrl+,]")).clicked() {
                state.page = Page::Settings;
                ui.close();
            }
        });
        titles.push(r_edit.response);

        let r_view = ui.menu_button(tla!("View"), |ui| {
            if ui
                .selectable_label(state.show_sidebar, tla!("Show Sidebar Rail  [Ctrl+B]"))
                .clicked()
            {
                state.show_sidebar = !state.show_sidebar;
                ui.close();
            }
            ui.separator();
            for skin in SkinKind::all() {
                if ui
                    .selectable_label(
                        state.skin == skin,
                        tlf!("Theme: {skin}", "skin" => skin.label()),
                    )
                    .clicked()
                {
                    state.skin = skin;
                    apply_skin(&ctx, skin);
                    state.save_prefs(ctx.zoom_factor());
                    ui.close();
                }
            }
            ui.separator();
            if ui.button(tla!("Zoom In (Ctrl+Wheel Up)")).clicked() {
                let next = (ctx.zoom_factor() * 1.1).clamp(0.6, 2.5);
                ctx.set_zoom_factor(next);
                state.save_prefs(next);
                ui.close();
            }
            if ui.button(tla!("Zoom Out (Ctrl+Wheel Down)")).clicked() {
                let next = (ctx.zoom_factor() / 1.1).clamp(0.6, 2.5);
                ctx.set_zoom_factor(next);
                state.save_prefs(next);
                ui.close();
            }
            if ui.button(tla!("Reset Zoom (100%)")).clicked() {
                ctx.set_zoom_factor(1.0);
                state.save_prefs(1.0);
                ui.close();
            }
            ui.separator();
            for page in Page::ALL {
                if ui
                    .selectable_label(state.page == page, page.title())
                    .clicked()
                {
                    state.page = page;
                    ui.close();
                }
            }
        });
        titles.push(r_view.response);

        let r_comms = ui.menu_button(tla!("Comms"), |ui| {
            if ui.button(tla!("Morning Digest (Dry Run)")).clicked() {
                state.trigger_digest(true);
                ui.close();
            }
            if ui.button(tla!("Sync Repo Routes")).clicked() {
                state.spawn_ops(
                    "devcraft_sync_routes",
                    "devcraft_sync_routes",
                    json!({ "guild_id": state.discord_guild_id }),
                );
                ui.close();
            }
            if ui.button(tla!("AI Triage Inbox")).clicked() {
                state.spawn_ops("ai_triage_inbox", "ai_triage_inbox", json!({ "limit": 20 }));
                ui.close();
            }
            if ui
                .button(tla!("Run Due Scheduled Jobs (Dry Run)"))
                .clicked()
            {
                state.spawn_ops(
                    "schedule_run_due",
                    "schedule_run_due",
                    json!({ "dry_run": true }),
                );
                ui.close();
            }
        });
        titles.push(r_comms.response);

        let r_win = ui.menu_button(tla!("Window"), |ui| {
            if ui.button(tla!("Reset Panel Layout")).clicked() {
                state.show_sidebar = true;
                state.chat.open = false;
                state.chat.maximized = false;
                ctx.set_zoom_factor(1.0);
                state.save_prefs(1.0);
                ui.close();
            }
            ui.separator();
            if ui
                .selectable_label(state.show_sidebar, tla!("Sidebar Rail  [Ctrl+B]"))
                .clicked()
            {
                state.show_sidebar = !state.show_sidebar;
                ui.close();
            }
            if ui
                .selectable_label(state.chat.open, tla!("Chat Dock  [Ctrl+J]"))
                .clicked()
            {
                state.chat.open = !state.chat.open;
                ui.close();
            }
        });
        titles.push(r_win.response);

        let r_help = ui.menu_button(tla!("Help"), |ui| {
            if ui.button(tla!("Command Palette...  [Ctrl+K]")).clicked() {
                state.palette_open = true;
                ui.close();
            }
            if ui.button(tla!("Keyboard Shortcuts...  [F1]")).clicked() {
                state.help_dialog = Some(HelpDialog::Shortcuts);
                ui.close();
            }
            ui.separator();
            if ui.button(tla!("Welcome Screen...")).clicked() {
                state.welcome.open = true;
                ui.close();
            }
            if ui.button(tla!("Getting Started...")).clicked() {
                state.open_help_tab(HelpTab::GetStarted);
                ui.close();
            }
            if ui.button(tla!("Usage (GUI, CLI & MCP)...")).clicked() {
                state.open_help_tab(HelpTab::Usage);
                ui.close();
            }
            if ui.button(tla!("Tips & Tricks...")).clicked() {
                state.open_help_tab(HelpTab::Tips);
                ui.close();
            }
            if ui.button(tla!("Common Pitfalls & Safety...")).clicked() {
                state.open_help_tab(HelpTab::Pitfalls);
                ui.close();
            }
            if ui.button(tla!("Planned Extensions...")).clicked() {
                state.open_help_tab(HelpTab::Planned);
                ui.close();
            }
            if ui.button(tla!("Bundled Skills...")).clicked() {
                state.open_help_tab(HelpTab::Skills);
                ui.close();
            }
            if ui.button(tla!("Help & Docs...")).clicked() {
                state.open_help_tab(HelpTab::GetStarted);
                ui.close();
            }
            ui.separator();
            if ui.button(tla!("Licenses & Notices...")).clicked() {
                state.help_dialog = Some(HelpDialog::Licenses);
                ui.close();
            }
            if ui.button(tla!("About CommsCraft")).clicked() {
                state.help_dialog = Some(HelpDialog::About);
                ui.close();
            }
        });
        titles.push(r_help.response);

        switch_on_hover(&ctx, &titles);
    });
}
