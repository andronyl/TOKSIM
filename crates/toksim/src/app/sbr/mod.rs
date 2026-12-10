//! SBR-1 (boiling water reactor) displays: plant mimic, annunciator,
//! reactor (rods, neutron monitoring, power-flow map, thermal limits),
//! RPV / recirculation / feedwater, steam and turbine, ECCS and containment,
//! electrical, and severe accident management.
//!
//! Mimic conventions follow Japanese practice: red means running / open /
//! energised, green means stopped / closed; annunciator windows are red for
//! major faults (重故障), amber for minor faults (軽故障) and white for status.
mod plant;
mod reactor;
mod safety;

use eframe::egui::{self, Align2, Color32, RichText, Sense, Stroke, Ui, Vec2};
use toksim_core::smr::annunciator::{PANELS, WinKind, WinState, windows};
use toksim_core::smr::view::channel;
use toksim_core::smr::{L1, L2, L3, L8, ModeSwitch, Smr, SmrCommand, TurbineState};

use super::chart::{self, Src, StripOpts, pen_ch};
use super::mimic::Canvas;
use super::style;
use super::widgets::{self, Lvl, grade, state_tag};
use super::{Disp, St};
use crate::i18n::{t, tf};

pub use plant::{rpv, steam};
pub use reactor::reactor;
pub use safety::{eccs, electrical, samg};

/// Japanese mimic colours: red = running / open, green = stopped / closed.
pub fn run_color(on: bool) -> Color32 {
    if on { Color32::from_rgb(0xE0, 0x30, 0x28) } else { Color32::from_rgb(0x2C, 0xA0, 0x48) }
}

pub(super) fn cols2(ui: &mut Ui, f: impl FnOnce(&mut Ui, &mut Ui)) {
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        f(&mut a[0], &mut b[0]);
    });
}

pub(super) fn pc(name: &str, label: &'static str, k: chart::PenKind) -> chart::Pen {
    pen_ch(channel(name).unwrap_or(0), label, k)
}

pub(super) fn trend(ui: &mut Ui, s: &Smr, st: &St, pens: &[chart::Pen], o: &StripOpts) {
    let Some(tr) = s.trend.as_ref() else { return };
    let clock = |t: f64| s.clock(t);
    chart::strip_src(ui, &st.pal, &Src { tr, t: s.t, clock: &clock }, pens, st.window, o);
}

pub(super) fn btn(ui: &mut Ui, txt: &str, danger: bool) -> bool {
    let mut b = egui::Button::new(RichText::new(t!(txt)).font(style::prop(11.5)));
    if danger {
        b = b.stroke(Stroke::new(1.5, style::EMERG));
    }
    ui.add(b).clicked()
}

/// A red / green status lamp with a label.
pub(super) fn lamp(ui: &mut Ui, on: bool, label: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 5.0, run_color(on));
        ui.label(RichText::new(t!(label)).font(style::prop(11.0)));
    });
}

fn level_lvl(l: f64) -> Lvl {
    if !l.is_finite() {
        Lvl::Med
    } else if !(L1..=L8).contains(&l) {
        Lvl::Emerg
    } else if l < L2 {
        Lvl::High
    } else if l < L3 {
        Lvl::Med
    } else {
        Lvl::Normal
    }
}

// ================================================================= overview
/// Plant mimic.
pub fn overview(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    ui.horizontal(|ui| {
        if btn(ui, "MANUAL SCRAM", true) {
            st.smr(SmrCommand::ManualScram);
        }
        if btn(ui, "ALTERNATE ROD INSERTION", true) {
            st.smr(SmrCommand::Ari);
        }
        if btn(ui, "TURBINE TRIP", false) {
            st.smr(SmrCommand::TurbineTrip);
        }
        ui.separator();
        state_tag(ui, &p, &tf!("MODE {}", t!(s.mode.label())), if s.mode == ModeSwitch::Run { Lvl::Normal } else { Lvl::Med }, 120.0);
        state_tag(ui, &p, &t!(if s.tripped { "SCRAMMED" } else { "CRITICAL" }), if s.tripped { Lvl::Med } else { Lvl::Normal }, 100.0);
        state_tag(ui, &p, &t!(s.turbine.label()), if s.turbine == TurbineState::Tripped { Lvl::Med } else { Lvl::Normal }, 90.0);
        if v.eccs_init {
            state_tag(ui, &p, &t!("ECCS INITIATED"), Lvl::High, 120.0);
        }
        if v.samg {
            state_tag(ui, &p, &t!("SAMG"), Lvl::Emerg, 60.0);
        }
    });
    let h = (ui.available_height() - 4.0).max(440.0);
    let mut c = Canvas::with_height(ui, &p, Vec2::new(ui.available_width(), h), 600.0);
    let g = |x: f64, w: f64, tr: f64, low: bool| grade(x, w, tr, low);
    // primary containment
    let cont_c = if v.cont_failed {
        style::EMERG
    } else if v.p_dw > toksim_core::smr::DW_HI_P {
        style::HIGH
    } else {
        p.border
    };
    c.painter.rect_stroke(egui::Rect::from_min_max(c.at(20.0, 30.0), c.at(420.0, 590.0)), 14.0, Stroke::new(2.0, cont_c), egui::StrokeKind::Inside);
    c.text(30.0, 34.0, &tf!("DRYWELL {:.3} MPa  {:.0} C", v.p_dw, v.t_dw), 10.0, p.ink2, Align2::LEFT_TOP);
    // reactor pressure vessel
    c.block(
        150.0,
        80.0,
        140.0,
        250.0,
        &t!("REACTOR"),
        &[
            (tf!("APRM {:5.1} %", v.aprm), g(v.aprm, 100.5, 118.0, false)),
            (tf!("P {:5.2} MPa", v.p), g(v.p, 7.3, 7.48, false)),
            (tf!("level {:+.2} m", v.level_fz), level_lvl(v.level_fz)),
            (tf!("flow {:3.0} %", v.flow * 100.0), Lvl::Normal),
            (tf!("void {:3.0} %", v.void_frac * 100.0), Lvl::Normal),
            (tf!("MCPR {:4.2}", v.mcpr.min(9.99)), g(v.mfmcpr_inv(), 0.95, 1.0, false)),
            (tf!("CET {:4.0} C", v.t_cet), g(v.t_cet, 350.0, 650.0, false)),
            (tf!("core dmg {:3.0}%", v.core_damage * 100.0), if v.core_damage > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
        ],
        Some(Disp::SmrReactor),
    );
    // recirculation pumps
    for (i, x) in [(0usize, 120.0), (1, 290.0)] {
        c.pipe(&[(x + 10.0, 330.0), (x + 10.0, 380.0)], v.recirc_run[i]);
        c.painter.circle_filled(c.at(x + 10.0, 395.0), 12.0 * c.s(), run_color(v.recirc_run[i]));
        c.text(x + 10.0, 415.0, &tf!("RIP-{} {:3.0}%", ["A", "B"][i], v.recirc_speed[i] * 100.0), 9.5, p.ink, Align2::CENTER_TOP);
    }
    // suppression pool
    c.block(
        60.0,
        460.0,
        320.0,
        90.0,
        &t!("SUPPRESSION POOL / WETWELL"),
        &[
            (tf!("{:5.1} C   level {:+.2} m", v.pool_t, v.pool_level), g(v.pool_t, 35.0, 43.0, false)),
            (tf!("wetwell {:.3} MPa  H2 {:.1} %", v.p_ww, v.h2_ww * 100.0), g(v.h2_ww, 0.04, 0.06, false)),
        ],
        Some(Disp::SmrEccs),
    );
    // SRVs to the pool
    let srv_open = v.srv_open.iter().any(|o| *o);
    c.pipe(&[(280.0, 120.0), (400.0, 120.0), (400.0, 460.0)], srv_open);
    c.text(405.0, 300.0, &tf!("SRV {}/6", v.srv_open.iter().filter(|o| **o).count()), 9.5, if srv_open { style::HIGH } else { p.ink2 }, Align2::LEFT_CENTER);
    // main steam: MSIVs, turbine, bypass, condenser
    let steam_on = v.msiv.iter().any(|m| *m > 0.5);
    c.pipe(&[(290.0, 100.0), (470.0, 100.0)], steam_on);
    c.valve(440.0, 100.0, steam_on, "MSIV", None);
    c.pipe(&[(470.0, 100.0), (560.0, 100.0)], v.steam_turbine > 1.0);
    c.block(
        560.0,
        60.0,
        150.0,
        110.0,
        &t!("TURBINE-GENERATOR"),
        &[
            (t!(v.turbine.map_or("-", toksim_core::smr::TurbineState::label)), Lvl::Normal),
            (tf!("{:5.1} MWe  {:4.0} rpm", v.p_e, v.turb_speed), Lvl::Normal),
            (tf!("load set {:4.1} MWe", v.load_sp), Lvl::Normal),
        ],
        Some(Disp::SmrSecondary),
    );
    c.pipe(&[(520.0, 100.0), (520.0, 230.0), (560.0, 230.0)], v.steam_bypass > 0.5);
    c.text(525.0, 165.0, &tf!("bypass {:3.0}%", v.bpv * 100.0), 9.5, p.ink2, Align2::LEFT_CENTER);
    c.block(
        560.0,
        200.0,
        150.0,
        80.0,
        &t!("CONDENSER"),
        &[
            (t!(if v.cond_avail { "vacuum normal" } else { "VACUUM LOW" }), if v.cond_avail { Lvl::Normal } else { Lvl::High }),
            (tf!("hotwell {:3.0} %", v.hotwell * 100.0), g(v.hotwell, 0.3, 0.1, true)),
        ],
        None,
    );
    // feedwater back to the vessel
    let fw_on = v.fw_flow > 1.0;
    c.pipe(&[(620.0, 280.0), (620.0, 320.0), (290.0, 320.0)], fw_on);
    c.text(
        460.0,
        325.0,
        &tf!("feedwater {:5.1} kg/s  {:3.0} C  {}", v.fw_flow, v.t_fw, t!(if v.fw_3e { "3-element" } else { "1-element" })),
        9.5,
        p.ink2,
        Align2::CENTER_TOP,
    );
    // ECCS and electrical summary
    c.block(
        460.0,
        380.0,
        250.0,
        110.0,
        &t!("ECCS"),
        &[
            (tf!("RCIC {:4.1}  HPCF {:4.1} kg/s", v.rcic, v.hpcf), Lvl::Normal),
            (tf!("LPCI {:4.1}  CS {:4.1} kg/s", v.rhr_flow.iter().sum::<f64>(), v.cs), Lvl::Normal),
            (tf!("alternative injection {:4.1} kg/s", v.alt_inj), Lvl::Normal),
            (
                tf!(
                    "ADS {}",
                    t!(if v.ads {
                        "ACTUATED"
                    } else if v.ads_inhibit {
                        "INHIBITED"
                    } else {
                        "ready"
                    })
                ),
                if v.ads { Lvl::High } else { Lvl::Normal },
            ),
        ],
        Some(Disp::SmrEccs),
    );
    c.block(
        460.0,
        500.0,
        250.0,
        80.0,
        &t!("ELECTRICAL"),
        &[
            (
                tf!("grid {}  6.9 kV {}", t!(if v.grid { "on" } else { "OFF" }), t!(if v.bus_n { "on" } else { "OFF" })),
                if v.bus_n { Lvl::Normal } else { Lvl::High },
            ),
            (
                tf!("div I {}  div II {}", t!(if v.bus_1e[0] { "on" } else { "OFF" }), t!(if v.bus_1e[1] { "on" } else { "OFF" })),
                if v.bus_1e.iter().all(|b| !*b) { Lvl::Emerg } else { Lvl::Normal },
            ),
            (tf!("battery {:3.0} %", v.battery * 100.0), g(v.battery, 0.4, 0.15, true)),
        ],
        Some(Disp::SmrElectrical),
    );
    c.finish(st);
    let _ = (L1, L2);
}

trait ViewExt {
    fn mfmcpr_inv(&self) -> f64;
}

impl ViewExt for toksim_core::smr::SmrView {
    fn mfmcpr_inv(&self) -> f64 {
        self.mflcpr
    }
}

// ================================================================= annunciator
/// Annunciator panels (Japanese colour convention).
pub fn annunciator(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    ui.horizontal(|ui| {
        for (txt, c) in
            [("SILENCE", SmrCommand::AnnSilence), ("ACKNOWLEDGE", SmrCommand::AnnAck), ("RESET", SmrCommand::AnnReset), ("LAMP TEST", SmrCommand::AnnTest)]
        {
            if ui.add(egui::Button::new(RichText::new(t!(txt)).font(style::mono(12.5)).strong()).min_size(Vec2::new(120.0, 28.0))).clicked() {
                st.smr(c);
            }
        }
        let (lit, alert) = s.ann.count();
        ui.label(
            RichText::new(tf!("windows lit {}   alerting {}   chime {}", lit, alert, t!(if s.ann.bell { "SOUNDING" } else { "-" }))).font(style::mono(11.5)),
        );
    });
    ui.horizontal(|ui| {
        for (c, label) in [
            (Color32::from_rgb(0xE8, 0x2A, 0x22), "major fault (重故障)"),
            (Color32::from_rgb(0xF0, 0xA8, 0x20), "minor fault (軽故障)"),
            (Color32::from_rgb(0xF4, 0xF0, 0xDC), "status"),
        ] {
            let (r, _) = ui.allocate_exact_size(Vec2::new(18.0, 12.0), Sense::hover());
            ui.painter().rect_filled(r, 1.0, c);
            ui.label(RichText::new(t!(label)).font(style::prop(10.5)).color(p.ink2));
        }
        ui.label(RichText::new(t!("Click a window for its alarm response procedure.")).font(style::prop(10.5)).color(p.ink2));
    });
    let time = ui.input(|i| i.time);
    let fast = (time * 5.0) as i64 % 2 == 0;
    let slow = (time * 1.6) as i64 % 2 == 0;
    let test = s.ann.lamp_test > 0.0;
    let ws = windows();
    let avail = ui.available_width();
    ui.columns(2, |cols| {
        let (left, right) = cols.split_at_mut(1);
        let left = &mut left[0];
        let right = &mut right[0];
        for (pi, title) in PANELS.iter().enumerate() {
            let target = if pi % 2 == 0 { &mut *left } else { &mut *right };
            target.label(RichText::new(t!(title)).font(style::mono(11.0)).color(p.ink2));
            let idx: Vec<usize> = ws.iter().enumerate().filter(|(_, w)| w.panel == pi).map(|(i, _)| i).collect();
            let per_row = if pi == 4 { 9 } else { 6 };
            let tile_w = ((avail / 2.0 - 30.0) / per_row as f32).min(118.0);
            for row in idx.chunks(per_row) {
                target.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for &i in row {
                        let w = &ws[i];
                        let state = s.ann.state.get(i).copied().unwrap_or(WinState::Normal);
                        let first = s.ann.first_out == Some(i);
                        let lit = test
                            || match state {
                                WinState::Normal => false,
                                WinState::Alert => fast,
                                WinState::Ack => true,
                                WinState::Ringback => slow,
                            };
                        let dark = Color32::from_rgb(0x20, 0x20, 0x20);
                        let (lens, ink) = match w.kind {
                            WinKind::Major => (Color32::from_rgb(0xE8, 0x2A, 0x22), Color32::WHITE),
                            WinKind::Minor => (Color32::from_rgb(0xF0, 0xA8, 0x20), dark),
                            WinKind::Status => (Color32::from_rgb(0xF4, 0xF0, 0xDC), dark),
                            WinKind::FirstOut => {
                                if first {
                                    (Color32::from_rgb(0xFF, 0x30, 0x20), Color32::WHITE)
                                } else {
                                    (Color32::from_rgb(0xF0, 0xB0, 0x30), dark)
                                }
                            }
                        };
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(tile_w, 40.0), Sense::click());
                        let painter = ui.painter_at(r);
                        painter.rect_filled(r, 0.0, Color32::from_rgb(0x18, 0x18, 0x18));
                        let inner = r.shrink(2.0);
                        painter.rect_filled(inner, 1.0, if lit { lens } else { Color32::from_rgb(0x3A, 0x3A, 0x36) });
                        let txt_c = if lit { ink } else { Color32::from_rgb(0x8A, 0x88, 0x80) };
                        let text = t!(w.text);
                        let lines: Vec<&str> = text.split('|').collect();
                        let n = lines.len() as f32;
                        for (k, l) in lines.iter().enumerate() {
                            let y = inner.center().y + (k as f32 - (n - 1.0) / 2.0) * 11.0;
                            painter.text(egui::pos2(inner.center().x, y), Align2::CENTER_CENTER, *l, style::mono(9.0), txt_c);
                        }
                        if st.ann_sel == Some(i) || resp.has_focus() {
                            painter.rect_stroke(r, 0.0, Stroke::new(2.0, p.select), egui::StrokeKind::Inside);
                        }
                        if resp.clicked() {
                            st.ann_sel = Some(i);
                        }
                    }
                });
            }
            target.add_space(6.0);
        }
        let b = right;
        widgets::header(b, &p, &t!("ALARM RESPONSE PROCEDURE"));
        if let Some(i) = st.ann_sel
            && let Some(w) = ws.get(i)
        {
            b.label(RichText::new(tf!("{}   {}", w.id, t!(w.text).replace('|', " "))).font(style::mono(13.0)).strong());
            b.label(t!(w.arp));
        } else {
            b.label(RichText::new(t!("select a window")).color(p.ink2));
        }
    });
}
