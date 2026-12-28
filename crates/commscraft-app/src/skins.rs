pub use craft_biz_ui::skins::{
    self, paint_backdrop, skin_settings_card, skin_toolbar_controls, status_led, SkinId,
    SkinPalette, SkinState,
};
use egui::{Color32, CornerRadius};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub raw: SkinPalette,
    pub bg: Color32,
    pub rail: Color32,
    pub card: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
}

pub fn palette_from_skin(p: &SkinPalette) -> Palette {
    let [r, g, b, _] = p.accent_a.to_array();
    Palette {
        raw: *p,
        bg: p.canvas,
        rail: p.chassis,
        card: p.card_fill,
        border: p.card_border,
        text: p.text_primary,
        muted: p.text_secondary,
        accent: p.accent_a,
        accent_soft: Color32::from_rgba_unmultiplied(r, g, b, if p.is_light { 28 } else { 40 }),
        ok: p.accent_ok,
        warn: p.accent_warn,
        err: craft_biz_ui::theme::tone_solid(craft_biz_ui::Tone::Danger, !p.is_light),
    }
}

#[cfg(test)]
pub fn palette_for_id(id: SkinId) -> Palette {
    let sp = id.palette(id.recommended_decor());
    palette_from_skin(&sp)
}

/// Global Ctrl + MouseWheel zoom (`0.6..=2.5`).
pub fn handle_zoom(ctx: &egui::Context) {
    let scroll_y = ctx.input(|i| {
        if i.modifiers.ctrl || i.modifiers.command {
            i.smooth_scroll_delta.y
        } else {
            0.0
        }
    });
    if scroll_y.abs() > 0.0 {
        let step = if scroll_y > 0.0 {
            1.1_f32
        } else {
            1.0 / 1.1_f32
        };
        let next = (ctx.zoom_factor() * step).clamp(0.6, 2.5);
        ctx.set_zoom_factor(next);
    }
}

/// Skin-aware card backed by `craft_biz_ui::skins::skin_card` with optional left domain accent stripe.
pub fn card_frame(
    ui: &mut egui::Ui,
    pal: Palette,
    accent: Option<Color32>,
    body: impl FnOnce(&mut egui::Ui),
) {
    let resp = skins::skin_card(ui, &pal.raw, body);
    if let Some(color) = accent {
        let r = resp.response.rect;
        let stripe = egui::Rect::from_min_max(r.left_top(), egui::pos2(r.left() + 3.5, r.bottom()));
        ui.painter()
            .rect_filled(stripe, CornerRadius::same(2), color);
    }
}

/// Vector status LED backed by `craft_biz_ui::skins::status_led`.
pub fn status_dot(ui: &mut egui::Ui, color: Color32) {
    skins::status_led(ui, color);
}
