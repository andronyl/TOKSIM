//! HMI widgets: process value rows, analog range indicators, state tags.
use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, Ui, Vec2};

use super::style::{self, Pal};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

/// Format a value with sensible precision.
pub fn fmt(v: f64) -> String {
    if !v.is_finite() {
        return "---".into();
    }
    let a = v.abs();
    if a == 0.0 {
        "0".into()
    } else if !(1e-3..1e5).contains(&a) {
        format!("{v:.2e}")
    } else if a >= 100.0 {
        format!("{v:.1}")
    } else if a >= 10.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}

/// Abnormal-state level for a value row.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lvl {
    Normal,
    Low,
    Med,
    High,
    Emerg,
}

impl Lvl {
    pub fn color(self) -> Option<Color32> {
        match self {
            Lvl::Normal => None,
            Lvl::Low => Some(style::LOW),
            Lvl::Med => Some(style::MED),
            Lvl::High => Some(style::HIGH),
            Lvl::Emerg => Some(style::EMERG),
        }
    }
    pub fn tag(self) -> &'static str {
        match self {
            Lvl::Normal => "",
            Lvl::Low => "LO",
            Lvl::Med => "WARN",
            Lvl::High => "ALM",
            Lvl::Emerg => "TRIP",
        }
    }
}

/// Grade a value against warning / trip thresholds (high-side unless `low`).
pub fn grade(v: f64, warn: f64, trip: f64, low: bool) -> Lvl {
    let over = |x: f64| if low { v <= x } else { v >= x };
    if over(trip) {
        Lvl::High
    } else if over(warn) {
        Lvl::Med
    } else {
        Lvl::Normal
    }
}

/// Section header (dim caps text with a rule).
pub fn header(ui: &mut Ui, p: &Pal, text: &str) {
    let text = crate::i18n::tr(text);
    ui.add_space(4.0);
    ui.label(egui::RichText::new(text).font(style::prop(11.5)).color(p.ink2).strong());
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, p.border));
    ui.add_space(2.0);
}

/// A state indicator: text always shown, colour only when abnormal.
pub fn state_tag(ui: &mut Ui, p: &Pal, text: &str, lvl: Lvl, width: f32) -> egui::Response {
    let text = crate::i18n::tr(text);
    let text = text.as_str();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 18.0), Sense::click());
    let painter = ui.painter_at(rect);
    match lvl.color() {
        Some(c) => {
            painter.rect_filled(rect, 1.0, c);
            painter.text(rect.center(), Align2::CENTER_CENTER, text, style::mono(11.0), style::on_color(c));
        }
        None => {
            painter.rect_filled(rect, 1.0, p.surface);
            painter.rect_stroke(rect, 1.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
            painter.text(rect.center(), Align2::CENTER_CENTER, text, style::mono(11.0), p.ink);
        }
    }
    resp
}

/// Key/value grid helper: (label, value, unit, level)
pub fn kv_table(ui: &mut Ui, p: &Pal, id: &str, rows: &[(String, String, &str, Lvl)]) {
    egui::Grid::new(id).num_columns(4).spacing([10.0, 2.0]).striped(true).show(ui, |ui| {
        for (label, val, unit, lvl) in rows {
            let label = &crate::i18n::tr(label);
            let val = &crate::i18n::tr(val);
            if val.is_empty() && unit.is_empty() {
                ui.label(egui::RichText::new(t!(label)).strong().color(p.ink2).font(style::prop(11.0)));
                ui.label("");
                ui.label("");
                ui.label("");
                ui.end_row();
                continue;
            }
            ui.label(egui::RichText::new(t!(label)).font(style::prop(12.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(val).font(style::mono(12.0)).color(p.ink));
            });
            ui.label(egui::RichText::new(*unit).font(style::mono(11.0)).color(p.ink2));
            if *lvl != Lvl::Normal {
                state_tag(ui, p, lvl.tag(), *lvl, 38.0);
            } else {
                ui.label("");
            }
            ui.end_row();
        }
    });
}

/// ISA-101 analog indicator: value against a normal operating band and limits.
#[allow(clippy::too_many_arguments)]
pub fn analog(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    v: Option<f64>,
    unit: &str,
    range: (f64, f64),
    normal: (f64, f64),
    limits: (Option<f64>, Option<f64>),
    low_bad: bool,
) {
    let w = ui.available_width().max(220.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let lw = 150.0f32.min(w * 0.38);
    let vw = 96.0;
    painter.text(rect.left_center() + Vec2::new(2.0, 0.0), Align2::LEFT_CENTER, crate::i18n::tr(label), style::prop(11.5), p.ink2);
    let bar = Rect::from_min_max(rect.min + Vec2::new(lw, 5.0), rect.max - Vec2::new(vw, 5.0));
    painter.rect_filled(bar, 0.0, p.surface);
    let sx = |x: f64| bar.left() + ((x.clamp(range.0, range.1) - range.0) / (range.1 - range.0)) as f32 * bar.width();
    // normal band
    painter.rect_filled(Rect::from_x_y_ranges(sx(normal.0)..=sx(normal.1), bar.y_range()), 0.0, p.grid);
    painter.rect_stroke(bar, 0.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    let (warn, trip) = limits;
    for (x, c) in [(warn, style::MED), (trip, style::HIGH)] {
        if let Some(x) = x {
            painter.vline(sx(x), (bar.top() - 3.0)..=(bar.bottom() + 3.0), Stroke::new(2.0, c));
        }
    }
    let mut lvl = Lvl::Normal;
    if let Some(v) = v {
        let x = sx(v);
        // pointer
        let tri = vec![egui::pos2(x, bar.center().y), egui::pos2(x - 5.0, bar.top() - 2.0), egui::pos2(x + 5.0, bar.top() - 2.0)];
        lvl = match (warn, trip) {
            (_, Some(t)) if (low_bad && v <= t) || (!low_bad && v >= t) => Lvl::High,
            (Some(wn), _) if (low_bad && v <= wn) || (!low_bad && v >= wn) => Lvl::Med,
            _ => Lvl::Normal,
        };
        painter.add(egui::Shape::convex_polygon(tri, lvl.color().unwrap_or(p.ink), Stroke::NONE));
        painter.vline(x, bar.y_range(), Stroke::new(2.0, lvl.color().unwrap_or(p.ink)));
        painter.text(egui::pos2(bar.right() + 6.0, rect.center().y), Align2::LEFT_CENTER, tf!("{} {unit}", fmt(v)), style::mono(11.5), p.ink);
    } else {
        painter.text(egui::pos2(bar.right() + 6.0, rect.center().y), Align2::LEFT_CENTER, "---", style::mono(11.5), p.ink2);
    }
    if lvl != Lvl::Normal {
        let tag = Rect::from_min_size(egui::pos2(rect.right() - 34.0, rect.top() + 3.0), Vec2::new(32.0, 16.0));
        let c = lvl.color().unwrap_or(p.ink);
        painter.rect_filled(tag, 1.0, c);
        painter.text(tag.center(), Align2::CENTER_CENTER, lvl.tag(), style::mono(10.0), style::on_color(c));
    }
    resp.on_hover_text(tf!("normal {} .. {} {unit}", fmt(normal.0), fmt(normal.1)));
}

/// Horizontal progress bar with text.
pub fn bar(ui: &mut Ui, p: &Pal, frac: f64, text: &str, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, p.surface);
    let mut f = rect;
    f.set_width(rect.width() * frac.clamp(0.0, 1.0) as f32);
    painter.rect_filled(f, 0.0, p.series[0]);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, crate::i18n::tr(text), style::mono(10.5), p.ink);
}
