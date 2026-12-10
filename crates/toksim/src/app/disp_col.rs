//! HCR-18 collider displays: ring overview, beam, magnets and cryogenics,
//! machine protection, experiments and online physics monitoring.
use eframe::egui::{self, Align2, Color32, RichText, Sense, Stroke, Ui, Vec2};
use toksim_core::collider::view::col_channel;
use toksim_core::collider::{BIS_INPUTS, BeamMode, ColCommand, Collider, Daq, E_TOP, Hv, N_GG, N_MM, SectorState};

use super::chart::{self, PenKind::Series, Src, StripOpts, pen_ch};
use super::style;
use super::widgets::{self, Lvl, grade, state_tag};
use super::{Disp, St};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

fn cols2(ui: &mut Ui, f: impl FnOnce(&mut Ui, &mut Ui)) {
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        f(&mut a[0], &mut b[0]);
    });
}

fn pc(name: &str, label: &'static str, k: super::chart::PenKind) -> super::chart::Pen {
    // names are constants checked by `every_pen_names_a_channel`
    pen_ch(col_channel(name).unwrap_or(0), label, k)
}

fn trend(ui: &mut Ui, c: &Collider, st: &St, pens: &[super::chart::Pen], o: &StripOpts) {
    let Some(tr) = c.trend.as_ref() else { return };
    let clock = |t: f64| c.clock(t);
    chart::strip_src(ui, &st.pal, &Src { tr, t: c.t, clock: &clock }, pens, st.window, o);
}

fn btn(ui: &mut Ui, txt: &str, danger: bool) -> bool {
    let mut b = egui::Button::new(RichText::new(t!(txt)).font(style::prop(11.5)));
    if danger {
        b = b.stroke(Stroke::new(1.5, style::EMERG));
    }
    ui.add(b).clicked()
}

/// Sequence buttons shared by the overview and the beam display.
fn sequence_bar(ui: &mut Ui, c: &Collider, st: &mut St) {
    ui.horizontal_wrapped(|ui| {
        for (txt, cmd, danger) in [
            ("PRECYCLE", ColCommand::Precycle, false),
            ("INJECT", ColCommand::Inject, false),
            ("START RAMP", ColCommand::StartRamp, false),
            ("SQUEEZE", ColCommand::StartSqueeze, false),
            ("COLLIDE", ColCommand::Collide, false),
            ("DECLARE STABLE BEAMS", ColCommand::DeclareStableBeams, false),
            ("DUMP BEAMS", ColCommand::Dump, true),
        ] {
            if btn(ui, txt, danger) {
                st.col(cmd);
            }
        }
        let mut af = c.auto_fill;
        if ui.checkbox(&mut af, t!("auto fill")).changed() {
            st.col(ColCommand::AutoFill(af));
        }
    });
}

// ================================================================= overview
pub fn overview(ui: &mut Ui, c: &Collider, st: &mut St) {
    let p = st.pal;
    let v = &c.v;
    sequence_bar(ui, c, st);
    ui.horizontal(|ui| {
        state_tag(ui, &p, c.mode.label(), Lvl::Normal, 200.0);
        state_tag(ui, &p, if v.permit { "BEAM PERMIT TRUE" } else { "BEAM PERMIT FALSE" }, if v.permit { Lvl::Normal } else { Lvl::Med }, 150.0);
        ui.label(
            RichText::new(tf!(
                "fill {}   {:.2} TeV   beta* {:.2} m   {}",
                c.fill_no,
                v.energy / 1000.0,
                v.beta_star,
                if v.permit { "" } else { c.bis_reason.as_str() }
            ))
            .font(style::mono(12.0)),
        );
    });
    let h = (ui.available_height() - 4.0).max(420.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, p.surface);
    let center = egui::pos2(rect.left() + rect.width() * 0.36, rect.center().y);
    let r = (rect.height() * 0.40).min(rect.width() * 0.28);
    // sectors as arcs
    let mut click_sector = None;
    for i in 0..8 {
        let s = &c.sectors[i];
        let a0 = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::FRAC_PI_4 + 0.04;
        let a1 = a0 + std::f32::consts::FRAC_PI_4 - 0.08;
        let pts: Vec<egui::Pos2> = (0..=24)
            .map(|k| {
                let a = a0 + (a1 - a0) * k as f32 / 24.0;
                center + Vec2::new(a.cos(), a.sin()) * r
            })
            .collect();
        let col = match s.state {
            SectorState::Damaged => style::EMERG,
            SectorState::Quench => style::HIGH,
            _ if s.temp > 2.15 => style::MED,
            SectorState::Off | SectorState::Discharge => p.axis,
            _ => p.pipe,
        };
        painter.add(egui::Shape::line(pts, Stroke::new(9.0, col)));
        let am = f32::midpoint(a0, a1);
        let lp = center + Vec2::new(am.cos(), am.sin()) * (r + 34.0);
        painter.text(lp, Align2::CENTER_CENTER, tf!("{}\n{:.2} K", s.tag, s.temp), style::mono(10.5), p.ink);
        if let Some(pos) = resp.interact_pointer_pos()
            && resp.clicked()
            && (pos - lp).length() < 40.0
        {
            click_sector = Some(i);
        }
    }
    // beam
    if v.beam {
        let n = 64;
        let t = ui.input(|i| i.time) as f32;
        for k in 0..n {
            let a = k as f32 / n as f32 * std::f32::consts::TAU + t * 0.6;
            let pnt = center + Vec2::new(a.cos(), a.sin()) * (r - 12.0);
            painter.circle_filled(pnt, 1.8, p.series[0]);
            let a2 = -(k as f32 / n as f32 * std::f32::consts::TAU) - t * 0.6;
            painter.circle_filled(center + Vec2::new(a2.cos(), a2.sin()) * (r - 18.0), 1.8, p.series[1]);
        }
    }
    // interaction points
    for x in &c.exps {
        let a = -std::f32::consts::FRAC_PI_2 + (f32::from(x.ip) - 1.0) * std::f32::consts::FRAC_PI_4;
        let pnt = center + Vec2::new(a.cos(), a.sin()) * r;
        painter.circle_filled(pnt, 8.0, if x.lumi > 0.0 { style::MED } else { p.equip_off });
        painter.circle_stroke(pnt, 8.0, Stroke::new(1.5, p.ink));
        let lp = center + Vec2::new(a.cos(), a.sin()) * (r - 52.0);
        painter.text(lp, Align2::CENTER_CENTER, tf!("IP{} {}\n{:.2}e34", x.ip, x.tag, x.lumi), style::mono(10.5), p.ink);
    }
    painter.text(
        center,
        Align2::CENTER_CENTER,
        format!("{}\n{:.2} TeV\n{:.0} MJ stored", c.mode.label(), v.energy / 1000.0, v.stored_mj),
        style::mono(13.0),
        p.ink,
    );
    // side panel
    let x0 = rect.left() + rect.width() * 0.70;
    let mut y = rect.top() + 12.0;
    let line = |painter: &egui::Painter, y: &mut f32, t: String, c: Color32| {
        painter.text(egui::pos2(x0, *y), Align2::LEFT_TOP, t!(t), style::mono(12.0), c);
        *y += 18.0;
    };
    line(&painter, &mut y, "BEAMS".into(), p.ink2);
    line(&painter, &mut y, format!("B1 {:6.3}e14 p  {:4} bunches", v.i_b1, c.beams[0].n_bunches), p.ink);
    line(&painter, &mut y, format!("B2 {:6.3}e14 p  {:4} bunches", v.i_b2, c.beams[1].n_bunches), p.ink);
    line(&painter, &mut y, format!("emittance {:4.2} um", v.emit), p.ink);
    line(&painter, &mut y, format!("losses {:5.3} x threshold", v.loss), if v.loss > 0.5 * v.blm_factor { style::HIGH } else { p.ink });
    line(
        &painter,
        &mut y,
        format!("orbit RMS {:5.0} um  fb {}", v.orbit, if v.orbit_fb { "ON" } else { "OFF" }),
        if v.orbit > 100.0 { style::MED } else { p.ink },
    );
    line(&painter, &mut y, format!("pile-up   {:5.1}", v.pileup), p.ink);
    y += 8.0;
    line(&painter, &mut y, "PROTECTION".into(), p.ink2);
    line(&painter, &mut y, format!("permit {}  masked {}", if v.permit { "TRUE" } else { "FALSE" }, v.masked), if v.masked > 0 { style::MED } else { p.ink });
    line(&painter, &mut y, format!("LBDS {}  dumps {}  async {}", if v.lbds { "ARMED" } else { "OFF" }, c.dumps, c.async_dumps), p.ink);
    line(&painter, &mut y, format!("BLM thresholds x{:.2}", v.blm_factor), if v.blm_factor > 1.05 { style::HIGH } else { p.ink });
    line(
        &painter,
        &mut y,
        format!("access {}  patrol {}", if v.access { "ACCESS MODE" } else { "BEAM MODE" }, if v.patrol_ok { "OK" } else { "REQUIRED" }),
        if v.breach { style::EMERG } else { p.ink },
    );
    line(&painter, &mut y, format!("tunnel O2 min {:4.1} %", v.o2_min), if v.o2_min < 19.5 { style::EMERG } else { p.ink });
    y += 8.0;
    line(&painter, &mut y, "SUPPLY".into(), p.ink2);
    line(&painter, &mut y, format!("{:5.0} MW  {}", v.power_mw, if v.grid { "" } else { "SUPPLY LOST" }), if v.grid { p.ink } else { style::EMERG });
    if resp.clicked() {
        if click_sector.is_some() {
            st.goto(Disp::ColMagnets);
        } else if let Some(pos) = resp.interact_pointer_pos()
            && pos.x > x0
        {
            st.goto(Disp::ColProtection);
        }
    }
}

// ================================================================= beam
pub fn beam(ui: &mut Ui, c: &Collider, st: &mut St) {
    let p = st.pal;
    let v = &c.v;
    sequence_bar(ui, c, st);
    cols2(ui, |a, b| {
        widgets::header(a, &p, "FILLING SCHEME / OPTICS");
        a.horizontal(|ui| {
            let mut nb = st.col_fill.0;
            let mut npb = st.col_fill.1;
            ui.add(egui::DragValue::new(&mut nb).range(1..=2448).suffix(" bunches"));
            ui.add(egui::DragValue::new(&mut npb).range(0.1..=1.6).speed(0.01).suffix(" e11 p/b"));
            st.col_fill = (nb, npb);
            if ui.button(t!("SET")).clicked() {
                st.col(ColCommand::SetFill(nb, npb * 1e11));
            }
            ui.separator();
            let mut bs = c.beta_target;
            if ui.add(egui::DragValue::new(&mut bs).range(0.25..=11.0).speed(0.01).prefix("beta* ").suffix(" m").update_while_editing(false)).changed() {
                st.col(ColCommand::SetBetaStar(bs));
            }
        });
        a.horizontal(|ui| {
            let mut o = c.orbit_fb;
            if ui.checkbox(&mut o, t!("orbit feedback")).changed() {
                st.col(ColCommand::OrbitFb(o));
            }
            let mut t = c.tune_fb;
            if ui.checkbox(&mut t, t!("tune feedback")).changed() {
                st.col(ColCommand::TuneFb(t));
            }
            let mut rf = c.rf_on && c.rf_ok;
            if ui.checkbox(&mut rf, "RF").changed() {
                st.col(ColCommand::Rf(rf));
            }
        });
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("Beam mode".into(), c.mode.label().into(), "", Lvl::Normal),
            ("Energy".into(), format!("{:.0}", v.energy), "GeV", Lvl::Normal),
            ("beta* (IP1/5)".into(), format!("{:.2}", v.beta_star), "m", Lvl::Normal),
            ("Beam 1".into(), format!("{:.3}", v.i_b1), "1e14 p", Lvl::Normal),
            ("Beam 2".into(), format!("{:.3}", v.i_b2), "1e14 p", Lvl::Normal),
            ("Bunches".into(), format!("{}", v.bunches), "", Lvl::Normal),
            ("Normalised emittance".into(), format!("{:.2}", v.emit), "um", grade(v.emit, 3.5, 5.0, false)),
            ("Stored energy (both)".into(), format!("{:.0}", v.stored_mj), "MJ", Lvl::Normal),
            ("Beam losses".into(), format!("{:.3}", v.loss), "x thr", grade(v.loss, 0.5 * v.blm_factor, v.blm_factor, false)),
            ("Orbit RMS".into(), format!("{:.0}", v.orbit), "um", grade(v.orbit, 100.0, 300.0, false)),
            ("Tune deviation".into(), format!("{:.4}", v.tune), "", grade(v.tune, 0.005, 0.01, false)),
            ("Total luminosity".into(), format!("{:.2}", v.lumi_total), "1e34", Lvl::Normal),
            ("Pile-up (GPD)".into(), format!("{:.1}", v.pileup), "", Lvl::Normal),
            ("Fill duration".into(), if c.beam_present() { format!("{:.1}", (c.t - c.fill_start) / 3600.0) } else { "-".into() }, "h", Lvl::Normal),
        ];
        widgets::kv_table(a, &p, "col_beam", &rows);
        let h = 125.0;
        trend(b, c, st, &[pc("energy", "E", Series(0))], &StripOpts { title: "Beam energy", unit: "GeV", ymin: Some(0.0), height: h, ..Default::default() });
        trend(
            b,
            c,
            st,
            &[pc("i_b1", "B1", Series(0)), pc("i_b2", "B2", Series(1))],
            &StripOpts { title: "Beam intensity", unit: "1e14 p", ymin: Some(0.0), height: h, ..Default::default() },
        );
        trend(
            b,
            c,
            st,
            &[pc("lumi_gpda", "GPD-A", Series(0)), pc("lumi_gpdb", "GPD-B", Series(1)), pc("lumi_fwd", "FWD", Series(2)), pc("lumi_hix", "HIX", Series(3))],
            &StripOpts { title: "Luminosity", unit: "1e34 cm-2 s-1", ymin: Some(0.0), height: h, ..Default::default() },
        );
        trend(
            b,
            c,
            st,
            &[pc("loss", "BLM max", Series(0))],
            &StripOpts { title: "Beam losses", unit: "x threshold", ymin: Some(0.0), limits: &[(v.blm_factor, "dump")], height: h, ..Default::default() },
        );
        trend(b, c, st, &[pc("beta_star", "beta*", Series(0))], &StripOpts { title: "beta*", unit: "m", ymin: Some(0.0), height: h, ..Default::default() });
    });
}

// ================================================================= magnets
pub fn magnets(ui: &mut Ui, c: &Collider, st: &mut St) {
    let p = st.pal;
    ui.horizontal(|ui| {
        if ui.button(t!("ALL CIRCUITS ON")).clicked() {
            st.col(ColCommand::PowerAll(true));
        }
        if btn(ui, "ALL CIRCUITS OFF", true) {
            st.col(ColCommand::PowerAll(false));
        }
        if ui.button(t!("PRECYCLE")).clicked() {
            st.col(ColCommand::Precycle);
        }
        state_tag(ui, &p, if c.precycled { "PRECYCLED" } else { "PRECYCLE REQUIRED" }, if c.precycled { Lvl::Normal } else { Lvl::Med }, 140.0);
        if c.precycle_t > 0.0 {
            ui.label(tf!("precycle {:.0} s", c.precycle_t));
        }
    });
    egui::Grid::new("sectors").num_columns(11).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
        for h in ["Sector", "Circuit", "Current", "Stored", "Temp", "Cryo", "QPS", "Splice", "Vacuum", "O2", ""] {
            ui.label(RichText::new(t!(h)).color(p.ink2));
        }
        ui.end_row();
        for (i, s) in c.sectors.iter().enumerate() {
            ui.label(RichText::new(&s.tag).font(style::mono(12.0)));
            let (txt, l) = match s.state {
                SectorState::On => ("ON", Lvl::Normal),
                SectorState::Ramping => ("RAMPING", Lvl::Normal),
                SectorState::Off => ("OFF", Lvl::Normal),
                SectorState::Discharge => ("DISCHARGE", Lvl::Med),
                SectorState::Quench => ("QUENCH", Lvl::High),
                SectorState::Damaged => ("DAMAGED", Lvl::Emerg),
            };
            state_tag(ui, &p, txt, l, 80.0);
            ui.label(RichText::new(tf!("{:5.1} %", s.current * 100.0)).font(style::mono(11.5)));
            ui.label(RichText::new(tf!("{:5.0} MJ", 900.0 * s.current * s.current)).font(style::mono(11.5)));
            ui.label(RichText::new(tf!("{:6.2} K", s.temp)).font(style::mono(11.5)).color(if s.temp > 2.15 { style::HIGH } else { p.ink }));
            state_tag(ui, &p, if s.cryo_tripped || !s.cryo_on { "TRIPPED" } else { "RUNNING" }, if s.cryo_tripped { Lvl::High } else { Lvl::Normal }, 70.0);
            state_tag(ui, &p, if s.qps_ok { "OK" } else { "FAULT" }, if s.qps_ok { Lvl::Normal } else { Lvl::Med }, 50.0);
            ui.label(RichText::new(tf!("{:5.1} nOhm", s.splice)).font(style::mono(11.0)).color(if s.splice > 10.0 { style::HIGH } else { p.ink2 }));
            ui.label(if s.vacuum_ok { "OK" } else { "LEAK" });
            ui.label(RichText::new(tf!("{:4.1} %", s.o2)).font(style::mono(11.0)).color(if s.o2 < 19.5 { style::EMERG } else { p.ink }));
            ui.horizontal(|ui| {
                if ui.small_button("ON").clicked() {
                    st.col(ColCommand::PowerSector(i, true));
                }
                if ui.small_button(t!("OFF")).clicked() {
                    st.col(ColCommand::PowerSector(i, false));
                }
                if ui.small_button(t!("CRYO RESTART")).clicked() {
                    st.col(ColCommand::CryoRestart(i));
                }
                if s.state == SectorState::Damaged {
                    ui.label(RichText::new(tf!("repair {:.0} h", s.repair_h)).color(style::HIGH));
                    if ui.small_button(t!("REPAIR")).clicked() {
                        st.col(ColCommand::RepairSector(i));
                    }
                }
            });
            ui.end_row();
        }
    });
    ui.label(
        RichText::new(t!("Interconnect splice resistances were last measured at installation. Splices above about 50 nOhm can burn through at high current."))
            .color(p.ink2),
    );
    let h = 130.0;
    trend(
        ui,
        c,
        st,
        &[pc("temp_max", "warmest sector", Series(0))],
        &StripOpts { title: "Magnet temperature", unit: "K", ymin: Some(0.0), limits: &[(2.15, "cryo")], height: h, ..Default::default() },
    );
    trend(
        ui,
        c,
        st,
        &[pc("o2_min", "O2", Series(0))],
        &StripOpts { title: "Tunnel oxygen (lowest sector)", unit: "%", limits: &[(19.5, "ODH")], height: h, ..Default::default() },
    );
}

// ================================================================= protection
pub fn protection(ui: &mut Ui, c: &Collider, st: &mut St) {
    let p = st.pal;
    let v = &c.v;
    cols2(ui, |a, b| {
        widgets::header(a, &p, "BEAM INTERLOCK SYSTEM");
        a.label(RichText::new(tf!("beam permit {}   {}", if v.permit { "TRUE" } else { "FALSE" }, c.bis_reason)).font(style::mono(12.5)).strong());
        egui::Grid::new("bis").num_columns(3).striped(true).show(a, |ui| {
            let states = bis_states(c);
            for (k, ok) in BIS_INPUTS.iter().zip(states) {
                ui.label(RichText::new(*k).font(style::mono(12.0)));
                state_tag(ui, &p, if ok { "OK" } else { "NOT OK" }, if ok { Lvl::Normal } else { Lvl::High }, 70.0);
                let masked = c.masked.contains(*k);
                ui.horizontal(|ui| {
                    if ui.small_button(if masked { "unmask" } else { "mask (eng)" }).clicked() {
                        st.col(ColCommand::Mask((*k).into(), !masked));
                    }
                    if masked {
                        state_tag(ui, &p, "MASKED", Lvl::Med, 70.0);
                    }
                });
                ui.end_row();
            }
        });
        widgets::header(a, &p, "BEAM LOSS MONITORS");
        a.horizontal(|ui| {
            ui.label(t!("threshold factor"));
            let mut f = st.col_blm;
            ui.add(egui::DragValue::new(&mut f).range(0.2..=10.0).speed(0.05));
            st.col_blm = f;
            if ui.button(t!("APPLY (engineer)")).clicked() {
                st.col(ColCommand::BlmFactor(f));
            }
            ui.label(RichText::new(tf!("in use x{:.2}", c.blm_factor)).font(style::mono(11.5)));
        });
        widgets::header(a, &p, "BEAM DUMP SYSTEM");
        a.horizontal(|ui| {
            state_tag(ui, &p, if c.lbds_armed { "ARMED" } else { "DISARMED" }, if c.lbds_armed { Lvl::Normal } else { Lvl::Med }, 80.0);
            if ui.button(t!("ARM")).clicked() {
                st.col(ColCommand::ArmLbds(true));
            }
            if ui.button(t!("DISARM (eng)")).clicked() {
                st.col(ColCommand::ArmLbds(false));
            }
            ui.label(RichText::new(tf!("dump block {:.0} C   dumps {}   asynchronous {}", c.tde_temp, c.dumps, c.async_dumps)).font(style::mono(11.5)));
        });
        widgets::header(a, &p, "ACCESS SYSTEM");
        a.horizontal(|ui| {
            state_tag(ui, &p, if c.access_mode { "ACCESS MODE" } else { "BEAM MODE" }, Lvl::Normal, 100.0);
            state_tag(ui, &p, if c.patrol_ok { "PATROLLED" } else { "PATROL REQUIRED" }, if c.patrol_ok { Lvl::Normal } else { Lvl::Med }, 120.0);
            if ui.button(t!("ACCESS MODE")).clicked() {
                st.col(ColCommand::AccessMode(true));
            }
            if ui.button(t!("BEAM MODE")).clicked() {
                st.col(ColCommand::AccessMode(false));
            }
            if ui.button(t!("PATROL")).clicked() {
                st.col(ColCommand::Patrol);
            }
            if c.patrol_t > 0.0 {
                ui.label(tf!("patrol {:.0} s", c.patrol_t));
            }
        });
        if c.breach {
            a.label(RichText::new(tf!("ACCESS VIOLATION: person in the beam zone, estimated dose {:.2} mSv", c.person_dose)).color(style::EMERG).strong());
        }
        let h = 140.0;
        trend(
            b,
            c,
            st,
            &[pc("loss", "BLM max", Series(0))],
            &StripOpts { title: "Beam losses", unit: "x threshold", ymin: Some(0.0), limits: &[(c.blm_factor, "dump")], height: h, ..Default::default() },
        );
        trend(
            b,
            c,
            st,
            &[pc("orbit", "orbit", Series(0))],
            &StripOpts { title: "Orbit RMS", unit: "um", ymin: Some(0.0), limits: &[(300.0, "SIS")], height: h, ..Default::default() },
        );
        trend(
            b,
            c,
            st,
            &[pc("stored", "stored", Series(0))],
            &StripOpts { title: "Stored beam energy", unit: "MJ", ymin: Some(0.0), height: h, ..Default::default() },
        );
        trend(
            b,
            c,
            st,
            &[pc("tde", "TDE", Series(0))],
            &StripOpts { title: "Dump block temperature", unit: "C", ymin: Some(0.0), height: h, ..Default::default() },
        );
    });
}

fn bis_states(c: &Collider) -> [bool; 9] {
    let powering_ok = c.sectors.iter().all(|s| matches!(s.state, SectorState::On | SectorState::Ramping));
    let qps_ok = c.sectors.iter().all(|s| s.state != SectorState::Quench && s.state != SectorState::Damaged);
    let injecting = matches!(c.mode, BeamMode::Injection | BeamMode::Setup);
    [
        powering_ok,
        qps_ok,
        c.loss < c.blm_factor,
        c.sectors.iter().all(|s| s.vacuum_ok),
        c.rf_ok && c.rf_on,
        c.lbds_armed,
        !c.access_mode && c.patrol_ok && !c.breach,
        !injecting || c.exps.iter().all(|x| x.inj_ready),
        c.orbit_rms < 300.0 || c.energy < 1000.0,
    ]
}

// ================================================================= experiments
pub fn experiments(ui: &mut Ui, c: &Collider, st: &mut St) {
    let p = st.pal;
    ui.label(
        RichText::new(t!("Experiment shifters: detector HV to STANDBY and READY FOR INJECTION before every fill; ramp HV only in STABLE BEAMS. Untick AUTO to run a detector by hand from this desk."))
            .color(p.ink2),
    );
    egui::Grid::new("exps").num_columns(10).striped(true).spacing([10.0, 6.0]).show(ui, |ui| {
        for h in ["Experiment", "Shifter", "HV", "Inj. ready", "DAQ / run", "Solenoid", "Lumi", "Delivered", "Recorded", "Damage"] {
            ui.label(RichText::new(t!(h)).color(p.ink2));
        }
        ui.end_row();
        for (k, x) in c.exps.iter().enumerate() {
            ui.vertical(|ui| {
                ui.label(RichText::new(tf!("IP{} {}", x.ip, x.tag)).font(style::mono(12.5)).strong());
                ui.label(RichText::new(&x.name).font(style::prop(10.5)).color(p.ink2));
            });
            let mut auto = x.auto;
            if ui.checkbox(&mut auto, t!("AUTO")).changed() {
                st.col(ColCommand::ExpAuto(k, auto));
            }
            ui.horizontal(|ui| {
                state_tag(ui, &p, x.hv.label(), if x.hv == Hv::On && matches!(c.mode, BeamMode::Injection) { Lvl::High } else { Lvl::Normal }, 70.0);
                if ui.small_button("ON").clicked() {
                    st.col(ColCommand::ExpHv(k, true));
                }
                if ui.small_button(t!("STBY")).clicked() {
                    st.col(ColCommand::ExpHv(k, false));
                }
            });
            ui.horizontal(|ui| {
                state_tag(ui, &p, if x.inj_ready { "READY" } else { "NOT READY" }, if x.inj_ready { Lvl::Normal } else { Lvl::Med }, 75.0);
                if ui.small_button(if x.inj_ready { "withdraw" } else { "ready" }).clicked() {
                    st.col(ColCommand::ExpReady(k, !x.inj_ready));
                }
            });
            ui.horizontal(|ui| {
                let (t, l) = match x.daq {
                    Daq::Stopped => ("STOPPED", Lvl::Normal),
                    Daq::Running => ("RUNNING", Lvl::Normal),
                    Daq::Busy => ("BUSY", Lvl::Med),
                };
                state_tag(ui, &p, t, l, 66.0);
                ui.label(RichText::new(tf!("{}", x.run_no)).font(style::mono(11.0)));
                if ui.small_button(t!("START")).clicked() {
                    st.col(ColCommand::ExpRun(k, true));
                }
                if ui.small_button(t!("STOP")).clicked() {
                    st.col(ColCommand::ExpRun(k, false));
                }
                if ui.small_button(t!("RESYNC")).clicked() {
                    st.col(ColCommand::ExpResync(k));
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(tf!("{:3.0} %", x.solenoid * 100.0)).font(style::mono(11.0)));
                let mut on = x.solenoid_on;
                if ui.checkbox(&mut on, "").changed() {
                    st.col(ColCommand::ExpSolenoid(k, on));
                }
            });
            ui.label(
                RichText::new(tf!("{:.3}e34{}", x.lumi, if x.level > 0.0 { format!(" (lev {:.2})", x.level) } else { String::new() })).font(style::mono(11.0)),
            );
            ui.label(RichText::new(tf!("{:.2} pb-1", x.delivered)).font(style::mono(11.0)));
            ui.label(
                RichText::new(tf!("{:.2} pb-1 ({:.0} %)", x.recorded, if x.delivered > 0.0 { x.recorded / x.delivered * 100.0 } else { 0.0 }))
                    .font(style::mono(11.0)),
            );
            ui.label(RichText::new(tf!("{:.1} %", x.damage * 100.0)).font(style::mono(11.0)).color(if x.damage > 0.0 { style::HIGH } else { p.ink2 }));
            ui.end_row();
        }
    });
    let h = 130.0;
    trend(
        ui,
        c,
        st,
        &[pc("delivered", "delivered", Series(0)), pc("recorded", "recorded", Series(1))],
        &StripOpts { title: "GPD-A integrated luminosity", unit: "pb-1", ymin: Some(0.0), height: h, ..Default::default() },
    );
    trend(ui, c, st, &[pc("pileup", "pile-up", Series(0))], &StripOpts { title: "Pile-up", unit: "", ymin: Some(0.0), height: h, ..Default::default() });
}

// ================================================================= physics
pub fn physics(ui: &mut Ui, c: &Collider, st: &mut St) {
    let p = st.pal;
    ui.horizontal(|ui| {
        for (k, x) in c.exps.iter().enumerate().filter(|(_, x)| x.tag.starts_with("GPD")) {
            if ui.selectable_label(st.col_phys == k, &x.tag).clicked() {
                st.col_phys = k;
            }
        }
    });
    let x = &c.exps[st.col_phys];
    let names = ["Z -> l l", "W -> l nu", "t tbar", "Higgs"];
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tf!("recorded {:.2} fb-1   sqrt(s) = {:.1} TeV", x.recorded / 1000.0, 2.0 * c.energy.max(E_TOP) / 1000.0)).font(style::mono(12.0)),
        );
        for (n, e) in names.iter().zip(x.events) {
            ui.label(RichText::new(tf!("   {n}: {}", widgets::fmt(e))).font(style::mono(12.0)));
        }
    });
    ui.label(
        RichText::new(tf!(
            "diphoton excess at 125 GeV: {:.1} sigma{}",
            x.significance,
            if x.significance > 5.0 {
                "   OBSERVATION"
            } else if x.significance > 3.0 {
                "   EVIDENCE"
            } else {
                ""
            }
        ))
        .font(style::mono(13.0))
        .strong(),
    );
    cols2(ui, |a, b| {
        histogram(a, &p, "Diphoton invariant mass", "m(gamma gamma) [GeV]", &x.h_gg, 100.0, 1.0, N_GG);
        histogram(b, &p, "Dimuon invariant mass", "m(mu mu) [GeV]", &x.h_mumu, 70.0, 1.0, N_MM);
    });
}

#[allow(clippy::too_many_arguments)]
fn histogram(ui: &mut Ui, p: &style::Pal, title: &str, xlabel: &str, h: &[f64], x0: f64, w: f64, n: usize) {
    let width = ui.available_width();
    let height = (ui.available_height() - 10.0).clamp(240.0, 520.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, p.surface);
    painter.text(
        rect.left_top() + Vec2::new(6.0, 4.0),
        Align2::LEFT_TOP,
        format!("{title}   entries {}", widgets::fmt(h.iter().sum::<f64>())),
        style::prop(12.0),
        p.ink,
    );
    let plot = egui::Rect::from_min_max(rect.min + Vec2::new(54.0, 24.0), rect.max - Vec2::new(10.0, 30.0));
    let ymax = h.iter().copied().fold(0.0, f64::max).max(1.0) * 1.15;
    let (yt, ystep) = chart::ticks(0.0, ymax, 5.0);
    for y in yt {
        let py = plot.bottom() - (y / ymax) as f32 * plot.height();
        painter.hline(plot.x_range(), py, Stroke::new(1.0, p.grid));
        painter.text(
            egui::pos2(plot.left() - 4.0, py),
            Align2::RIGHT_CENTER,
            if ystep >= 1.0 { format!("{y:.0}") } else { format!("{y:.1}") },
            style::mono(10.0),
            p.ink2,
        );
    }
    let bw = plot.width() / n as f32;
    for (i, &c) in h.iter().enumerate().take(n) {
        // statistical fluctuation: draw the counts as recorded (integer events)
        let cnt = c.floor();
        let top = plot.bottom() - (cnt / ymax) as f32 * plot.height();
        let r =
            egui::Rect::from_min_max(egui::pos2(plot.left() + i as f32 * bw + 0.5, top), egui::pos2(plot.left() + (i + 1) as f32 * bw - 0.5, plot.bottom()));
        painter.rect_filled(r, 0.0, p.series[0].gamma_multiply(0.75));
        if cnt > 0.0 {
            let err = cnt.sqrt() / ymax * f64::from(plot.height());
            painter.vline(r.center().x, (top - err as f32)..=(top + err as f32), Stroke::new(1.0, p.ink));
        }
    }
    for k in 0..=n / 10 {
        let x = plot.left() + (k * 10) as f32 * bw;
        painter.vline(x, plot.bottom()..=plot.bottom() + 4.0, Stroke::new(1.0, p.axis));
        painter.text(egui::pos2(x, plot.bottom() + 5.0), Align2::CENTER_TOP, tf!("{:.0}", x0 + (k * 10) as f64 * w), style::mono(10.0), p.ink2);
    }
    painter.text(egui::pos2(plot.center().x, rect.bottom() - 4.0), Align2::CENTER_BOTTOM, xlabel, style::prop(11.0), p.ink2);
    painter.rect_stroke(plot, 0.0, Stroke::new(1.0, p.axis), egui::StrokeKind::Inside);
    if let Some(pos) = resp.hover_pos()
        && plot.contains(pos)
    {
        let i = (((pos.x - plot.left()) / bw) as usize).min(n - 1);
        chart::tooltip(
            &painter,
            p,
            rect,
            pos,
            &format!("{:.0}-{:.0} GeV", x0 + i as f64 * w, x0 + (i + 1) as f64 * w),
            &[(p.ink, format!("{:.0}", h[i].floor()), "events".into())],
        );
    }
}
