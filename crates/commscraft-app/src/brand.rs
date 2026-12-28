use commscraft_core::AdapterKind;
use egui::{Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::skins::{card_frame, Palette};
use crate::state::Page;

/// Signature domain color for each supported comms adapter.
pub fn adapter_color(kind: AdapterKind) -> Color32 {
    match kind {
        AdapterKind::Discord => Color32::from_rgb(88, 101, 242),
        AdapterKind::Telegram => Color32::from_rgb(14, 165, 233),
        AdapterKind::Slack => Color32::from_rgb(224, 30, 90),
        AdapterKind::Matrix => Color32::from_rgb(16, 185, 129),
        AdapterKind::Bluesky => Color32::from_rgb(2, 132, 199),
        AdapterKind::Mastodon => Color32::from_rgb(99, 100, 255),
        AdapterKind::Teams => Color32::from_rgb(98, 100, 167),
        AdapterKind::WhatsApp => Color32::from_rgb(34, 197, 94),
        AdapterKind::Signal => Color32::from_rgb(58, 118, 240),
    }
}

/// Paint the CommsCraft Broadcast Prism brand mark directly on GPU (razor-sharp at any zoom).
pub fn draw_brand_mark(ui: &mut egui::Ui, size: f32, pal: Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.5;
    let [ar, ag, ab, _] = pal.accent.to_array();
    let [br, bg, bb, _] = pal.raw.accent_b.to_array();

    // Rounded skin-aware badge
    p.rect(
        rect,
        CornerRadius::same((size * 0.22).round() as u8),
        pal.card,
        Stroke::new(1.4, pal.accent),
        StrokeKind::Inside,
    );
    // Concentric broadcast rings
    p.circle_stroke(
        c,
        r * 0.68,
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(br, bg, bb, 130)),
    );
    p.circle_stroke(
        c,
        r * 0.44,
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(ar, ag, ab, 175)),
    );
    // Diamond signal prism
    let d = r * 0.52;
    let diamond = vec![
        Pos2::new(c.x, c.y - d),
        Pos2::new(c.x + d * 0.72, c.y),
        Pos2::new(c.x, c.y + d),
        Pos2::new(c.x - d * 0.72, c.y),
    ];
    p.add(egui::Shape::convex_polygon(
        diamond,
        pal.raw.accent_b,
        Stroke::new(1.0, pal.accent),
    ));
    p.circle_filled(c, (r * 0.17).max(1.8), pal.text);
}

/// Generate a crisp 64x64 RGBA native window/taskbar icon in pure Rust.
pub fn window_icon_data() -> egui::IconData {
    let size: u32 = 64;
    let mut rgba = vec![0_u8; (size * size * 4) as usize];
    let half = size as f32 * 0.5;

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5 - half;
            let fy = y as f32 + 0.5 - half;
            let dist = (fx * fx + fy * fy).sqrt();
            let manhattan = fx.abs() / 13.0 + fy.abs() / 18.0;

            // Rounded square mask
            let ax = fx.abs() - 22.0;
            let ay = fy.abs() - 22.0;
            let corner_dist = (ax.max(0.0).powi(2) + ay.max(0.0).powi(2)).sqrt();
            if corner_dist > 8.0 {
                continue;
            }

            let pixel = if dist <= 4.5 {
                [248, 250, 252, 255]
            } else if manhattan <= 1.0 {
                [34, 211, 238, 255]
            } else if (dist - 19.0).abs() <= 1.4 {
                [129, 140, 248, 220]
            } else if corner_dist >= 6.4 || ax >= 6.4 || ay >= 6.4 {
                [99, 102, 241, 255]
            } else {
                [19, 24, 52, 255]
            };

            let idx = ((y * size + x) * 4) as usize;
            if let Some(slot) = rgba.get_mut(idx..idx + 4) {
                slot.copy_from_slice(&pixel);
            }
        }
    }

    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}

/// Colored pill badge for an adapter (`DISCORD`, `TELEGRAM`, `MATRIX`, etc.).
pub fn adapter_pill(ui: &mut egui::Ui, kind: AdapterKind) {
    let col = adapter_color(kind);
    let bg = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 36);
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, col))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(kind.as_str().to_ascii_uppercase())
                    .size(11.5)
                    .strong()
                    .color(col),
            );
        });
}

/// High-contrast KPI metric card with colored left accent stripe.
pub fn kpi_card(
    ui: &mut egui::Ui,
    pal: Palette,
    label: &str,
    value: &str,
    sub: &str,
    accent: Color32,
) {
    card_frame(ui, pal, Some(accent), |ui| {
        ui.set_min_size(egui::vec2(ui.available_width(), 72.0));
        ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
            ui.label(egui::RichText::new(label).size(12.0).color(pal.muted));
            ui.label(
                egui::RichText::new(value)
                    .size(24.0)
                    .strong()
                    .color(pal.text),
            );
            ui.label(egui::RichText::new(sub).size(11.5).color(pal.muted));
        });
    });
}

/// Crisp 14x14 vector sidebar icon for each page (zero Unicode tofu).
pub fn draw_page_icon(ui: &mut egui::Ui, page: Page, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let s = Stroke::new(1.5, color);
    let c = rect.center();
    let r = rect.shrink(1.5);

    match page {
        Page::Chats => {
            let bubble = egui::Rect::from_min_max(r.min, Pos2::new(r.right(), r.bottom() - 3.0));
            p.rect_stroke(bubble, CornerRadius::same(3), s, StrokeKind::Inside);
            p.line_segment(
                [
                    Pos2::new(r.left() + 3.0, bubble.bottom()),
                    Pos2::new(r.left() + 3.0, r.bottom()),
                ],
                s,
            );
        }
        Page::Calls => {
            // A camera.
            let body = egui::Rect::from_min_max(
                Pos2::new(r.left(), r.top() + 2.5),
                Pos2::new(r.right() - 4.5, r.bottom() - 2.5),
            );
            p.rect_stroke(body, CornerRadius::same(2), s, StrokeKind::Inside);
            p.line_segment(
                [
                    Pos2::new(body.right(), c.y),
                    Pos2::new(r.right(), body.top()),
                ],
                s,
            );
            p.line_segment(
                [
                    Pos2::new(body.right(), c.y),
                    Pos2::new(r.right(), body.bottom()),
                ],
                s,
            );
            p.line_segment(
                [
                    Pos2::new(r.right(), body.top()),
                    Pos2::new(r.right(), body.bottom()),
                ],
                s,
            );
        }
        Page::Needs => {
            // A flag.
            p.line_segment([r.left_top(), r.left_bottom()], s);
            let flag = egui::Rect::from_min_max(r.min, Pos2::new(r.right(), c.y + 1.0));
            p.rect_stroke(flag, CornerRadius::same(1), s, StrokeKind::Inside);
        }
        Page::Today => {
            p.rect_stroke(r, CornerRadius::same(2), s, StrokeKind::Inside);
            p.line_segment(
                [
                    Pos2::new(r.left(), c.y + 1.0),
                    Pos2::new(r.right(), c.y + 1.0),
                ],
                s,
            );
        }
        Page::Outbox => {
            p.line_segment([Pos2::new(c.x, r.bottom()), Pos2::new(c.x, r.top())], s);
            p.line_segment(
                [
                    Pos2::new(r.left() + 1.5, c.y - 1.0),
                    Pos2::new(c.x, r.top()),
                ],
                s,
            );
            p.line_segment(
                [
                    Pos2::new(r.right() - 1.5, c.y - 1.0),
                    Pos2::new(c.x, r.top()),
                ],
                s,
            );
        }
        Page::Fleet => {
            p.circle_stroke(c, 5.2, s);
            p.circle_filled(c, 2.0, color);
        }
        Page::Bridge => {
            p.circle_filled(Pos2::new(r.left() + 2.0, c.y), 2.2, color);
            p.circle_filled(Pos2::new(r.right() - 2.0, c.y), 2.2, color);
            p.line_segment(
                [
                    Pos2::new(r.left() + 2.0, c.y),
                    Pos2::new(r.right() - 2.0, c.y),
                ],
                s,
            );
        }
        Page::Discord => {
            p.rect_stroke(r, CornerRadius::same(4), s, StrokeKind::Inside);
            p.circle_filled(Pos2::new(c.x - 2.2, c.y), 1.3, color);
            p.circle_filled(Pos2::new(c.x + 2.2, c.y), 1.3, color);
        }
        Page::Telegram => {
            let tri = vec![
                Pos2::new(r.left(), c.y),
                Pos2::new(r.right(), r.top() + 1.0),
                Pos2::new(c.x + 1.0, r.bottom() - 1.0),
            ];
            p.add(egui::Shape::closed_line(tri, s));
        }
        Page::Slack => {
            p.line_segment(
                [
                    Pos2::new(c.x - 2.2, r.top()),
                    Pos2::new(c.x - 2.2, r.bottom()),
                ],
                s,
            );
            p.line_segment(
                [
                    Pos2::new(c.x + 2.2, r.top()),
                    Pos2::new(c.x + 2.2, r.bottom()),
                ],
                s,
            );
            p.line_segment(
                [
                    Pos2::new(r.left(), c.y - 2.2),
                    Pos2::new(r.right(), c.y - 2.2),
                ],
                s,
            );
            p.line_segment(
                [
                    Pos2::new(r.left(), c.y + 2.2),
                    Pos2::new(r.right(), c.y + 2.2),
                ],
                s,
            );
        }
        Page::Social => {
            p.circle_stroke(c, 5.2, s);
            p.line_segment([Pos2::new(r.left(), c.y), Pos2::new(r.right(), c.y)], s);
            p.line_segment([Pos2::new(c.x, r.top()), Pos2::new(c.x, r.bottom())], s);
        }
        Page::AiBiz => {
            let diamond = vec![
                Pos2::new(c.x, r.top()),
                Pos2::new(r.right(), c.y),
                Pos2::new(c.x, r.bottom()),
                Pos2::new(r.left(), c.y),
            ];
            p.add(egui::Shape::closed_line(diamond, s));
            p.circle_filled(c, 1.8, color);
        }
        Page::Settings => {
            let top = Rect::from_min_max(
                Pos2::new(r.left(), r.top() + 2.0),
                Pos2::new(r.right(), r.top() + 2.0),
            );
            p.line_segment([top.left_top(), top.right_top()], s);
            p.circle_filled(Pos2::new(c.x - 2.0, r.top() + 2.0), 2.0, color);
            p.line_segment(
                [
                    Pos2::new(r.left(), r.bottom() - 2.0),
                    Pos2::new(r.right(), r.bottom() - 2.0),
                ],
                s,
            );
            p.circle_filled(Pos2::new(c.x + 2.0, r.bottom() - 2.0), 2.0, color);
        }
    }
}
