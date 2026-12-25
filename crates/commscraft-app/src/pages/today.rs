use commscraft_core::AdapterKind;
use serde_json::json;

use crate::brand::{adapter_pill, kpi_card};
use crate::skins::{card_frame, Palette};
use crate::state::AppState;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    ui.heading(tla!("Today / Unified Inbox"));
    ui.label(
        egui::RichText::new(tla!(
            "Sanitized inbound messages across non-email adapters (7-day TTL default)."
        ))
        .color(pal.muted),
    );
    ui.add_space(8.0);

    let configured_count = state.adapters.iter().filter(|a| a.configured).count();
    let sent_count = state.outbox.iter().filter(|o| o.status == "sent").count();
    let fail_count = state.outbox.iter().filter(|o| o.status == "failed").count();
    let pending_approvals = state
        .approvals
        .iter()
        .filter(|a| a.status == "pending")
        .count();

    ui.columns(4, |cols| {
        kpi_card(
            &mut cols[0],
            pal,
            &tla!("CONFIGURED ADAPTERS"),
            &format!("{configured_count}/{}", state.adapters.len()),
            &tla!("Direct native Rust"),
            pal.accent,
        );
        kpi_card(
            &mut cols[1],
            pal,
            &tla!("INBOX CACHED"),
            &state.inbound.len().to_string(),
            &tla!("Sanitized WAL SQLite"),
            pal.ok,
        );
        kpi_card(
            &mut cols[2],
            pal,
            &tla!("OUTBOX SENT / FAIL"),
            &format!("{sent_count} / {fail_count}"),
            &tla!("Durable delivery ledger"),
            if fail_count > 0 { pal.err } else { pal.ok },
        );
        kpi_card(
            &mut cols[3],
            pal,
            &tla!("PENDING APPROVALS"),
            &pending_approvals.to_string(),
            &tla!("Phone-in-the-loop gate"),
            if pending_approvals > 0 {
                pal.warn
            } else {
                pal.muted
            },
        );
    });
    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.horizontal(|ui| {
            let lbl = ui.label(tla!("Search:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.inbox_search)
                    .hint_text(tla!("Filter by author, channel, or text...")),
            )
            .labelled_by(lbl.id);

            if ui
                .selectable_label(state.inbox_filter_adapter.is_none(), tla!("All"))
                .clicked()
            {
                state.inbox_filter_adapter = None;
                state.refresh_local();
            }
            for kind in [
                AdapterKind::Discord,
                AdapterKind::Telegram,
                AdapterKind::Slack,
            ] {
                if ui
                    .selectable_label(state.inbox_filter_adapter == Some(kind), kind.as_str())
                    .clicked()
                {
                    state.inbox_filter_adapter = Some(kind);
                    state.refresh_local();
                }
            }
            if ui.button(tla!("FTS5 Search")).clicked() && !state.inbox_search.trim().is_empty() {
                state.spawn_ops(
                    "fts5_search",
                    "search",
                    json!({ "query": state.inbox_search, "limit": 30 }),
                );
            }
            if ui.button(tla!("Prune Expired")).clicked() {
                state.spawn_ops("inbox_prune", "inbox_prune", json!({}));
            }
        });
    });

    ui.add_space(8.0);

    card_frame(ui, pal, Some(pal.ok), |ui| {
        ui.label(egui::RichText::new(tla!("Quick Reply / Send")).strong());
        ui.horizontal(|ui| {
            for kind in [
                AdapterKind::Discord,
                AdapterKind::Telegram,
                AdapterKind::Slack,
            ] {
                ui.selectable_value(&mut state.quick_reply_adapter, kind, kind.as_str());
            }
        });
        ui.horizontal(|ui| {
            let t_lbl = ui.label(tla!("Target ID:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.quick_reply_target)
                    .hint_text("channel_id or chat_id"),
            )
            .labelled_by(t_lbl.id);
        });
        ui.horizontal(|ui| {
            let m_lbl = ui.label(tla!("Message:"));
            ui.add(
                egui::TextEdit::singleline(&mut state.quick_reply_text)
                    .hint_text(tla!("Write reply...")),
            )
            .labelled_by(m_lbl.id);
            if ui.button(tla!("Send")).clicked() {
                let adapter = state.quick_reply_adapter.as_str().to_string();
                let target = state.quick_reply_target.clone();
                let text = state.quick_reply_text.clone();
                state.spawn_ops(
                    "send",
                    "send",
                    json!({ "adapter": adapter, "target_id": target, "text": text }),
                );
            }
            if ui.button(tla!("Dry Run")).clicked() {
                let adapter = state.quick_reply_adapter.as_str().to_string();
                let target = state.quick_reply_target.clone();
                let text = state.quick_reply_text.clone();
                state.spawn_ops(
                    "send_dry_run",
                    "send",
                    json!({ "adapter": adapter, "target_id": target, "text": text, "dry_run": true }),
                );
            }
        });
    });

    ui.add_space(8.0);
    show_hourly_chart(ui, &state.hourly_telemetry, pal);
    ui.add_space(8.0);

    let q = state.inbox_search.trim().to_ascii_lowercase();
    egui::ScrollArea::vertical()
        .id_salt("today_inbox_scroll")
        .show(ui, |ui| {
            if state.inbound.is_empty() {
                ui.label(tla!("No inbound messages cached yet."));
                return;
            }
            for item in state.inbound.clone() {
                let matches = q.is_empty()
                    || item.author_name.to_ascii_lowercase().contains(&q)
                    || item.channel_id.to_ascii_lowercase().contains(&q)
                    || item.text.to_ascii_lowercase().contains(&q);
                if !matches {
                    continue;
                }
                card_frame(ui, pal, None, |ui| {
                    ui.horizontal(|ui| {
                        adapter_pill(ui, item.adapter);
                        ui.label(format!("#{}", item.channel_id));
                        ui.label(tlf!("by {name}", "name" => item.author_name));
                        ui.label(egui::RichText::new(&item.received_at).color(pal.muted));
                    });
                    ui.label(&item.text);
                });
                ui.add_space(4.0);
            }
        });
}

/// Zero-dependency GPU canvas bar chart for hourly inbound message telemetry.
fn show_hourly_chart(ui: &mut egui::Ui, buckets: &[(String, i64)], pal: Palette) {
    card_frame(ui, pal, Some(pal.accent), |ui| {
        ui.label(egui::RichText::new(tla!("Hourly Message Activity (SQLite Telemetry)")).strong());
        let desired = egui::vec2(ui.available_width().max(240.0), 86.0);
        let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::hover());
        let painter = ui.painter_at(rect);
        let grid_stroke = egui::Stroke::new(1.0, pal.border);
        for frac in [0.0_f32, 0.5, 1.0] {
            let y = egui::lerp(rect.top() + 8.0..=rect.bottom() - 10.0, frac);
            painter.line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                grid_stroke,
            );
        }
        if buckets.is_empty() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                tla!("No hourly inbound activity recorded yet."),
                egui::FontId::proportional(13.5),
                pal.muted,
            );
            return;
        }
        let max_val = buckets.iter().map(|(_, v)| *v).max().unwrap_or(1).max(1) as f32;
        let plot = rect.shrink2(egui::vec2(8.0, 10.0));
        let count = buckets.len().max(1) as f32;
        let slot_w = plot.width() / count;
        let bar_w = (slot_w * 0.65).clamp(4.0, 28.0);
        let mut hover_tip: Option<String> = None;
        for (idx, (label, val)) in buckets.iter().enumerate() {
            let frac = (*val as f32 / max_val).clamp(0.05, 1.0);
            let h = plot.height() * frac;
            let x0 = plot.left() + (idx as f32) * slot_w + (slot_w - bar_w) * 0.5;
            let bar = egui::Rect::from_min_max(
                egui::pos2(x0, plot.bottom() - h),
                egui::pos2(x0 + bar_w, plot.bottom()),
            );
            painter.rect_filled(bar, egui::CornerRadius::same(3), pal.accent);
            if let Some(pos) = resp.hover_pos() {
                if bar.expand(4.0).contains(pos) {
                    hover_tip = Some(tlf!("{hour}: {n} messages", "hour" => label, "n" => val));
                }
            }
        }
        if let Some(tip) = hover_tip {
            resp.on_hover_text(tip);
        }
    });
}
