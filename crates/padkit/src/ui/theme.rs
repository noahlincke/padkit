//! Dark graphite, one accent.

use egui::{
    vec2, Align2, Color32, Context, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use std::sync::Arc;

const fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

pub const BG: Color32 = rgb(0x0F1012);
pub const SIDEBAR: Color32 = rgb(0x0B0C0D);
pub const CARD: Color32 = rgb(0x16171A);
pub const RAISED: Color32 = rgb(0x1D1F23);
pub const HOVER: Color32 = rgb(0x24262B);
pub const BORDER: Color32 = rgb(0x26282D);
pub const BORDER_STRONG: Color32 = rgb(0x383B42);
pub const TEXT: Color32 = rgb(0xE8E9EC);
pub const MUTED: Color32 = rgb(0x9599A3);
pub const FAINT: Color32 = rgb(0x62666F);
pub const ACCENT: Color32 = rgb(0x7C8CFF);
pub const ACCENT_DIM: Color32 = rgb(0x23264A);
pub const GOOD: Color32 = rgb(0x4CC38A);
pub const WARN: Color32 = rgb(0xE5A84B);
pub const BAD: Color32 = rgb(0xE5686B);

pub const RADIUS: CornerRadius = CornerRadius::same(7);

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn install(ctx: &Context) {
    let mut f = FontDefinitions::empty();
    for (name, weight) in [("regular", 450.0), ("bold", 600.0)] {
        let mut d = FontData::from_static(include_bytes!("../../assets/Inter.ttf"));
        d.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", weight)]);
        f.font_data.insert(name.into(), Arc::new(d));
    }
    f.families.insert(FontFamily::Proportional, vec!["regular".into()]);
    f.families.insert(FontFamily::Monospace, vec!["regular".into()]);
    f.families.insert(FontFamily::Name("bold".into()), vec!["bold".into()]);
    // Games are named in every script; the system's own font covers those.
    if let Some(d) = SYSTEM_FONTS.iter().find_map(|p| std::fs::read(p).ok()) {
        f.font_data.insert("system".into(), Arc::new(FontData::from_owned(d)));
        f.families.values_mut().for_each(|v| v.push("system".into()));
    }
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles = [
            (Small, font(11.5)),
            (Body, font(13.0)),
            (Button, font(13.0)),
            (Heading, bold(17.0)),
            (Monospace, font(12.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.animation_time = 0.09;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.override_text_color = None;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, BORDER_STRONG);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(9);
        v.popup_shadow =
            egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(150) };
        v.window_shadow = v.popup_shadow;
        v.extreme_bg_color = rgb(0x0B0C0D);
        v.selection.bg_fill = ACCENT_DIM;
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        v.warn_fg_color = WARN;
        v.error_fg_color = BAD;
        v.slider_trailing_fill = true;
        let w = &mut v.widgets;
        for (state, fill, border, text) in [
            (&mut w.noninteractive, CARD, BORDER, TEXT),
            (&mut w.inactive, RAISED, BORDER, TEXT),
            (&mut w.hovered, HOVER, BORDER_STRONG, TEXT),
            (&mut w.active, HOVER, ACCENT, TEXT),
            (&mut w.open, HOVER, BORDER_STRONG, TEXT),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, border);
            state.fg_stroke = Stroke::new(1.0, text);
            state.corner_radius = RADIUS;
            state.expansion = 0.0;
        }
    });
}

const SYSTEM_FONTS: &[&str] = &[
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "C:\\Windows\\Fonts\\msyh.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
];

// ── Small pieces ────────────────────────────────────────────────────────

/// Text cut off with … where it doesn't fit.
pub fn fitted(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(8.0));
    ui.fonts_mut(|f| f.layout_job(job))
}

pub fn label(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    ui.label(egui::RichText::new(text).font(font).color(color))
}

/// A line of small grey text that wraps.
pub fn hint(ui: &mut Ui, text: &str) -> Response {
    label(ui, text, self::font(12.0), MUTED)
}

/// SMALL HEADINGS over a group.
pub fn heading(ui: &mut Ui, text: &str) {
    label(ui, text, bold(11.5), FAINT);
}

pub fn button(ui: &mut Ui, text: &str) -> Response {
    ui.button(egui::RichText::new(text).font(font(12.5))).on_hover_cursor(CursorIcon::PointingHand)
}

/// A button that is only its icon.
pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, RADIUS, HOVER);
    }
    icon.paint(ui.painter(), r.center(), 14.0, if resp.hovered() { TEXT } else { MUTED });
    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip)
}

/// An on/off switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(32.0, 18.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let fill = if *on { ACCENT } else { BORDER_STRONG };
    ui.painter().rect_filled(r, CornerRadius::same(9), fill);
    let x = egui::lerp(r.left() + 9.0..=r.right() - 9.0, t);
    ui.painter().circle_filled(egui::pos2(x, r.center().y), 6.5, TEXT);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// A search field with its icon, focused as soon as it appears.
pub fn search(ui: &mut Ui, text: &mut String, hint: &str, width: f32, focus: bool) -> Response {
    let f = egui::Frame::new()
        .fill(SIDEBAR)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(RADIUS)
        .inner_margin(egui::Margin::symmetric(9, 5));
    f.show(ui, |ui| {
        ui.set_width(width - 18.0);
        ui.spacing_mut().interact_size.y = 18.0;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            Icon::Search.paint(ui.painter(), r.center(), 13.0, FAINT);
            let edit = egui::TextEdit::singleline(text)
                .hint_text(hint)
                .frame(egui::Frame::NONE)
                .desired_width(f32::INFINITY);
            let r = ui.add(edit);
            if focus {
                r.request_focus();
            }
            r
        })
        .inner
    })
    .inner
}

/// Icons, drawn with lines so they need no font.
#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Search,
    Plus,
    Close,
    Check,
    Gear,
    Games,
    More,
    Undo,
}

impl Icon {
    pub fn paint(self, p: &egui::Painter, at: egui::Pos2, size: f32, color: Color32) {
        let s = Stroke::new(1.5, color);
        let k = size / 16.0;
        let pt = |x: f32, y: f32| at + vec2(x, y) * k;
        let line = |v: &[(f32, f32)]| {
            p.line(v.iter().map(|(x, y)| pt(*x, *y)).collect(), s);
        };
        match self {
            Icon::Search => {
                p.circle_stroke(pt(-1.0, -1.0), 4.8 * k, s);
                line(&[(2.6, 2.6), (6.5, 6.5)]);
            }
            Icon::Plus => {
                line(&[(-5.5, 0.0), (5.5, 0.0)]);
                line(&[(0.0, -5.5), (0.0, 5.5)]);
            }
            Icon::Close => {
                line(&[(-4.5, -4.5), (4.5, 4.5)]);
                line(&[(-4.5, 4.5), (4.5, -4.5)]);
            }
            Icon::Check => line(&[(-5.0, 0.5), (-1.5, 4.0), (5.5, -4.0)]),
            Icon::Gear => {
                p.circle_stroke(at, 2.3 * k, s);
                p.circle_stroke(at, 5.2 * k, s);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::TAU / 8.0;
                    let d = vec2(a.cos(), a.sin());
                    p.line_segment([at + d * 5.2 * k, at + d * 7.4 * k], Stroke::new(2.0, color));
                }
            }
            Icon::Games => {
                let r = egui::Rect::from_center_size(at, vec2(15.0, 10.0) * k);
                p.rect_stroke(r, CornerRadius::same(5), s, StrokeKind::Middle);
                line(&[(-5.0, 0.0), (-1.6, 0.0)]);
                line(&[(-3.3, -1.7), (-3.3, 1.7)]);
                p.circle_filled(pt(3.4, 0.0), 1.3 * k, color);
            }
            Icon::More => [-5.0, 0.0, 5.0].iter().for_each(|x| {
                p.circle_filled(pt(*x, 0.0), 1.4 * k, color);
            }),
            Icon::Undo => {
                line(&[(-2.0, -6.0), (-5.5, -2.5), (-2.0, 1.0)]);
                line(&[
                    (-5.5, -2.5),
                    (1.5, -2.5),
                    (4.6, -1.2),
                    (5.5, 1.5),
                    (4.6, 4.2),
                    (1.5, 5.5),
                    (-2.0, 5.5),
                ]);
            }
        }
    }
}

/// A name in a small keycap.
pub fn keycap(ui: &Ui, rect: egui::Rect, text: &str, on: bool) {
    let (fill, color) = if on { (ACCENT, SIDEBAR) } else { (RAISED, TEXT) };
    ui.painter().rect(
        rect,
        CornerRadius::same(5),
        fill,
        Stroke::new(1.0, if on { ACCENT } else { BORDER_STRONG }),
        StrokeKind::Inside,
    );
    let size = if text.chars().count() > 2 { 10.0 } else { 11.5 };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, bold(size), color);
}
