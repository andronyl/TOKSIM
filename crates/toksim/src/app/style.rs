//! Visual style: ISA-101 high-performance HMI palette (grey, colour only for
//! abnormal states) with a day and a night variant.
use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle, Visuals};
use toksim_core::control::alarms::Priority;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Theme {
    Day,
    Night,
}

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
    match p {
        Priority::Emergency => EMERG,
        Priority::High => HIGH,
        Priority::Medium => MED,
        Priority::Low => LOW,
    }
}

pub fn on_color(c: Color32) -> Color32 {
    if c == EMERG { Color32::WHITE } else { Color32::from_rgb(0x10, 0x10, 0x10) }
}

pub fn pal(t: Theme) -> Pal {
    match t {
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
    let p = pal(t);
    let mut v = if t == Theme::Day { Visuals::light() } else { Visuals::dark() };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.surface;
    v.faint_bg_color = p.raised;
    v.override_text_color = Some(p.ink);
    v.selection.bg_fill = p.select;
    v.selection.stroke = Stroke::new(1.0, p.ink);
    v.window_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.weak_bg_fill = p.raised;
    v.widgets.inactive.bg_fill = p.raised;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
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
    s.spacing.button_padding = egui::vec2(6.0, 2.0);
    s.spacing.interact_size.y = 18.0;
    ctx.set_global_style(s);
}

pub fn mono(sz: f32) -> FontId {
    FontId::new(sz, FontFamily::Monospace)
}

pub fn prop(sz: f32) -> FontId {
    FontId::new(sz, FontFamily::Proportional)
}
