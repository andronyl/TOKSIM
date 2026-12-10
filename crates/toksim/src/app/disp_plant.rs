//! Plant system displays.
use eframe::egui::{self, RichText, Ui, Vec2};
use toksim_core::engine::commands::Hcd;
use toksim_core::engine::{Command, Engine};
use toksim_core::plant::confinement::ZoneId;
use toksim_core::plant::fire::FireState;

use super::chart::{
    self,
    PenKind::{Ref, Series},
    StripOpts, pen,
};
use super::mimic::{Canvas, Eq};
use super::style;
use super::widgets::{self, Lvl, fmt, grade, state_tag};
use super::{Faceplate, St};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

fn cols2(ui: &mut Ui, f: impl FnOnce(&mut Ui, &mut Ui)) {
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        f(&mut a[0], &mut b[0]);
    });
}

pub fn hcd(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    ui.columns(3, |c| {
        for (i, (h, name)) in [(Hcd::Nbi, "NEUTRAL BEAM INJECTION"), (Hcd::Ecrh, "ELECTRON CYCLOTRON"), (Hcd::Icrh, "ION CYCLOTRON")].into_iter().enumerate() {
            let ui = &mut c[i];
            let s = match h {
                Hcd::Nbi => &e.nbi.sys,
                Hcd::Ecrh => &e.ecrh.sys,
                Hcd::Icrh => &e.icrh.sys,
            };
            widgets::header(ui, &p, name);
            ui.horizontal(|ui| {
                let lvl = if s.state == toksim_core::plant::heating::HcdState::Tripped { Lvl::Med } else { Lvl::Normal };
                let txt =
                    if s.state == toksim_core::plant::heating::HcdState::Tripped { format!("TRIPPED: {}", s.trip_reason) } else { s.state.label().to_string() };
                state_tag(ui, &p, &txt, lvl, 230.0);
                if ui.small_button(t!("faceplate")).clicked() {
                    st.open(Faceplate::Hcd(h));
                }
            });
            let mut rows: Vec<(String, String, &str, Lvl)> = vec![
                ("Installed power".into(), format!("{:.1}", s.p_max), "MW", Lvl::Normal),
                ("Units in service".into(), format!("{}/{}", s.units_ok, s.units), "", if s.units_ok < s.units { Lvl::Low } else { Lvl::Normal }),
                ("Available".into(), format!("{:.1}", s.available()), "MW", Lvl::Normal),
                ("Requested".into(), format!("{:.1}", if s.manual { s.p_manual } else { s.p_request }), "MW", Lvl::Normal),
                ("Delivered".into(), format!("{:.2}", s.p), "MW", Lvl::Normal),
                ("Wall-plug".into(), format!("{:.1}", s.wallplug()), "MWe", Lvl::Normal),
                ("Energy this pulse".into(), format!("{:.0}", s.energy), "MJ", Lvl::Normal),
                ("Trips".into(), format!("{}", s.trip_count), "", Lvl::Normal),
                ("Supply".into(), if s.powered { "AVAILABLE".into() } else { "LOST".into() }, "", if s.powered { Lvl::Normal } else { Lvl::High }),
            ];
            match h {
                Hcd::Nbi => {
                    rows.push(("Beam energy".into(), format!("{:.0}", e.nbi.energy_kev), "keV", Lvl::Normal));
                    rows.push((
                        "Shine-through".into(),
                        format!("{:.2}", v.shine * 100.0),
                        "%",
                        grade(v.shine, 0.8 * e.nbi.shine_limit, e.nbi.shine_limit, false),
                    ));
                    rows.push(("Deposition rho".into(), format!("{:.2}", v.rho_nb), "-", Lvl::Normal));
                    rows.push(("NB driven current".into(), format!("{:.2}", v.i_nbcd), "MA", Lvl::Normal));
                }
                Hcd::Ecrh => {
                    rows.push(("Frequency".into(), format!("{:.0}", e.ecrh.freq), "GHz", Lvl::Normal));
                    rows.push(("Deposition rho".into(), format!("{:.3}", e.ecrh.rho), "-", Lvl::Normal));
                    rows.push(("Steering".into(), if e.ecrh.rho_auto.is_some() { "PCS (NTM/SAW)".into() } else { "programme".into() }, "", Lvl::Normal));
                    rows.push((
                        "Absorption".into(),
                        format!("{:.1}", v.ec_absorb * 100.0),
                        "%",
                        if v.plasma { grade(v.ec_absorb, 0.9, 0.85, true) } else { Lvl::Normal },
                    ));
                    rows.push(("EC driven current".into(), format!("{:.3}", v.i_eccd), "MA", Lvl::Normal));
                }
                Hcd::Icrh => {
                    rows.push(("Antenna coupling".into(), format!("{:.1}", v.ic_coupling * 100.0), "%", Lvl::Normal));
                    rows.push(("VSWR".into(), format!("{:.2}", e.icrh.vswr), "", grade(e.icrh.vswr, 1.5, 2.0, false)));
                }
            }
            widgets::kv_table(ui, &p, &format!("hcd{i}"), &rows);
        }
    });
    let w = st.window;
    cols2(ui, |a, b| {
        chart::strip(
            a,
            &p,
            e,
            &[pen("p_nbi", "NBI", Series(0)), pen("p_ec", "ECRH", Series(1)), pen("p_ic", "ICRH", Series(2))],
            w,
            &StripOpts { title: "Injected power", unit: "MW", ymin: Some(0.0), height: 160.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("rho_ec", "rho_EC", Series(0))],
            w,
            &StripOpts { title: "ECRH deposition", unit: "rho", ymin: Some(0.0), ymax: Some(1.0), height: 160.0, ..Default::default() },
        );
    });
}

pub fn fuel(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let f = &e.fuel;
    cols2(ui, |a, b| {
        widgets::header(a, &p, "FUELLING AND PUMPING");
        a.horizontal(|ui| {
            if ui.small_button(t!("GV-D2 faceplate")).clicked() {
                st.open(Faceplate::GasValve);
            }
            if ui.small_button(t!("pellet injector faceplate")).clicked() {
                st.open(Faceplate::Pellet);
            }
        });
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("GV-D2 flow".into(), format!("{:.2}", f.d2.q), "Pa m3/s", if f.d2.stuck_open { Lvl::High } else { Lvl::Normal }),
            ("GV-T2 flow".into(), format!("{:.2}", f.t2.q), "Pa m3/s", Lvl::Normal),
            (
                "Pellet injector".into(),
                if f.pellets.jammed {
                    "JAMMED".into()
                } else if f.pellets.freq > 0.0 {
                    "FIRING".into()
                } else {
                    "READY".into()
                },
                "",
                if f.pellets.jammed { Lvl::Med } else { Lvl::Normal },
            ),
            ("Pellet frequency".into(), format!("{:.1}", f.pellets.freq), "Hz", Lvl::Normal),
            ("Pellet size".into(), format!("{:.1}", f.pellets.size), "1e20", Lvl::Normal),
            ("Seed species / rate".into(), format!("{} / {:.3}", f.seed_species.name(), v.seed), "1e20/s", Lvl::Normal),
            ("Pumping (relative)".into(), format!("{:.2}", v.pump), "-", Lvl::Normal),
            ("Torus cryopumps".into(), format!("{:.0}", f.cryopumps * 100.0), "%", if f.cryopumps < 1.0 { Lvl::Low } else { Lvl::Normal }),
            ("Particle outflux".into(), format!("{:.1}", v.gamma_out), "1e20/s", Lvl::Normal),
            ("Tritium fraction".into(), format!("{:.3}", v.f_t), "-", Lvl::Normal),
            ("Greenwald fraction".into(), format!("{:.3}", v.fg), "-", if v.plasma { grade(v.fg, 0.95, 1.05, false) } else { Lvl::Normal }),
        ];
        widgets::kv_table(a, &p, "fuel", &rows);
        widgets::header(a, &p, "DIVERTOR");
        let lim = e.cfg.blanket.divertor_q_limit;
        let d = &e.div;
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("Power across separatrix".into(), format!("{:.1}", v.p_sep), "MW", Lvl::Normal),
            ("Heat flux width".into(), format!("{:.2}", v.lambda_q * 1000.0), "mm", Lvl::Normal),
            ("Wetted area".into(), format!("{:.2}", v.a_wet), "m2", Lvl::Normal),
            ("Radiated fraction".into(), format!("{:.3}", v.f_rad_div), "-", Lvl::Normal),
            ("Peak heat flux".into(), format!("{:.2}", v.q_div), "MW/m2", grade(v.q_div, 0.8 * lim, lim, false)),
            ("Target Te".into(), format!("{:.1}", v.te_target), "eV", Lvl::Normal),
            ("Detachment".into(), v.detach.into(), "", Lvl::Normal),
            ("Surface temperature".into(), format!("{:.0}", v.t_surf), "C", grade(v.t_surf, 1300.0, 3420.0, false)),
            ("Last ELM heat impact".into(), format!("{:.1}", v.elm_hif), "MJ/m2s^.5", grade(v.elm_hif, 30.0, 40.0, false)),
            ("Erosion".into(), format!("{:.2}", d.erosion), "um", Lvl::Normal),
            ("Thermal fatigue index".into(), format!("{:.0}", d.fatigue), "", grade(d.fatigue, 300.0, 1000.0, false)),
            ("Melt events".into(), format!("{}", d.melt_events), "", if d.melt_events > 0 { Lvl::Med } else { Lvl::Normal }),
        ];
        widgets::kv_table(a, &p, "div", &rows);
        let w = st.window;
        let dl = [(lim, "design limit")];
        chart::strip(
            b,
            &p,
            e,
            &[pen("gas", "D2+T2", Series(0))],
            w,
            &StripOpts { title: "Gas injection", unit: "Pa m3/s", ymin: Some(0.0), height: 120.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("pellet_hz", "pellets", Series(0))],
            w,
            &StripOpts { title: "Pellet frequency", unit: "Hz", ymin: Some(0.0), height: 120.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("seed", "seed", Series(0))],
            w,
            &StripOpts { title: "Impurity seeding", unit: "1e20/s", ymin: Some(0.0), height: 120.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("q_div", "qdiv", Series(0)), pen("q_div_ref", "ref", Ref)],
            w,
            &StripOpts { title: "Divertor peak heat flux", unit: "MW/m2", ymin: Some(0.0), limits: &dl, height: 130.0, ..Default::default() },
        );
        let tl = [(1300.0, "recrystallisation"), (3420.0, "W melting")];
        chart::strip(
            b,
            &p,
            e,
            &[pen("t_surf", "T_surf", Series(0))],
            w,
            &StripOpts { title: "Target surface temperature", unit: "C", ymin: Some(0.0), limits: &tl, height: 130.0, ..Default::default() },
        );
        let mut cw = pen("c_w", "c_W", Series(0));
        cw.scale = 1e5;
        let wl = [(3.0, "accumulation")];
        chart::strip(
            b,
            &p,
            e,
            &[cw],
            w,
            &StripOpts { title: "Tungsten concentration", unit: "1e-5", ymin: Some(0.0), limits: &wl, height: 120.0, ..Default::default() },
        );
    });
}

pub fn magnets(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let mg = &e.mag;
    let mc = mg.cfg();
    cols2(ui, |a, b| {
        a.horizontal(|ui| {
            let lvl = if v.tf_arc {
                Lvl::Emerg
            } else if v.tf_fast_discharge {
                Lvl::High
            } else {
                Lvl::Normal
            };
            state_tag(ui, &p, &format!("TF {}", v.tf_state), lvl, 230.0);
            if ui.small_button(t!("TF faceplate")).clicked() {
                st.open(Faceplate::Tf);
            }
        });
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("TOROIDAL FIELD".into(), String::new(), "", Lvl::Normal),
            ("Conductor".into(), mc.tf_type.clone(), "", Lvl::Normal),
            ("Field on axis".into(), format!("{:.3}", v.b0), "T", Lvl::Normal),
            ("Stored energy".into(), format!("{:.2}", v.tf_stored), "GJ", Lvl::Normal),
            ("Winding temperature".into(), format!("{:.2}", v.tf_temp), "K", Lvl::Normal),
            ("Current-sharing temperature".into(), format!("{:.2}", mc.tf_tcs), "K", Lvl::Normal),
            ("Temperature margin".into(), format!("{:.2}", v.tf_margin), "K", if v.tf_on { grade(v.tf_margin, 1.0, 0.3, true) } else { Lvl::Normal }),
            (
                "Quench detection".into(),
                if e.techspec.qds_known_bad { "INOPERABLE".into() } else { "OPERABLE".into() },
                "",
                if e.techspec.qds_known_bad { Lvl::High } else { Lvl::Normal },
            ),
            ("Coil condition".into(), if mg.coil_ok { "NORMAL".into() } else { "ARC DAMAGE".into() }, "", if mg.coil_ok { Lvl::Normal } else { Lvl::Emerg }),
            ("Quenches".into(), format!("{}", mg.quench_count), "", Lvl::Normal),
            ("CENTRAL SOLENOID".into(), String::new(), "", Lvl::Normal),
            ("Flux swing".into(), format!("{:.1}", mg.cs_flux_total), "Wb", Lvl::Normal),
            ("Flux remaining".into(), format!("{:.2}", v.cs_remaining), "Wb", Lvl::Normal),
            ("Loop voltage".into(), format!("{:.3}", v.v_cs), "V", Lvl::Normal),
            ("VS3 converter".into(), if v.vs_ok { "AVAILABLE".into() } else { "FAULT".into() }, "", if v.vs_ok { Lvl::Normal } else { Lvl::High }),
            ("CRYOPLANT & CRYOSTAT".into(), String::new(), "", Lvl::Normal),
            ("Heat load".into(), format!("{:.2}", v.cryo_load), "kW", grade(v.cryo_load / v.cryo_cap.max(1e-3), 0.9, 1.0, false)),
            ("Capacity available".into(), format!("{:.2}", v.cryo_cap), "kW", if v.cryo_avail < 1.0 { Lvl::Med } else { Lvl::Normal }),
            ("Cryostat pressure".into(), format!("{:.2e}", v.cryostat_pressure), "Pa", grade(v.cryostat_pressure, 1e-2, 1e3, false)),
            ("Quench line relief".into(), if e.cryostat.quench_line_ok { "NORMAL".into() } else { "FAILED".into() }, "", Lvl::Normal),
            ("Helium in quench tanks".into(), format!("{:.0}", e.cryostat.quench_tank), "kg", Lvl::Normal),
            (
                "Helium released to building".into(),
                format!("{:.0}", e.cryostat.he_released),
                "kg",
                if e.cryostat.he_released > 0.0 { Lvl::High } else { Lvl::Normal },
            ),
        ];
        widgets::kv_table(a, &p, "mag", &rows);
        widgets::analog(a, &p, "CS flux remaining", Some(v.cs_frac * 100.0), "%", (0.0, 100.0), (20.0, 100.0), (Some(10.0), Some(6.0)), true);
        widgets::analog(a, &p, "TF temperature margin", Some(v.tf_margin), "K", (0.0, 12.0), (1.5, 12.0), (Some(1.0), Some(0.3)), true);
        let w = st.window;
        chart::strip(
            b,
            &p,
            e,
            &[pen("b0", "B0", Series(0))],
            w,
            &StripOpts { title: "Toroidal field", unit: "T", ymin: Some(0.0), height: 120.0, ..Default::default() },
        );
        let mut cs = pen("cs_frac", "CS", Series(0));
        cs.scale = 100.0;
        chart::strip(
            b,
            &p,
            e,
            &[cs],
            w,
            &StripOpts { title: "CS flux remaining", unit: "%", ymin: Some(0.0), ymax: Some(100.0), height: 120.0, ..Default::default() },
        );
        chart::strip(b, &p, e, &[pen("v_cs", "Vcs", Series(0))], w, &StripOpts { title: "CS loop voltage", unit: "V", height: 120.0, ..Default::default() });
        let ml = [(1.0, "minimum")];
        chart::strip(
            b,
            &p,
            e,
            &[pen("tf_margin", "margin", Series(0))],
            w,
            &StripOpts { title: "TF temperature margin", unit: "K", ymin: Some(0.0), limits: &ml, height: 120.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("cryo_load", "load", Series(0))],
            w,
            &StripOpts { title: "Cryoplant load", unit: "kW", ymin: Some(0.0), height: 120.0, ..Default::default() },
        );
    });
}

pub fn vacuum(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let vv = &e.vessel;
    let mut c = Canvas::new(ui, &p, Vec2::new(ui.available_width(), 300.0));
    c.block(
        330.0,
        60.0,
        300.0,
        210.0,
        "VACUUM VESSEL",
        &[
            (format!("total     {:10.3e} Pa", vv.pressure()), grade(vv.pressure(), 1e-3, 1.0, false)),
            (format!("gas       {:10.3e} Pa", vv.p_gas), Lvl::Normal),
            (format!("steam     {:10.3e} Pa", vv.p_steam), if vv.p_steam > 100.0 { Lvl::High } else { Lvl::Normal }),
            (format!("hydrogen  {:10.3e} Pa", vv.p_h2), grade(vv.h2_fraction(), 0.02, 0.04, false)),
            (format!("H2 / O2   {:5.2} % / {:5.2} %", vv.h2_fraction() * 100.0, vv.o2_fraction() * 100.0), grade(vv.h2_fraction(), 0.02, 0.04, false)),
            (format!("water in vessel {:8.0} kg", vv.water_mass), Lvl::Normal),
            (format!("wall temp {:6.0} C", vv.wall_temp), Lvl::Normal),
            (format!("integrity {:6.0} %", vv.integrity * 100.0), grade(vv.integrity, 0.9, 0.6, true)),
            (format!("dust mobilised {:6.2} kg", vv.dust_mobilised), if vv.dust_mobilised > 0.0 { Lvl::Med } else { Lvl::Normal }),
            (format!("deflagrations {}", vv.deflagrations), if vv.deflagrations > 0 { Lvl::Emerg } else { Lvl::Normal }),
        ],
        None,
    );
    c.ui_clicks.push((egui::Rect::from_min_max(c.at(330.0, 60.0), c.at(630.0, 270.0)), Faceplate::Vessel));
    c.pipe(&[(630.0, 120.0), (720.0, 120.0)], vv.rupture_disk_open);
    c.valve(680.0, 120.0, vv.rupture_disk_open, "RUPTURE DISK", if vv.rupture_disk_open { Some(style::EMERG) } else { None });
    c.block(
        720.0,
        60.0,
        250.0,
        110.0,
        "VVPSS SUPPRESSION TANK",
        &[
            (format!("operable  {}", if vv.vvpss_operable { "YES" } else { "NO" }), if vv.vvpss_operable { Lvl::Normal } else { Lvl::High }),
            (format!("condensed {:8.0} kg", vv.tank_mass), Lvl::Normal),
            (format!("relief    {:8.1} kg/s", vv.relief_flow), Lvl::Normal),
        ],
        None,
    );
    c.pipe(&[(330.0, 160.0), (240.0, 160.0)], true);
    c.block(
        30.0,
        110.0,
        210.0,
        110.0,
        "TORUS CRYOPUMPS",
        &[
            (format!("available {:5.0} %", e.fuel.cryopumps * 100.0), if e.fuel.cryopumps < 1.0 { Lvl::Low } else { Lvl::Normal }),
            (format!("pump speed {:6.0} m3/s", vv.pump_speed * e.fuel.cryopumps), Lvl::Normal),
            (format!("vented    {}", if vv.vented { "YES" } else { "no" }), if vv.vented { Lvl::Low } else { Lvl::Normal }),
        ],
        None,
    );
    c.label(480.0, 280.0, "air ingress / coolant ingress / breach");
    c.text(
        480.0,
        30.0,
        &format!("air leak {:.2} Pa m3/s   water ingress {:.2} kg/s   breached {}", vv.air_leak, vv.water_leak, if vv.breached { "YES" } else { "no" }),
        11.0,
        if vv.breached { style::EMERG } else { p.ink2 },
        egui::Align2::CENTER_TOP,
    );
    c.finish(st);
    ui.horizontal(|ui| {
        if ui.button(t!("VENT VESSEL (maintenance)")).clicked() {
            st.cmd(Command::VentVessel);
        }
        if ui.button(t!("START PUMP-DOWN")).clicked() {
            st.cmd(Command::PumpDownVessel);
        }
        let _ = v;
    });
    let w = st.window;
    cols2(ui, |a, b| {
        chart::strip(
            a,
            &p,
            e,
            &[pen("vv_pressure", "p", Series(0))],
            w,
            &StripOpts { title: "Vacuum vessel pressure", unit: "Pa", ymin: Some(0.0), height: 160.0, ..Default::default() },
        );
        let mut h2 = pen("vv_h2_frac", "H2", Series(0));
        h2.scale = 100.0;
        let hl = [(4.0, "flammability")];
        chart::strip(
            b,
            &p,
            e,
            &[h2],
            w,
            &StripOpts { title: "Hydrogen fraction", unit: "%", ymin: Some(0.0), limits: &hl, height: 160.0, ..Default::default() },
        );
    });
}

pub fn cooling(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let mut c = Canvas::with_height(ui, &p, Vec2::new(ui.available_width(), (ui.available_height() - 300.0).max(300.0)), 400.0);
    for (k, (lp, y)) in [(&e.fw, 15.0f32), (&e.divc, 225.0f32)].into_iter().enumerate() {
        let flow_on = lp.flow > 0.05;
        // vessel component
        c.block(
            20.0,
            y,
            170.0,
            160.0,
            if k == 0 { "FIRST WALL / BLANKET" } else { "DIVERTOR CASSETTES" },
            &[
                (format!("component {:5.0} C", lp.component_temp), grade(lp.component_temp, 450.0, 600.0, false)),
                (format!("heat load {:6.1} MW", lp.p_load), Lvl::Normal),
                (format!("in-vsl leak {:5.1} kg/s", lp.leak_in), if lp.leak_in > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
            ],
            None,
        );
        c.pipe(&[(190.0, y + 40.0), (300.0, y + 40.0)], flow_on);
        c.valve(250.0, y + 40.0, !lp.isolated, &format!("{}-IV-1", if k == 0 { "FW" } else { "DIV" }), if lp.isolated { Some(style::HIGH) } else { None });
        c.pipe(&[(300.0, y + 40.0), (300.0, y + 20.0), (420.0, y + 20.0)], flow_on);
        c.pipe(&[(300.0, y + 40.0), (300.0, y + 80.0), (420.0, y + 80.0)], flow_on);
        let pa = Eq::from_pump(lp.pumps[0].state);
        let pb = Eq::from_pump(lp.pumps[1].state);
        c.pump(440.0, y + 20.0, &lp.pumps[0].tag, pa, Some(Faceplate::Pump(k, 0)));
        c.pump(440.0, y + 80.0, &lp.pumps[1].tag, pb, Some(Faceplate::Pump(k, 1)));
        c.pipe(&[(460.0, y + 20.0), (540.0, y + 20.0), (540.0, y + 50.0), (600.0, y + 50.0)], flow_on);
        c.pipe(&[(460.0, y + 80.0), (540.0, y + 80.0), (540.0, y + 50.0)], flow_on);
        c.block(
            600.0,
            y,
            190.0,
            160.0,
            if k == 0 { "FW LOOP / PRIMARY HX" } else { "DIVERTOR LOOP HX" },
            &[
                (format!("flow     {:5.0} %", lp.flow * 100.0), grade(lp.flow, 0.9, 0.6, true)),
                (format!("pressure {:5.2} MPa", lp.pressure), grade(lp.pressure / lp.p_design, 0.92, 0.85, true)),
                (format!("T in/out {:4.0}/{:4.0} C", lp.t_in, lp.t_out), Lvl::Normal),
                (format!("inventory {:5.0} %", lp.inventory / lp.inventory_design * 100.0), grade(lp.inventory / lp.inventory_design, 0.95, 0.92, true)),
                (format!("coolant  {}", lp.coolant), Lvl::Normal),
                (format!("ex-vsl leak {:5.1} kg/s", lp.leak_ex), if lp.leak_ex > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
                (format!("pressuriser {}", if lp.pressuriser_ok { "NORMAL" } else { "FAILED" }), if lp.pressuriser_ok { Lvl::Normal } else { Lvl::Med }),
            ],
            None,
        );
        c.pipe(&[(790.0, y + 50.0), (870.0, y + 50.0)], flow_on);
        c.ui_clicks.push((egui::Rect::from_min_max(c.at(600.0, y), c.at(790.0, y + 160.0)), Faceplate::CoolingLoop(k)));
    }
    c.block(
        870.0,
        15.0,
        120.0,
        160.0,
        "TURBINE",
        &[
            (v.turbine.to_string(), if v.turbine == "TRIPPED" { Lvl::Med } else { Lvl::Normal }),
            (format!("{:5.0} MWe", v.p_gross), Lvl::Normal),
            (format!("sink {:3.0} %", e.pht.heat_sink * 100.0), if e.pht.heat_sink < 1.0 { Lvl::High } else { Lvl::Normal }),
        ],
        Some(super::Disp::Power),
    );
    c.text(500.0, 195.0, &format!("decay heat {:.2} MW", v.decay_heat), 11.0, p.ink2, egui::Align2::CENTER_TOP);
    c.finish(st);
    let w = st.window;
    cols2(ui, |a, b| {
        let mut f = pen("fw_flow", "FW", Series(0));
        f.scale = 100.0;
        let mut d = pen("div_flow", "DIV", Series(1));
        d.scale = 100.0;
        let fl = [(60.0, "PPS-01 trip")];
        chart::strip(a, &p, e, &[f, d], w, &StripOpts { title: "Coolant flow", unit: "%", ymin: Some(0.0), ymax: Some(110.0), limits: &fl, height: 140.0 });
        let tl = [(600.0, "damage threshold")];
        chart::strip(
            b,
            &p,
            e,
            &[pen("fw_temp", "FW", Series(0)), pen("div_temp", "DIV", Series(1))],
            w,
            &StripOpts { title: "Component temperature", unit: "C", ymin: Some(0.0), limits: &tl, height: 140.0, ..Default::default() },
        );
        chart::strip(
            a,
            &p,
            e,
            &[pen("fw_pressure", "FW", Series(0))],
            w,
            &StripOpts { title: "First wall loop pressure", unit: "MPa", ymin: Some(0.0), height: 130.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("decay_heat", "decay", Series(0))],
            w,
            &StripOpts { title: "Decay heat", unit: "MW", ymin: Some(0.0), height: 130.0, ..Default::default() },
        );
    });
}

pub fn electrical(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let el = &e.elec;
    let mut c = Canvas::new(ui, &p, Vec2::new(ui.available_width(), (ui.available_height() - 166.0).max(320.0)));
    // single-line diagram
    c.text(
        120.0,
        20.0,
        &format!("154 kV GRID  {}", if el.grid { "CONNECTED" } else { "LOST" }),
        12.0,
        if el.grid { p.ink } else { style::EMERG },
        egui::Align2::CENTER_TOP,
    );
    c.pipe(&[(120.0, 40.0), (120.0, 70.0)], el.grid);
    for (i, x) in [60.0f32, 180.0].into_iter().enumerate() {
        c.pipe(&[(120.0, 70.0), (x, 70.0), (x, 90.0)], el.grid);
        c.breaker(x, 100.0, el.main_tx[i] && el.grid, &format!("MT-{}", i + 1));
        c.pipe(&[(x, 110.0), (x, 140.0)], el.main_tx[i] && el.grid);
        if !el.main_tx[i] {
            c.text(x, 115.0, "OUT", 10.0, style::HIGH, egui::Align2::CENTER_TOP);
        }
    }
    let c4col = v.class4;
    c.pipe(&[(40.0, 140.0), (900.0, 140.0)], c4col);
    c.text(
        910.0,
        132.0,
        &format!("CLASS IV {}", if c4col { "ENERGISED" } else { "DEAD" }),
        11.0,
        if c4col { p.ink } else { style::HIGH },
        egui::Align2::LEFT_TOP,
    );
    for (x, lab, val) in [
        (300.0, "H&CD", format!("{:.0} MWe", v.recirc.hcd)),
        (420.0, "CRYO", format!("{:.0} MWe", v.recirc.cryo)),
        (540.0, "MAGNET PS", format!("{:.0} MWe", v.recirc.magnets)),
        (660.0, "PUMPS", format!("{:.0} MWe", v.recirc.pumps)),
        (780.0, "SITE", format!("{:.0} MWe", v.recirc.base + v.recirc.tritium)),
    ] {
        c.pipe(&[(x, 140.0), (x, 180.0)], c4col);
        c.breaker(x, 190.0, c4col, "");
        c.text(x, 205.0, lab, 10.5, p.ink, egui::Align2::CENTER_TOP);
        c.text(x, 220.0, &val, 10.5, p.ink2, egui::Align2::CENTER_TOP);
    }
    for (i, x) in [120.0f32, 600.0].into_iter().enumerate() {
        let train = if i == 0 { "A" } else { "B" };
        let on = el.class3[i];
        c.pipe(&[(x, 140.0), (x, 270.0)], c4col);
        c.breaker(x, 280.0, c4col && !el.class3_lost[i], "");
        c.pipe(&[(x - 60.0, 300.0), (x + 260.0, 300.0)], on);
        c.text(
            x + 270.0,
            293.0,
            &format!("CLASS III {train} {}", if on { "" } else { "DEAD" }),
            11.0,
            if on { p.ink } else { style::HIGH },
            egui::Align2::LEFT_TOP,
        );
        let d = &el.diesels[i];
        c.pump(x + 60.0, 360.0, &d.tag, Eq::from_diesel(d.state), Some(Faceplate::Diesel(i)));
        c.text(x + 60.0, 412.0, d.state.label(), 10.0, p.ink2, egui::Align2::CENTER_TOP);
        c.pipe(&[(x + 60.0, 345.0), (x + 60.0, 300.0)], d.state == toksim_core::plant::electrical::DieselState::Running);
        c.text(x + 160.0, 320.0, &format!("{}-P-A  DS-{}  VAC  I&C", if i == 0 { "FW" } else { "DIV" }, train), 10.0, p.ink2, egui::Align2::CENTER_TOP);
        if el.class3_lost[i] {
            c.text(x, 250.0, "TRAIN LOST", 10.5, style::EMERG, egui::Align2::CENTER_TOP);
        }
    }
    c.block(
        40.0,
        430.0,
        260.0,
        110.0,
        "CLASS II / UPS",
        &[
            (format!("battery {:5.0} %", el.battery * 100.0), grade(el.battery, 0.8, 0.25, true)),
            (format!("class II {}", if el.class2 { "AVAILABLE" } else { "LOST" }), if el.class2 { Lvl::Normal } else { Lvl::Emerg }),
            (format!("SBO time {:6.0} s", el.sbo_time), if el.sbo { Lvl::Emerg } else { Lvl::Normal }),
        ],
        None,
    );
    c.finish(st);
    let w = st.window;
    cols2(ui, |a, b| {
        chart::strip(
            a,
            &p,
            e,
            &[pen("p_gross", "gross", Series(0)), pen("p_recirc", "recirc", Series(1)), pen("p_net", "net", Series(2))],
            w,
            &StripOpts { title: "Electrical power", unit: "MWe", height: 150.0, ..Default::default() },
        );
        let mut bt = pen("battery", "battery", Series(0));
        bt.scale = 100.0;
        chart::strip(
            b,
            &p,
            e,
            &[bt],
            w,
            &StripOpts { title: "Station battery", unit: "%", ymin: Some(0.0), ymax: Some(100.0), height: 150.0, ..Default::default() },
        );
    });
}

pub fn safety(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let conf = &e.conf;
    cols2(ui, |a, b| {
        widgets::header(a, &p, "BUILDING ZONES");
        egui::Grid::new("zones").num_columns(6).striped(true).spacing([10.0, 3.0]).show(a, |ui| {
            for h in ["Zone", "Tritium DAC", "dP Pa", "O2 %", "Dose uSv/h", ""] {
                ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(11.0)));
            }
            ui.end_row();
            for z in &conf.zones {
                ui.label(t!(z.id.label()));
                ui.label(RichText::new(tf!("{:.2}", z.dac())).font(style::mono(11.5)));
                ui.label(RichText::new(tf!("{:.0}", z.dp)).font(style::mono(11.5)));
                ui.label(RichText::new(tf!("{:.1}", z.oxygen)).font(style::mono(11.5)));
                ui.label(RichText::new(fmt(z.dose_rate)).font(style::mono(11.5)));
                let lvl = if z.dac() > 10.0 || z.oxygen < 19.5 {
                    Lvl::Emerg
                } else if z.dac() > 1.0 {
                    Lvl::Med
                } else {
                    Lvl::Normal
                };
                state_tag(
                    ui,
                    &p,
                    if lvl == Lvl::Emerg {
                        "EVACUATE"
                    } else if lvl == Lvl::Med {
                        "RESTRICT"
                    } else {
                        "NORMAL"
                    },
                    lvl,
                    80.0,
                );
                ui.end_row();
            }
        });
        widgets::header(a, &p, "DETRITIATION AND VENTILATION");
        a.horizontal(|ui| {
            for i in 0..2 {
                let lvl = match conf.ds_trains[i] {
                    toksim_core::plant::confinement::TrainState::Failed => Lvl::High,
                    toksim_core::plant::confinement::TrainState::TaggedOut => Lvl::Low,
                    _ => Lvl::Normal,
                };
                if state_tag(ui, &p, &format!("DS-{} {}", if i == 0 { "A" } else { "B" }, conf.ds_trains[i].label()), lvl, 150.0).clicked() {
                    st.open(Faceplate::DsTrain(i));
                }
            }
        });
        a.horizontal(|ui| {
            state_tag(
                ui,
                &p,
                if conf.normal_vent { "NORMAL VENTILATION RUNNING" } else { "NORMAL VENTILATION ISOLATED" },
                if conf.normal_vent { Lvl::Normal } else { Lvl::Low },
                230.0,
            );
            if ui.button(t!("RESTORE NORMAL VENTILATION")).clicked() {
                st.cmd(Command::ResetVentilation);
            }
        });
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("Stack release rate".into(), format!("{:.2e}", conf.stack_rate), "g/s", Lvl::Normal),
            ("Cumulative stack release".into(), format!("{:.4}", conf.stack_release), "g", grade(conf.stack_release, 0.01, 0.1, false)),
            ("Off-site dose estimate".into(), format!("{:.4}", conf.offsite_dose), "mSv", grade(conf.offsite_dose, 0.01, 0.1, false)),
            ("Helium released".into(), format!("{:.0}", conf.he_released), "kg", Lvl::Normal),
            ("Decay heat".into(), format!("{:.2}", conf.decay_heat), "MW", Lvl::Normal),
            ("TRITIUM INVENTORY".into(), String::new(), "", Lvl::Normal),
            ("Storage".into(), format!("{:.1}", e.trit.storage), "g", grade(e.trit.storage, 100.0, 20.0, true)),
            (
                "In-vessel".into(),
                format!("{:.3}", e.trit.in_vessel),
                "g",
                grade(e.trit.in_vessel, 0.8 * e.cfg.site.t_invessel_limit, e.cfg.site.t_invessel_limit, false),
            ),
            ("Vessel atmosphere".into(), format!("{:.4}", e.x.t_vessel_atm), "g", Lvl::Normal),
            ("Coolant (HTO)".into(), format!("{:.4}", e.trit.coolant), "g", Lvl::Normal),
            ("Processing".into(), format!("{:.3}", e.trit.processing), "g", if e.trit.processing_ok { Lvl::Normal } else { Lvl::Med }),
            ("Blanket".into(), format!("{:.4}", e.trit.blanket), "g", Lvl::Normal),
            (
                "Burn / feed / breed".into(),
                format!("{:.2} / {:.2} / {:.2}", e.trit.burn_rate * 1e3, e.trit.feed_rate * 1e3, e.trit.breed_rate * 1e3),
                "mg/s",
                Lvl::Normal,
            ),
        ];
        widgets::kv_table(a, &p, "trit", &rows);
        widgets::header(b, &p, "FIRE PROTECTION");
        egui::Grid::new("fire").num_columns(3).striped(true).show(b, |ui| {
            for f in &e.fire.zones {
                ui.label(t!(f.zone.label()));
                let lvl = match f.state {
                    FireState::None => Lvl::Normal,
                    FireState::Suppressed | FireState::BurnedOut => Lvl::Low,
                    _ => Lvl::Emerg,
                };
                state_tag(ui, &p, f.state.label(), lvl, 100.0);
                ui.label(if f.suppression_ok { "suppression ready" } else { "suppression IMPAIRED" });
                ui.end_row();
            }
        });
        let w = st.window;
        chart::strip(
            b,
            &p,
            e,
            &[pen("vault_dac", "vault", Series(0))],
            w,
            &StripOpts { title: "Vault airborne tritium", unit: "DAC", ymin: Some(0.0), limits: &[(10.0, "evacuation")], height: 130.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("hall_o2", "O2", Series(0))],
            w,
            &StripOpts { title: "Tokamak building oxygen", unit: "%", limits: &[(19.5, "ODH")], height: 130.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("stack_release", "stack", Series(0))],
            w,
            &StripOpts { title: "Cumulative stack release", unit: "g", ymin: Some(0.0), height: 130.0, ..Default::default() },
        );
        let _ = (v, ZoneId::Vault);
    });
}

pub fn power(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let b = &e.cfg.blanket;
    let h = &e.health;
    let r = &v.recirc;
    cols2(ui, |a, c| {
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("PLASMA".into(), String::new(), "", Lvl::Normal),
            ("Fusion power".into(), format!("{:.1}", v.p_fus), "MW", Lvl::Normal),
            ("  neutrons / alphas".into(), format!("{:.1} / {:.1}", v.p_neut, v.p_alpha), "MW", Lvl::Normal),
            ("Physics gain Q".into(), format!("{:.2}", v.q_plasma), "-", Lvl::Normal),
            ("Neutron wall load".into(), format!("{:.3}", v.nwl), "MW/m2", Lvl::Normal),
            ("THERMAL".into(), String::new(), "", Lvl::Normal),
            ("Blanket multiplication".into(), format!("{:.2}", b.multiplication), "-", Lvl::Normal),
            ("Thermal power".into(), format!("{:.1}", v.p_th), "MWth", Lvl::Normal),
            ("Coolant".into(), b.coolant.clone(), "", Lvl::Normal),
            ("Inlet / outlet".into(), format!("{:.0} / {:.0}", v.t_in, v.t_out), "C", if v.t_out_hi { Lvl::High } else { Lvl::Normal }),
            ("ELECTRICAL".into(), String::new(), "", Lvl::Normal),
            ("Turbine-generator".into(), v.turbine.into(), "", Lvl::Normal),
            ("Gross electric".into(), format!("{:.1}", v.p_gross), "MWe", Lvl::Normal),
            ("  H&CD".into(), format!("{:.1}", r.hcd), "MWe", Lvl::Normal),
            ("  cryoplant".into(), format!("{:.1}", r.cryo), "MWe", Lvl::Normal),
            ("  magnet supplies".into(), format!("{:.1}", r.magnets), "MWe", Lvl::Normal),
            ("  coolant pumps".into(), format!("{:.1}", r.pumps), "MWe", Lvl::Normal),
            ("  tritium plant".into(), format!("{:.1}", r.tritium), "MWe", Lvl::Normal),
            ("  safety systems".into(), format!("{:.1}", r.safety), "MWe", Lvl::Normal),
            ("  site base load".into(), format!("{:.1}", r.base), "MWe", Lvl::Normal),
            ("Recirculating".into(), format!("{:.1}", v.p_recirc), "MWe", Lvl::Normal),
            ("Net electric".into(), format!("{:.1}", v.p_net), "MWe", Lvl::Normal),
            ("Engineering gain".into(), format!("{:.3}", v.q_eng), "-", Lvl::Normal),
            ("Gross energy (session)".into(), format!("{:.2}", e.pht.e_gross), "MWh", Lvl::Normal),
        ];
        widgets::kv_table(a, &p, "power", &rows);
        widgets::header(a, &p, "COMPONENT CONDITION");
        for (n, x) in [("First wall", h.first_wall), ("Divertor", h.divertor), ("Vacuum vessel", h.vessel), ("TF coils", h.tf_coils)] {
            widgets::analog(a, &p, n, Some(x), "%", (0.0, 100.0), (60.0, 100.0), (Some(50.0), Some(20.0)), true);
        }
        a.label(
            RichText::new(tf!(
                "disruptions {}  unmitigated {}  runaway beams {}  VDEs {}   FW fluence {:.0} MW s/m2 ({:.1e} dpa)",
                h.disruptions,
                h.unmitigated,
                h.runaways,
                h.vdes,
                h.fluence,
                h.dpa()
            ))
            .font(style::mono(11.0)),
        );
        let w = st.window;
        chart::strip(
            c,
            &p,
            e,
            &[pen("p_gross", "gross", Series(0)), pen("p_recirc", "recirc", Series(1)), pen("p_net", "net", Series(2))],
            w,
            &StripOpts { title: "Electrical power", unit: "MWe", height: 150.0, ..Default::default() },
        );
        chart::strip(
            c,
            &p,
            e,
            &[pen("p_th", "P_th", Series(0))],
            w,
            &StripOpts { title: "Thermal power", unit: "MWth", ymin: Some(0.0), height: 140.0, ..Default::default() },
        );
        chart::strip(
            c,
            &p,
            e,
            &[pen("t_out", "T_out", Series(0))],
            w,
            &StripOpts { title: "Primary outlet temperature", unit: "C", height: 140.0, ..Default::default() },
        );
        chart::strip(
            c,
            &p,
            e,
            &[pen("t_storage", "storage", Series(0))],
            w,
            &StripOpts { title: "Tritium storage", unit: "g", height: 140.0, ..Default::default() },
        );
    });
}
