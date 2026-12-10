//! Visual style: ISA-101 high-performance HMI palette (grey, colour only for
//! abnormal states) with a day and a night variant.
use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle, Visuals};
use toksim_core::control::alarms::Priority;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Debug)]
pub enum Theme {
    Day,
    Night,
    /// high contrast: black background, white text, yellow selection, thick borders
    Contrast,
}

static CVD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Colour-blind-safe alarm and trend colours (Okabe-Ito).
static COMPACT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Compact controls: 18 px instead of the 24 px WCAG 2.5.8 minimum target size.
/// Takes effect at the next [`apply`].
pub fn set_compact(on: bool) {
    COMPACT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether compact controls are on.
pub fn compact() -> bool {
    COMPACT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Minimum height of a control [points]: 24 meets WCAG 2.2 AA target size.
pub const TARGET_SIZE: f32 = 24.0;

pub fn set_cvd(on: bool) {
    CVD.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Colour-blind-safe palette in use.
pub fn cvd() -> bool {
    CVD.load(std::sync::atomic::Ordering::Relaxed)
}

/// Okabe-Ito colours (safe for protan, deutan and tritan vision).
pub const OKABE_ITO: [Color32; 8] = [
    Color32::from_rgb(0x00, 0x72, 0xB2),
    Color32::from_rgb(0xE6, 0x9F, 0x00),
    Color32::from_rgb(0x00, 0x9E, 0x73),
    Color32::from_rgb(0xD5, 0x5E, 0x00),
    Color32::from_rgb(0xCC, 0x79, 0xA7),
    Color32::from_rgb(0x56, 0xB4, 0xE9),
    Color32::from_rgb(0xF0, 0xE4, 0x42),
    Color32::from_rgb(0x00, 0x00, 0x00),
];

#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub ink: Color32,
    pub ink2: Color32,
    pub grid: Color32,
    pub axis: Color32,
    pub border: Color32,
    pub equip: Color32,
    pub equip_off: Color32,
    pub pipe: Color32,
    pub select: Color32,
    pub series: [Color32; 8],
}

pub const EMERG: Color32 = Color32::from_rgb(0xE3, 0x1A, 0x1C);
pub const HIGH: Color32 = Color32::from_rgb(0xFF, 0x7F, 0x00);
pub const MED: Color32 = Color32::from_rgb(0xF5, 0xD0, 0x0A);
pub const LOW: Color32 = Color32::from_rgb(0x1F, 0x9B, 0xDE);

pub fn prio_color(p: Priority) -> Color32 {
    if cvd() {
        // vermillion, orange, yellow, blue: distinct in lightness as well as hue
        return match p {
            Priority::Emergency => Color32::from_rgb(0xD5, 0x5E, 0x00),
            Priority::High => Color32::from_rgb(0xE6, 0x9F, 0x00),
            Priority::Medium => Color32::from_rgb(0xF0, 0xE4, 0x42),
            Priority::Low => Color32::from_rgb(0x56, 0xB4, 0xE9),
        };
    }
    match p {
        Priority::Emergency => EMERG,
        Priority::High => HIGH,
        Priority::Medium => MED,
        Priority::Low => LOW,
    }
}

pub fn on_color(c: Color32) -> Color32 {
    // WCAG: pick the text colour with the larger contrast against the fill
    let l = rel_luminance(c);
    if (1.05) / (l + 0.05) > (l + 0.05) / 0.05 { Color32::WHITE } else { Color32::from_rgb(0x10, 0x10, 0x10) }
}

/// WCAG relative luminance.
pub fn rel_luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let x = f32::from(v) / 255.0;
        if x <= 0.039_28 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// WCAG contrast ratio between two colours.
#[cfg_attr(not(test), allow(dead_code))]
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (rel_luminance(a), rel_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub fn pal(t: Theme) -> Pal {
    let mut p = pal_base(t);
    if cvd() {
        p.series = OKABE_ITO;
        if t != Theme::Day {
            p.series[7] = Color32::from_rgb(0xE0, 0xE0, 0xE0);
        }
    }
    p
}

fn pal_base(t: Theme) -> Pal {
    match t {
        Theme::Contrast => Pal {
            bg: Color32::BLACK,
            panel: Color32::from_rgb(0x08, 0x08, 0x08),
            surface: Color32::BLACK,
            raised: Color32::from_rgb(0x20, 0x20, 0x20),
            ink: Color32::WHITE,
            ink2: Color32::from_rgb(0xE0, 0xE0, 0xE0),
            grid: Color32::from_rgb(0x40, 0x40, 0x40),
            axis: Color32::from_rgb(0xC0, 0xC0, 0xC0),
            border: Color32::WHITE,
            equip: Color32::WHITE,
            equip_off: Color32::from_rgb(0x18, 0x18, 0x18),
            pipe: Color32::from_rgb(0xD0, 0xD0, 0xD0),
            select: Color32::from_rgb(0x55, 0x48, 0x00),
            series: [
                Color32::from_rgb(0x56, 0xB4, 0xE9),
                Color32::from_rgb(0xE6, 0x9F, 0x00),
                Color32::from_rgb(0x00, 0xD0, 0x9E),
                Color32::from_rgb(0xFF, 0xFF, 0x60),
                Color32::from_rgb(0xFF, 0x8C, 0xC6),
                Color32::from_rgb(0x9E, 0xE8, 0x5A),
                Color32::from_rgb(0xC0, 0xA8, 0xFF),
                Color32::from_rgb(0xFF, 0x70, 0x70),
            ],
        },
        Theme::Day => Pal {
            bg: Color32::from_rgb(0xC8, 0xC8, 0xC8),
            panel: Color32::from_rgb(0xD4, 0xD4, 0xD4),
            surface: Color32::from_rgb(0xE2, 0xE2, 0xE2),
            raised: Color32::from_rgb(0xBC, 0xBC, 0xBC),
            ink: Color32::from_rgb(0x14, 0x14, 0x14),
            ink2: Color32::from_rgb(0x55, 0x55, 0x55),
            grid: Color32::from_rgb(0xCC, 0xCC, 0xCC),
            axis: Color32::from_rgb(0x90, 0x90, 0x90),
            border: Color32::from_rgb(0x9A, 0x9A, 0x9A),
            equip: Color32::from_rgb(0x50, 0x50, 0x50),
            equip_off: Color32::from_rgb(0xF4, 0xF4, 0xF4),
            pipe: Color32::from_rgb(0x70, 0x70, 0x70),
            select: Color32::from_rgb(0xA8, 0xB8, 0xCC),
            series: [
                Color32::from_rgb(0x25, 0x7d, 0xe0),
                Color32::from_rgb(0xf4, 0x72, 0x30),
                Color32::from_rgb(0x00, 0x9a, 0x7c),
                Color32::from_rgb(0xb8, 0x80, 0x00),
                Color32::from_rgb(0xd4, 0x5f, 0x93),
                Color32::from_rgb(0x00, 0x8a, 0x17),
                Color32::from_rgb(0x6a, 0x4c, 0xe2),
                Color32::from_rgb(0xc8, 0x36, 0x37),
            ],
        },
        Theme::Night => Pal {
            bg: Color32::from_rgb(0x1E, 0x1E, 0x1E),
            panel: Color32::from_rgb(0x26, 0x26, 0x26),
            surface: Color32::from_rgb(0x1A, 0x1A, 0x1A),
            raised: Color32::from_rgb(0x33, 0x33, 0x33),
            ink: Color32::from_rgb(0xE6, 0xE6, 0xE6),
            ink2: Color32::from_rgb(0x9C, 0x9C, 0x9C),
            grid: Color32::from_rgb(0x2E, 0x2E, 0x2E),
            axis: Color32::from_rgb(0x50, 0x50, 0x50),
            border: Color32::from_rgb(0x44, 0x44, 0x44),
            equip: Color32::from_rgb(0xB0, 0xB0, 0xB0),
            equip_off: Color32::from_rgb(0x30, 0x30, 0x30),
            pipe: Color32::from_rgb(0x88, 0x88, 0x88),
            select: Color32::from_rgb(0x2A, 0x3D, 0x55),
            series: [
                Color32::from_rgb(0x33, 0x8c, 0xed),
                Color32::from_rgb(0xe7, 0x66, 0x24),
                Color32::from_rgb(0x00, 0xa8, 0x88),
                Color32::from_rgb(0xd2, 0x8e, 0x05),
                Color32::from_rgb(0xe2, 0x4d, 0x8b),
                Color32::from_rgb(0x0a, 0xac, 0x23),
                Color32::from_rgb(0x98, 0x87, 0xef),
                Color32::from_rgb(0xeb, 0x62, 0x63),
            ],
        },
    }
}

pub fn apply(ctx: &egui::Context, t: Theme) {
    apply_with(ctx, t, compact());
}

/// Apply a theme with an explicit control size (tests use this to leave the
/// process-wide setting alone).
pub fn apply_with(ctx: &egui::Context, t: Theme, compact: bool) {
    let p = pal(t);
    let mut v = if t == Theme::Day { Visuals::light() } else { Visuals::dark() };
    if t == Theme::Contrast {
        v.selection.bg_fill = Color32::from_rgb(0xFF, 0xD7, 0x00);
    }
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.surface;
    v.faint_bg_color = p.raised;
    v.override_text_color = Some(p.ink);
    if t != Theme::Contrast {
        v.selection.bg_fill = p.select;
    }
    v.selection.stroke = Stroke::new(if t == Theme::Contrast { 2.0 } else { 1.0 }, p.ink);
    // keyboard focus is always visible (WCAG 2.4.7 / 2.4.11)
    v.widgets.active.fg_stroke = Stroke::new(2.0, p.ink);
    v.window_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.weak_bg_fill = p.raised;
    v.widgets.inactive.bg_fill = p.raised;
    v.widgets.inactive.bg_stroke = Stroke::new(if t == Theme::Contrast { 1.5 } else { 1.0 }, p.border);
    v.widgets.hovered.weak_bg_fill = p.select;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.axis);
    v.widgets.active.weak_bg_fill = p.select;
    v.window_corner_radius = egui::CornerRadius::same(0);
    v.menu_corner_radius = egui::CornerRadius::same(0);
    v.widgets.inactive.corner_radius = egui::CornerRadius::same(1);
    v.widgets.hovered.corner_radius = egui::CornerRadius::same(1);
    v.widgets.active.corner_radius = egui::CornerRadius::same(1);
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(0);
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    ctx.set_visuals_of(egui::Theme::Light, v.clone());
    ctx.set_visuals_of(egui::Theme::Dark, v);
    let mut s = (*ctx.global_style()).clone();
    s.text_styles = [
        (TextStyle::Heading, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(12.5, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace)),
        (TextStyle::Button, FontId::new(12.5, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(10.5, FontFamily::Proportional)),
    ]
    .into();
    s.spacing.item_spacing = egui::vec2(6.0, 3.0);
    if compact {
        s.spacing.button_padding = egui::vec2(6.0, 2.0);
        s.spacing.interact_size.y = 18.0;
    } else {
        // WCAG 2.5.8 target size: every control at least 24 x 24
        s.spacing.button_padding = egui::vec2(8.0, 5.0);
        s.spacing.interact_size = egui::vec2(TARGET_SIZE, TARGET_SIZE);
        s.spacing.icon_width = 16.0;
    }
    ctx.set_global_style(s);
}

pub fn mono(sz: f32) -> FontId {
    FontId::new(sz, FontFamily::Monospace)
}

pub fn prop(sz: f32) -> FontId {
    FontId::new(sz, FontFamily::Proportional)
}

#[cfg(test)]
mod tests {

    #[test]
    fn controls_meet_the_wcag_target_size_unless_compact() {
        let ctx = egui::Context::default();
        apply_with(&ctx, Theme::Day, false);
        let sp = ctx.global_style().spacing.clone();
        assert!(sp.interact_size.y >= TARGET_SIZE && sp.interact_size.x >= TARGET_SIZE);
        apply_with(&ctx, Theme::Day, true);
        assert!(ctx.global_style().spacing.interact_size.y < TARGET_SIZE);
    }

    use super::*;

    /// WCAG 2.2 AA: text on alarm colours and body text on the backgrounds
    /// keep a contrast ratio of at least 4.5:1.
    #[test]
    fn text_contrast_meets_wcag_aa() {
        for cvd_on in [false, true] {
            set_cvd(cvd_on);
            for pr in [Priority::Emergency, Priority::High, Priority::Medium, Priority::Low] {
                let c = prio_color(pr);
                assert!(contrast(on_color(c), c) >= 4.5, "{pr:?} cvd {cvd_on}: {}", contrast(on_color(c), c));
            }
            for t in [Theme::Day, Theme::Night, Theme::Contrast] {
                let p = pal(t);
                assert!(contrast(p.ink, p.bg) >= 4.5, "{t:?} ink/bg");
                assert!(contrast(p.ink, p.panel) >= 4.5, "{t:?} ink/panel");
                assert!(contrast(p.ink2, p.panel) >= 3.0, "{t:?} ink2/panel (large or secondary text)");
            }
            assert!(contrast(pal(Theme::Contrast).ink, pal(Theme::Contrast).bg) >= 7.0, "AAA in the high-contrast theme");
        }
        set_cvd(false);
    }
}
