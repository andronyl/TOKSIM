//! A 3D map of Sado Island drawn with the egui painter (no GPU code, so it
//! runs everywhere the workstation runs): the terrain from the bundled
//! elevation model, the coastline, roads (closed sections in red), the
//! site buildings and the towns, the plume as a coloured dose-rate layer,
//! vehicles on the roads and the ferries at sea.
//!
//! The terrain is a regular triangle mesh projected in software and drawn
//! back to front (painter's algorithm). Camera: drag to orbit, right-drag
//! or Shift+drag to pan, scroll to zoom; "follow" locks onto a vehicle.
use std::sync::OnceLock;

use eframe::egui::{self, Align2, Color32, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use toksim_core::geo::{self, RoadClass};
use toksim_core::offsite::VehicleKind;
use toksim_core::site::Site;

use super::St;
use super::offsite::dose_color;
use super::style;
use crate::i18n::{Lang, lang, t, tf};

/// Vertical exaggeration of the terrain.
const VEX: f64 = 2.5;
/// Terrain mesh spacing [DEM cells].
const STEP: usize = 3;

/// Camera state.
#[derive(Clone, Debug)]
pub struct Cam {
    /// look-at point (island coordinates) [m]
    pub tx: f64,
    /// look-at point (island coordinates) [m]
    pub ty: f64,
    /// azimuth of the camera around the target [deg, from north, clockwise]
    pub yaw: f64,
    /// elevation angle [deg]
    pub pitch: f64,
    /// distance to the target [m]
    pub dist: f64,
    /// vehicle followed (id)
    pub follow: Option<u64>,
    /// layers
    pub roads: bool,
    /// plume layer
    pub plume: bool,
    /// place names
    pub labels: bool,
}

impl Default for Cam {
    fn default() -> Self {
        Self { tx: -2500.0, ty: -6000.0, yaw: 200.0, pitch: 38.0, dist: 62_000.0, follow: None, roads: true, plume: true, labels: true }
    }
}

struct Terrain {
    /// vertices: (x, y, z) island coordinates, shade 0..1, land
    v: Vec<(f64, f64, f64, f32, bool)>,
    /// triangles (vertex indices)
    tri: Vec<[u32; 3]>,
}

fn terrain() -> &'static Terrain {
    static T: OnceLock<Terrain> = OnceLock::new();
    T.get_or_init(|| {
        let g = geo::geo();
        let d = &g.dem;
        let nx = (d.nx - 1) / STEP + 1;
        let ny = (d.ny - 1) / STEP + 1;
        let mut v = Vec::with_capacity(nx * ny);
        let cell = d.cell * STEP as f64;
        for j in 0..ny {
            for i in 0..nx {
                let x = d.x0 + i as f64 * cell;
                let y = d.y0 + j as f64 * cell;
                let land = d.is_land(x, y);
                let h = if land { d.height(x, y).max(1.0) } else { -5.0 };
                // shade from the slope (sun in the south-west, low)
                let hx = d.height(x + cell, y) - d.height(x - cell, y);
                let hy = d.height(x, y + cell) - d.height(x, y - cell);
                let n = (-hx * VEX / (2.0 * cell), -hy * VEX / (2.0 * cell), 1.0);
                let len = (n.0 * n.0 + n.1 * n.1 + n.2 * n.2).sqrt();
                let sun = (-0.5, -0.45, 0.74);
                let lam = ((n.0 * sun.0 + n.1 * sun.1 + n.2 * sun.2) / len).clamp(0.0, 1.0);
                v.push((x, y, h, (0.35 + 0.65 * lam) as f32, land));
            }
        }
        let mut tri = Vec::new();
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                let a = (j * nx + i) as u32;
                let b = a + 1;
                let c = a + nx as u32;
                let dd = c + 1;
                let any_land = [a, b, c, dd].iter().any(|k| v[*k as usize].4);
                if any_land {
                    tri.push([a, b, dd]);
                    tri.push([a, dd, c]);
                }
            }
        }
        Terrain { v, tri }
    })
}

struct View {
    eye: (f64, f64, f64),
    fwd: (f64, f64, f64),
    right: (f64, f64, f64),
    up: (f64, f64, f64),
    f: f64,
    center: Pos2,
}

impl View {
    fn new(cam: &Cam, rect: Rect) -> Self {
        let (yaw, pitch) = (cam.yaw.to_radians(), cam.pitch.clamp(5.0, 89.0).to_radians());
        let ground = geo::geo().dem.height(cam.tx, cam.ty).max(0.0) * VEX;
        let eye = (cam.tx + cam.dist * pitch.cos() * yaw.sin(), cam.ty + cam.dist * pitch.cos() * yaw.cos(), ground + cam.dist * pitch.sin());
        let fwd = norm((cam.tx - eye.0, cam.ty - eye.1, ground - eye.2));
        let right = norm(cross(fwd, (0.0, 0.0, 1.0)));
        let up = cross(right, fwd);
        Self { eye, fwd, right, up, f: f64::from(rect.height()) * 1.2, center: rect.center() }
    }
    /// Screen position and depth of a world point (z already exaggerated).
    fn project(&self, x: f64, y: f64, z: f64) -> Option<(Pos2, f64)> {
        let d = (x - self.eye.0, y - self.eye.1, z - self.eye.2);
        let depth = dot(d, self.fwd);
        if depth < 50.0 {
            return None;
        }
        let sx = dot(d, self.right) / depth * self.f;
        let sy = dot(d, self.up) / depth * self.f;
        Some((Pos2::new(self.center.x + sx as f32, self.center.y - sy as f32), depth))
    }
    fn ground(&self, x: f64, y: f64, above: f64) -> Option<(Pos2, f64)> {
        let h = geo::geo().dem.height(x, y).max(0.0);
        self.project(x, y, (h + above) * VEX)
    }
}

fn norm(a: (f64, f64, f64)) -> (f64, f64, f64) {
    let l = dot(a, a).sqrt().max(1e-9);
    (a.0 / l, a.1 / l, a.2 / l)
}
fn dot(a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
    a.0 * b.0 + a.1 * b.1 + a.2 * b.2
}
fn cross(a: (f64, f64, f64), b: (f64, f64, f64)) -> (f64, f64, f64) {
    (a.1 * b.2 - a.2 * b.1, a.2 * b.0 - a.0 * b.2, a.0 * b.1 - a.1 * b.0)
}

fn land_color(h: f64, snow: bool) -> (f32, f32, f32) {
    if snow && h > 250.0 {
        return (0.93, 0.94, 0.96);
    }
    match h {
        x if x < 20.0 => (0.55, 0.66, 0.38),
        x if x < 150.0 => (0.40, 0.58, 0.30),
        x if x < 500.0 => (0.33, 0.48, 0.26),
        x if x < 800.0 => (0.48, 0.44, 0.33),
        _ => (0.62, 0.58, 0.52),
    }
}

fn vehicle_color(k: VehicleKind) -> Color32 {
    match k {
        VehicleKind::Car => Color32::from_rgb(0xFF, 0xE0, 0x40),
        VehicleKind::Bus => Color32::from_rgb(0x40, 0xC0, 0xFF),
        VehicleKind::FireEngine => Color32::from_rgb(0xFF, 0x30, 0x30),
        VehicleKind::PowerTruck => Color32::from_rgb(0xFF, 0x90, 0x20),
        VehicleKind::Ambulance => Color32::WHITE,
    }
}

/// The 3D island map display.
pub fn show(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let veh: Vec<(u64, VehicleKind, f64, f64, f64)> = s.off.vehicles.iter().map(|v| (v.id, v.kind, v.x, v.y, v.kmh)).collect();
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut st.cam.roads, t!("roads"));
        ui.checkbox(&mut st.cam.plume, t!("plume"));
        ui.checkbox(&mut st.cam.labels, t!("names"));
        if ui.button(t!("RESET VIEW")).clicked() {
            let keep = (st.cam.roads, st.cam.plume, st.cam.labels);
            st.cam = Cam::default();
            (st.cam.roads, st.cam.plume, st.cam.labels) = keep;
        }
        if ui.button(t!("SITE")).clicked() {
            st.cam.tx = geo::SITE.0;
            st.cam.ty = geo::SITE.1;
            st.cam.dist = 9000.0;
            st.cam.follow = None;
        }
        if ui.button(t!("FOLLOW NEXT VEHICLE")).clicked() && !veh.is_empty() {
            let cur = st.cam.follow.and_then(|id| veh.iter().position(|v| v.0 == id));
            let next = cur.map_or(0, |i| (i + 1) % veh.len());
            st.cam.follow = Some(veh[next].0);
            st.cam.dist = st.cam.dist.min(8000.0);
        }
        if st.cam.follow.is_some() && ui.button(t!("STOP FOLLOWING")).clicked() {
            st.cam.follow = None;
        }
        if let Some(id) = st.cam.follow {
            match veh.iter().find(|v| v.0 == id) {
                Some(v) => {
                    st.cam.tx = v.2;
                    st.cam.ty = v.3;
                    ui.label(RichText::new(tf!("following {} #{}  {:.0} km/h", t!(v.1.label()), id, v.4)).font(style::mono(11.0)));
                }
                None => st.cam.follow = None,
            }
        }
        ui.label(RichText::new(t!("drag: orbit   right-drag / Shift+drag: pan   scroll: zoom")).color(p.ink2).font(style::prop(10.0)));
    });
    let h = (ui.available_height() - 6.0).max(520.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click_and_drag());
    // camera input
    let pan = resp.dragged_by(egui::PointerButton::Secondary) || (resp.dragged() && ui.input(|i| i.modifiers.shift));
    let d = resp.drag_delta();
    if pan {
        let yaw = st.cam.yaw.to_radians();
        let k = st.cam.dist / f64::from(rect.height()) * 1.0;
        let (rx, ry) = (yaw.cos(), -yaw.sin());
        let (fx, fy) = (-yaw.sin(), -yaw.cos());
        st.cam.tx -= (f64::from(d.x) * rx - f64::from(d.y) * fx) * k;
        st.cam.ty -= (f64::from(d.x) * ry - f64::from(d.y) * fy) * k;
        st.cam.follow = None;
    } else if resp.dragged() {
        st.cam.yaw = (st.cam.yaw - f64::from(d.x) * 0.35).rem_euclid(360.0);
        st.cam.pitch = (st.cam.pitch + f64::from(d.y) * 0.25).clamp(8.0, 88.0);
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            st.cam.dist = (st.cam.dist * (1.0 - f64::from(scroll) * 0.0015)).clamp(1500.0, 160_000.0);
        }
    }
    // keyboard: arrows orbit, +/- zoom (when the map has focus)
    if resp.has_focus() || resp.hovered() {
        ui.input(|i| {
            if i.key_down(egui::Key::ArrowLeft) {
                st.cam.yaw = (st.cam.yaw + 1.5).rem_euclid(360.0);
            }
            if i.key_down(egui::Key::ArrowRight) {
                st.cam.yaw = (st.cam.yaw - 1.5).rem_euclid(360.0);
            }
            if i.key_down(egui::Key::ArrowUp) {
                st.cam.pitch = (st.cam.pitch + 1.0).min(88.0);
            }
            if i.key_down(egui::Key::ArrowDown) {
                st.cam.pitch = (st.cam.pitch - 1.0).max(8.0);
            }
            if i.key_down(egui::Key::Plus) || i.key_down(egui::Key::Equals) {
                st.cam.dist = (st.cam.dist * 0.98).max(1500.0);
            }
            if i.key_down(egui::Key::Minus) {
                st.cam.dist = (st.cam.dist * 1.02).min(160_000.0);
            }
        });
    }
    if resp.clicked() {
        resp.request_focus();
    }
    let painter = ui.painter_at(rect);
    draw(&painter, rect, s, &st.cam);
    // legend
    let leg = [
        (VehicleKind::Car, "evacuee cars"),
        (VehicleKind::Bus, "buses"),
        (VehicleKind::FireEngine, "fire engines"),
        (VehicleKind::PowerTruck, "power trucks"),
        (VehicleKind::Ambulance, "ambulances"),
    ];
    let mut y = rect.top() + 8.0;
    painter.rect_filled(Rect::from_min_size(Pos2::new(rect.left() + 6.0, y - 4.0), Vec2::new(150.0, 112.0)), 3.0, Color32::from_black_alpha(140));
    for (k, n) in leg {
        painter.circle_filled(Pos2::new(rect.left() + 16.0, y + 6.0), 4.0, vehicle_color(k));
        painter.text(Pos2::new(rect.left() + 26.0, y + 6.0), Align2::LEFT_CENTER, t!(n), style::prop(10.0), Color32::WHITE);
        y += 16.0;
    }
    painter.text(Pos2::new(rect.left() + 16.0, y + 6.0), Align2::LEFT_CENTER, t!("rings: PAZ 5 km, UPZ 30 km"), style::prop(9.5), Color32::WHITE);
    painter.text(
        rect.right_bottom() - Vec2::new(6.0, 4.0),
        Align2::RIGHT_BOTTOM,
        t!("terrain x2.5 vertical; map data © OpenStreetMap contributors (ODbL)"),
        style::prop(9.0),
        Color32::from_gray(200),
    );
}

fn draw(painter: &egui::Painter, rect: Rect, s: &Site, cam: &Cam) {
    let view = View::new(cam, rect);
    // sky and sea
    painter.rect_filled(rect, 0.0, Color32::from_rgb(0x9C, 0xC2, 0xE0));
    let horizon = rect.top() + rect.height() * (0.5 - (cam.pitch.to_radians().tan() as f32 * 0.5).min(0.5));
    painter.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), horizon.max(rect.top())), rect.max), 0.0, Color32::from_rgb(0x2A, 0x5E, 0x8C));
    let ter = terrain();
    let snow = s.u.svc.weather.snow_cm > 5.0;
    let proj: Vec<Option<(Pos2, f64)>> = ter.v.iter().map(|v| view.project(v.0, v.1, v.2.max(0.0) * VEX)).collect();
    let mut order: Vec<(f64, usize)> = Vec::with_capacity(ter.tri.len());
    for (k, t) in ter.tri.iter().enumerate() {
        let (Some(a), Some(b), Some(c)) = (proj[t[0] as usize], proj[t[1] as usize], proj[t[2] as usize]) else { continue };
        if !rect.expand(200.0).contains(a.0) && !rect.expand(200.0).contains(b.0) && !rect.expand(200.0).contains(c.0) {
            continue;
        }
        order.push((a.1 + b.1 + c.1, k));
    }
    order.sort_by(|x, y| y.0.total_cmp(&x.0));
    let mut mesh = Mesh::default();
    for (_, k) in &order {
        let t = ter.tri[*k];
        let base = mesh.vertices.len() as u32;
        for idx in t {
            let v = ter.v[idx as usize];
            let (pos, _) = proj[idx as usize].unwrap_or((Pos2::ZERO, 0.0));
            let col = if v.4 {
                let (r, g, b) = land_color(v.2, snow);
                Color32::from_rgb((r * v.3 * 255.0) as u8, (g * v.3 * 255.0) as u8, (b * v.3 * 255.0) as u8)
            } else {
                Color32::from_rgb(0x2A, 0x5E, 0x8C)
            };
            mesh.colored_vertex(pos, col);
        }
        mesh.add_triangle(base, base + 1, base + 2);
    }
    painter.add(Shape::mesh(mesh));
    let g = geo::geo();
    // coastline
    for ring in &g.coast {
        let pts: Vec<Pos2> = ring.iter().filter_map(|(x, y)| view.project(*x, *y, 2.0).map(|p| p.0)).collect();
        if pts.len() > 2 {
            painter.add(Shape::line(pts, Stroke::new(1.0, Color32::from_rgb(0xE8, 0xE0, 0xC8))));
        }
    }
    // plume: dose rate on a grid around the site
    if cam.plume && s.u.env.releases.iter().any(|(_, r)| r.noble + r.iodine + r.tritium > 0.0) {
        let n = 34;
        let half = 30_000.0;
        let cell = 2.0 * half / f64::from(n);
        for j in 0..n {
            for i in 0..n {
                let x = geo::SITE.0 - half + (f64::from(i) + 0.5) * cell;
                let y = geo::SITE.1 - half + (f64::from(j) + 0.5) * cell;
                let (sx, sy) = geo::geo_to_site(x, y);
                let r = s.u.env.dose_rate_at(sx, sy);
                if r < 0.1 {
                    continue;
                }
                let corners =
                    [(x - cell / 2.0, y - cell / 2.0), (x + cell / 2.0, y - cell / 2.0), (x + cell / 2.0, y + cell / 2.0), (x - cell / 2.0, y + cell / 2.0)];
                let pts: Vec<Pos2> = corners.iter().filter_map(|(a, b)| view.ground(*a, *b, 60.0).map(|q| q.0)).collect();
                if pts.len() == 4 {
                    let c = dose_color(r);
                    painter.add(Shape::convex_polygon(pts, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 110), Stroke::NONE));
                }
            }
        }
    }
    // roads
    if cam.roads {
        let closed: std::collections::HashSet<usize> = s.off.closures.iter().map(|c| c.edge).collect();
        let far = cam.dist > 45_000.0;
        for (k, e) in g.edges.iter().enumerate() {
            if far && matches!(e.class, RoadClass::Tertiary) {
                continue;
            }
            let pts: Vec<Pos2> = e.pts.iter().filter_map(|(x, y)| view.ground(*x, *y, 8.0).map(|q| q.0)).collect();
            if pts.len() < 2 {
                continue;
            }
            let (w, c) = if closed.contains(&k) {
                (2.5, Color32::from_rgb(0xFF, 0x20, 0x20))
            } else {
                match e.class {
                    RoadClass::Trunk => (2.0, Color32::from_rgb(0xF6, 0xC4, 0x5A)),
                    RoadClass::Primary => (1.6, Color32::from_rgb(0xF0, 0xE0, 0x90)),
                    _ => (1.0, Color32::from_rgb(0xE8, 0xE8, 0xE8)),
                }
            };
            painter.add(Shape::line(pts, Stroke::new(w, c)));
        }
    }
    // PAZ and UPZ rings
    for (r, c) in [(geo::PAZ, style::EMERG), (geo::UPZ, style::HIGH)] {
        let pts: Vec<Pos2> = (0..=96)
            .filter_map(|k| {
                let a = f64::from(k) / 96.0 * std::f64::consts::TAU;
                view.ground(geo::SITE.0 + r * a.sin(), geo::SITE.1 + r * a.cos(), 30.0).map(|q| q.0)
            })
            .collect();
        if pts.len() > 2 {
            painter.add(Shape::line(pts, Stroke::new(1.5, c)));
        }
    }
    // site buildings (boxes) and town blocks
    site_buildings(painter, &view);
    let ja = lang() == Lang::Ja;
    for c in &s.off.communities {
        let hgt = 40.0 + (f64::from(c.pop)).sqrt() * 1.5;
        box3(painter, &view, c.x, c.y, 300.0, 300.0, hgt, Color32::from_rgb(0xD8, 0xD0, 0xC0));
        if cam.labels
            && let Some((q, _)) = view.ground(c.x, c.y, hgt + 80.0)
        {
            painter.text(q, Align2::CENTER_BOTTOM, if ja { &c.ja } else { &c.name }, style::prop(10.5), Color32::WHITE);
            let r = Rect::from_center_size(q + Vec2::new(0.0, 8.0), Vec2::new(36.0, 11.0));
            painter.rect_filled(r, 2.0, dose_color(c.post_usv_h));
            painter.text(r.center(), Align2::CENTER_CENTER, tf!("{:.2}", c.post_usv_h), style::mono(8.5), Color32::BLACK);
        }
    }
    // vehicles
    for v in &s.off.vehicles {
        if let Some((q, d)) = view.ground(v.x, v.y, 20.0) {
            let r = (2200.0 / d * 60.0).clamp(2.0, 6.0) as f32;
            painter.circle_filled(q, r, vehicle_color(v.kind));
            if cam.follow == Some(v.id) {
                painter.circle_stroke(q, r + 4.0, Stroke::new(2.0, Color32::WHITE));
            }
        }
    }
    // ferries
    for f in &s.off.ferries {
        if let Some((q, _)) = view.project(f.x, f.y, 10.0) {
            painter.add(Shape::convex_polygon(
                vec![q + Vec2::new(-9.0, 0.0), q + Vec2::new(9.0, 0.0), q + Vec2::new(6.0, 5.0), q + Vec2::new(-6.0, 5.0)],
                if f.suspended { Color32::from_gray(140) } else { Color32::WHITE },
                Stroke::new(1.0, Color32::BLACK),
            ));
            if cam.labels {
                painter.text(q + Vec2::new(0.0, -4.0), Align2::CENTER_BOTTOM, if ja { &f.ja } else { &f.name }, style::prop(9.5), Color32::WHITE);
            }
        }
    }
    // the site itself
    if let Some((q, _)) = view.ground(geo::SITE.0, geo::SITE.1, 120.0)
        && cam.labels
    {
        painter.text(q, Align2::CENTER_BOTTOM, t!("research site (SBR-1, SRR-1, LSC, HCR-18)"), style::prop(10.5), Color32::from_rgb(0xFF, 0xE0, 0xE0));
    }
}

#[allow(clippy::too_many_arguments)]
fn box3(painter: &egui::Painter, view: &View, x: f64, y: f64, w: f64, d: f64, h: f64, c: Color32) {
    let g0 = geo::geo().dem.height(x, y).max(0.0);
    let corners = [(x - w / 2.0, y - d / 2.0), (x + w / 2.0, y - d / 2.0), (x + w / 2.0, y + d / 2.0), (x - w / 2.0, y + d / 2.0)];
    let bot: Vec<Option<(Pos2, f64)>> = corners.iter().map(|(a, b)| view.project(*a, *b, g0 * VEX)).collect();
    let top: Vec<Option<(Pos2, f64)>> = corners.iter().map(|(a, b)| view.project(*a, *b, (g0 + h) * VEX)).collect();
    // sides, farthest first
    let mut sides: Vec<(f64, usize)> = (0..4).filter_map(|k| Some((bot[k]?.1 + bot[(k + 1) % 4]?.1, k))).collect();
    sides.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, k) in sides {
        let (Some(a), Some(b), Some(cc), Some(dd)) = (bot[k], bot[(k + 1) % 4], top[(k + 1) % 4], top[k]) else { continue };
        let shade = if k % 2 == 0 { 0.75 } else { 0.9 };
        let col = Color32::from_rgb((f32::from(c.r()) * shade) as u8, (f32::from(c.g()) * shade) as u8, (f32::from(c.b()) * shade) as u8);
        painter.add(Shape::convex_polygon(vec![a.0, b.0, cc.0, dd.0], col, Stroke::new(0.5, Color32::from_black_alpha(80))));
    }
    let t: Vec<Pos2> = top.iter().filter_map(|q| q.map(|q| q.0)).collect();
    if t.len() == 4 {
        painter.add(Shape::convex_polygon(t, c, Stroke::new(0.5, Color32::from_black_alpha(80))));
    }
}

fn site_buildings(painter: &egui::Painter, view: &View) {
    // site-local offsets [m] of the main buildings (same layout as the site map)
    let (sx, sy) = geo::SITE;
    let blocks = [
        (-320.0, 180.0, 80.0, 80.0, 60.0, Color32::from_rgb(0xC8, 0xD0, 0xD8)), // SBR-1 reactor building
        (-200.0, 180.0, 140.0, 60.0, 35.0, Color32::from_rgb(0xB0, 0xB8, 0xC0)), // turbine hall
        (160.0, -120.0, 160.0, 120.0, 50.0, Color32::from_rgb(0xD0, 0xC8, 0xB8)), // tokamak hall
        (-560.0, -260.0, 60.0, 60.0, 30.0, Color32::from_rgb(0xD8, 0xD8, 0xE8)), // SRR-1
        (330.0, 60.0, 60.0, 50.0, 25.0, Color32::from_rgb(0xC0, 0xC0, 0xB0)),   // tritium facility
        (470.0, -520.0, 120.0, 40.0, 20.0, Color32::from_rgb(0xB8, 0xC0, 0xB0)), // HSN-1
    ];
    for (dx, dy, w, d, h, c) in blocks {
        let (x, y) = geo::site_to_geo(dx, dy);
        box3(painter, view, x, y, w, d, h, c);
    }
    // the collider ring (a few kilometres across, under the hills)
    let pts: Vec<Pos2> = (0..=72)
        .filter_map(|k| {
            let a = f64::from(k) / 72.0 * std::f64::consts::TAU;
            view.ground(sx + 1500.0 * a.sin(), sy + 1500.0 * a.cos(), 5.0).map(|q| q.0)
        })
        .collect();
    if pts.len() > 2 {
        painter.add(Shape::line(pts, Stroke::new(1.5, Color32::from_rgb(0x80, 0x60, 0xC0))));
    }
}
