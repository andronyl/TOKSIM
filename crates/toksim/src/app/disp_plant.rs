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
mod systems;
#[allow(unused_imports)]
use crate::i18n::{t, tf};
#[allow(unused_imports)]
pub use systems::*;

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
