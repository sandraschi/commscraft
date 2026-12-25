//! "Needs me": open approvals, unread mentions and failed CI runs in one list.

use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use commscraft_core::needs_me::{local_items, NeedsItem, NeedsKind};
use commscraft_core::AdapterKind;
use egui::{Align, Layout, RichText};
use serde_json::json;

use crate::skins::Palette;
use crate::state::{AppState, AsyncReply};

/// How often DevCraft is asked for failed CI runs while the window is open.
const CI_EVERY: Duration = Duration::from_secs(600);
const MAX_DETAIL_CHARS: usize = 400;

#[derive(Default)]
pub struct NeedsUi {
    local: Vec<NeedsItem>,
    ci: Vec<NeedsItem>,
    ci_note: Option<String>,
    ci_asked: Option<Instant>,
    loading: bool,
    catching_up: bool,
    /// The catch-up text, or why there is none.
    catch_up: Option<Result<String, String>>,
    problem: Option<String>,
}

impl NeedsUi {
    /// Shown in the sidebar.
    pub fn count(&self) -> usize {
        self.local.len() + self.ci.len()
    }
}

enum Action {
    Decide(String, bool),
    OpenChat(AdapterKind, String),
    Hide(String),
}

impl AppState {
    pub fn refresh_needs(&mut self) {
        self.needs.local = local_items(&self.engine.store).unwrap_or_default();
    }

    /// Ask for CI results when the last ones are old, or at once when `force` is set.
    pub fn refresh_ci(&mut self, force: bool) {
        let due = self.needs.ci_asked.is_none_or(|t| t.elapsed() >= CI_EVERY);
        if self.needs.loading || !(due || force) {
            return;
        }
        self.needs.loading = true;
        self.needs.ci_asked = Some(Instant::now());
        self.spawn_ops("needs_me", "needs_me", json!({}));
    }

    /// Handles replies to this page's operations; returns `false` for all others.
    pub fn on_needs_reply(&mut self, reply: &AsyncReply) -> bool {
        let p = &reply.payload;
        let ok = p["success"].as_bool().unwrap_or(false);
        let error = p["error"].as_str().unwrap_or("it failed").to_string();
        match reply.tag.as_str() {
            "needs_me" => {
                self.needs.loading = false;
                if ok {
                    self.needs.ci = serde_json::from_value(p["ci"].clone()).unwrap_or_default();
                    self.needs.ci_note = p["ci_note"].as_str().map(str::to_string);
                } else {
                    self.needs.problem = Some(error);
                }
                // The reply may be older than a decision made meanwhile, so ask the store.
                self.refresh_needs();
            }
            "needs_catch_up" => {
                self.needs.catching_up = false;
                self.needs.catch_up = Some(if ok {
                    Ok(p["summary"].as_str().unwrap_or_default().to_string())
                } else {
                    Err(tlf!("No summary. {error}", "error" => error))
                });
            }
            "needs_decide" => {
                self.needs.problem = (!ok).then_some(error);
                self.refresh_local();
            }
            _ => return false,
        }
        true
    }

    fn run_needs_action(&mut self, action: Action) {
        match action {
            Action::Decide(id, approved) => self.spawn_ops(
                "needs_decide",
                "approval_resolve",
                json!({ "id": id, "approved": approved, "resolved_by": "desktop" }),
            ),
            Action::OpenChat(kind, id) => self.open_chat(kind, &id),
            Action::Hide(key) => {
                self.needs.ci.retain(|i| i.key != key);
                self.spawn_ops("needs_hide", "needs_me_hide", json!({ "key": key }));
            }
        }
    }
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.horizontal(|ui| {
        ui.heading(tla!("Needs me"));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(!state.needs.loading, egui::Button::new(tla!("Refresh")))
                .clicked()
            {
                state.refresh_local();
                state.refresh_ci(true);
            }
            let catch_up = egui::Button::new(tla!("Catch me up"));
            if ui
                .add_enabled(!state.needs.catching_up, catch_up)
                .on_hover_text(tla!("Summarize unread conversations with your local model"))
                .clicked()
            {
                state.needs.catching_up = true;
                state.spawn_ops("needs_catch_up", "ai_catch_up", json!({}));
            }
            if state.needs.loading || state.needs.catching_up {
                ui.spinner();
            }
        });
    });
    ui.add_space(6.0);

    let mut action = None;
    let mut close_summary = false;
    let needs = &state.needs;
    egui::ScrollArea::vertical()
        .id_salt("needs_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if let Some(problem) = &needs.problem {
                ui.label(RichText::new(problem).color(pal.err));
                ui.add_space(6.0);
            }
            if let Some(result) = &needs.catch_up {
                close_summary = summary_card(ui, result, pal);
            }
            section(
                ui,
                &tla!("Approvals"),
                NeedsKind::Approval,
                &needs.local,
                pal,
                &mut action,
            );
            section(
                ui,
                &tla!("Mentions and direct messages"),
                NeedsKind::Mention,
                &needs.local,
                pal,
                &mut action,
            );
            section(
                ui,
                &tla!("Failed CI"),
                NeedsKind::Ci,
                &needs.ci,
                pal,
                &mut action,
            );
            if let Some(note) = &needs.ci_note {
                ui.label(RichText::new(note).size(12.5).color(pal.muted));
            }
            if needs.count() == 0 && !needs.loading {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| ui.heading(tla!("Nothing is waiting for you")));
            }
        });
    if close_summary {
        state.needs.catch_up = None;
    }
    if let Some(action) = action {
        state.run_needs_action(action);
    }
}

fn summary_card(ui: &mut egui::Ui, result: &Result<String, String>, pal: Palette) -> bool {
    let mut close = false;
    card(ui, pal, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(tla!("While you were away")).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button(tla!("Close")).clicked();
            });
        });
        match result {
            Ok(text) => ui.add(egui::Label::new(text).wrap()),
            Err(why) => ui.add(egui::Label::new(RichText::new(why).color(pal.err)).wrap()),
        };
    });
    close
}

fn section(
    ui: &mut egui::Ui,
    title: &str,
    kind: NeedsKind,
    items: &[NeedsItem],
    pal: Palette,
    action: &mut Option<Action>,
) {
    let mut items = items.iter().filter(|i| i.kind == kind).peekable();
    if items.peek().is_none() {
        return;
    }
    ui.add_space(4.0);
    ui.label(RichText::new(title).strong().color(pal.muted));
    for item in items {
        card(ui, pal, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    buttons(ui, item, pal, action);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(&item.title).strong()).truncate());
                    });
                });
            });
            let detail: String = item.detail.trim().chars().take(MAX_DETAIL_CHARS).collect();
            ui.add(egui::Label::new(detail).wrap());
            ui.label(RichText::new(when(&item.at)).size(12.0).color(pal.muted));
        });
    }
    ui.add_space(6.0);
}

/// Laid out from the right, so the first button is the rightmost one.
fn buttons(ui: &mut egui::Ui, item: &NeedsItem, pal: Palette, action: &mut Option<Action>) {
    match item.kind {
        NeedsKind::Approval => {
            if ui
                .button(RichText::new(tla!("Reject")).color(pal.err))
                .clicked()
            {
                *action = Some(Action::Decide(item.key.clone(), false));
            }
            if ui
                .button(RichText::new(tla!("Approve")).color(pal.ok))
                .clicked()
            {
                *action = Some(Action::Decide(item.key.clone(), true));
            }
        }
        NeedsKind::Mention => {
            if ui.button(tla!("Open chat")).clicked() {
                if let Some(kind) = item.adapter {
                    *action = Some(Action::OpenChat(kind, item.channel_id.clone()));
                }
            }
        }
        NeedsKind::Ci => {
            if ui.button(tla!("Hide")).clicked() {
                *action = Some(Action::Hide(item.key.clone()));
            }
            ui.hyperlink_to(tla!("Open run"), &item.key);
        }
    }
}

fn card(ui: &mut egui::Ui, pal: Palette, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(pal.card)
        .stroke(egui::Stroke::new(1.0, pal.border))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            content(ui);
        });
    ui.add_space(4.0);
}

fn when(at: &str) -> String {
    DateTime::parse_from_rfc3339(at)
        .map(|t| {
            t.with_timezone(&Local)
                .format("%a %d %b, %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}
