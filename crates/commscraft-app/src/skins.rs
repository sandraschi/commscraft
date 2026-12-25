use craft_biz_ui::skins::SkinId;
use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, StrokeKind, TextStyle, Visuals};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinKind {
    SlateDark,
    CrispLight,
    MidnightIndigo,
    WarmSand,
    /// One of the suite's shared skins.
    Suite(SkinId),
}

impl SkinKind {
    pub const OWN: [Self; 4] = [
        Self::SlateDark,
        Self::CrispLight,
        Self::MidnightIndigo,
        Self::WarmSand,
    ];

    /// CommsCraft's own skins, then the suite's.
    pub fn all() -> impl Iterator<Item = Self> {
        Self::OWN
            .into_iter()
            .chain(SkinId::ALL.iter().copied().map(Self::Suite))
    }

    /// The name in `ui.json`.
    pub fn code(self) -> String {
        match self {
            Self::SlateDark => "slate_dark".to_string(),
            Self::CrispLight => "crisp_light".to_string(),
            Self::MidnightIndigo => "midnight_indigo".to_string(),
            Self::WarmSand => "warm_sand".to_string(),
            Self::Suite(id) => format!("suite:{id:?}"),
        }
    }

    /// An unknown name gives the default skin.
    pub fn from_code(code: &str) -> Self {
        Self::all()
            .find(|s| s.code() == code)
            .unwrap_or(Self::SlateDark)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SlateDark => "Obsidian Slate",
            Self::CrispLight => "Crisp Paper",
            Self::MidnightIndigo => "Midnight Indigo",
            Self::WarmSand => "Warm Sand",
            Self::Suite(id) => id.label(),
        }
    }

    pub fn is_dark(self) -> bool {
        match self {
            Self::SlateDark | Self::MidnightIndigo => true,
            Self::CrispLight | Self::WarmSand => false,
            Self::Suite(id) => !id.is_light(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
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

pub fn palette_for(skin: SkinKind) -> Palette {
    match skin {
        SkinKind::SlateDark => Palette {
            bg: Color32::from_rgb(9, 13, 20),
            rail: Color32::from_rgb(12, 18, 30),
            card: Color32::from_rgb(17, 26, 44),
            border: Color32::from_rgb(38, 54, 84),
            text: Color32::from_rgb(245, 247, 250),
            muted: Color32::from_rgb(178, 190, 208),
            accent: Color32::from_rgb(99, 102, 241),
            accent_soft: Color32::from_rgba_unmultiplied(99, 102, 241, 38),
            ok: Color32::from_rgb(34, 197, 94),
            warn: Color32::from_rgb(245, 158, 11),
            err: Color32::from_rgb(239, 68, 68),
        },
        SkinKind::CrispLight => Palette {
            bg: Color32::from_rgb(248, 250, 252),
            rail: Color32::from_rgb(241, 245, 249),
            card: Color32::from_rgb(255, 255, 255),
            border: Color32::from_rgb(203, 213, 225),
            text: Color32::from_rgb(15, 23, 42),
            muted: Color32::from_rgb(51, 65, 85),
            accent: Color32::from_rgb(79, 70, 229),
            accent_soft: Color32::from_rgba_unmultiplied(79, 70, 229, 28),
            ok: Color32::from_rgb(21, 128, 61),
            warn: Color32::from_rgb(180, 83, 9),
            err: Color32::from_rgb(185, 28, 28),
        },
        SkinKind::MidnightIndigo => Palette {
            bg: Color32::from_rgb(12, 10, 28),
            rail: Color32::from_rgb(16, 13, 38),
            card: Color32::from_rgb(24, 20, 54),
            border: Color32::from_rgb(58, 50, 112),
            text: Color32::from_rgb(244, 243, 255),
            muted: Color32::from_rgb(196, 193, 230),
            accent: Color32::from_rgb(129, 140, 248),
            accent_soft: Color32::from_rgba_unmultiplied(129, 140, 248, 40),
            ok: Color32::from_rgb(52, 211, 153),
            warn: Color32::from_rgb(251, 191, 36),
            err: Color32::from_rgb(248, 113, 113),
        },
        SkinKind::WarmSand => Palette {
            bg: Color32::from_rgb(250, 247, 242),
            rail: Color32::from_rgb(243, 238, 230),
            card: Color32::from_rgb(255, 255, 255),
            border: Color32::from_rgb(214, 207, 196),
            text: Color32::from_rgb(28, 25, 23),
            muted: Color32::from_rgb(87, 83, 78),
            accent: Color32::from_rgb(13, 148, 136),
            accent_soft: Color32::from_rgba_unmultiplied(13, 148, 136, 28),
            ok: Color32::from_rgb(21, 128, 61),
            warn: Color32::from_rgb(180, 83, 9),
            err: Color32::from_rgb(185, 28, 28),
        },
        SkinKind::Suite(id) => {
            let p = id.palette(id.recommended_decor());
            let [r, g, b, _] = p.accent_a.to_array();
            Palette {
                bg: p.canvas,
                rail: p.chassis,
                card: p.card_fill,
                border: p.card_border,
                text: p.text_primary,
                muted: p.text_secondary,
                accent: p.accent_a,
                accent_soft: Color32::from_rgba_unmultiplied(
                    r,
                    g,
                    b,
                    if p.is_light { 28 } else { 40 },
                ),
                ok: p.accent_ok,
                warn: p.accent_warn,
                err: craft_biz_ui::theme::tone_solid(craft_biz_ui::Tone::Danger, !p.is_light),
            }
        }
    }
}

pub fn apply_skin(ctx: &egui::Context, skin: SkinKind) {
    let pal = palette_for(skin);
    let mut visuals = if skin.is_dark() {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.panel_fill = pal.bg;
    visuals.window_fill = pal.card;
    visuals.extreme_bg_color = if skin.is_dark() {
        Color32::from_rgb(7, 10, 15)
    } else {
        Color32::from_rgb(241, 245, 249)
    };
    visuals.override_text_color = Some(pal.text);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.5, pal.accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    // Text keeps its normal color when selected, so the fill has to stay soft.
    visuals.selection.bg_fill = pal.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, pal.accent);

    let theme = if skin.is_dark() {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, visuals);

    let mut style = (*ctx.style_of(theme)).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(22.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.5, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.5, FontFamily::Monospace),
    );
    ctx.set_style_of(theme, style);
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

/// Vector-painted Sun / Crescent Moon theme toggle button (zero Unicode tofu risk).
pub fn theme_toggle_button(ui: &mut egui::Ui, skin: &mut SkinKind) -> bool {
    let size = egui::vec2(28.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&resp);
        ui.painter().rect(
            rect,
            CornerRadius::same(6),
            visuals.bg_fill,
            visuals.bg_stroke,
            StrokeKind::Inside,
        );
        let center = rect.center();
        let painter = ui.painter();
        if skin.is_dark() {
            let sun = Color32::from_rgb(251, 191, 36);
            painter.circle_filled(center, 4.5, sun);
            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::TAU / 8.0;
                let dir = egui::vec2(angle.cos(), angle.sin());
                painter.line_segment(
                    [center + dir * 6.5, center + dir * 9.2],
                    Stroke::new(1.6, sun),
                );
            }
        } else {
            let moon = Color32::from_rgb(30, 41, 59);
            painter.circle_filled(center, 6.5, moon);
            painter.circle_filled(center + egui::vec2(3.0, -2.2), 5.5, visuals.bg_fill);
        }
    }
    let clicked = resp
        .on_hover_text(tla!("Toggle Light / Dark theme"))
        .clicked();
    if clicked {
        *skin = if skin.is_dark() {
            SkinKind::CrispLight
        } else {
            SkinKind::SlateDark
        };
        apply_skin(ui.ctx(), *skin);
    }
    clicked
}

/// Crisp bordered card with optional left domain accent stripe.
pub fn card_frame(
    ui: &mut egui::Ui,
    pal: Palette,
    accent: Option<Color32>,
    body: impl FnOnce(&mut egui::Ui),
) {
    let frame = egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12));
    let resp = frame.show(ui, body);
    if let Some(color) = accent {
        let r = resp.response.rect;
        let stripe = egui::Rect::from_min_max(r.left_top(), egui::pos2(r.left() + 3.5, r.bottom()));
        ui.painter()
            .rect_filled(stripe, CornerRadius::same(2), color);
    }
}

/// Status dot drawn with vector geometry (zero Unicode glyph dependency).
pub fn status_dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}
