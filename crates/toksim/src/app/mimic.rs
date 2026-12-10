//! Process mimic primitives (ISA-101 style) and the Level 1 plant overview.
#![allow(clippy::too_many_arguments)]
use eframe::egui::{self, Align2, Color32, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};
use toksim_core::engine::Engine;
use toksim_core::plant::cooling::PumpState;
use toksim_core::plant::electrical::DieselState;

use super::style::{self, Pal};
use super::widgets::{Lvl, fmt};
use super::{Disp, Faceplate, St};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Eq {
    Running,
    Stopped,
    Tripped,
    Failed,
    Tagged,
}

impl Eq {
    pub fn from_pump(s: PumpState) -> Self {
        match s {
            PumpState::Running => Eq::Running,
            PumpState::Stopped => Eq::Stopped,
            PumpState::Tripped => Eq::Tripped,
            PumpState::Failed => Eq::Failed,
            PumpState::TaggedOut => Eq::Tagged,
        }
    }
    pub fn from_diesel(s: DieselState) -> Self {
        match s {
            DieselState::Running | DieselState::Starting => Eq::Running,
            DieselState::Standby => Eq::Stopped,
            DieselState::Failed => Eq::Failed,
            DieselState::TaggedOut => Eq::Tagged,
        }
    }
    fn abnormal(self) -> Option<Color32> {
        match self {
            Eq::Tripped => Some(style::HIGH),
            Eq::Failed => Some(style::EMERG),
            Eq::Tagged => Some(style::LOW),
            _ => None,
        }
    }
}

pub struct Canvas<'a> {
    pub painter: Painter,
    pub rect: Rect,
    pub p: &'a Pal,
    pub resp: Response,
    pub ui_clicks: Vec<(Rect, Faceplate)>,
    pub nav: Vec<(Rect, Disp)>,
    /// design-space height (width is always 1000)
    pub dh: f32,
}

impl<'a> Canvas<'a> {
    pub fn new(ui: &mut Ui, p: &'a Pal, size: Vec2) -> Self {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, p.surface);
        Self { painter, rect, p, resp, ui_clicks: Vec::new(), nav: Vec::new(), dh: 600.0 }
    }
    /// a canvas whose drawing occupies 1000 x `dh` design units
    pub fn with_height(ui: &mut Ui, p: &'a Pal, size: Vec2, dh: f32) -> Self {
        let mut c = Self::new(ui, p, size);
        c.dh = dh;
        c
    }
    /// map normalised (0..1000, 0..dh) design coordinates to screen
    pub fn at(&self, x: f32, y: f32) -> Pos2 {
        let s = self.s();
        let ox = self.rect.left() + (self.rect.width() - 1000.0 * s) / 2.0;
        egui::pos2(ox + x * s, self.rect.top() + y * s)
    }
    pub fn s(&self) -> f32 {
        (self.rect.width() / 1000.0).min(self.rect.height() / self.dh)
    }
    pub fn pipe(&self, pts: &[(f32, f32)], active: bool) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.at(x, y)).collect();
        let w = if active { 2.5 } else { 1.5 };
        let c = if active { self.p.pipe } else { self.p.axis };
        self.painter.add(egui::Shape::line(v, Stroke::new(w * self.s().max(0.6), c)));
    }
    pub fn text(&self, x: f32, y: f32, t: &str, sz: f32, c: Color32, al: Align2) {
        self.painter.text(self.at(x, y), al, crate::i18n::tr(t), style::mono(sz * self.s().clamp(0.75, 1.3)), c);
    }
    pub fn label(&self, x: f32, y: f32, t: &str) {
        self.text(x, y, t, 11.0, self.p.ink2, Align2::CENTER_TOP);
    }
    pub fn pump(&mut self, x: f32, y: f32, tag: &str, st: Eq, fp: Option<Faceplate>) {
        let c = self.at(x, y);
        let r = 13.0 * self.s().max(0.7);
        let ab = st.abnormal();
        let fill = if st == Eq::Running { self.p.equip } else { self.p.equip_off };
        self.painter.circle(c, r, fill, Stroke::new(if ab.is_some() { 3.0 } else { 1.5 }, ab.unwrap_or(self.p.equip)));
        // impeller triangle
        let tri = vec![c + Vec2::new(-r * 0.5, -r * 0.6), c + Vec2::new(r * 0.7, 0.0), c + Vec2::new(-r * 0.5, r * 0.6)];
        self.painter.add(egui::Shape::closed_line(tri, Stroke::new(1.0, if st == Eq::Running { self.p.equip_off } else { self.p.equip })));
        self.painter.text(c + Vec2::new(0.0, r + 2.0), Align2::CENTER_TOP, tag, style::mono(10.0), self.p.ink);
        let stxt = match st {
            Eq::Running => "",
            Eq::Stopped => "STOP",
            Eq::Tripped => "TRIP",
            Eq::Failed => "FAIL",
            Eq::Tagged => "TAG",
        };
        if !stxt.is_empty() {
            self.painter.text(c + Vec2::new(0.0, r + 14.0), Align2::CENTER_TOP, crate::i18n::tr(stxt), style::mono(10.0), ab.unwrap_or(self.p.ink2));
        }
        if let Some(f) = fp {
            self.ui_clicks.push((Rect::from_center_size(c, Vec2::splat(2.0 * r + 6.0)), f));
        }
    }
    pub fn valve(&self, x: f32, y: f32, open: bool, tag: &str, abnormal: Option<Color32>) {
        let c = self.at(x, y);
        let r = 8.0 * self.s().max(0.7);
        let pts1 = vec![c + Vec2::new(-r, -r * 0.7), c, c + Vec2::new(-r, r * 0.7)];
        let pts2 = vec![c + Vec2::new(r, -r * 0.7), c, c + Vec2::new(r, r * 0.7)];
        let fill = if open { self.p.equip } else { self.p.equip_off };
        let st = Stroke::new(1.5, abnormal.unwrap_or(self.p.equip));
        self.painter.add(egui::Shape::convex_polygon(pts1, fill, st));
        self.painter.add(egui::Shape::convex_polygon(pts2, fill, st));
        self.painter.text(c + Vec2::new(0.0, -r - 1.0), Align2::CENTER_BOTTOM, tag, style::mono(9.5), self.p.ink2);
        if !open {
            self.painter.text(c + Vec2::new(0.0, r + 1.0), Align2::CENTER_TOP, crate::i18n::tr("CLOSED"), style::mono(9.5), abnormal.unwrap_or(self.p.ink2));
        }
    }
    pub fn breaker(&self, x: f32, y: f32, closed: bool, tag: &str) {
        let c = self.at(x, y);
        let r = 7.0 * self.s().max(0.7);
        let rr = Rect::from_center_size(c, Vec2::splat(2.0 * r));
        self.painter.rect(rr, 0.0, if closed { self.p.equip } else { self.p.equip_off }, Stroke::new(1.5, self.p.equip), egui::StrokeKind::Inside);
        self.painter.text(c + Vec2::new(r + 3.0, 0.0), Align2::LEFT_CENTER, tag, style::mono(9.5), self.p.ink2);
    }
    /// Equipment block with a title and value lines; clickable to navigate.
    pub fn block(&mut self, x: f32, y: f32, w: f32, h: f32, title: &str, lines: &[(String, Lvl)], nav: Option<Disp>) {
        let r = Rect::from_min_max(self.at(x, y), self.at(x + w, y + h));
        let worst = lines.iter().map(|l| l.1).fold(Lvl::Normal, |a, b| if lvl_rank(b) > lvl_rank(a) { b } else { a });
        let stroke = match worst.color() {
            Some(c) => Stroke::new(2.5, c),
            None => Stroke::new(1.0, self.p.border),
        };
        self.painter.rect(r, 0.0, self.p.panel, stroke, egui::StrokeKind::Inside);
        self.painter.text(
            r.left_top() + Vec2::new(5.0, 3.0),
            Align2::LEFT_TOP,
            crate::i18n::tr(title),
            style::prop(11.5 * self.s().clamp(0.8, 1.2)),
            self.p.ink2,
        );
        let lh = 14.0 * self.s().clamp(0.8, 1.2);
        for (i, (t, l)) in lines.iter().enumerate() {
            let pos = r.left_top() + Vec2::new(6.0, 18.0 * self.s().clamp(0.8, 1.2) + i as f32 * lh);
            if pos.y + lh > r.bottom() {
                break;
            }
            let c = match l.color() {
                Some(c) => {
                    let tr = Rect::from_min_size(pos - Vec2::new(2.0, 0.0), Vec2::new(r.width() - 8.0, lh));
                    self.painter.rect_filled(tr, 0.0, c);
                    style::on_color(c)
                }
                None => self.p.ink,
            };
            self.painter.text(pos, Align2::LEFT_TOP, crate::i18n::tr(t), style::mono(11.0 * self.s().clamp(0.8, 1.15)), c);
        }
        if let Some(d) = nav {
            self.nav.push((r, d));
        }
    }
    pub fn finish(self, st: &mut St) {
        if self.resp.clicked()
            && let Some(pos) = self.resp.interact_pointer_pos()
        {
            for (r, f) in &self.ui_clicks {
                if r.contains(pos) {
                    st.open(*f);
                    return;
                }
            }
            for (r, d) in &self.nav {
                if r.contains(pos) {
                    st.disp = *d;
                    return;
                }
            }
        }
    }
}

fn lvl_rank(l: Lvl) -> u8 {
    match l {
        Lvl::Normal => 0,
        Lvl::Low => 1,
        Lvl::Med => 2,
        Lvl::High => 3,
        Lvl::Emerg => 4,
    }
}

pub fn on_off(b: bool) -> &'static str {
    if b { "ON" } else { "OFF" }
}

/// Level 1: the whole plant on one screen.
pub fn overview(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let size = Vec2::new(ui.available_width(), (ui.available_height() - 6.0).max(420.0));
    let mut c = Canvas::new(ui, &p, size);
    let g = |x: f64, w: f64, t: f64, low: bool| super::widgets::grade(x, w, t, low);
    // electrical
    c.block(
        10.0,
        10.0,
        190.0,
        120.0,
        "ELECTRICAL",
        &[
            (format!("grid       {}", if e.elec.grid { "CONNECTED" } else { "LOST" }), if e.elec.grid { Lvl::Normal } else { Lvl::High }),
            (format!("class IV   {}", on_off(v.class4)), if v.class4 { Lvl::Normal } else { Lvl::High }),
            (
                format!("class III  A {}  B {}", on_off(v.class3a), on_off(v.class3b)),
                if v.sbo {
                    Lvl::Emerg
                } else if !(v.class3a && v.class3b) {
                    Lvl::Med
                } else {
                    Lvl::Normal
                },
            ),
            (format!("EDG A      {}", v.edg_a), Lvl::Normal),
            (format!("EDG B      {}", v.edg_b), Lvl::Normal),
            (format!("battery    {:.0} %", v.battery * 100.0), g(v.battery, 0.8, 0.25, true)),
            (format!("load       {:.0} MWe", v.p_recirc), Lvl::Normal),
        ],
        Some(Disp::Electrical),
    );
    // magnets
    c.block(
        10.0,
        150.0,
        190.0,
        120.0,
        "MAGNETS & CRYO",
        &[
            (format!("TF {}", v.tf_state), if v.tf_fast_discharge || v.tf_arc { Lvl::High } else { Lvl::Normal }),
            (format!("B0         {:.2} T", v.b0), Lvl::Normal),
            (format!("TF margin  {:.2} K", v.tf_margin), if v.tf_on { g(v.tf_margin, 1.0, 0.3, true) } else { Lvl::Normal }),
            (format!("CS flux    {:.0} %", v.cs_frac * 100.0), Lvl::Normal),
            (format!("cryo load  {:.1}/{:.0} kW", v.cryo_load, v.cryo_cap), g(v.cryo_load / v.cryo_cap.max(1e-3), 0.9, 1.0, false)),
            (format!("cryostat   {:.1e} Pa", v.cryostat_pressure), g(v.cryostat_pressure, 1e-2, 1e3, false)),
        ],
        Some(Disp::Magnets),
    );
    // heating & fuelling
    c.block(
        10.0,
        290.0,
        190.0,
        135.0,
        "H&CD",
        &[
            (format!("NBI   {:5.1} MW {}", v.p_nbi, v.nbi_state), if v.nbi_state == "TRIPPED" { Lvl::Med } else { Lvl::Normal }),
            (format!("ECRH  {:5.1} MW {}", v.p_ec, v.ecrh_state), if v.ecrh_state == "TRIPPED" { Lvl::Med } else { Lvl::Normal }),
            (format!("ICRH  {:5.1} MW {}", v.p_ic, v.icrh_state), if v.icrh_state == "TRIPPED" { Lvl::Low } else { Lvl::Normal }),
            (format!("gas {:.1} Pa m3/s  pel {:.1} Hz", v.gas, v.pellet_hz), if v.valve_stuck { Lvl::High } else { Lvl::Normal }),
            (format!("seed {:.2} e20/s", v.seed), Lvl::Normal),
        ],
        Some(Disp::Hcd),
    );
    // tokamak
    let tok = Rect::from_min_max(c.at(250.0, 40.0), c.at(560.0, 400.0));
    c.painter.rect(tok, 6.0, p.panel, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    c.text(255.0, 44.0, "TOKAMAK", 12.0, p.ink2, Align2::LEFT_TOP);
    // vessel outline and plasma
    let ctr = c.at(405.0, 210.0);
    let s = c.s();
    let vessel_col = if v.vv_breached {
        style::EMERG
    } else if v.vv_pressure > 1.0 {
        style::HIGH
    } else {
        p.equip
    };
    let vv: Vec<Pos2> = (0..64)
        .map(|i| {
            let t = i as f32 / 64.0 * std::f32::consts::TAU;
            ctr + Vec2::new(75.0 * s * (t + 0.3 * t.sin()).cos(), -120.0 * s * t.sin())
        })
        .collect();
    c.painter.add(egui::Shape::closed_line(vv, Stroke::new(2.0, vessel_col)));
    if v.plasma {
        let fill = if v.mode == "H" { p.series[0] } else { p.series[0].gamma_multiply(0.6) };
        let pl: Vec<Pos2> = (0..48)
            .map(|i| {
                let t = i as f32 / 48.0 * std::f32::consts::TAU;
                ctr + Vec2::new(52.0 * s * (t + 0.3 * t.sin()).cos(), -88.0 * s * t.sin() - v.zpos as f32 * 20.0 * s)
            })
            .collect();
        c.painter.add(egui::Shape::convex_polygon(pl, fill.gamma_multiply(0.7), Stroke::new(1.5, fill)));
    }
    let lines = [
        (v.phase.to_string(), Lvl::Normal),
        (format!("Ip   {:6.2} MA", v.ip), Lvl::Normal),
        (format!("Pfus {:6.0} MW", v.p_fus), Lvl::Normal),
        (format!("Q    {:6.2}", v.q_plasma), Lvl::Normal),
        (format!("W    {:6.0} MJ", v.w_th), Lvl::Normal),
        (format!("vessel {:.1e} Pa", v.vv_pressure), g(v.vv_pressure, 1e-3, 1.0, false)),
    ];
    for (i, (t, l)) in lines.iter().enumerate() {
        let pos = c.at(260.0, 300.0 + i as f32 * 15.0);
        let col = l.color().unwrap_or(p.ink);
        c.painter.text(pos, Align2::LEFT_TOP, t!(t), style::mono(11.0 * s.clamp(0.8, 1.2)), col);
    }
    c.nav.push((tok, Disp::Plasma));
    // feeds into the tokamak
    c.pipe(&[(200.0, 70.0), (250.0, 70.0)], v.class4);
    c.pipe(&[(200.0, 210.0), (250.0, 210.0)], v.tf_on);
    c.pipe(&[(200.0, 355.0), (250.0, 355.0)], v.p_aux > 0.0);
    // cooling loops
    c.pipe(&[(560.0, 120.0), (640.0, 120.0)], v.fw_flow > 0.1);
    c.pump(
        600.0,
        160.0,
        "FW",
        if v.fw_pumps >= 2 {
            Eq::Running
        } else if v.fw_pumps == 1 {
            Eq::Tripped
        } else {
            Eq::Failed
        },
        Some(Faceplate::CoolingLoop(0)),
    );
    c.pipe(&[(560.0, 300.0), (640.0, 300.0)], v.div_flow > 0.1);
    c.pump(
        600.0,
        340.0,
        "DIV",
        if v.div_pumps >= 2 {
            Eq::Running
        } else if v.div_pumps == 1 {
            Eq::Tripped
        } else {
            Eq::Failed
        },
        Some(Faceplate::CoolingLoop(1)),
    );
    c.block(
        640.0,
        40.0,
        170.0,
        150.0,
        "FIRST WALL / BLANKET",
        &[
            (format!("flow  {:5.0} %", v.fw_flow * 100.0), g(v.fw_flow, 0.9, 0.6, true)),
            (format!("press {:5.2} MPa", v.fw_pressure), g(v.fw_pressure / v.fw_pressure_design.max(1e-6), 0.9, 0.85, true)),
            (format!("FW T  {:5.0} C", v.fw_temp), g(v.fw_temp, 450.0, 600.0, false)),
            (format!("T out {:5.0} C", v.fw_t_out), Lvl::Normal),
            (format!("inv   {:5.0} %", v.fw_inventory * 100.0), g(v.fw_inventory, 0.95, 0.92, true)),
            (
                if v.loca_in {
                    "IN-VESSEL BREAK".to_string()
                } else if v.loca_ex {
                    "EX-VESSEL BREAK".to_string()
                } else {
                    "no leak".to_string()
                },
                if v.loca_in || v.loca_ex { Lvl::Emerg } else { Lvl::Normal },
            ),
        ],
        Some(Disp::Cooling),
    );
    c.block(
        640.0,
        220.0,
        170.0,
        120.0,
        "DIVERTOR",
        &[
            (format!("q peak {:5.1} MW/m2", v.q_div), g(v.q_div, 0.8 * e.cfg.blanket.divertor_q_limit, e.cfg.blanket.divertor_q_limit, false)),
            (format!("T surf {:5.0} C", v.t_surf), g(v.t_surf, 1300.0, 3420.0, false)),
            (v.detach.to_string(), Lvl::Normal),
            (format!("flow   {:5.0} %", v.div_flow * 100.0), g(v.div_flow, 0.9, 0.6, true)),
        ],
        Some(Disp::Fuel),
    );
    // power conversion
    c.pipe(&[(810.0, 110.0), (840.0, 110.0)], v.p_th > 1.0);
    c.block(
        840.0,
        40.0,
        150.0,
        150.0,
        "POWER CONVERSION",
        &[
            (format!("P th   {:6.0} MW", v.p_th), Lvl::Normal),
            (format!("turb  {}", v.turbine), if v.turbine == "TRIPPED" { Lvl::Med } else { Lvl::Normal }),
            (format!("gross  {:6.1} MWe", v.p_gross), Lvl::Normal),
            (format!("recirc {:6.1} MWe", v.p_recirc), Lvl::Normal),
            (format!("net    {:6.1} MWe", v.p_net), Lvl::Normal),
            (format!("Q eng  {:6.2}", v.q_eng), Lvl::Normal),
        ],
        Some(Disp::Power),
    );
    // confinement and tritium
    c.block(
        250.0,
        420.0,
        200.0,
        150.0,
        "CONFINEMENT",
        &[
            (format!("vault   {:7.2} DAC", v.vault_dac), g(v.vault_dac, 1.0, 10.0, false)),
            (format!("bldg    {:7.2} DAC", v.hall_dac), g(v.hall_dac, 1.0, 10.0, false)),
            (format!("O2 bldg {:7.1} %", v.hall_o2), g(v.hall_o2, 20.0, 19.5, true)),
            (format!("DS trains run {} oper {}", v.ds_running, v.ds_operable), if v.ds_operable < 2 { Lvl::Med } else { Lvl::Normal }),
            (format!("stack   {:7.4} g", v.stack_release), g(v.stack_release, 0.01, 0.1, false)),
            (format!("dose    {:7.4} mSv", v.offsite_dose), g(v.offsite_dose, 0.01, 0.1, false)),
        ],
        Some(Disp::Safety),
    );
    c.block(
        470.0,
        420.0,
        170.0,
        150.0,
        "TRITIUM PLANT",
        &[
            (format!("storage {:8.1} g", v.t_storage), g(v.t_storage, 100.0, 20.0, true)),
            (format!("in-vessel {:6.2} g", v.t_invessel), g(v.t_invessel, 0.8 * e.cfg.site.t_invessel_limit, e.cfg.site.t_invessel_limit, false)),
            (format!("coolant {:8.3} g", v.t_coolant), Lvl::Normal),
            (format!("processing {}", if v.t_proc_ok { "OK" } else { "UNAVAIL" }), if v.t_proc_ok { Lvl::Normal } else { Lvl::Med }),
        ],
        Some(Disp::Safety),
    );
    let fire_lines: Vec<(String, Lvl)> = e
        .fire
        .zones
        .iter()
        .map(|f| {
            (
                format!("{:22} {}", f.zone.label().chars().take(22).collect::<String>(), f.state.label()),
                if f.state == toksim_core::plant::fire::FireState::None { Lvl::Normal } else { Lvl::Emerg },
            )
        })
        .collect();
    c.block(660.0, 420.0, 330.0, 150.0, "FIRE PROTECTION", &fire_lines, Some(Disp::Safety));
    c.block(
        10.0,
        445.0,
        230.0,
        125.0,
        "PROTECTION & TECH SPECS",
        &[
            (format!("trip latched  {}", if v.protection_trip { "YES" } else { "no" }), if v.protection_trip { Lvl::High } else { Lvl::Normal }),
            (format!("bypasses      {}", v.bypasses), if v.bypasses > 0 { Lvl::Low } else { Lvl::Normal }),
            (format!("LCOs entered  {}", v.lco_entered), if v.lco_entered > 0 { Lvl::Med } else { Lvl::Normal }),
            (format!("LCOs overdue  {}", v.lco_overdue), if v.lco_overdue > 0 { Lvl::High } else { Lvl::Normal }),
            (format!("work orders   {}", v.open_work_orders), Lvl::Normal),
            (format!("DMS {}", if e.pcs.dms_armed { "ARMED" } else { "DISARMED" }), if e.pcs.dms_armed { Lvl::Normal } else { Lvl::Med }),
        ],
        Some(Disp::Protection),
    );
    c.finish(st);
    let _ = fmt;
}
