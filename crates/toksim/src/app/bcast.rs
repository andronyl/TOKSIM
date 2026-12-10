//! The emergency broadcast bar of the fictional island broadcaster: a map
//! strip that zooms from all of Japan to Sado and Niigata (tsunami warning
//! coasts, seismic intensity squares, PAZ and UPZ rings, the plume and the
//! monitoring posts on a dose-rate colour scale), a scrolling ticker with
//! Japanese headlines and English underneath, and the subtitles of the
//! bulletin being read. The chime and the bulletin voice are in `audio`.
use std::sync::OnceLock;
use std::time::Instant;

use eframe::egui::{self, Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use toksim_core::broadcast::{CHANNEL, CHANNEL_JA};
use toksim_core::geo;
use toksim_core::site::Site;

use super::offsite::dose_color;
use super::style;
use crate::i18n::{t, tf};

/// Bar state on this workstation.
#[derive(Default)]
pub struct BarState {
    /// on-air serial seen (a new serial restarts the zoom)
    pub serial: u64,
    /// zoom start
    pub since: Option<Instant>,
    /// minimised
    pub small: bool,
}

/// A prefecture ring: name, Japanese name, (lon, lat) points.
type Ring = (String, String, Vec<(f32, f32)>);

fn japan() -> &'static [Ring] {
    static J: OnceLock<Vec<Ring>> = OnceLock::new();
    J.get_or_init(|| {
        include_str!("../../assets/map/japan.txt")
            .lines()
            .filter(|l| l.starts_with("R\t"))
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let pts = f.get(3)?.split(' ').filter_map(|p| p.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).collect();
                Some((f.get(1)?.to_string(), f.get(2)?.to_string(), pts))
            })
            .collect()
    })
}

/// JMA seismic intensity colours by class.
pub fn shindo_color(i: f64) -> Color32 {
    match i {
        x if x < 0.5 => Color32::from_rgb(0xF2, 0xF2, 0xFF),
        x if x < 1.5 => Color32::from_rgb(0xF2, 0xF2, 0xFF),
        x if x < 2.5 => Color32::from_rgb(0x00, 0xAA, 0xFF),
        x if x < 3.5 => Color32::from_rgb(0x00, 0x41, 0xFF),
        x if x < 4.5 => Color32::from_rgb(0xFA, 0xE6, 0x96),
        x if x < 5.0 => Color32::from_rgb(0xFF, 0xE6, 0x00),
        x if x < 5.5 => Color32::from_rgb(0xFF, 0x99, 0x00),
        x if x < 6.0 => Color32::from_rgb(0xFF, 0x28, 0x00),
        x if x < 6.5 => Color32::from_rgb(0xA5, 0x00, 0x21),
        _ => Color32::from_rgb(0xB4, 0x00, 0x68),
    }
}

/// JMA tsunami warning colours: advisory yellow, warning red, major warning purple.
pub fn tsunami_color(class: u8) -> Color32 {
    match class {
        3 => Color32::from_rgb(0xC8, 0x00, 0xFF),
        2 => Color32::from_rgb(0xFF, 0x28, 0x00),
        _ => Color32::from_rgb(0xFA, 0xF5, 0x00),
    }
}

fn region_prefecture(region: &str) -> &'static str {
    match region {
        "Sado" | "Niigata Kaetsu" | "Niigata Joetsu" => "Niigata",
        "Yamagata" => "Yamagata",
        "Toyama" => "Toyama",
        _ => "Ishikawa",
    }
}

/// The bar, shown at the top of the workstation while on air.
pub fn bar(ui: &mut Ui, s: &Site, st: &mut BarState) {
    let bc = &s.bc;
    if bc.serial != st.serial {
        st.serial = bc.serial;
        st.since = Some(Instant::now());
        st.small = false;
    }
    let h = if st.small { 34.0 } else { 168.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let pt = ui.painter_at(rect);
    pt.rect_filled(rect, 0.0, Color32::from_rgb(0x0B, 0x16, 0x2E));
    // channel badge
    let badge = Rect::from_min_size(rect.min, Vec2::new(132.0, h));
    pt.rect_filled(badge, 0.0, Color32::from_rgb(0xC8, 0x10, 0x2E));
    pt.text(badge.center_top() + Vec2::new(0.0, 4.0), Align2::CENTER_TOP, CHANNEL_JA, style::prop(16.0), Color32::WHITE);
    if !st.small {
        pt.text(badge.center_top() + Vec2::new(0.0, 26.0), Align2::CENTER_TOP, t!("TSB"), style::prop(26.0), Color32::WHITE);
        pt.text(badge.center_top() + Vec2::new(0.0, 60.0), Align2::CENTER_TOP, "緊急放送", style::prop(15.0), Color32::from_rgb(0xFF, 0xF0, 0xA0));
        pt.text(badge.center_top() + Vec2::new(0.0, 80.0), Align2::CENTER_TOP, t!("EMERGENCY"), style::prop(11.0), Color32::from_rgb(0xFF, 0xF0, 0xA0));
        pt.text(
            badge.center_bottom() - Vec2::new(0.0, 6.0),
            Align2::CENTER_BOTTOM,
            crate::i18n::datetime(s.tok.plant_time).get(11..16).unwrap_or(""),
            style::mono(18.0),
            Color32::WHITE,
        );
    }
    // map
    let map_w = if st.small { 0.0 } else { (rect.height() * 1.9).min(330.0) };
    if !st.small {
        let mrect = Rect::from_min_size(Pos2::new(badge.right(), rect.top()), Vec2::new(map_w, h));
        map(&pt, mrect, s, st);
    }
    // ticker
    let trect = Rect::from_min_max(Pos2::new(badge.right() + map_w + 8.0, rect.top()), rect.max);
    let tp = ui.painter_at(trect);
    let now = ui.input(|i| i.time) as f32;
    let ja: Vec<String> = bc.headlines.iter().map(|h| h.ja.clone()).collect();
    let en: Vec<String> = bc.headlines.iter().map(|h| h.en.clone()).collect();
    let line_ja = ja.join("　◆　");
    let line_en = en.join("   ◆   ");
    let (y_ja, y_en) = if st.small { (trect.top() + 4.0, trect.top() + 20.0) } else { (trect.top() + 10.0, trect.top() + 44.0) };
    let fs_ja = if st.small { 14.0 } else { 24.0 };
    let fs_en = if st.small { 10.0 } else { 15.0 };
    let gal = tp.layout_no_wrap(line_ja.clone(), style::prop(fs_ja), Color32::WHITE);
    let w = gal.size().x + trect.width();
    let x = trect.right() - (now * 90.0) % w;
    tp.galley(Pos2::new(x, y_ja), gal, Color32::WHITE);
    let gal_en = tp.layout_no_wrap(line_en.clone(), style::prop(fs_en), Color32::from_rgb(0xC8, 0xD8, 0xFF));
    let w2 = gal_en.size().x + trect.width();
    let x2 = trect.right() - (now * 70.0) % w2;
    tp.galley(Pos2::new(x2, y_en), gal_en, Color32::from_rgb(0xC8, 0xD8, 0xFF));
    if !st.small {
        // the latest bulletin as subtitles (Japanese, then English)
        let sub = Rect::from_min_max(Pos2::new(trect.left(), trect.top() + 72.0), Pos2::new(trect.right() - 4.0, trect.bottom() - 4.0));
        tp.rect_filled(sub, 2.0, Color32::from_black_alpha(140));
        let gj = tp.layout(bc.bulletin_ja.clone(), style::prop(13.0), Color32::WHITE, sub.width() - 12.0);
        let gh = gj.size().y;
        tp.galley(sub.min + Vec2::new(6.0, 4.0), gj, Color32::WHITE);
        let ge = tp.layout(bc.bulletin_en.clone(), style::prop(11.0), Color32::from_rgb(0xC0, 0xC0, 0xC0), sub.width() - 12.0);
        tp.galley(sub.min + Vec2::new(6.0, 8.0 + gh), ge, Color32::WHITE);
    }
    // minimise button
    let br = Rect::from_min_size(rect.right_top() + Vec2::new(-26.0, 4.0), Vec2::splat(20.0));
    let r = ui.interact(br, egui::Id::unique("bcast_min"), Sense::click()).on_hover_text(t!("minimise / restore the broadcast bar"));
    pt.text(br.center(), Align2::CENTER_CENTER, if st.small { "▾" } else { "▴" }, style::prop(14.0), Color32::WHITE);
    if r.clicked() {
        st.small = !st.small;
    }
    ui.ctx().request_repaint();
    let _ = (CHANNEL, RichText::new(""), Stroke::NONE);
}

fn map(pt: &egui::Painter, rect: Rect, s: &Site, st: &BarState) {
    // everything stays inside the map box (the coast must not spill into the ticker)
    let pt = &pt.with_clip_rect(rect);
    let bc = &s.bc;
    pt.rect_filled(rect, 0.0, Color32::from_rgb(0x14, 0x3C, 0x6E));
    // zoom from Japan to Sado and Niigata over 6 s
    let k = st.since.map_or(1.0, |t| (t.elapsed().as_secs_f32() / 6.0).clamp(0.0, 1.0));
    let k = k * k * (3.0 - 2.0 * k);
    let lerp = |a: f32, b: f32| a + (b - a) * k;
    let (lon0, lon1, lat0, lat1) = (lerp(128.0, 137.4), lerp(146.5, 140.4), lerp(30.5, 36.7), lerp(46.0, 38.75));
    // keep the aspect ratio of the rectangle
    let mid_lat = f32::midpoint(lat0, lat1);
    let cosl = mid_lat.to_radians().cos();
    let sx = rect.width() / ((lon1 - lon0) * cosl);
    let sy = rect.height() / (lat1 - lat0);
    let scale = sx.min(sy);
    let cx = f32::midpoint(lon0, lon1);
    let cy = mid_lat;
    let to = |lon: f32, lat: f32| Pos2::new(rect.center().x + (lon - cx) * cosl * scale, rect.center().y - (lat - cy) * scale);
    let coasts: Vec<(&str, u8)> = bc.coasts.iter().map(|c| (region_prefecture(&c.region), c.class)).collect();
    for (name, _ja, pts) in japan() {
        let poly: Vec<Pos2> = pts.iter().map(|(lo, la)| to(*lo, *la)).collect();
        if !poly.iter().any(|p| rect.expand(40.0).contains(*p)) {
            continue;
        }
        let fill = Color32::from_rgb(0x5E, 0x7A, 0x52);
        // concave rings: outline only plus a soft fill through the triangle fan
        let mut mesh = egui::Mesh::default();
        let c = poly.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2()) / poly.len() as f32;
        let ci = mesh.vertices.len() as u32;
        mesh.colored_vertex(c.to_pos2(), fill);
        for p in &poly {
            mesh.colored_vertex(*p, fill);
        }
        for i in 0..poly.len() as u32 {
            mesh.add_triangle(ci, ci + 1 + i, ci + 1 + (i + 1) % poly.len() as u32);
        }
        pt.add(Shape::mesh(mesh));
        let warn = coasts.iter().filter(|(n, _)| *n == name.as_str()).map(|x| x.1).max();
        let stroke = match warn {
            Some(cl) => Stroke::new(3.0, tsunami_color(cl)),
            None => Stroke::new(0.6, Color32::from_rgb(0xD8, 0xE0, 0xC8)),
        };
        pt.add(Shape::closed_line(poly, stroke));
    }
    // PAZ and UPZ rings and the plume
    let (slat, slon) = geo::to_latlon(geo::SITE.0, geo::SITE.1);
    let site = to(slon as f32, slat as f32);
    let km = scale / 111.0;
    pt.circle_stroke(site, 30.0 * km, Stroke::new(1.0, Color32::from_rgb(0xFF, 0xA0, 0x40)));
    pt.circle_stroke(site, 5.0 * km, Stroke::new(1.2, Color32::from_rgb(0xFF, 0x40, 0x40)));
    if s.u.env.releases.iter().any(|(_, r)| r.noble + r.iodine > 0.0) && km > 2.0 {
        let n = 18;
        for j in 0..n {
            for i in 0..n {
                let x = geo::SITE.0 - 30_000.0 + (f64::from(i) + 0.5) * 60_000.0 / f64::from(n);
                let y = geo::SITE.1 - 30_000.0 + (f64::from(j) + 0.5) * 60_000.0 / f64::from(n);
                let (sx2, sy2) = geo::geo_to_site(x, y);
                let r = s.u.env.dose_rate_at(sx2, sy2);
                if r > 0.5 {
                    let (la, lo) = geo::to_latlon(x, y);
                    let c = dose_color(r);
                    pt.circle_filled(
                        to(lo as f32, la as f32),
                        (60.0 / f64::from(n) * f64::from(km) * 0.6) as f32,
                        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 110),
                    );
                }
            }
        }
    }
    pt.circle_filled(site, 2.5, Color32::from_rgb(0xFF, 0x30, 0x30));
    // seismic intensity squares
    for p in &bc.intensity {
        let q = to(p.lon as f32, p.lat as f32);
        let r = Rect::from_center_size(q, Vec2::splat(13.0));
        pt.rect_filled(r, 1.0, shindo_color(p.i));
        pt.rect_stroke(r, 1.0, Stroke::new(0.8, Color32::BLACK), egui::StrokeKind::Inside);
        let lab = toksim_core::site::climate::shindo(p.i).replace("lower", "-").replace("upper", "+").replace(' ', "");
        pt.text(q, Align2::CENTER_CENTER, t!(lab), style::prop(8.5), if p.i >= 4.5 && p.i < 6.0 { Color32::BLACK } else { Color32::WHITE });
    }
    // monitoring posts (once zoomed in)
    if km > 2.5 {
        for p in &bc.posts {
            let q = to(p.lon as f32, p.lat as f32);
            pt.circle_filled(q, 3.2, dose_color(p.usv_h));
            pt.circle_stroke(q, 3.2, Stroke::new(0.5, Color32::BLACK));
            if p.usv_h >= 1.0 && km > 6.0 {
                pt.text(q + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, tf!("{:.1}", p.usv_h), style::mono(8.5), Color32::WHITE);
            }
        }
    }
    pt.text(rect.left_bottom() + Vec2::new(3.0, -2.0), Align2::LEFT_BOTTOM, t!("Natural Earth"), style::prop(7.5), Color32::from_gray(180));
}
