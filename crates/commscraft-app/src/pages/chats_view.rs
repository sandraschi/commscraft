//! The messenger: conversations on the left, messages in the middle, reply box below.

use chrono::{DateTime, Local};
use commscraft_core::store::chats::{ChatLine, ChatSummary};
use commscraft_core::AdapterKind;
use egui::{Align, Color32, CornerRadius, Layout, RichText, Sense};
use serde_json::json;

use crate::brand::adapter_color;
use crate::live::{describe, Tone};
use crate::skins::{status_dot, Palette};
use crate::state::AppState;

/// Messages by one author within this many minutes are shown as one block.
const BLOCK_MINUTES: i64 = 5;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    egui::Panel::left("chats_list")
        .resizable(true)
        .default_size(270.0)
        .size_range(200.0..=420.0)
        .frame(egui::Frame::new().inner_margin(egui::Margin {
            right: 8,
            ..Default::default()
        }))
        .show(ui, |ui| show_list(ui, state, pal));

    if state.chats.open.is_none() {
        show_welcome(ui, state, pal);
        return;
    }
    show_header(ui, state, pal);
    egui::Panel::bottom("chats_composer")
        .resizable(false)
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 6)))
        .show(ui, |ui| show_composer(ui, state, pal));
    egui::CentralPanel::default()
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 0)))
        .show(ui, |ui| show_messages(ui, state, pal));
}

fn show_list(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.horizontal(|ui| {
        let width = ui.available_width() - 74.0;
        ui.add(
            egui::TextEdit::singleline(&mut state.chats.filter)
                .hint_text(tla!("Find a conversation"))
                .desired_width(width),
        );
        let label = if state.chats.syncing {
            "...".to_string()
        } else {
            tla!("Sync")
        };
        if ui
            .add_enabled(!state.chats.syncing, egui::Button::new(label))
            .on_hover_text(tla!("Fetch channel names from Discord and Slack"))
            .clicked()
        {
            state.sync_chats();
        }
    });
    ui.add_space(4.0);

    let q = state.chats.filter.trim().to_lowercase();
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("chats_list_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut heading = None;
            for chat in &state.chats.list {
                let hit = q.is_empty()
                    || chat.name.to_lowercase().contains(&q)
                    || chat.group.to_lowercase().contains(&q);
                if !hit {
                    continue;
                }
                let group = (chat.adapter, chat.group.as_str());
                if heading != Some(group) {
                    heading = Some(group);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        status_dot(ui, adapter_color(chat.adapter));
                        ui.add(
                            egui::Label::new(
                                RichText::new(group_title(chat))
                                    .size(12.0)
                                    .strong()
                                    .color(pal.muted),
                            )
                            .truncate(),
                        );
                    });
                }
                let open = state
                    .chats
                    .open
                    .as_ref()
                    .is_some_and(|(k, id)| *k == chat.adapter && *id == chat.channel_id);
                if chat_row(ui, chat, open, pal) {
                    clicked = Some((chat.adapter, chat.channel_id.clone()));
                }
            }
            if state.chats.list.is_empty() {
                ui.label(
                    RichText::new(tla!(
                        "Nothing here yet. Press Sync, or send the bot a message."
                    ))
                    .color(pal.muted),
                );
            }
        });
    if let Some((kind, id)) = clicked {
        state.open_chat(kind, &id);
    }
}

fn chat_row(ui: &mut egui::Ui, chat: &ChatSummary, open: bool, pal: Palette) -> bool {
    let unread = chat.unread > 0;
    let resp = egui::Frame::new()
        .fill(if open {
            pal.accent_soft
        } else {
            Color32::TRANSPARENT
        })
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if unread {
                        badge(ui, chat.unread, pal);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let name = RichText::new(display_name(chat)).color(pal.text);
                        ui.add(
                            egui::Label::new(if unread { name.strong() } else { name })
                                .selectable(false)
                                .truncate(),
                        );
                    });
                });
            });
            if !chat.last_text.is_empty() {
                let first = chat.last_text.lines().next().unwrap_or_default();
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{}: {first}", chat.last_author))
                            .size(12.5)
                            .color(pal.muted),
                    )
                    .selectable(false)
                    .truncate(),
                );
            }
        });
    let id = ui.scope_id().with(("chat", chat.adapter, &chat.channel_id));
    let click = ui.interact(resp.response.rect, id, Sense::click());
    if click.hovered() && !open {
        ui.painter().rect_stroke(
            resp.response.rect,
            CornerRadius::same(6),
            egui::Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );
    }
    let name = display_name(chat);
    click.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            tlf!("Open {name}", "name" => name),
        )
    });
    click.clicked()
}

fn badge(ui: &mut egui::Ui, count: i64, pal: Palette) {
    let text = if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    };
    egui::Frame::new()
        .fill(pal.err)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .size(11.5)
                        .strong()
                        .color(readable_on(pal.err)),
                )
                .selectable(false),
            );
        });
}

/// Black or white, whichever reads better on `bg`.
fn readable_on(bg: Color32) -> Color32 {
    let luma = 0.299 * f32::from(bg.r()) + 0.587 * f32::from(bg.g()) + 0.114 * f32::from(bg.b());
    if luma > 150.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// Chats without a server are grouped under the adapter id; show the service name.
fn group_title(chat: &ChatSummary) -> &str {
    if chat.group == chat.adapter.as_str() {
        chat.adapter.display_name()
    } else {
        &chat.group
    }
}

fn display_name(chat: &ChatSummary) -> String {
    let is_channel = chat.group != "Direct messages"
        && matches!(chat.adapter, AdapterKind::Discord | AdapterKind::Slack);
    match (chat.name.is_empty(), is_channel) {
        (true, _) => chat.channel_id.clone(),
        (false, true) => format!("# {}", chat.name),
        (false, false) => chat.name.clone(),
    }
}

fn show_welcome(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.add_space(24.0);
    ui.vertical_centered(|ui| {
        ui.heading(tla!("Pick a conversation"));
        ui.label(
            RichText::new(tla!("New messages show up here while CommsCraft is open."))
                .color(pal.muted),
        );
        ui.add_space(12.0);
        for kind in commscraft_core::listeners::LIVE_KINDS {
            let (text, tone) = describe(&state.live.status(kind));
            ui.label(
                RichText::new(format!("{}: {text}", kind.display_name()))
                    .color(tone_color(tone, pal)),
            );
        }
        if let Some(problem) = &state.chats.problem {
            ui.add_space(8.0);
            ui.label(RichText::new(problem).color(pal.err));
        }
    });
}

fn tone_color(tone: Tone, pal: Palette) -> Color32 {
    match tone {
        Tone::Good => pal.ok,
        Tone::Warn => pal.warn,
        Tone::Bad => pal.err,
        Tone::Neutral => pal.muted,
    }
}

fn show_header(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    let Some((kind, id)) = state.chats.open.clone() else {
        return;
    };
    let (name, group) = state
        .chats
        .open_summary()
        .map(|c| (display_name(c), group_title(c).to_string()))
        .unwrap_or_else(|| (id, String::new()));
    let (status, tone) = describe(&state.live.status(kind));
    egui::Panel::top("chats_header")
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).size(18.0).strong());
                ui.label(RichText::new(group).color(pal.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(tla!("Reload")).clicked() {
                        state.load_history();
                    }
                    ui.label(
                        RichText::new(format!("{}: {status}", kind.display_name()))
                            .size(12.5)
                            .color(tone_color(tone, pal)),
                    );
                    if state.chats.loading {
                        ui.spinner();
                    }
                });
            });
        });
}

fn show_messages(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    let mut action = None;
    egui::ScrollArea::vertical()
        .id_salt(("chat_messages", &state.chats.open))
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.add_space(6.0);
            let mut prev: Option<(&ChatLine, Option<DateTime<Local>>)> = None;
            for line in &state.chats.lines {
                let at = local_time(&line.at);
                let new_day = match (&prev, at) {
                    (Some((_, Some(p))), Some(t)) => p.date_naive() != t.date_naive(),
                    (None, Some(_)) => true,
                    _ => false,
                };
                if new_day {
                    day_separator(ui, at, pal);
                }
                let same_block = !new_day
                    && prev.as_ref().is_some_and(|(p, pt)| {
                        p.author == line.author
                            && p.mine == line.mine
                            && matches!((pt, at), (Some(a), Some(b))
                                if (b - *a).num_minutes().abs() < BLOCK_MINUTES)
                    });
                if let Some(a) = message_row(ui, line, at, !same_block, pal) {
                    action = Some((a, line.clone()));
                }
                prev = Some((line, at));
            }
            if state.chats.lines.is_empty() && !state.chats.loading {
                ui.label(RichText::new(tla!("No messages yet.")).color(pal.muted));
            }
            ui.add_space(6.0);
        });

    if let (Some((emoji, line)), Some((kind, id))) = (action, state.chats.open.clone()) {
        state.spawn_ops(
            format!("message_{emoji}"),
            "reaction_trigger",
            json!({
                "adapter": kind,
                "channel_id": id,
                "message_id": if line.id.is_empty() { "local" } else { &line.id },
                "emoji": emoji,
                "user_id": line.author,
                "message_text": line.text,
            }),
        );
    }
}

fn day_separator(ui: &mut egui::Ui, at: Option<DateTime<Local>>, pal: Palette) {
    let Some(at) = at else { return };
    ui.add_space(6.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(at.format("%A, %e %B %Y").to_string())
                .size(12.0)
                .strong()
                .color(pal.muted),
        );
    });
}

/// Draws one message; returns the workflow alias picked from its menu.
fn message_row(
    ui: &mut egui::Ui,
    line: &ChatLine,
    at: Option<DateTime<Local>>,
    first_of_block: bool,
    pal: Palette,
) -> Option<&'static str> {
    let mut action = None;
    if first_of_block {
        ui.add_space(6.0);
    }
    let resp = egui::Frame::new()
        .fill(if line.mine {
            pal.accent_soft
        } else {
            Color32::TRANSPARENT
        })
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                if first_of_block {
                    avatar(ui, &line.author);
                } else {
                    ui.add_space(32.0 + ui.spacing().item_spacing.x);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if first_of_block {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&line.author).strong());
                            if let Some(at) = at {
                                ui.label(
                                    RichText::new(at.format("%H:%M").to_string())
                                        .size(12.0)
                                        .color(pal.muted),
                                );
                            }
                        });
                    }
                    body_text(ui, &line.text);
                    if let Some(e) = &line.error {
                        ui.label(
                            RichText::new(tlf!("Not sent: {e}", "e" => e))
                                .size(12.5)
                                .color(pal.err),
                        );
                    }
                });
            });
        });
    resp.response
        .interact(Sense::click())
        .on_hover_text_at_pointer(tla!("Right-click for actions"))
        .context_menu(|ui| {
            if ui.button(tla!("Copy text")).clicked() {
                ui.ctx().copy_text(line.text.clone());
                ui.close();
            }
            ui.separator();
            for (label, alias) in [
                (tla!("Save to Memops"), "brain"),
                (tla!("Make a DevCraft todo"), "pushpin"),
                (tla!("Bookmark"), "bookmark"),
            ] {
                if ui.button(label).clicked() {
                    action = Some(alias);
                    ui.close();
                }
            }
        });
    action
}

fn avatar(ui: &mut egui::Ui, author: &str) {
    const COLORS: [(u8, u8, u8); 6] = [
        (79, 70, 229),
        (13, 118, 110),
        (180, 83, 9),
        (157, 23, 77),
        (30, 100, 175),
        (77, 101, 20),
    ];
    let hash = author.bytes().fold(7_usize, |h, b| {
        h.wrapping_mul(31).wrapping_add(usize::from(b))
    });
    let (r, g, b) = COLORS[hash % COLORS.len()];
    let (rect, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 15.0, Color32::from_rgb(r, g, b));
    let initial = author
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        egui::FontId::proportional(15.0),
        Color32::WHITE,
    );
}

/// Message text with clickable links.
fn body_text(ui: &mut egui::Ui, text: &str) {
    for row in text.lines() {
        if !row.contains("http://") && !row.contains("https://") {
            ui.add(egui::Label::new(row).wrap());
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for word in row.split_inclusive(' ') {
                let trimmed = word.trim();
                if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                    ui.hyperlink(trimmed);
                    ui.label(" ");
                } else {
                    ui.label(word);
                }
            }
        });
    }
}

fn show_composer(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    if let Some(problem) = &state.chats.problem {
        ui.label(RichText::new(problem).size(13.0).color(pal.err));
    }
    let Some(key) = state.chats.open.clone() else {
        return;
    };
    let configured = state
        .adapters
        .iter()
        .any(|a| a.adapter == key.0 && a.configured);
    if !configured {
        ui.label(
            RichText::new(tlf!("{app} is not set up, so you can only read here.", "app" => key.0.display_name()
            ))
            .color(pal.muted),
        );
        return;
    }
    let sending = state.chats.sending.is_some();
    let hint = state
        .chats
        .open_summary()
        .map(|c| tlf!("Message {name}", "name" => display_name(c)))
        .unwrap_or_default();
    let mut send = false;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = if sending { "Sending..." } else { "Send" };
            send = ui.add_enabled(!sending, egui::Button::new(label)).clicked();
            let draft = state.chats.drafts.entry(key).or_default();
            let edit = ui.add(
                egui::TextEdit::multiline(draft)
                    .hint_text(hint)
                    .desired_rows(2)
                    .desired_width(ui.available_width())
                    .return_key(egui::KeyboardShortcut::new(
                        egui::Modifiers::SHIFT,
                        egui::Key::Enter,
                    )),
            );
            send |= edit.has_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.is_none());
        });
    });
    ui.label(
        RichText::new(tla!("Enter sends, Shift+Enter starts a new line"))
            .size(11.5)
            .color(pal.muted),
    );
    if send {
        state.send_draft();
    }
}

fn local_time(rfc3339: &str) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(rfc3339)
        .ok()
        .map(|t| t.with_timezone(&Local))
}
