//! Plasma displays: trends, profiles, equilibrium, stability, PCS.
use eframe::egui::{self, Align2, Color32, Pos2, RichText, Shape, Stroke, Ui, Vec2};
use toksim_core::control::pcs::LoopTag;
use toksim_core::control::pid::LoopMode;
use toksim_core::engine::commands::ProgParam;
use toksim_core::engine::{Command, Engine};
use toksim_core::physics::geometry as geo;

use super::chart::{self, Curve, PenKind, StripOpts, XyOpts, pen};
use super::style::{self, Pal};
use super::widgets::{self, Lvl, fmt, grade, state_tag};
use super::{Faceplate, St};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

fn two_cols(ui: &mut Ui, f: impl FnOnce(&mut Ui, &mut Ui)) {
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        f(&mut a[0], &mut b[0]);
    });
}

pub fn plasma(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let w = st.window;
    let m = &e.cfg.machine;
    // five rows of trends sized to the display area
    let h = ((ui.available_height() - 24.0) / 5.0 - 4.0).clamp(110.0, 260.0);
    use PenKind::*;
    two_cols(ui, |a, b| {
        chart::strip(
            a,
            &p,
            e,
            &[pen("ip", "Ip", Series(0)), pen("ip_ref", "ref", Ref)],
            w,
            &StripOpts { title: "Plasma current", unit: "MA", ymin: Some(0.0), height: h, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("nbar", "ne", Series(0)), pen("ne_ref", "ref", Ref), pen("n_gw", "nGW", Limit)],
            w,
            &StripOpts { title: "Line-average density", unit: "1e20/m3", ymin: Some(0.0), height: h, ..Default::default() },
        );
        chart::strip(
            a,
            &p,
            e,
            &[pen("te0", "Te0", Series(0)), pen("ti0", "Ti0", Series(1)), pen("te_ped", "Te,ped", Series(2))],
            w,
            &StripOpts { title: "Temperatures", unit: "keV", ymin: Some(0.0), height: h, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("w_th", "W", Series(0))],
            w,
            &StripOpts { title: "Stored thermal energy", unit: "MJ", ymin: Some(0.0), height: h, ..Default::default() },
        );
        chart::strip(
            a,
            &p,
            e,
            &[pen("p_fus", "Pfus", Series(0)), pen("p_alpha", "Palpha", Series(1)), pen("pfus_ref", "ref", Ref)],
            w,
            &StripOpts { title: "Fusion power", unit: "MW", ymin: Some(0.0), height: h, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[
                pen("p_aux", "Paux", Series(0)),
                pen("p_ohm", "Pohm", Series(1)),
                pen("p_rad", "Prad", Series(2)),
                pen("p_sep", "Psep", Series(3)),
                pen("p_lh", "PLH", Ref),
            ],
            w,
            &StripOpts { title: "Heating and losses", unit: "MW", ymin: Some(0.0), height: h, ..Default::default() },
        );
        let bl = [(m.beta_n_limit, "limit")];
        chart::strip(
            a,
            &p,
            e,
            &[pen("beta_n", "betaN", Series(0))],
            w,
            &StripOpts { title: "Normalised beta", unit: "-", ymin: Some(0.0), limits: &bl, height: h, ..Default::default() },
        );
        let ql = [(2.0, "q95 = 2")];
        chart::strip(
            b,
            &p,
            e,
            &[pen("q95", "q95", Series(0))],
            w,
            &StripOpts { title: "Edge safety factor q95", unit: "-", ymin: Some(0.0), limits: &ql, height: h, ..Default::default() },
        );
        let dl = [(e.cfg.blanket.divertor_q_limit, "design limit")];
        chart::strip(
            a,
            &p,
            e,
            &[pen("q_div", "qdiv", Series(0)), pen("q_div_ref", "ref", Ref)],
            w,
            &StripOpts { title: "Divertor peak heat flux", unit: "MW/m2", ymin: Some(0.0), limits: &dl, height: h, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("halpha", "Dalpha", Series(0))],
            w,
            &StripOpts { title: "D-alpha (ELM monitor)", unit: "a.u.", ymin: Some(0.0), height: h, ..Default::default() },
        );
    });
}

pub fn profiles(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let Some(pl) = e.plasma.as_ref().filter(|pl| pl.alive && pl.has_out) else {
        ui.label(RichText::new(t!("No plasma: profile diagnostics idle.")).color(p.ink2));
        return;
    };
    let pr = &pl.profiles;
    let r: Vec<f64> = pr.rho.to_vec();
    // Thomson scattering: 20 chords sampled at 20 Hz with 5 % noise
    let need = st.ts_sample.as_ref().is_none_or(|s| e.t - s.0 >= 0.05 || s.0 > e.t);
    if need {
        let mut seed = (e.t * 1000.0) as u64 | 1;
        let mut gauss = || {
            let mut s = 0.0;
            for _ in 0..6 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                s += (seed >> 11) as f64 / (1u64 << 53) as f64;
            }
            (s - 3.0) / 0.707
        };
        let rho_ts: Vec<f64> = (0..20).map(|i| 0.04 + 0.94 * i as f64 / 19.0).collect();
        let g = pl.grid();
        let te: Vec<f64> = rho_ts.iter().map(|&x| g.interp(&pr.te, x) * (1.0 + 0.05 * gauss())).collect();
        let ne: Vec<f64> = rho_ts.iter().map(|&x| g.interp(&pr.ne, x) * (1.0 + 0.04 * gauss())).collect();
        st.ts_sample = Some((e.t, te, ne));
    }
    let (_, te_ts, ne_ts) = st.ts_sample.clone().unwrap_or_default();
    let rho_ts: Vec<f64> = (0..20).map(|i| 0.04 + 0.94 * i as f64 / 19.0).collect();
    let xh = ((ui.available_height() - 16.0) / 3.0 - 5.0).clamp(160.0, 340.0);
    let xo = |title: &'static str, y: &'static str| XyOpts {
        title,
        xlabel: "rho",
        ylabel: y,
        xrange: Some((0.0, 1.0)),
        yrange: (Some(0.0), None),
        height: xh,
        nearest: false,
    };
    two_cols(ui, |a, b| {
        let mut ts = Curve::line("Te Thomson", rho_ts.clone(), te_ts.clone(), 0);
        ts.line = false;
        ts.markers = true;
        chart::xy(a, &p, &[Curve::line("Te", r.clone(), pr.te.to_vec(), 0), Curve::line("Ti", r.clone(), pr.ti.to_vec(), 1), ts], &xo("Temperature", "keV"));
        let mut tn = Curve::line("ne Thomson", rho_ts.clone(), ne_ts.clone(), 0);
        tn.line = false;
        tn.markers = true;
        chart::xy(b, &p, &[Curve::line("ne", r.clone(), pr.ne.to_vec(), 0), tn], &xo("Electron density", "1e20/m3"));
        let mut qc = vec![Curve::line("q", r.clone(), pr.q.to_vec(), 0)];
        for (qv, lab) in [(1.0, "q = 1"), (1.5, "q = 3/2"), (2.0, "q = 2/1")] {
            qc.push(Curve::refline(lab, vec![0.0, 1.0], vec![qv, qv]));
        }
        chart::xy(a, &p, &qc, &xo("Safety factor", "-"));
        chart::xy(
            b,
            &p,
            &[
                Curve::line("alpha", r.clone(), pr.p_alpha.to_vec(), 0),
                Curve::line("aux", r.clone(), pr.p_aux.to_vec(), 1),
                Curve::line("ohmic", r.clone(), pr.p_ohm.to_vec(), 2),
                Curve::line("radiation", r.clone(), pr.p_rad.to_vec(), 3),
            ],
            &xo("Power densities", "MW/m3"),
        );
        chart::xy(
            a,
            &p,
            &[Curve::line("chi_e", r.clone(), pr.chi_e.to_vec(), 0), Curve::line("chi_i", r.clone(), pr.chi_i.to_vec(), 1)],
            &xo("Heat diffusivity", "m2/s"),
        );
        chart::xy(b, &p, &[Curve::line("pfus", r.clone(), pr.p_fus.to_vec(), 0)], &xo("Fusion power density", "MW/m3"));
    });
}

/// Te colour ramp (sequential blue), low values recede toward the surface.
fn te_color(p: &Pal, frac: f64, day: bool) -> Color32 {
    const RAMP: [(u8, u8, u8); 13] = [
        (0xcc, 0xe3, 0xfd),
        (0xb6, 0xd5, 0xf8),
        (0x9d, 0xc8, 0xf7),
        (0x84, 0xb9, 0xf3),
        (0x6a, 0xab, 0xf1),
        (0x51, 0x9c, 0xed),
        (0x33, 0x8c, 0xed),
        (0x25, 0x7d, 0xe0),
        (0x23, 0x70, 0xcd),
        (0x1b, 0x64, 0xbe),
        (0x17, 0x57, 0xac),
        (0x0f, 0x4a, 0x96),
        (0x0e, 0x3d, 0x7e),
    ];
    let f = frac.clamp(0.0, 1.0);
    let i = (f * 12.0).round() as usize;
    let (r, g, b) = if day { RAMP[i] } else { RAMP[12 - i] };
    let _ = p;
    Color32::from_rgb(r, g, b)
}

pub fn cross_section(ui: &mut Ui, e: &Engine, st: &St, size: Vec2) {
    let p = st.pal;
    let m = &e.cfg.machine;
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, p.surface);
    let (r0, a, k) = (m.r0, m.a, m.kappa);
    let rmin = r0 - 1.75 * a;
    let rmax = r0 + 1.75 * a;
    let zmax = k * a * 1.55;
    let bar_w = 56.0;
    let w = rect.width() - bar_w - 10.0;
    let h = rect.height() - 26.0;
    let sc = (w as f64 / (rmax - rmin)).min(h as f64 / (2.0 * zmax));
    let cx = rect.left() as f64 + 8.0 + (w as f64 - sc * (rmax - rmin)) / 2.0;
    let cy = rect.top() as f64 + 20.0 + h as f64 / 2.0;
    let x = |rr: f64| (cx + (rr - rmin) * sc) as f32;
    let y = |zz: f64| (cy - zz * sc) as f32;
    let poly = |rr: &[f64], zz: &[f64]| -> Vec<Pos2> { rr.iter().zip(zz).map(|(&a, &b)| egui::pos2(x(a), y(b))).collect() };
    // TF coil, CS, PF coils
    let rin = r0 - 1.55 * a;
    let rout = r0 + 1.65 * a;
    let mut tf = Vec::new();
    for i in 0..=60 {
        let t = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / 60.0;
        tf.push(egui::pos2(x(rin + (rout - rin) * t.cos()), y(zmax * 0.95 * t.sin())));
    }
    painter.add(Shape::closed_line(tf, Stroke::new(1.2, p.axis)));
    painter.rect(
        egui::Rect::from_min_max(egui::pos2(x(r0 - 1.72 * a), y(zmax * 0.85)), egui::pos2(x(r0 - 1.60 * a), y(-zmax * 0.85))),
        0.0,
        p.raised,
        Stroke::new(1.0, p.axis),
        egui::StrokeKind::Inside,
    );
    for (rr, zz) in [
        (r0 - 0.9 * a, 1.32 * k * a),
        (r0 + 0.4 * a, 1.38 * k * a),
        (r0 + 1.45 * a, 0.75 * k * a),
        (r0 + 1.45 * a, -0.75 * k * a),
        (r0 + 0.4 * a, -1.38 * k * a),
        (r0 - 0.9 * a, -1.32 * k * a),
    ] {
        let s = (0.09 * a * sc) as f32;
        painter.rect(
            egui::Rect::from_center_size(egui::pos2(x(rr), y(zz)), Vec2::splat(2.0 * s)),
            0.0,
            p.raised,
            Stroke::new(1.0, p.axis),
            egui::StrokeKind::Inside,
        );
    }
    let (rv, zv) = geo::flux_surface(r0, a * 1.22, k * 1.02, m.delta * 0.85, 1.0, 0.0, 120, 0.0);
    painter.add(Shape::closed_line(poly(&rv, &zv), Stroke::new(1.6, p.ink2)));
    let (rv2, zv2) = geo::flux_surface(r0, a * 1.32, k * 1.03, m.delta * 0.8, 1.0, 0.0, 120, 0.0);
    let vessel_col = if e.v.vv_breached {
        style::EMERG
    } else if e.v.vv_pressure > 1.0 {
        style::HIGH
    } else {
        p.axis
    };
    painter.add(Shape::closed_line(poly(&rv2, &zv2), Stroke::new(1.0, vessel_col)));
    let pl = e.plasma.as_ref().filter(|p| p.alive && p.has_out);
    let (kap, dl) = (m.kappa, m.delta);
    let zoff = pl.map(|p| -p.zpos).unwrap_or(0.0);
    let xp_r = r0 - dl * a * 1.05;
    let xp_z = -k * a * 1.08;
    let tz = xp_z - 0.42 * a;
    let tcol = if e.v.t_surf > 3420.0 {
        style::EMERG
    } else if e.v.t_surf > 1300.0 {
        style::HIGH
    } else {
        p.ink2
    };
    painter.line_segment([egui::pos2(x(xp_r - 0.30 * a), y(tz + 0.05 * a)), egui::pos2(x(xp_r - 0.18 * a), y(tz - 0.1 * a))], Stroke::new(3.0, tcol));
    painter.line_segment([egui::pos2(x(xp_r + 0.30 * a), y(tz - 0.1 * a)), egui::pos2(x(xp_r + 0.42 * a), y(tz + 0.05 * a))], Stroke::new(3.0, tcol));
    let day = st.theme == super::style::Theme::Day;
    let te_max = pl.map(|p| p.profiles.te[0].max(25.0)).unwrap_or(25.0);
    if let Some(pl) = pl {
        let o = &pl.out;
        let shift = a * a / (2.0 * r0) * (o.beta_p + o.li / 2.0);
        let g = pl.grid();
        for i in 0..20 {
            let lv = 1.0 - 0.95 * i as f64 / 19.0;
            let (rr, zz) = geo::flux_surface(r0, a, kap, dl, lv, shift, 90, zoff);
            let te = g.interp(&pl.profiles.te, lv);
            painter.add(Shape::convex_polygon(poly(&rr, &zz), te_color(&p, te / te_max, !day), Stroke::NONE));
        }
        for (lab, rq) in [("q=1", o.rho_q1), ("q=3/2", o.rho_q32), ("q=2", o.rho_q21)] {
            if rq > 0.02 && rq < 0.99 {
                let (rr, zz) = geo::flux_surface(r0, a, kap, dl, rq, shift, 90, zoff);
                let pts = poly(&rr, &zz);
                painter.add(Shape::dashed_line(&pts, Stroke::new(1.0, p.ink), 4.0, 3.0));
                painter.text(pts[8] + Vec2::new(3.0, -2.0), Align2::LEFT_BOTTOM, t!(lab), style::mono(10.0), p.ink);
            }
        }
        let ax = r0 + shift;
        let c = egui::pos2(x(ax), y(zoff));
        painter.line_segment([c - Vec2::new(4.0, 0.0), c + Vec2::new(4.0, 0.0)], Stroke::new(1.5, p.ink));
        painter.line_segment([c - Vec2::new(0.0, 4.0), c + Vec2::new(0.0, 4.0)], Stroke::new(1.5, p.ink));
        if e.ecrh.sys.p > 0.05 {
            let (rr, zz) = geo::flux_surface(r0, a, kap, dl, e.ecrh.rho.max(0.02), shift, 90, zoff);
            let tgt = egui::pos2(x(rr[14]), y(zz[14]));
            let l = egui::pos2(x(r0 + 1.05 * a), y(k * a * 1.12));
            painter.line_segment([l, tgt], Stroke::new(2.0, p.series[1]));
            painter.circle(tgt, 4.0, p.series[1], Stroke::new(1.5, p.surface));
            painter.text(l + Vec2::new(4.0, -2.0), Align2::LEFT_BOTTOM, tf!("ECRH {:.0} MW", e.ecrh.sys.p), style::mono(10.0), p.ink2);
        }
    }
    let (rs, zs) = geo::separatrix(r0, a, kap, dl, 160, zoff);
    let pts = poly(&rs, &zs);
    if pl.is_some() {
        painter.add(Shape::closed_line(pts.clone(), Stroke::new(1.6, p.ink)));
        let (i, _) = zs.iter().enumerate().fold((0, f64::INFINITY), |acc, (i, &z)| if z < acc.1 { (i, z) } else { acc });
        let xp = pts[i];
        painter.line_segment([xp, egui::pos2(x(xp_r - 0.24 * a), y(tz - 0.03 * a))], Stroke::new(1.6, p.ink));
        painter.line_segment([xp, egui::pos2(x(xp_r + 0.36 * a), y(tz - 0.03 * a))], Stroke::new(1.6, p.ink));
    } else {
        painter.add(Shape::dashed_line(&pts, Stroke::new(1.0, p.ink2), 2.0, 3.0));
    }
    painter.text(rect.left_top() + Vec2::new(6.0, 3.0), Align2::LEFT_TOP, t!("Poloidal cross-section"), style::prop(12.0), p.ink);
    let txt = match pl {
        None => "NO PLASMA".to_string(),
        Some(pl) => format!("{}-mode  R0={:.2} m  a={:.2} m  kappa={:.2}  delta={:.2}  Z={:+.3} m", pl.mode.label(), r0, a, kap, dl, -pl.zpos),
    };
    painter.text(rect.right_top() + Vec2::new(-bar_w - 8.0, 3.0), Align2::RIGHT_TOP, t!(txt), style::mono(10.5), p.ink2);
    // Te colour bar
    let bx = rect.right() - bar_w + 6.0;
    let by = rect.top() + 40.0;
    let bh = (rect.height() - 80.0).max(80.0);
    for i in 0..13 {
        let yy = by + bh - (i + 1) as f32 * bh / 13.0;
        painter.rect_filled(egui::Rect::from_min_size(egui::pos2(bx, yy), Vec2::new(12.0, bh / 13.0 + 0.5)), 0.0, te_color(&p, i as f64 / 12.0, !day));
    }
    painter.rect_stroke(egui::Rect::from_min_size(egui::pos2(bx, by), Vec2::new(12.0, bh)), 0.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    for f in [0.0, 0.25, 0.5, 0.75, 1.0] {
        painter.text(egui::pos2(bx + 15.0, by + bh - f * bh), Align2::LEFT_CENTER, tf!("{:.0}", te_max * f as f64), style::mono(10.0), p.ink2);
    }
    painter.text(egui::pos2(bx - 2.0, by - 8.0), Align2::LEFT_BOTTOM, t!("Te keV"), style::mono(10.0), p.ink2);
}

pub fn equilibrium(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let m = &e.cfg.machine;
    ui.horizontal_top(|ui| {
        let h = (ui.available_height() - 10.0).clamp(420.0, 800.0);
        let w = (ui.available_width() * 0.55).max(380.0);
        cross_section(ui, e, st, Vec2::new(w, h));
        ui.vertical(|ui| {
            let vol = geo::plasma_volume(m.r0, m.a, m.kappa, m.delta);
            let rows: Vec<(String, String, &str, Lvl)> = vec![
                ("GEOMETRY".into(), "".into(), "", Lvl::Normal),
                ("Major radius R0".into(), format!("{:.3}", m.r0), "m", Lvl::Normal),
                ("Minor radius a".into(), format!("{:.3}", m.a), "m", Lvl::Normal),
                ("Aspect ratio".into(), format!("{:.2}", m.r0 / m.a), "-", Lvl::Normal),
                ("Elongation".into(), format!("{:.3}", m.kappa), "-", Lvl::Normal),
                ("Triangularity".into(), format!("{:.3}", m.delta), "-", Lvl::Normal),
                ("Plasma volume".into(), format!("{vol:.1}"), "m3", Lvl::Normal),
                ("Toroidal field B0".into(), fmt(v.b0), "T", Lvl::Normal),
                ("CURRENT".into(), "".into(), "", Lvl::Normal),
                ("Plasma current".into(), fmt(v.ip), "MA", Lvl::Normal),
                ("q95 / q0".into(), format!("{:.2} / {:.2}", v.q95, v.q0), "-", Lvl::Normal),
                ("Internal inductance li(3)".into(), fmt(v.li), "-", Lvl::Normal),
                ("Plasma inductance".into(), format!("{:.2}", v.lp * 1e6), "uH", Lvl::Normal),
                ("Loop voltage".into(), format!("{:.3}", v.v_loop), "V", Lvl::Normal),
                ("Bootstrap / NB / EC current".into(), format!("{:.2} / {:.2} / {:.2}", v.i_bs, v.i_nbcd, v.i_eccd), "MA", Lvl::Normal),
                ("Non-inductive fraction".into(), fmt(v.f_ni), "-", Lvl::Normal),
                ("rho(q=1) / (3/2) / (2)".into(), format!("{:.2} / {:.2} / {:.2}", v.rho_q1, v.rho_q32, v.rho_q21), "-", Lvl::Normal),
                ("BETA".into(), "".into(), "", Lvl::Normal),
                ("beta_t / beta_p".into(), format!("{:.3} / {:.3}", v.beta_t, v.beta_p), "% / -", Lvl::Normal),
                ("beta_N".into(), fmt(v.beta_n), "-", grade(v.beta_n, 0.9 * m.beta_n_limit, m.beta_n_limit, false)),
                ("VERTICAL STABILITY".into(), "".into(), "", Lvl::Normal),
                ("Controllable elongation".into(), fmt(v.kappa_lim), "-", Lvl::Normal),
                ("VS margin".into(), fmt(v.vs_margin), "-", if v.plasma { grade(v.vs_margin, 0.05, 0.0, true) } else { Lvl::Normal }),
                ("Vertical position".into(), format!("{:+.3}", -v.zpos), "m", Lvl::Normal),
                ("VS3 converter".into(), if v.vs_ok { "AVAILABLE".into() } else { "FAULT".into() }, "", if v.vs_ok { Lvl::Normal } else { Lvl::High }),
            ];
            widgets::kv_table(ui, &p, "eqtab", &rows);
        });
    });
}

pub fn stability(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let tr = &e.trend;
    let idx = |n| toksim_core::engine::snapshot::channel_index(n).unwrap_or(0);
    let (tq, q95) = tr.get(idx("q95"), Some(e.t - 600.0));
    let (_, fg) = tr.get(idx("fg"), Some(e.t - 600.0));
    let (_, li) = tr.get(idx("li"), Some(e.t - 600.0));
    let (_, bn) = tr.get(idx("beta_n"), Some(e.t - 600.0));
    let ok: Vec<bool> = q95.iter().map(|&q| q > 0.5 && q < 90.0).collect();
    let inv_q: Vec<f64> = q95.iter().zip(&ok).map(|(&q, &o)| if o { 1.0 / q } else { f64::NAN }).collect();
    let fgv: Vec<f64> = fg.iter().zip(&ok).map(|(&f, &o)| if o { f } else { f64::NAN }).collect();
    let liv: Vec<f64> = li.iter().zip(&ok).map(|(&f, &o)| if o { f } else { f64::NAN }).collect();
    let bnv: Vec<f64> = bn.iter().zip(&ok).map(|(&f, &o)| if o { f } else { f64::NAN }).collect();
    let _ = tq;
    let lim = e.cfg.machine.beta_n_limit;
    two_cols(ui, |a, b| {
        let mut traj = Curve::line("trajectory (10 min)", inv_q.clone(), fgv.clone(), 0);
        traj.faded = true;
        let mut now = Curve::line("present", inv_q.last().copied().into_iter().collect(), fgv.last().copied().into_iter().collect(), 0);
        now.line = false;
        now.point = true;
        now.label = String::new();
        chart::xy(
            a,
            &p,
            &[traj, now, Curve::limit("n = nGW", vec![0.0, 0.6], vec![1.0, 1.0]), Curve::limit("q95 = 2", vec![0.5, 0.5], vec![1.3, 0.05])],
            &XyOpts {
                title: "Density limit space",
                xlabel: "1/q95",
                ylabel: "n/nGW",
                xrange: Some((0.0, 0.6)),
                yrange: (Some(0.0), Some(1.3)),
                height: 300.0,
                nearest: true,
            },
        );
        let mut traj = Curve::line("trajectory (10 min)", liv.clone(), bnv.clone(), 0);
        traj.faded = true;
        let mut now = Curve::line("", liv.last().copied().into_iter().collect(), bnv.last().copied().into_iter().collect(), 0);
        now.line = false;
        now.point = true;
        chart::xy(
            a,
            &p,
            &[
                traj,
                now,
                Curve::limit("betaN = 4 li", vec![0.5, 1.4], vec![2.0, 5.6]),
                Curve::limit(&format!("betaN = {lim:.1}"), vec![0.5, 1.4], vec![lim, lim]),
            ],
            &XyOpts {
                title: "Pressure limit space",
                xlabel: "li",
                ylabel: "betaN",
                xrange: Some((0.5, 1.4)),
                yrange: (Some(0.0), Some(4.5)),
                height: 300.0,
                nearest: true,
            },
        );
        widgets::header(b, &p, "PROXIMITY TO OPERATIONAL LIMITS");
        let al = v.plasma;
        let o = |x: f64| if al { Some(x) } else { None };
        widgets::analog(b, &p, "Greenwald fraction", o(v.fg), "", (0.0, 1.3), (0.4, 0.9), (Some(0.95), Some(1.05)), false);
        widgets::analog(b, &p, "betaN / limit", o(v.beta_n / lim), "", (0.0, 1.2), (0.2, 0.8), (Some(0.9), Some(1.0)), false);
        widgets::analog(b, &p, "q95", o(v.q95), "", (1.5, 8.0), (2.8, 7.0), (Some(2.5), Some(2.0)), true);
        widgets::analog(b, &p, "VS margin", o(v.vs_margin), "", (-0.1, 0.5), (0.08, 0.5), (Some(0.05), Some(0.0)), true);
        widgets::analog(b, &p, "Prad / Pheat", o(v.p_rad / v.p_heat.max(1e-3)), "", (0.0, 1.3), (0.1, 0.7), (Some(0.8), Some(1.0)), false);
        widgets::analog(b, &p, "Disruption predictor", o(v.risk), "", (0.0, 1.0), (0.0, 0.3), (Some(0.5), Some(e.pcs.dms_threshold)), false);
        widgets::header(b, &p, "MHD STATUS");
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("Confinement mode".into(), v.mode.into(), "", Lvl::Normal),
            ("ELM frequency".into(), format!("{:.2}", v.elm_freq), "Hz", Lvl::Normal),
            ("Last ELM energy".into(), format!("{:.2}", v.elm_dw), "MJ", Lvl::Normal),
            ("ELM heat impact".into(), format!("{:.1}", v.elm_hif), "MJ/m2s^.5", grade(v.elm_hif, 30.0, 40.0, false)),
            ("Pedestal alpha / crit".into(), format!("{:.2} / {:.2}", v.alpha_ped, v.alpha_crit), "", Lvl::Normal),
            ("Sawtooth period".into(), format!("{:.2}", v.saw_period), "s", Lvl::Normal),
            (
                "Tearing mode".into(),
                v.ntm.map(|(m, n)| format!("{m}/{n}")).unwrap_or_else(|| "-".into()),
                "",
                if v.ntm.is_some() { Lvl::Med } else { Lvl::Normal },
            ),
            ("Island width".into(), format!("{:.2}", v.ntm_w * 100.0), "cm", Lvl::Normal),
            ("Mode locked".into(), if v.locked { "YES".into() } else { "no".into() }, "", if v.locked { Lvl::High } else { Lvl::Normal }),
        ];
        widgets::kv_table(b, &p, "mhd", &rows);
        widgets::header(b, &p, "DISRUPTION MITIGATION SYSTEM");
        b.horizontal(|ui| {
            let (txt, lvl) = if e.pcs.dms_fired {
                ("FIRED", Lvl::High)
            } else if e.pcs.dms_armed {
                (if e.pcs.dms_auto { "ARMED - AUTO" } else { "ARMED - MANUAL" }, Lvl::Normal)
            } else {
                ("DISARMED", Lvl::Med)
            };
            state_tag(ui, &p, txt, lvl, 150.0);
            if ui.add(egui::Button::new(t!("FIRE DMS")).stroke(Stroke::new(1.5, style::EMERG))).clicked() {
                st.cmd(Command::DmsFire);
            }
        });
        let pens = [pen("risk", "risk", PenKind::Series(0))];
        let thr = [(e.pcs.dms_threshold, "DMS threshold")];
        chart::strip(
            b,
            &p,
            e,
            &pens,
            st.window,
            &StripOpts { title: "Disruption predictor", unit: "-", ymin: Some(0.0), ymax: Some(1.0), limits: &thr, height: 120.0 },
        );
    });
}

pub fn pcs(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    two_cols(ui, |a, b| {
        widgets::header(a, &p, "PULSE PROGRAMME (shift supervisor)");
        let pu = &e.cfg.pulse;
        egui::Grid::new("prog").num_columns(3).striped(true).spacing([10.0, 3.0]).show(a, |ui| {
            for pp in ProgParam::ALL {
                let (label, unit, lo, hi, step) = pp.meta();
                let mut v = match pp {
                    ProgParam::IpFlattop => pu.ip_flattop,
                    ProgParam::IpRampRate => pu.ip_ramp_rate,
                    ProgParam::IpRampdownRate => pu.ip_rampdown_rate,
                    ProgParam::Flattop => pu.flattop,
                    ProgParam::DensityFg => pu.density_fg,
                    ProgParam::TritiumFrac => pu.tritium_frac,
                    ProgParam::Nbi => pu.nbi,
                    ProgParam::Ecrh => pu.ecrh,
                    ProgParam::Icrh => pu.icrh,
                    ProgParam::EcrhRho => pu.ecrh_rho,
                    ProgParam::HeatingAt => pu.heating_at,
                    ProgParam::QDivTarget => pu.q_div_target,
                    ProgParam::PfusTarget => pu.pfus_target,
                };
                ui.label(t!(label));
                let r = ui.add(egui::DragValue::new(&mut v).range(lo..=hi).speed(step).update_while_editing(false));
                if r.changed() && !r.dragged() {
                    st.cmd(Command::SetProgram(pp, v));
                }
                if r.drag_stopped() {
                    st.cmd(Command::SetProgram(pp, v));
                }
                ui.label(RichText::new(unit).color(p.ink2).font(style::mono(11.0)));
                ui.end_row();
            }
            ui.label(t!("Core fuelling"));
            let mut fm = pu.fuel_mode;
            egui::ComboBox::from_id_salt("fuelmode").selected_text(fm.as_str()).show_ui(ui, |ui| {
                for m in [toksim_core::config::FuelMode::Gas, toksim_core::config::FuelMode::Pellet, toksim_core::config::FuelMode::Mixed] {
                    if ui.selectable_value(&mut fm, m, m.as_str()).clicked() {
                        st.cmd(Command::SetFuelMode(m));
                    }
                }
            });
            ui.label("");
            ui.end_row();
            ui.label(t!("Seed impurity"));
            let mut sp = pu.seed_species;
            egui::ComboBox::from_id_salt("seedsp").selected_text(sp.name()).show_ui(ui, |ui| {
                for s in toksim_core::physics::radiation::SEED_SPECIES {
                    if ui.selectable_value(&mut sp, s, s.name()).clicked() {
                        st.cmd(Command::SetSeedSpecies(s));
                    }
                }
            });
            ui.label("");
            ui.end_row();
        });
        let mut b1 = e.cfg.pulse.seeding;
        if a.checkbox(&mut b1, t!("Divertor seeding control (QDIV)")).changed() {
            st.cmd(Command::SetSeeding(b1));
        }
        let mut b2 = e.cfg.pulse.pfus_control;
        if a.checkbox(&mut b2, t!("Fusion power control (PFUS)")).changed() {
            st.cmd(Command::SetPfusControl(b2));
        }
        let mut b3 = e.cfg.pulse.rmp;
        if a.checkbox(&mut b3, t!("ELM suppression coils (RMP)")).changed() {
            st.cmd(Command::SetRmp(b3));
        }
        widgets::header(a, &p, "SUPERVISORY CONTROL");
        let mut n = e.pcs.ntm_control;
        if a.checkbox(&mut n, t!("NTM suppression by ECCD (steer to q = m/n)")).changed() {
            st.cmd(Command::SetNtmControl(n));
        }
        let mut s = e.pcs.saw_control;
        if a.checkbox(&mut s, t!("Sawtooth pacing by ECCD at q = 1")).changed() {
            st.cmd(Command::SetSawControl(s));
        }
        let mut arm = e.pcs.dms_armed;
        if a.checkbox(&mut arm, t!("DMS armed (engineer)")).changed() {
            st.cmd(Command::DmsArm(arm));
        }
        let mut auto = e.pcs.dms_auto;
        if a.checkbox(&mut auto, t!("DMS auto-fire on predictor")).changed() {
            st.cmd(Command::SetDmsAuto(auto));
        }
        a.horizontal(|ui| {
            ui.label(t!("DMS predictor threshold"));
            let mut th = e.pcs.dms_threshold;
            let r = ui.add(egui::DragValue::new(&mut th).range(0.3..=1.0).speed(0.01).update_while_editing(false));
            if r.changed() && !r.dragged() || r.drag_stopped() {
                st.cmd(Command::SetDmsThreshold(th));
            }
        });

        widgets::header(b, &p, "FEEDBACK LOOPS");
        egui::Grid::new("loops").num_columns(7).striped(true).spacing([8.0, 3.0]).show(b, |ui| {
            for h in ["Tag", "Mode", "Active", "SP", "PV", "OUT", ""] {
                ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(11.0)));
            }
            ui.end_row();
            for t in LoopTag::ALL {
                let l = e.pcs.get(t);
                if ui.link(RichText::new(&l.tag).font(style::mono(12.0))).on_hover_text(t!(l.description)).clicked() {
                    st.open(Faceplate::Loop(t));
                }
                let lvl = if l.mode == LoopMode::Man { Lvl::Med } else { Lvl::Normal };
                state_tag(ui, &p, l.mode.label(), lvl, 46.0);
                ui.label(if l.active { "YES" } else { "no" });
                ui.label(RichText::new(fmt(l.sp)).font(style::mono(11.5)));
                ui.label(RichText::new(fmt(l.pv)).font(style::mono(11.5)));
                ui.label(RichText::new(tf!("{} {}", fmt(l.out), l.out_unit)).font(style::mono(11.5)));
                if ui.small_button(t!("faceplate")).clicked() {
                    st.open(Faceplate::Loop(t));
                }
                ui.end_row();
            }
        });
        widgets::header(b, &p, "PRE-PULSE CHECKLIST");
        for (name, ok) in e.precheck() {
            b.horizontal(|ui| {
                state_tag(ui, &p, if ok { "OK" } else { "NOT MET" }, if ok { Lvl::Normal } else { Lvl::Med }, 64.0);
                ui.label(t!(name));
            });
        }
        widgets::header(b, &p, "PULSE HISTORY");
        egui::Grid::new("pulses").num_columns(7).striped(true).spacing([8.0, 2.0]).show(b, |ui| {
            for h in ["Pulse", "Dur s", "Flat s", "Pfus max", "Q", "W MJ", "Termination"] {
                ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(11.0)));
            }
            ui.end_row();
            for pr in e.pulses.iter().rev().take(12) {
                ui.label(RichText::new(tf!("{}", pr.pulse)).font(style::mono(11.0)));
                ui.label(RichText::new(tf!("{:.1}", pr.duration)).font(style::mono(11.0)));
                ui.label(RichText::new(tf!("{:.1}", pr.t_flattop)).font(style::mono(11.0)));
                ui.label(RichText::new(tf!("{:.0}", pr.max_pfus)).font(style::mono(11.0)));
                ui.label(RichText::new(tf!("{:.2}", pr.max_q)).font(style::mono(11.0)));
                ui.label(RichText::new(tf!("{:.0}", pr.max_w)).font(style::mono(11.0)));
                ui.label(RichText::new(&pr.reason).font(style::prop(11.0)));
                ui.end_row();
            }
        });
    });
}

pub fn _unused(_: Color32) {}
