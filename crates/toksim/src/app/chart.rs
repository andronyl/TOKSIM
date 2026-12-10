//! Trend and x-y charts drawn with the egui painter.  Strip charts read
//! per-pixel min/max envelopes from the historian, so drawing cost depends on the
//! chart width, not on the length of the record.
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use toksim_core::engine::Engine;

use super::style::{self, Pal};
use super::widgets::fmt;
#[allow(unused_imports)]
use crate::i18n::{t, tf};

#[derive(Clone, Copy)]
pub enum PenKind {
    Series(usize),
    Ref,
    Limit,
}

#[derive(Clone)]
pub struct Pen {
    pub ch: usize,
    pub label: &'static str,
    pub kind: PenKind,
    pub scale: f64,
}

/// A pen on a channel of any historian (collider, SMR).
pub fn pen_ch(ch: usize, label: &'static str, kind: PenKind) -> Pen {
    Pen { ch, label, kind, scale: 1.0 }
}

/// Historian source for strip charts.
pub struct Src<'a> {
    pub tr: &'a toksim_core::engine::Trend,
    pub t: f64,
    pub clock: &'a dyn Fn(f64) -> String,
}

pub fn pen(name: &str, label: &'static str, kind: PenKind) -> Pen {
    // pen names are constants checked by `every_pen_names_a_channel`; an unknown one draws channel 0
    let ch = toksim_core::engine::snapshot::channel_index(name).unwrap_or(0);
    Pen { ch, label, kind, scale: 1.0 }
}

pub fn nice_step(span: f64, n: f64) -> f64 {
    if span <= 0.0 || !span.is_finite() {
        return 1.0;
    }
    let raw = span / n;
    let mag = 10f64.powf(raw.log10().floor());
    for m in [1.0, 2.0, 2.5, 5.0, 10.0] {
        if raw <= m * mag {
            return m * mag;
        }
    }
    10.0 * mag
}

pub fn ticks(lo: f64, hi: f64, n: f64) -> (Vec<f64>, f64) {
    let step = nice_step(hi - lo, n);
    let mut v = (lo / step - 1e-9).ceil() * step;
    let mut out = Vec::new();
    while v <= hi + 1e-9 * step && out.len() < 50 {
        out.push(v);
        v += step;
    }
    (out, step)
}

fn tick_label(v: f64, step: f64) -> String {
    // snap ticks within rounding of zero, so the axis never reads "-0"
    let v = if v.abs() < 1e-6 * step.abs().max(1e-300) { 0.0 } else { v };
    if step >= 1.0 || v == 0.0 {
        if v.abs() >= 1e5 {
            return format!("{v:.1e}");
        }
        return format!("{v:.0}");
    }
    let dec = (-step.log10().floor()) as usize;
    let dec = dec.min(6);
    let s = format!("{v:.dec$}");
    if step * 10f64.powi(dec as i32) % 1.0 > 1e-6 { format!("{v:.prec$}", prec = dec + 1) } else { s }
}

fn pen_color(p: &Pal, k: PenKind) -> Color32 {
    match k {
        PenKind::Series(i) => p.series[i % 8],
        PenKind::Ref => p.ink2,
        PenKind::Limit => style::EMERG,
    }
}

pub struct StripOpts<'a> {
    pub title: &'a str,
    pub unit: &'a str,
    pub ymin: Option<f64>,
    pub ymax: Option<f64>,
    pub limits: &'a [(f64, &'a str)],
    pub height: f32,
}

impl Default for StripOpts<'_> {
    fn default() -> Self {
        Self { title: "", unit: "", ymin: None, ymax: None, limits: &[], height: 150.0 }
    }
}

const PAD_L: f32 = 48.0;
const PAD_R: f32 = 8.0;
const PAD_T: f32 = 18.0;
const PAD_B: f32 = 16.0;

#[allow(clippy::too_many_arguments)]
fn frame(
    painter: &egui::Painter,
    p: &Pal,
    r: Rect,
    plot: Rect,
    xt: &[f64],
    xstep: f64,
    xs: &dyn Fn(f64) -> f32,
    yt: &[f64],
    ystep: f64,
    ys: &dyn Fn(f64) -> f32,
    xfmt: &dyn Fn(f64) -> String,
) {
    painter.rect_filled(r, 0.0, p.surface);
    let grid = Stroke::new(1.0, p.grid);
    for &v in yt {
        painter.hline(plot.x_range(), ys(v), grid);
        painter.text(egui::pos2(plot.left() - 4.0, ys(v)), Align2::RIGHT_CENTER, tick_label(v, ystep), style::mono(10.0), p.ink2);
    }
    let mut last = f32::NEG_INFINITY;
    for &v in xt {
        let x = xs(v);
        painter.vline(x, plot.y_range(), grid);
        let s = xfmt(v);
        let w = s.len() as f32 * 6.2;
        if x - w / 2.0 > last + 6.0 && x + w / 2.0 < r.right() {
            painter.text(egui::pos2(x, plot.bottom() + 2.0), Align2::CENTER_TOP, s, style::mono(10.0), p.ink2);
            last = x + w / 2.0;
        }
    }
    let _ = xstep;
    let ax = Stroke::new(1.0, p.axis);
    painter.hline(plot.x_range(), plot.bottom(), ax);
    painter.vline(plot.left(), plot.y_range(), ax);
}

/// Time-history strip chart for historian channels.
pub fn strip(ui: &mut Ui, p: &Pal, e: &Engine, pens: &[Pen], window: Option<f64>, o: &StripOpts) {
    let clock = |t: f64| e.plant_clock(t);
    strip_src(ui, p, &Src { tr: &e.trend, t: e.t, clock: &clock }, pens, window, o);
}

pub fn strip_src(ui: &mut Ui, p: &Pal, src: &Src, pens: &[Pen], window: Option<f64>, o: &StripOpts) {
    let w = ui.available_width().max(200.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, o.height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);
    let plot = Rect::from_min_max(rect.min + Vec2::new(PAD_L, PAD_T), rect.max - Vec2::new(PAD_R, PAD_B));
    let tr = src.tr;
    let t_now = src.t;
    let (x0, x1) = match window {
        Some(wn) => {
            let a = (t_now - wn).max(0.0);
            (a, a + wn)
        }
        None => (tr.t.first().copied().unwrap_or(0.0), t_now.max(tr.t.first().copied().unwrap_or(0.0) + 1.0)),
    };
    let buckets = plot.width().max(10.0) as usize;
    let data: Vec<Vec<(f64, f32, f32)>> = pens.iter().map(|pn| tr.envelope(pn.ch, x0, x1, buckets)).collect();
    // y range from measured pens; refs only when close to the data
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (d, pn) in data.iter().zip(pens) {
        if matches!(pn.kind, PenKind::Series(_)) {
            for &(_, a, b) in d {
                lo = lo.min(f64::from(a) * pn.scale);
                hi = hi.max(f64::from(b) * pn.scale);
            }
        }
    }
    let meas_hi = hi;
    for (d, pn) in data.iter().zip(pens) {
        if !matches!(pn.kind, PenKind::Series(_)) && meas_hi.is_finite() {
            let span = meas_hi.abs().max(1e-6);
            for &(_, a, b) in d {
                let (a, b) = (f64::from(a) * pn.scale, f64::from(b) * pn.scale);
                if b <= meas_hi + 0.6 * span {
                    hi = hi.max(b);
                }
                if a >= lo - 0.6 * span {
                    lo = lo.min(a);
                }
            }
        }
    }
    for &(v, _) in o.limits {
        if meas_hi.is_finite() && v <= meas_hi.abs() * 1.6 + 1e-9 {
            hi = hi.max(v);
        }
    }
    if !lo.is_finite() {
        lo = 0.0;
        hi = 1.0;
    }
    if let Some(m) = o.ymin {
        lo = lo.min(m);
    }
    if let Some(m) = o.ymax {
        hi = hi.max(m);
    }
    if hi - lo < 1e-9 {
        let d = (hi.abs() * 0.1).max(1e-3);
        lo -= d;
        hi += d;
    }
    let span = hi - lo;
    hi += 0.06 * span;
    if o.ymin.is_none() {
        lo -= 0.06 * span;
    }
    let xs = |v: f64| plot.left() + ((v - x0) / (x1 - x0)) as f32 * plot.width();
    let ys = |v: f64| plot.bottom() - ((v - lo) / (hi - lo)) as f32 * plot.height();
    let (yt, ystep) = ticks(lo, hi, f64::from((plot.height() / 28.0).max(2.0)));
    let (xt, xstep) = ticks(x0, x1, f64::from((plot.width() / 80.0).max(2.0)));
    let xfmt = |v: f64| if xstep >= 1.0 { format!("{v:.0}") } else { format!("{v:.1}") };
    frame(&painter, p, rect, plot, &xt, xstep, &xs, &yt, ystep, &ys, &xfmt);
    let clip = painter.with_clip_rect(plot.expand(1.0));
    for &(v, lab) in o.limits {
        if v >= lo && v <= hi {
            let y = ys(v);
            clip.add(Shape::dashed_line(&[egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)], Stroke::new(1.0, style::EMERG), 5.0, 4.0));
            clip.text(egui::pos2(plot.right() - 3.0, y - 2.0), Align2::RIGHT_BOTTOM, t!(lab), style::mono(9.5), p.ink2);
        }
    }
    // reference pens first so measured traces are on top
    let mut order: Vec<usize> = (0..pens.len()).collect();
    order.sort_by_key(|&i| u8::from(matches!(pens[i].kind, PenKind::Series(_))));
    for i in order {
        let pn = &pens[i];
        let d = &data[i];
        if d.len() < 2 {
            continue;
        }
        let c = pen_color(p, pn.kind);
        let mut pts = Vec::with_capacity(d.len() * 2);
        for &(t, a, b) in d {
            let x = xs(t);
            pts.push(egui::pos2(x, ys(f64::from(a) * pn.scale)));
            if b != a {
                pts.push(egui::pos2(x, ys(f64::from(b) * pn.scale)));
            }
        }
        match pn.kind {
            PenKind::Series(_) => {
                clip.add(Shape::line(pts, Stroke::new(1.6, c)));
            }
            _ => {
                clip.add(Shape::dashed_line(&pts, Stroke::new(1.0, c), 4.0, 3.0));
            }
        }
    }
    // header: title + legend with current values
    let mut x = rect.left() + 4.0;
    let title = if o.unit.is_empty() { crate::i18n::tr(o.title) } else { format!("{}  [{}]", crate::i18n::tr(o.title), o.unit) };
    let g = painter.layout_no_wrap(title, egui::FontId::new(12.0, egui::FontFamily::Proportional), p.ink);
    let tw = g.size().x;
    painter.galley(egui::pos2(x, rect.top() + 2.0), g, p.ink);
    x += tw + 14.0;
    for pn in pens {
        let cur = tr.last(pn.ch).map_or_else(|| "---".into(), |v| fmt(v * pn.scale));
        let txt = if pens.len() == 1 { cur } else { format!("{} {}", crate::i18n::tr(pn.label), cur) };
        let tw = txt.len() as f32 * 6.3;
        if x + tw + 20.0 > rect.right() {
            break;
        }
        if pens.len() > 1 {
            let c = pen_color(p, pn.kind);
            painter.line_segment([egui::pos2(x, rect.top() + 9.0), egui::pos2(x + 12.0, rect.top() + 9.0)], Stroke::new(2.0, c));
            x += 16.0;
        }
        painter.text(egui::pos2(x, rect.top() + 2.0), Align2::LEFT_TOP, &txt, style::mono(10.5), if pens.len() == 1 { p.ink } else { p.ink2 });
        x += tw + 10.0;
    }
    // hover crosshair: one readout for every pen
    if let Some(hp) = resp.hover_pos().filter(|h| plot.contains(*h)) {
        let th = x0 + f64::from((hp.x - plot.left()) / plot.width()) * (x1 - x0);
        let mut rows = Vec::new();
        let mut snap = None;
        for pn in pens {
            if let Some((ts, v)) = tr.at(pn.ch, th) {
                snap.get_or_insert(ts);
                rows.push((pen_color(p, pn.kind), fmt(v * pn.scale), pn.label.to_string()));
            }
        }
        if let Some(ts) = snap {
            let xp = xs(ts);
            painter.vline(xp, plot.y_range(), Stroke::new(1.0, p.ink2));
            tooltip(&painter, p, rect, egui::pos2(xp, hp.y), &format!("{}  {}", (src.clock)(ts).get(11..).unwrap_or(""), o.unit), &rows);
        }
    }
}

pub fn tooltip(painter: &egui::Painter, p: &Pal, bounds: Rect, anchor: Pos2, header: &str, rows: &[(Color32, String, String)]) {
    let vw = rows.iter().map(|r| r.1.len()).max().unwrap_or(0) as f32 * 7.0;
    let lw = rows.iter().map(|r| r.2.len()).max().unwrap_or(0) as f32 * 6.3;
    let w = (24.0 + vw + 8.0 + lw).max(header.len() as f32 * 6.3) + 12.0;
    let lh = 14.0;
    let h = lh * (rows.len() + 1) as f32 + 8.0;
    let mut x = anchor.x + 12.0;
    if x + w > bounds.right() - 2.0 {
        x = anchor.x - 12.0 - w;
    }
    let y = (anchor.y - h / 2.0).clamp(bounds.top() + 2.0, (bounds.bottom() - h - 2.0).max(bounds.top() + 2.0));
    let b = Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, h));
    painter.rect_filled(b, 0.0, p.raised);
    painter.rect_stroke(b, 0.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    painter.text(egui::pos2(x + 6.0, y + 4.0), Align2::LEFT_TOP, header, style::mono(10.0), p.ink2);
    for (i, (c, v, l)) in rows.iter().enumerate() {
        let yy = y + 4.0 + lh * (i + 1) as f32 + lh / 2.0;
        painter.line_segment([egui::pos2(x + 6.0, yy), egui::pos2(x + 18.0, yy)], Stroke::new(2.0, *c));
        painter.text(egui::pos2(x + 22.0 + vw, yy), Align2::RIGHT_CENTER, v, style::mono(11.0), p.ink);
        painter.text(egui::pos2(x + 30.0 + vw, yy), Align2::LEFT_CENTER, l, style::mono(10.0), p.ink2);
    }
}

/// x-y curve for profile and operating-space plots.
#[derive(Clone)]
pub struct Curve {
    pub label: String,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub kind: PenKind,
    pub markers: bool,
    pub line: bool,
    pub point: bool,
    pub faded: bool,
    pub text: Option<String>,
}

impl Curve {
    pub fn line(label: &str, x: Vec<f64>, y: Vec<f64>, k: usize) -> Self {
        Self { label: label.into(), x, y, kind: PenKind::Series(k), markers: false, line: true, point: false, faded: false, text: None }
    }
    pub fn limit(label: &str, x: Vec<f64>, y: Vec<f64>) -> Self {
        Self { label: label.into(), x, y, kind: PenKind::Limit, markers: false, line: true, point: false, faded: false, text: Some(label.into()) }
    }
    pub fn refline(label: &str, x: Vec<f64>, y: Vec<f64>) -> Self {
        Self { label: label.into(), x, y, kind: PenKind::Ref, markers: false, line: true, point: false, faded: false, text: Some(label.into()) }
    }
}

pub struct XyOpts<'a> {
    pub title: &'a str,
    pub xlabel: &'a str,
    pub ylabel: &'a str,
    pub xrange: Option<(f64, f64)>,
    pub yrange: (Option<f64>, Option<f64>),
    pub height: f32,
    pub nearest: bool,
}

pub fn xy(ui: &mut Ui, p: &Pal, curves: &[Curve], o: &XyOpts) {
    let w = ui.available_width().max(200.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, o.height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);
    let plot = Rect::from_min_max(rect.min + Vec2::new(PAD_L, PAD_T), rect.max - Vec2::new(PAD_R, PAD_B + 12.0));
    let (x0, x1) = o.xrange.unwrap_or_else(|| {
        let mut a = f64::INFINITY;
        let mut b = f64::NEG_INFINITY;
        for c in curves.iter().filter(|c| !matches!(c.kind, PenKind::Limit)) {
            for &v in &c.x {
                a = a.min(v);
                b = b.max(v);
            }
        }
        if a.is_finite() { (a, b.max(a + 1e-6)) } else { (0.0, 1.0) }
    });
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for c in curves.iter().filter(|c| !matches!(c.kind, PenKind::Limit | PenKind::Ref)) {
        for &v in c.y.iter().filter(|v| v.is_finite()) {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    if !lo.is_finite() {
        lo = 0.0;
        hi = 1.0;
    }
    if let Some(m) = o.yrange.0 {
        lo = m;
    }
    if let Some(m) = o.yrange.1 {
        hi = m;
    } else {
        hi += 0.08 * (hi - lo).max(1e-6);
    }
    if hi - lo < 1e-9 {
        hi = lo + 1.0;
    }
    let xs = |v: f64| plot.left() + ((v - x0) / (x1 - x0)) as f32 * plot.width();
    let ys = |v: f64| plot.bottom() - ((v - lo) / (hi - lo)) as f32 * plot.height();
    let (yt, ystep) = ticks(lo, hi, f64::from((plot.height() / 28.0).max(2.0)));
    let (xt, xstep) = ticks(x0, x1, f64::from((plot.width() / 70.0).max(2.0)));
    let xfmt = |v: f64| tick_label(v, xstep);
    frame(&painter, p, rect, plot, &xt, xstep, &xs, &yt, ystep, &ys, &xfmt);
    painter.text(egui::pos2(plot.center().x, rect.bottom() - 2.0), Align2::CENTER_BOTTOM, o.xlabel, style::mono(10.0), p.ink2);
    let clip = painter.with_clip_rect(plot.expand(5.0));
    let mut order: Vec<usize> = (0..curves.len()).collect();
    order.sort_by_key(|&i| u8::from(matches!(curves[i].kind, PenKind::Series(_))));
    for i in order {
        let c = &curves[i];
        let mut col = pen_color(p, c.kind);
        if c.faded {
            col = col.gamma_multiply(0.45);
        }
        let pts: Vec<Pos2> = c.x.iter().zip(&c.y).filter(|(_, y)| y.is_finite()).map(|(&x, &y)| egui::pos2(xs(x), ys(y))).collect();
        if c.line && pts.len() > 1 {
            match c.kind {
                PenKind::Series(_) => {
                    clip.add(Shape::line(pts.clone(), Stroke::new(if c.faded { 1.3 } else { 1.8 }, col)));
                }
                _ => {
                    clip.add(Shape::dashed_line(&pts, Stroke::new(1.0, col), 5.0, 4.0));
                }
            }
        }
        if c.markers {
            for q in &pts {
                clip.circle(*q, 3.5, col, Stroke::new(1.0, p.surface));
            }
        }
        if c.point
            && let Some(q) = pts.last()
        {
            clip.circle(*q, 5.0, col, Stroke::new(2.0, p.surface));
        }
        if let (Some(t), Some(q)) = (&c.text, pts.last()) {
            clip.text(*q + Vec2::new(-3.0, -3.0), Align2::RIGHT_BOTTOM, t!(t), style::mono(9.5), p.ink2);
        }
    }
    // header and legend
    let title = if o.ylabel.is_empty() { o.title.to_string() } else { format!("{}  [{}]", o.title, o.ylabel) };
    painter.text(rect.left_top() + Vec2::new(4.0, 2.0), Align2::LEFT_TOP, &title, style::prop(12.0), p.ink);
    let legend: Vec<&Curve> = curves.iter().filter(|c| matches!(c.kind, PenKind::Series(_)) && !c.label.is_empty()).collect();
    if legend.len() >= 2 {
        let mut x = rect.left() + 10.0 + title.len() as f32 * 6.8;
        for c in legend {
            let tw = c.label.len() as f32 * 6.3;
            if x + tw + 24.0 > rect.right() {
                break;
            }
            let col = pen_color(p, c.kind);
            if c.markers && !c.line {
                painter.circle_filled(egui::pos2(x + 6.0, rect.top() + 9.0), 3.5, col);
            } else {
                painter.line_segment([egui::pos2(x, rect.top() + 9.0), egui::pos2(x + 12.0, rect.top() + 9.0)], Stroke::new(2.0, col));
            }
            x += 16.0;
            painter.text(egui::pos2(x, rect.top() + 2.0), Align2::LEFT_TOP, &c.label, style::mono(10.5), p.ink2);
            x += tw + 10.0;
        }
    }
    if let Some(hp) = resp.hover_pos().filter(|h| plot.contains(*h)) {
        let hx = x0 + f64::from((hp.x - plot.left()) / plot.width()) * (x1 - x0);
        if o.nearest {
            let mut best: Option<(f32, &Curve, usize)> = None;
            for c in curves.iter().filter(|c| matches!(c.kind, PenKind::Series(_))) {
                for (j, (&x, &y)) in c.x.iter().zip(&c.y).enumerate() {
                    if !y.is_finite() {
                        continue;
                    }
                    let d = (xs(x) - hp.x).powi(2) + (ys(y) - hp.y).powi(2);
                    if best.as_ref().is_none_or(|b| d < b.0) {
                        best = Some((d, c, j));
                    }
                }
            }
            if let Some((d, c, j)) = best.filter(|b| b.0 < 24.0 * 24.0) {
                let q = egui::pos2(xs(c.x[j]), ys(c.y[j]));
                painter.circle_stroke(q, 6.0, Stroke::new(1.0, p.ink));
                tooltip(&painter, p, rect, q, &c.label, &[(p.ink2, fmt(c.x[j]), o.xlabel.into()), (p.ink2, fmt(c.y[j]), o.ylabel.into())]);
                let _ = d;
            }
        } else {
            let mut rows = Vec::new();
            let mut snap = None;
            for c in curves.iter().filter(|c| matches!(c.kind, PenKind::Series(_)) && !c.x.is_empty()) {
                let j = c.x.iter().enumerate().min_by(|a, b| (a.1 - hx).abs().total_cmp(&(b.1 - hx).abs())).map_or(0, |a| a.0);
                snap.get_or_insert(c.x[j]);
                rows.push((pen_color(p, c.kind), fmt(c.y[j]), c.label.clone()));
            }
            if let Some(sx) = snap {
                painter.vline(xs(sx), plot.y_range(), Stroke::new(1.0, p.ink2));
                tooltip(&painter, p, rect, egui::pos2(xs(sx), hp.y), &format!("{} = {}", o.xlabel, fmt(sx)), &rows);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// `pen`, `pc` and `idx` fall back to channel 0 for an unknown name; make sure
    /// no display relies on that by resolving every name written in the sources.
    #[test]
    fn every_pen_names_a_channel() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app");
        let mut checked = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (call, collider) in [("pen(\"", false), ("idx(\"", false), ("pc(\"", true)] {
                for (i, _) in src.match_indices(call) {
                    let prev = src[..i].chars().last().unwrap_or(' ');
                    if prev.is_alphanumeric() || prev == '_' {
                        continue;
                    }
                    let rest = &src[i + call.len()..];
                    let name = &rest[..rest.find('"').unwrap()];
                    let ok = if collider {
                        toksim_core::collider::view::col_channel(name).is_some()
                    } else {
                        toksim_core::engine::snapshot::channel_index(name).is_some()
                    };
                    assert!(ok, "{}: unknown channel {name:?}", path.display());
                    checked += 1;
                }
            }
        }
        assert!(checked > 50, "only {checked} pen names found");
    }
}
