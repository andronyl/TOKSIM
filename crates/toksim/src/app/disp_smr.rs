//! SMR-1 displays.  The process displays were added to the plant computer in a
//! 2009 upgrade; the annunciator is the original 1994 hard-wired lightbox board.
use eframe::egui::{self, Align2, Color32, RichText, Sense, Stroke, Ui, Vec2};
use toksim_core::smr::annunciator::{PANELS, WinKind, WinState, windows};
use toksim_core::smr::view::smr_channel;
use toksim_core::smr::{EdgState, Makeup, RodMode, Smr, SmrCommand, SmrMalfunction, TurbineState, ValveMode, sg_level};

use super::chart::{self, PenKind::*, Src, StripOpts, pen_ch};
use super::mimic::{Canvas, Eq};
use super::style;
use super::widgets::{self, Lvl, grade, state_tag};
use super::{Disp, St};

fn cols2(ui: &mut Ui, f: impl FnOnce(&mut Ui, &mut Ui)) {
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        f(&mut a[0], &mut b[0]);
    });
}

fn pc(name: &str, label: &'static str, k: super::chart::PenKind) -> super::chart::Pen {
    pen_ch(smr_channel(name).unwrap_or_else(|| panic!("smr channel {name}")), label, k)
}

fn trend(ui: &mut Ui, s: &Smr, st: &St, pens: &[super::chart::Pen], o: &StripOpts) {
    let Some(tr) = s.trend.as_ref() else { return };
    let clock = |t: f64| s.clock(t);
    chart::strip_src(ui, &st.pal, &Src { tr, t: s.t, clock: &clock }, pens, st.window, o);
}

fn btn(ui: &mut Ui, txt: &str, danger: bool) -> bool {
    let mut b = egui::Button::new(RichText::new(txt).font(style::prop(11.5)));
    if danger {
        b = b.stroke(Stroke::new(1.5, style::EMERG));
    }
    ui.add(b).clicked()
}

fn mode_buttons(ui: &mut Ui, cur: ValveMode, mk: impl Fn(ValveMode) -> SmrCommand, st: &mut St) {
    for m in [ValveMode::Auto, ValveMode::Open, ValveMode::Closed] {
        if ui.selectable_label(cur == m, m.label()).clicked() {
            st.smr(mk(m));
        }
    }
}

// ================================================================= overview
pub fn overview(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    ui.horizontal(|ui| {
        if btn(ui, "MANUAL REACTOR TRIP", true) {
            st.smr(SmrCommand::ReactorTrip);
        }
        if btn(ui, "SAFETY INJECTION", true) {
            st.smr(SmrCommand::SiActuate);
        }
        if btn(ui, "TURBINE TRIP", false) {
            st.smr(SmrCommand::TurbineTrip);
        }
        ui.separator();
        state_tag(ui, &p, if s.tripped { "REACTOR TRIPPED" } else { "REACTOR CRITICAL" }, if s.tripped { Lvl::Med } else { Lvl::Normal }, 150.0);
        state_tag(ui, &p, s.turbine.label(), if s.turbine == TurbineState::Tripped { Lvl::Med } else { Lvl::Normal }, 90.0);
        if s.si {
            state_tag(ui, &p, "SI ACTUATED", Lvl::High, 100.0);
        }
        if v.core_damage > 0.0 {
            state_tag(ui, &p, "CORE DAMAGE", Lvl::Emerg, 110.0);
        }
    });
    let h = (ui.available_height() - 4.0).max(440.0);
    let mut c = Canvas::with_height(ui, &p, Vec2::new(ui.available_width(), h), 600.0);
    let g = |x: f64, w: f64, t: f64, low: bool| grade(x, w, t, low);
    // containment boundary
    let cont_c = if s.cont.failed {
        style::EMERG
    } else if v.cont_p > 0.115 {
        style::HIGH
    } else {
        p.border
    };
    let r0 = c.at(20.0, 20.0);
    let r1 = c.at(640.0, 590.0);
    c.painter.rect_stroke(egui::Rect::from_min_max(r0, r1), 18.0, Stroke::new(2.0, cont_c), egui::StrokeKind::Inside);
    c.text(30.0, 24.0, &format!("CONTAINMENT  {:.3} MPa  {:.0} C  H2 {:.1} %", v.cont_p, v.cont_t, v.h2_frac * 100.0), 10.0, p.ink2, Align2::LEFT_TOP);
    // reactor vessel
    c.block(
        250.0,
        170.0,
        130.0,
        210.0,
        "REACTOR",
        &[
            (format!("{:5.1} %", v.n * 100.0), Lvl::Normal),
            (format!("rods {:3.0}", v.rods_cb * 228.0), if v.rod_ril { Lvl::Med } else { Lvl::Normal }),
            (format!("B {:4.0} ppm", v.boron), Lvl::Normal),
            (format!("CET {:4.0} C", v.t_cet), g(v.t_cet, 345.0, 650.0, false)),
            (format!("RVLIS {:3.0}%", v.rvlis * 100.0), g(v.rvlis, 0.8, 0.5, true)),
            (format!("DNBR {:4.2}", v.dnbr.min(9.99)), g(v.dnbr, 1.5, 1.2, true)),
            (format!("core dmg {:3.0}%", v.core_damage * 100.0), if v.core_damage > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
        ],
        Some(Disp::SmrReactor),
    );
    // pressuriser
    c.block(
        280.0,
        40.0,
        110.0,
        110.0,
        "PRESSURISER",
        &[
            (format!("{:5.2} MPa", v.p), g(v.p, 15.9, 16.6, false)),
            (format!("lvl {:3.0} %", v.pzr_level * 100.0), if v.pzr_level > 0.9 || v.pzr_level < 0.17 { Lvl::Med } else { Lvl::Normal }),
            (format!("htr {:3.0} kW", v.heater_kw), Lvl::Normal),
        ],
        Some(Disp::SmrRcs),
    );
    c.pipe(&[(335.0, 150.0), (335.0, 170.0)], true);
    // PORV and PRT
    c.pipe(&[(390.0, 60.0), (470.0, 60.0), (470.0, 90.0)], v.porv_actual);
    c.valve(420.0, 60.0, v.porv_demand, "PORV", if v.porv_demand { Some(style::HIGH) } else { None });
    c.valve(450.0, 60.0, s.porv_block, "BLOCK", if !s.porv_block { Some(style::LOW) } else { None });
    c.block(
        440.0,
        90.0,
        110.0,
        70.0,
        "RELIEF TANK",
        &[
            (format!("{:4.0} C {:4.2}", v.prt_t, v.prt_p), g(v.prt_p, 0.3, 0.85, false)),
            (format!("tailpipe {:3.0} C", v.tailpipe), g(v.tailpipe, 90.0, 150.0, false)),
        ],
        None,
    );
    // loops and SGs
    for (i, y) in [(0usize, 220.0f32), (1, 330.0)] {
        let sg = &s.sg[i];
        let flow_on = s.rcps[i].speed > 0.05;
        c.pipe(&[(380.0, y), (460.0, y)], flow_on || v.flow > 0.02);
        c.pump(
            430.0,
            y + 40.0,
            &s.rcps[i].tag,
            if s.rcps[i].damaged {
                Eq::Failed
            } else if s.rcps[i].running {
                Eq::Running
            } else {
                Eq::Stopped
            },
            None,
        );
        c.pipe(&[(460.0, y + 40.0), (380.0, y + 40.0)], flow_on);
        c.block(
            460.0,
            y - 20.0,
            140.0,
            90.0,
            &format!("STEAM GEN {}", if i == 0 { 'A' } else { 'B' }),
            &[
                (format!("lvl {:3.0} %", v.sg_level[i] * 100.0), g(v.sg_level[i], 0.35, 0.15, true)),
                (format!("{:4.2} MPa", v.sg_p[i]), g(v.sg_p[i], 7.4, 8.0, false)),
                (format!("FW {:3.0} AFW {:2.0}", sg.w_fw, sg.w_afw), Lvl::Normal),
            ],
            Some(Disp::SmrSecondary),
        );
        c.pipe(&[(600.0, y), (700.0, y), (700.0, 120.0), (720.0, 120.0)], sg.msiv && sg.w_steam > 1.0);
        c.valve(660.0, y, sg.msiv, &format!("MSIV-{}", if i == 0 { 'A' } else { 'B' }), None);
        c.valve(620.0, y - 40.0, sg.porv_open || sg.safety_open, "", if sg.porv_open || sg.safety_open { Some(style::MED) } else { None });
    }
    // turbine
    c.block(
        720.0,
        60.0,
        250.0,
        120.0,
        "TURBINE-GENERATOR",
        &[
            (s.turbine.label().to_string(), if s.turbine == TurbineState::Tripped { Lvl::Med } else { Lvl::Normal }),
            (format!("{:5.1} MWe  sp {:4.1}", v.p_e, s.load_sp), Lvl::Normal),
            (format!("dumps {:3.0} %", s.dump_pos * 100.0), Lvl::Normal),
            (format!("condenser {}", if v.cond_avail { "AVAILABLE" } else { "LOST" }), if v.cond_avail { Lvl::Normal } else { Lvl::Med }),
        ],
        Some(Disp::SmrSecondary),
    );
    // feedwater
    c.block(
        720.0,
        210.0,
        250.0,
        110.0,
        "FEEDWATER",
        &[
            (format!("MFW A {} B {}", on(s.mfw[0]), on(s.mfw[1])), if v.mfw_trip { Lvl::Med } else { Lvl::Normal }),
            (format!("AFW MD {} TD {}", on(s.afw_md), if s.tdafw_trip { "TRIP" } else { on(s.afw_td) }), if s.tdafw_trip { Lvl::High } else { Lvl::Normal }),
            (format!("CST {:3.0} %", v.cst * 100.0), g(v.cst, 0.25, 0.1, true)),
        ],
        Some(Disp::SmrSecondary),
    );
    // ECCS
    c.block(
        40.0,
        420.0,
        260.0,
        150.0,
        "ECCS",
        &[
            (format!("SI {}", if s.si { "ACTUATED" } else { "-" }), if s.si { Lvl::High } else { Lvl::Normal }),
            (format!("HPI {:4.1} kg/s", v.w_hpi), Lvl::Normal),
            (format!("LPI {:4.0} ACC {:4.0}", v.w_lpi, v.acc_flow), Lvl::Normal),
            (format!("RWST {:3.0} %{}", v.rwst * 100.0, if s.recirc { " RECIRC" } else { "" }), g(v.rwst, 0.25, 0.05, true)),
            (format!("break {:5.1} kg/s", v.w_break), if v.w_break > 0.5 { Lvl::High } else { Lvl::Normal }),
        ],
        Some(Disp::SmrEccs),
    );
    c.block(
        330.0,
        420.0,
        290.0,
        150.0,
        "CORE COOLING",
        &[
            (format!("subcooling {:5.1} C", v.subcool), g(v.subcool, 15.0, 0.0, true)),
            (format!("voids {:4.0} %  uncov {:3.0} %", v.void_frac * 100.0, v.uncovered * 100.0), if v.uncovered > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
            (format!("clad {:5.0} C  ox {:4.1} %", v.t_clad, v.ox * 100.0), g(v.t_clad, 650.0, 1200.0, false)),
            (format!("flow {:4.0} %", v.flow * 100.0), Lvl::Normal),
        ],
        Some(Disp::SmrEccs),
    );
    // electrical
    c.block(
        720.0,
        350.0,
        250.0,
        150.0,
        "ELECTRICAL",
        &[
            (
                format!("grid {}  {}", if s.grid { "ON" } else { "LOST" }, if s.house_load { "HOUSE LOAD" } else { "" }),
                if s.grid { Lvl::Normal } else { Lvl::High },
            ),
            (format!("bus N {}  bus 1E {}", on(s.bus_n), on(s.bus_1e)), if !s.bus_1e { Lvl::Emerg } else { Lvl::Normal }),
            (format!("EDG {}", s.edg.label()), if s.edg == EdgState::Failed { Lvl::Emerg } else { Lvl::Normal }),
            (format!("battery {:3.0} %", s.battery * 100.0), g(s.battery, 0.5, 0.15, true)),
        ],
        Some(Disp::SmrElectrical),
    );
    c.block(
        720.0,
        520.0,
        250.0,
        70.0,
        "RELEASE",
        &[
            (format!("dose {:.4} mSv", v.dose_msv), g(v.dose_msv, 0.1, 1.0, false)),
            (format!("INES est. {}", v.ines), if v.ines >= 4 { Lvl::Emerg } else { Lvl::Normal }),
        ],
        None,
    );
    c.finish(st);
}

fn on(b: bool) -> &'static str {
    if b { "ON" } else { "OFF" }
}

// ================================================================= annunciator
pub fn annunciator(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    ui.horizontal(|ui| {
        for (txt, c) in
            [("SILENCE", SmrCommand::AnnSilence), ("ACKNOWLEDGE", SmrCommand::AnnAck), ("RESET", SmrCommand::AnnReset), ("LAMP TEST", SmrCommand::AnnTest)]
        {
            if ui.add(egui::Button::new(RichText::new(txt).font(style::mono(12.5)).strong()).min_size(Vec2::new(120.0, 28.0))).clicked() {
                st.smr(c);
            }
        }
        let (lit, alert) = s.ann.count();
        ui.label(RichText::new(format!("windows lit {lit}   alerting {alert}   bell {}", if s.ann.bell { "RINGING" } else { "-" })).font(style::mono(11.5)));
    });
    ui.label(
        RichText::new("Original 1994 hard-wired annunciator: no priorities, no time stamps, no shelving. Click a window for its alarm response procedure.")
            .color(p.ink2)
            .font(style::prop(11.0)),
    );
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
            let target = if pi % 2 == 0 || pi == 4 { &mut *left } else { &mut *right };
            target.label(RichText::new(*title).font(style::mono(11.0)).color(p.ink2));
            let idx: Vec<usize> = ws.iter().enumerate().filter(|(_, w)| w.panel == pi).map(|(i, _)| i).collect();
            let per_row = if pi == 4 { 10 } else { 6 };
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
                        let (lens, ink) = match w.kind {
                            WinKind::Plain => (Color32::from_rgb(0xF4, 0xF0, 0xDC), Color32::from_rgb(0x20, 0x20, 0x20)),
                            WinKind::Trip => (Color32::from_rgb(0xE8, 0x3A, 0x2A), Color32::WHITE),
                            WinKind::FirstOut => {
                                if first {
                                    (Color32::from_rgb(0xFF, 0x30, 0x20), Color32::WHITE)
                                } else {
                                    (Color32::from_rgb(0xF0, 0xB0, 0x30), Color32::from_rgb(0x20, 0x20, 0x20))
                                }
                            }
                        };
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(tile_w, 40.0), Sense::click());
                        let painter = ui.painter_at(r);
                        let off = Color32::from_rgb(0x3A, 0x3A, 0x36);
                        painter.rect_filled(r, 0.0, Color32::from_rgb(0x18, 0x18, 0x18));
                        let inner = r.shrink(2.0);
                        painter.rect_filled(inner, 1.0, if lit { lens } else { off });
                        let txt_c = if lit { ink } else { Color32::from_rgb(0x8A, 0x88, 0x80) };
                        let lines: Vec<&str> = w.text.split('|').collect();
                        let n = lines.len() as f32;
                        for (k, l) in lines.iter().enumerate() {
                            let y = inner.center().y + (k as f32 - (n - 1.0) / 2.0) * 11.0;
                            painter.text(egui::pos2(inner.center().x, y), Align2::CENTER_CENTER, *l, style::mono(9.0), txt_c);
                        }
                        if st.ann_sel == Some(i) {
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
        widgets::header(b, &p, "ALARM RESPONSE PROCEDURE");
        if let Some(i) = st.ann_sel
            && let Some(w) = ws.get(i)
        {
            b.label(RichText::new(format!("{}   {}", w.id, w.text.replace('|', " "))).font(style::mono(13.0)).strong());
            b.label(w.arp);
        } else {
            b.label(RichText::new("select a window").color(p.ink2));
        }
    });
}

// ================================================================= reactor
pub fn reactor(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    cols2(ui, |a, b| {
        widgets::header(a, &p, "REACTOR CONTROL");
        a.horizontal(|ui| {
            if btn(ui, "MANUAL TRIP", true) {
                st.smr(SmrCommand::ReactorTrip);
            }
            if btn(ui, "RESET TRIP", false) {
                st.smr(SmrCommand::ResetTrip);
            }
            ui.separator();
            ui.label("rods");
            for m in [RodMode::Auto, RodMode::Manual] {
                if ui.selectable_label(s.rod_mode == m, format!("{m:?}").to_uppercase()).clicked() {
                    st.smr(SmrCommand::RodMode(m));
                }
            }
        });
        a.horizontal(|ui| {
            ui.label("control banks");
            for (lab, d) in [("IN 20", -20), ("IN 5", -5), ("OUT 5", 5), ("OUT 20", 20)] {
                if ui.button(lab).clicked() {
                    st.smr(SmrCommand::RodStep(d));
                }
            }
            ui.separator();
            ui.label("shutdown banks");
            if ui.button("WITHDRAW").clicked() {
                st.smr(SmrCommand::ShutdownBanks(true));
            }
            if ui.button("INSERT").clicked() {
                st.smr(SmrCommand::ShutdownBanks(false));
            }
        });
        a.horizontal(|ui| {
            ui.label("makeup");
            let mut rate = st.smr_makeup_rate;
            ui.add(egui::DragValue::new(&mut rate).range(0.0..=5.0).speed(0.05).suffix(" kg/s"));
            st.smr_makeup_rate = rate;
            for (lab, m) in [("BLEND", Makeup::Blend), ("BORATE", Makeup::Borate), ("DILUTE", Makeup::Dilute)] {
                if ui.selectable_label(s.makeup == m, lab).clicked() {
                    st.smr(SmrCommand::Makeup(m, rate));
                }
            }
            let mut eb = s.emerg_boration;
            if ui.checkbox(&mut eb, "EMERGENCY BORATION").changed() {
                st.smr(SmrCommand::EmergencyBoration(eb));
            }
        });
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("NEUTRONICS".into(), "".into(), "", Lvl::Normal),
            ("Power range".into(), format!("{:.2}", v.n * 100.0), "%", grade(v.n, 1.03, 1.09, false)),
            ("Log power".into(), format!("{:.2}", v.n_log), "decade", Lvl::Normal),
            ("Startup rate".into(), format!("{:.2}", v.sur), "dpm", grade(v.sur, 0.5, 1.0, false)),
            ("Thermal power".into(), format!("{:.1}", v.p_core), "MWt", Lvl::Normal),
            ("Decay heat".into(), format!("{:.2}", v.decay * 100.0), "%", Lvl::Normal),
            ("Reactivity".into(), format!("{:.0}", v.rho), "pcm", grade(v.rho, 100.0, 400.0, false)),
            ("Control banks".into(), format!("{:.0} / 228", v.rods_cb * 228.0), "steps", if v.rod_ril { Lvl::Med } else { Lvl::Normal }),
            ("Shutdown banks".into(), format!("{:.0} / 228", v.rods_sb * 228.0), "steps", Lvl::Normal),
            ("Boron".into(), format!("{:.0}", v.boron), "ppm", Lvl::Normal),
            ("Moderator temp. coeff.".into(), format!("{:+.1}", v.mtc), "pcm/K", if v.mtc > 0.0 { Lvl::Med } else { Lvl::Normal }),
            ("Xenon (rel. equilibrium)".into(), format!("{:.2}", v.xenon), "-", Lvl::Normal),
            ("Peaking factor".into(), format!("{:.2}", s.peaking), "-", grade(s.peaking, 1.5, 2.5, false)),
            ("THERMAL".into(), "".into(), "", Lvl::Normal),
            ("Fuel average".into(), format!("{:.0}", v.t_fuel), "C", grade(v.t_fuel, 1400.0, 2400.0, false)),
            ("Tavg / Tref".into(), format!("{:.1} / {:.1}", v.t_avg, v.t_ref), "C", Lvl::Normal),
            ("DNBR".into(), format!("{:.2}", v.dnbr.min(9.99)), "-", grade(v.dnbr, 1.5, 1.2, true)),
        ];
        widgets::kv_table(a, &p, "smr_rx", &rows);
        widgets::header(a, &p, "REACTIVITY BALANCE");
        let terms = s.reactivity_terms();
        let mut rows2: Vec<(String, String, &str, Lvl)> = vec![("core excess".into(), format!("{:+.0}", s.bias_pcm), "pcm", Lvl::Normal)];
        for (n, x) in terms {
            rows2.push((n.into(), format!("{x:+.0}"), "pcm", Lvl::Normal));
        }
        if s.rod_ejection_rho > 0.0 {
            rows2.push(("ejected rod".into(), format!("{:+.0}", s.rod_ejection_rho), "pcm", Lvl::Emerg));
        }
        widgets::kv_table(a, &p, "smr_rho", &rows2);
        let h = 130.0;
        trend(
            b,
            s,
            st,
            &[pc("power", "power", Series(0))],
            &StripOpts { title: "Power range", unit: "%", ymin: Some(0.0), limits: &[(109.0, "trip")], height: h, ..Default::default() },
        );
        trend(b, s, st, &[pc("rho", "rho", Series(0))], &StripOpts { title: "Reactivity", unit: "pcm", height: h, ..Default::default() });
        trend(
            b,
            s,
            st,
            &[pc("rods_cb", "control banks", Series(0))],
            &StripOpts { title: "Control banks", unit: "%", ymin: Some(0.0), ymax: Some(100.0), height: h, ..Default::default() },
        );
        trend(b, s, st, &[pc("boron", "boron", Series(0))], &StripOpts { title: "Boron", unit: "ppm", height: h, ..Default::default() });
        trend(
            b,
            s,
            st,
            &[pc("t_avg", "Tavg", Series(0)), pc("t_ref", "Tref", Ref)],
            &StripOpts { title: "Average temperature", unit: "C", height: h, ..Default::default() },
        );
    });
}

// ================================================================= RCS
pub fn rcs(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    cols2(ui, |a, b| {
        widgets::header(a, &p, "PRESSURISER");
        a.horizontal(|ui| {
            ui.label("heaters");
            mode_buttons(ui, s.heaters, SmrCommand::Heaters, st);
            ui.separator();
            ui.label("spray");
            mode_buttons(ui, s.spray, SmrCommand::Spray, st);
        });
        a.horizontal(|ui| {
            ui.label("PORV");
            mode_buttons(ui, s.porv, SmrCommand::Porv, st);
            ui.separator();
            ui.label("block valve");
            if ui.selectable_label(s.porv_block, "OPEN").clicked() {
                st.smr(SmrCommand::PorvBlock(true));
            }
            if ui.selectable_label(!s.porv_block, "CLOSED").clicked() {
                st.smr(SmrCommand::PorvBlock(false));
            }
        });
        a.horizontal(|ui| {
            // the 1994 PORV light shows the solenoid demand, not the valve position
            state_tag(
                ui,
                &p,
                if v.porv_demand { "PORV OPEN (demand)" } else { "PORV CLOSED (demand)" },
                if v.porv_demand { Lvl::Med } else { Lvl::Normal },
                160.0,
            );
            ui.label(RichText::new(format!("discharge line {:.0} C", v.tailpipe)).font(style::mono(11.5)));
        });
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("Pressure".into(), format!("{:.2}", v.p), "MPa", grade(v.p, 15.9, 16.6, false)),
            ("Level".into(), format!("{:.1}", v.pzr_level * 100.0), "%", if v.pzr_level > 0.92 || v.pzr_level < 0.17 { Lvl::Med } else { Lvl::Normal }),
            ("Heaters".into(), format!("{:.0}", v.heater_kw), "kW", Lvl::Normal),
            ("Spray valve".into(), format!("{:.0}", s.spray_pos * 100.0), "%", Lvl::Normal),
            ("Relief flow".into(), format!("{:.1}", v.w_relief), "kg/s", if v.w_relief > 0.5 { Lvl::High } else { Lvl::Normal }),
            (
                "Relief tank".into(),
                format!("{:.0} C  {:.2} MPa{}", v.prt_t, v.prt_p, if s.prt_burst { " DISK BURST" } else { "" }),
                "",
                grade(v.prt_p, 0.3, 0.85, false),
            ),
            ("REACTOR COOLANT SYSTEM".into(), "".into(), "", Lvl::Normal),
            ("Thot / Tcold".into(), format!("{:.1} / {:.1}", v.t_hot, v.t_cold), "C", Lvl::Normal),
            ("Core exit thermocouples".into(), format!("{:.0}", v.t_cet), "C", grade(v.t_cet, 345.0, 650.0, false)),
            ("Subcooling margin".into(), format!("{:.1}", v.subcool), "C", grade(v.subcool, 15.0, 0.0, true)),
            ("Flow".into(), format!("{:.0}", v.flow * 100.0), "%", Lvl::Normal),
            ("Steam voids".into(), format!("{:.1}", v.void_frac * 100.0), "%", if v.void_frac > 0.02 { Lvl::High } else { Lvl::Normal }),
            ("Vessel level (RVLIS)".into(), format!("{:.0}", v.rvlis * 100.0), "%", grade(v.rvlis, 0.8, 0.5, true)),
            ("Inventory".into(), format!("{:.0}", v.m_rcs / 1000.0), "t", Lvl::Normal),
            ("Charging".into(), format!("{:.1}", v.charging), "kg/s", Lvl::Normal),
            ("Seal leakoff".into(), format!("{:.2}", v.seal_leak), "kg/s", grade(v.seal_leak, 0.3, 2.0, false)),
            ("Break flow".into(), format!("{:.1}", v.w_break), "kg/s", if v.w_break > 0.1 { Lvl::Emerg } else { Lvl::Normal }),
        ];
        widgets::kv_table(a, &p, "smr_rcs", &rows);
        widgets::header(a, &p, "REACTOR COOLANT PUMPS / CVCS");
        for i in 0..2 {
            let r = &s.rcps[i];
            a.horizontal(|ui| {
                state_tag(ui, &p, &r.tag, Lvl::Normal, 60.0);
                state_tag(
                    ui,
                    &p,
                    if r.damaged {
                        "DAMAGED"
                    } else if r.running {
                        "RUNNING"
                    } else {
                        "STOPPED"
                    },
                    if r.damaged { Lvl::Emerg } else { Lvl::Normal },
                    80.0,
                );
                ui.label(RichText::new(format!("speed {:3.0} %  vib {:3.0}", r.speed * 100.0, r.vib)).font(style::mono(11.0)));
                if ui.button("START").clicked() {
                    st.smr(SmrCommand::Rcp(i, true));
                }
                if ui.button("STOP").clicked() {
                    st.smr(SmrCommand::Rcp(i, false));
                }
            });
        }
        a.horizontal(|ui| {
            ui.label("charging setpoint");
            let mut c = s.charging_sp;
            if ui.add(egui::DragValue::new(&mut c).range(0.0..=8.0).speed(0.05).suffix(" kg/s").update_while_editing(false)).changed() {
                st.smr(SmrCommand::Charging(c));
            }
            let mut l = s.letdown;
            if ui.checkbox(&mut l, "letdown").changed() {
                st.smr(SmrCommand::Letdown(l));
            }
        });
        let h = 120.0;
        trend(
            b,
            s,
            st,
            &[pc("p", "P", Series(0))],
            &StripOpts { title: "Pressuriser pressure", unit: "MPa", limits: &[(12.9, "trip"), (16.6, "trip")], height: h, ..Default::default() },
        );
        trend(
            b,
            s,
            st,
            &[pc("pzr_level", "level", Series(0))],
            &StripOpts { title: "Pressuriser level", unit: "%", ymin: Some(0.0), ymax: Some(100.0), height: h, ..Default::default() },
        );
        trend(
            b,
            s,
            st,
            &[pc("t_hot", "Thot", Series(0)), pc("t_avg", "Tavg", Series(1)), pc("t_cold", "Tcold", Series(2)), pc("t_cet", "CET", Series(3))],
            &StripOpts { title: "RCS temperatures", unit: "C", height: h, ..Default::default() },
        );
        trend(
            b,
            s,
            st,
            &[pc("subcool", "subcooling", Series(0))],
            &StripOpts { title: "Subcooling margin", unit: "C", limits: &[(15.0, "min")], height: h, ..Default::default() },
        );
        trend(
            b,
            s,
            st,
            &[pc("tailpipe", "PORV discharge", Series(0))],
            &StripOpts { title: "Relief line temperature", unit: "C", limits: &[(90.0, "alarm")], height: h, ..Default::default() },
        );
    });
}

// ================================================================= secondary
pub fn secondary(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    cols2(ui, |a, b| {
        widgets::header(a, &p, "TURBINE-GENERATOR");
        a.horizontal(|ui| {
            state_tag(ui, &p, s.turbine.label(), if s.turbine == TurbineState::Tripped { Lvl::Med } else { Lvl::Normal }, 90.0);
            ui.label("load setpoint");
            let mut l = s.load_sp;
            if ui.add(egui::DragValue::new(&mut l).range(0.0..=52.0).speed(0.2).suffix(" MWe").update_while_editing(false)).changed() {
                st.smr(SmrCommand::TurbineLoad(l));
            }
            if ui.button("LATCH").clicked() {
                st.smr(SmrCommand::TurbineLatch);
            }
            if btn(ui, "TRIP", true) {
                st.smr(SmrCommand::TurbineTrip);
            }
            let mut d = s.dumps_auto;
            if ui.checkbox(&mut d, "steam dumps auto").changed() {
                st.smr(SmrCommand::SteamDumps(d));
            }
        });
        a.label(
            RichText::new(format!(
                "generator {:.1} MWe   steam dumps {:.0} %   condenser {}",
                v.p_e,
                s.dump_pos * 100.0,
                if v.cond_avail { "available" } else { "LOST" }
            ))
            .font(style::mono(11.5)),
        );
        widgets::header(a, &p, "FEEDWATER");
        a.horizontal(|ui| {
            for i in 0..2 {
                let lab = format!("MFW-{}", if i == 0 { 'A' } else { 'B' });
                state_tag(ui, &p, &lab, if s.mfw[i] { Lvl::Normal } else { Lvl::Med }, 60.0);
                if ui.small_button("START").clicked() {
                    st.smr(SmrCommand::MfwPump(i, true));
                }
                if ui.small_button("STOP").clicked() {
                    st.smr(SmrCommand::MfwPump(i, false));
                }
            }
        });
        a.horizontal(|ui| {
            state_tag(ui, &p, "MD-AFW", Lvl::Normal, 60.0);
            ui.label(on(s.afw_md));
            if ui.small_button("START").clicked() {
                st.smr(SmrCommand::AfwMd(true));
            }
            if ui.small_button("STOP").clicked() {
                st.smr(SmrCommand::AfwMd(false));
            }
            ui.separator();
            state_tag(ui, &p, "TD-AFW", if s.tdafw_trip { Lvl::High } else { Lvl::Normal }, 60.0);
            ui.label(if s.tdafw_trip { "OVERSPEED TRIP" } else { on(s.afw_td) });
            if ui.small_button("START").clicked() {
                st.smr(SmrCommand::AfwTd(true));
            }
            if ui.small_button("RESET T&T").on_hover_text("reset the trip and throttle valve locally").clicked() {
                st.smr(SmrCommand::TdafwReset);
            }
        });
        for i in 0..2 {
            let sg = &s.sg[i];
            let tag = if i == 0 { 'A' } else { 'B' };
            widgets::header(a, &p, &format!("STEAM GENERATOR {tag}"));
            a.horizontal(|ui| {
                ui.label("FW control");
                if ui.selectable_label(sg.fw_auto, "AUTO").clicked() {
                    st.smr(SmrCommand::FwAuto(i, true));
                }
                if ui.selectable_label(!sg.fw_auto, "MANUAL").clicked() {
                    st.smr(SmrCommand::FwAuto(i, false));
                }
                let mut d = sg.fw_valve;
                if ui.add(egui::Slider::new(&mut d, 0.0..=1.0).text("FW valve")).drag_stopped() {
                    st.smr(SmrCommand::FwValve(i, d));
                }
            });
            a.horizontal(|ui| {
                ui.label("AFW valve");
                if ui.selectable_label(sg.afw_auto, "AUTO").clicked() {
                    st.smr(SmrCommand::AfwAuto(i, true));
                }
                let mut d = sg.afw_valve;
                if ui.add(egui::Slider::new(&mut d, 0.0..=1.0)).drag_stopped() {
                    st.smr(SmrCommand::AfwValve(i, d));
                }
                ui.label("PORV");
                mode_buttons(ui, sg.porv, |m| SmrCommand::SgPorv(i, m), st);
                ui.label("MSIV");
                if ui.selectable_label(sg.msiv, "OPEN").clicked() {
                    st.smr(SmrCommand::Msiv(i, true));
                }
                if ui.selectable_label(!sg.msiv, "CLOSED").clicked() {
                    st.smr(SmrCommand::Msiv(i, false));
                }
            });
            a.label(
                RichText::new(format!(
                    "level {:3.0} %  {:4.2} MPa  steam {:4.1}  FW {:4.1}  AFW {:4.1} kg/s{}",
                    sg_level(sg) * 100.0,
                    v.sg_p[i],
                    sg.w_steam,
                    sg.w_fw,
                    sg.w_afw,
                    if sg.activity > 1e6 { "  ACTIVITY HIGH" } else { "" }
                ))
                .font(style::mono(11.5)),
            );
        }
        let h = 130.0;
        trend(
            b,
            s,
            st,
            &[pc("sg_level_a", "SG A", Series(0)), pc("sg_level_b", "SG B", Series(1))],
            &StripOpts { title: "SG narrow-range level", unit: "%", ymin: Some(0.0), ymax: Some(100.0), limits: &[(15.0, "trip")], height: h },
        );
        trend(
            b,
            s,
            st,
            &[pc("sg_p_a", "SG A", Series(0)), pc("sg_p_b", "SG B", Series(1))],
            &StripOpts { title: "SG pressure", unit: "MPa", ymin: Some(0.0), height: h, ..Default::default() },
        );
        trend(
            b,
            s,
            st,
            &[pc("steam_flow", "steam", Series(0)), pc("fw_flow", "feed", Series(1))],
            &StripOpts { title: "Steam and feed flow", unit: "%", ymin: Some(0.0), height: h, ..Default::default() },
        );
        trend(b, s, st, &[pc("p_e", "Pe", Series(0))], &StripOpts { title: "Generator output", unit: "MWe", ymin: Some(0.0), height: h, ..Default::default() });
    });
}

// ================================================================= ECCS / containment
pub fn eccs(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    cols2(ui, |a, b| {
        widgets::header(a, &p, "EMERGENCY CORE COOLING");
        a.horizontal(|ui| {
            if btn(ui, "MANUAL SI", true) {
                st.smr(SmrCommand::SiActuate);
            }
            if ui.button("RESET SI").clicked() {
                st.smr(SmrCommand::SiReset);
            }
            state_tag(ui, &p, if s.si { "SI ACTUATED" } else { "SI NORMAL" }, if s.si { Lvl::High } else { Lvl::Normal }, 100.0);
        });
        a.horizontal(|ui| {
            for i in 0..2 {
                ui.label(format!("HPI-{}", i + 1));
                if ui.selectable_label(s.hpi[i], "RUN").clicked() {
                    st.smr(SmrCommand::Hpi(i, true));
                }
                if ui.selectable_label(!s.hpi[i], "STOP").clicked() {
                    st.smr(SmrCommand::Hpi(i, false));
                }
            }
            ui.label("LPI");
            if ui.selectable_label(s.lpi, "RUN").clicked() {
                st.smr(SmrCommand::Lpi(true));
            }
            if ui.selectable_label(!s.lpi, "STOP").clicked() {
                st.smr(SmrCommand::Lpi(false));
            }
        });
        a.horizontal(|ui| {
            let mut iso = s.acc_isolated;
            if ui.checkbox(&mut iso, "accumulators isolated").changed() {
                st.smr(SmrCommand::AccIsolate(iso));
            }
            let mut rc = s.recirc;
            if ui.checkbox(&mut rc, "sump recirculation").changed() {
                st.smr(SmrCommand::SumpRecirc(rc));
            }
        });
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("HPI flow".into(), format!("{:.1}", v.w_hpi), "kg/s", Lvl::Normal),
            ("LPI flow".into(), format!("{:.0}", v.w_lpi), "kg/s", Lvl::Normal),
            ("Accumulators".into(), format!("{:.0} / {:.0} t", s.acc_m[0] / 1000.0, s.acc_m[1] / 1000.0), "", Lvl::Normal),
            ("RWST".into(), format!("{:.0}", v.rwst * 100.0), "%", grade(v.rwst, 0.25, 0.05, true)),
            (
                "ECCS pumps".into(),
                if s.eccs_cavitating { "LOST SUCTION".into() } else { "normal".into() },
                "",
                if s.eccs_cavitating { Lvl::Emerg } else { Lvl::Normal },
            ),
            ("CORE".into(), "".into(), "", Lvl::Normal),
            ("Uncovered".into(), format!("{:.0}", v.uncovered * 100.0), "%", if v.uncovered > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
            ("Peak clad temperature".into(), format!("{:.0}", v.t_clad), "C", grade(v.t_clad, 650.0, 1200.0, false)),
            ("Zr oxidised".into(), format!("{:.1}", v.ox * 100.0), "%", grade(v.ox, 0.01, 0.17, false)),
            ("Rods failed".into(), format!("{:.1}", v.clad_failed * 100.0), "%", if v.clad_failed > 0.0 { Lvl::High } else { Lvl::Normal }),
            ("Core damage".into(), format!("{:.1}", v.core_damage * 100.0), "%", if v.core_damage > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
            (
                "Lower head".into(),
                if s.vessel_failed {
                    "FAILED".into()
                } else if s.relocated {
                    format!("debris, {:.0} s dry", s.lower_head)
                } else {
                    "intact".into()
                },
                "",
                if s.relocated { Lvl::Emerg } else { Lvl::Normal },
            ),
            ("CONTAINMENT".into(), "".into(), "", Lvl::Normal),
            ("Pressure".into(), format!("{:.3}", v.cont_p), "MPa", grade(v.cont_p, 0.13, 0.42, false)),
            ("Temperature".into(), format!("{:.0}", v.cont_t), "C", Lvl::Normal),
            ("Hydrogen".into(), format!("{:.2}", v.h2_frac * 100.0), "%", grade(v.h2_frac, 0.04, 0.08, false)),
            ("Steam".into(), format!("{:.0}", v.steam_frac * 100.0), "%", Lvl::Normal),
            ("Hydrogen burns".into(), format!("{}", s.cont.burns), "", if s.cont.burns > 0 { Lvl::High } else { Lvl::Normal }),
            ("Sump".into(), format!("{:.0}", s.cont.sump / 1000.0), "t", Lvl::Normal),
            (
                "Boundary".into(),
                if s.cont.failed {
                    "FAILED".into()
                } else if v.cont_isol_open {
                    "NOT ISOLATED".into()
                } else {
                    "isolated".into()
                },
                "",
                if s.cont.failed {
                    Lvl::Emerg
                } else if v.cont_isol_open && s.si {
                    Lvl::High
                } else {
                    Lvl::Normal
                },
            ),
            ("Boundary dose".into(), format!("{:.4}", v.dose_msv), "mSv", grade(v.dose_msv, 0.1, 1.0, false)),
        ];
        widgets::kv_table(a, &p, "smr_eccs", &rows);
        a.horizontal(|ui| {
            let mut cs = s.cs;
            if ui.checkbox(&mut cs, "containment spray").changed() {
                st.smr(SmrCommand::ContSpray(cs));
            }
            if ui.button("ISOLATE CONTAINMENT").clicked() {
                st.smr(SmrCommand::ContIsolate);
            }
            let mut vent = s.cont.vent_open;
            if ui.checkbox(&mut vent, "vent (unfiltered, engineer)").changed() {
                st.smr(SmrCommand::ContVent(vent));
            }
        });
        let h = 120.0;
        trend(
            b,
            s,
            st,
            &[pc("w_hpi", "HPI", Series(0)), pc("w_break", "break", Series(1)), pc("w_relief", "relief", Series(2))],
            &StripOpts { title: "Injection and losses", unit: "kg/s", ymin: Some(0.0), height: h, ..Default::default() },
        );
        trend(
            b,
            s,
            st,
            &[pc("t_clad", "clad", Series(0)), pc("t_cet", "CET", Series(1))],
            &StripOpts { title: "Core temperatures", unit: "C", ymin: Some(0.0), limits: &[(1200.0, "10 CFR 50.46")], height: h, ..Default::default() },
        );
        trend(
            b,
            s,
            st,
            &[pc("cont_p", "pressure", Series(0))],
            &StripOpts { title: "Containment pressure", unit: "MPa", ymin: Some(0.0), limits: &[(0.42, "design")], height: h, ..Default::default() },
        );
        trend(
            b,
            s,
            st,
            &[pc("h2", "H2", Series(0))],
            &StripOpts { title: "Containment hydrogen", unit: "%", ymin: Some(0.0), limits: &[(4.0, "LFL")], height: h, ..Default::default() },
        );
        trend(
            b,
            s,
            st,
            &[pc("dose", "dose", Series(0))],
            &StripOpts { title: "Site boundary dose", unit: "mSv", ymin: Some(0.0), height: h, ..Default::default() },
        );
    });
}

// ================================================================= electrical / protection
pub fn electrical(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    cols2(ui, |a, b| {
        widgets::header(a, &p, "ELECTRICAL");
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("Off-site grid".into(), if s.grid { "CONNECTED".into() } else { "LOST".into() }, "", if s.grid { Lvl::Normal } else { Lvl::High }),
            ("House-load operation".into(), on(s.house_load).into(), "", Lvl::Normal),
            ("6.9 kV bus N".into(), on(s.bus_n).into(), "", if s.bus_n { Lvl::Normal } else { Lvl::High }),
            ("4 kV bus 1E (single train)".into(), on(s.bus_1e).into(), "", if s.bus_1e { Lvl::Normal } else { Lvl::Emerg }),
            ("Emergency diesel".into(), s.edg.label().into(), "", if s.edg == EdgState::Failed { Lvl::Emerg } else { Lvl::Normal }),
            ("125 V DC battery".into(), format!("{:.0}", s.battery * 100.0), "%", grade(s.battery, 0.5, 0.15, true)),
            ("DC control power".into(), on(s.dc).into(), "", if s.dc { Lvl::Normal } else { Lvl::Emerg }),
        ];
        widgets::kv_table(a, &p, "smr_el", &rows);
        a.horizontal(|ui| {
            if ui.button("START EDG").clicked() {
                st.smr(SmrCommand::EdgStart);
            }
            if ui.button("STOP EDG").clicked() {
                st.smr(SmrCommand::EdgStop);
            }
        });
        widgets::header(b, &p, "REACTOR PROTECTION / ESFAS");
        b.label(RichText::new(format!("first out: {}", if s.first_out.is_empty() { "-" } else { &s.first_out })).font(style::mono(12.0)));
        egui::Grid::new("smr_rps").num_columns(3).striped(true).show(b, |ui| {
            let f = s.rps;
            for (k, on, what) in [
                ("HI FLUX", f.hi_flux, "power range > 109 %"),
                ("FLUX RATE", f.flux_rate, "power range +5 % / 2 s"),
                ("PZR P HI", f.p_hi, "pressuriser > 16.6 MPa"),
                ("PZR P LO", f.p_lo, "pressuriser < 12.9 MPa (above P-7)"),
                ("FLOW LO", f.flow_lo, "RCS flow < 87 % (above P-7)"),
                ("SG LVL LOLO", f.sg_lo, "either SG < 15 %"),
                ("OT DT", f.ot_dt, "hot leg within 8 C of saturation"),
                ("TURB TRIP", f.turb, "turbine trip above P-7"),
                ("SI", f.si, "SI: (P < 12.4 AND level < 17 %) OR containment > 0.13 MPa"),
                ("CS", s.cs, "containment spray: > 0.25 MPa"),
                ("MSIS", s.sg.iter().any(|x| !x.msiv), "steam line isolation"),
            ] {
                ui.label(RichText::new(k).font(style::mono(11.5)));
                state_tag(ui, &p, if on { "TRIPPED" } else { "normal" }, if on { Lvl::High } else { Lvl::Normal }, 70.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(what).font(style::prop(11.0)).color(p.ink2));
                    let byp = s.bypass.contains(k);
                    if ui.small_button(if byp { "remove bypass" } else { "bypass (eng)" }).clicked() {
                        st.smr(SmrCommand::Bypass(k.into(), !byp));
                    }
                    if byp {
                        state_tag(ui, &p, "BYPASSED", Lvl::Low, 70.0);
                    }
                });
                ui.end_row();
            }
        });
        if !s.faults.is_empty() {
            widgets::header(b, &p, "ACTIVE MALFUNCTIONS (instructor)");
            for f in &s.faults {
                b.label(RichText::new(f.description()).color(p.ink2));
            }
        }
        let _ = SmrMalfunction::ALL;
    });
}
