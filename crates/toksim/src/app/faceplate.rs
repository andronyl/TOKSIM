//! Device faceplates: state, mode, setpoints, interlocks and maintenance status.
use eframe::egui::{self, RichText, Ui};
use toksim_core::control::pid::LoopMode;
use toksim_core::engine::commands::Hcd;
use toksim_core::engine::safety::SurvTest;
use toksim_core::engine::{Command, Engine};
use toksim_core::plant::cooling::PumpState;
use toksim_core::plant::electrical::DieselState;
use toksim_core::plant::maintenance::WorkTarget;
use toksim_core::plant::reliability::Comp;

use super::style;
use super::widgets::{self, Lvl, fmt, state_tag};
use super::{Faceplate, St};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

pub fn title(f: Faceplate, e: &Engine) -> String {
    match f {
        Faceplate::Pump(l, i) => {
            let lp = if l == 0 { &e.fw } else { &e.divc };
            format!("{}  coolant pump", lp.pumps[i].tag)
        }
        Faceplate::Diesel(i) => format!("{}  emergency diesel generator", e.elec.diesels[i].tag),
        Faceplate::DsTrain(i) => format!("DS-{}  detritiation train", if i == 0 { "A" } else { "B" }),
        Faceplate::Hcd(h) => format!("{h:?}  heating system").to_uppercase(),
        Faceplate::Loop(t) => format!("{}  control loop", e.pcs.get(t).tag),
        Faceplate::CoolingLoop(i) => {
            if i == 0 {
                "FW/BLANKET COOLING LOOP".into()
            } else {
                "DIVERTOR COOLING LOOP".into()
            }
        }
        Faceplate::Tf => "TF COIL SYSTEM".into(),
        Faceplate::GasValve => "GV-D2  gas injection valve".into(),
        Faceplate::Pellet => "PI-1  pellet injector".into(),
        Faceplate::Vessel => "VACUUM VESSEL".into(),
    }
}

fn wo_line(ui: &mut Ui, e: &Engine, target: WorkTarget) {
    if let Some(o) = e.work.open().find(|o| o.target == target) {
        ui.label(RichText::new(tf!("{} {}  ({})", o.tag(), t!(o.state.label()), t!(o.title))).font(style::mono(10.5)).color(style::LOW));
    }
}

pub fn show(ui: &mut Ui, e: &Engine, st: &mut St, f: Faceplate) {
    let p = st.pal;
    match f {
        Faceplate::Pump(l, i) => {
            let lp = if l == 0 { &e.fw } else { &e.divc };
            let pm = &lp.pumps[i];
            let lvl = match pm.state {
                PumpState::Running | PumpState::Stopped => Lvl::Normal,
                PumpState::Tripped => Lvl::High,
                PumpState::Failed => Lvl::Emerg,
                PumpState::TaggedOut => Lvl::Low,
            };
            state_tag(ui, &p, pm.state.label(), lvl, 160.0);
            let supply = if pm.essential { "class III (diesel-backed) or class IV" } else { "class IV" };
            widgets::kv_table(
                ui,
                &p,
                "fp",
                &[
                    ("Speed".into(), format!("{:.0}", pm.speed * 100.0), "%", Lvl::Normal),
                    ("Run hours".into(), format!("{:.1}", pm.hours), "h", Lvl::Normal),
                    ("Supply".into(), supply.into(), "", Lvl::Normal),
                    ("Loop flow".into(), format!("{:.0}", lp.flow * 100.0), "%", Lvl::Normal),
                ],
            );
            ui.label(RichText::new(t!("Interlocks: stop blocked while plasma present")).color(p.ink2).font(style::prop(11.0)));
            ui.horizontal(|ui| {
                if ui.button(t!("START")).clicked() {
                    st.cmd(Command::PumpStart(l, i));
                }
                if ui.button(t!("STOP")).clicked() {
                    st.cmd(Command::PumpStop(l, i));
                }
            });
            let comp = match (l, i) {
                (0, 0) => Comp::FwPumpA,
                (0, _) => Comp::FwPumpB,
                (_, 0) => Comp::DivPumpA,
                _ => Comp::DivPumpB,
            };
            wo_line(ui, e, WorkTarget::Component(comp));
        }
        Faceplate::Diesel(i) => {
            let d = &e.elec.diesels[i];
            let lvl = match d.state {
                DieselState::Failed => Lvl::Emerg,
                DieselState::TaggedOut => Lvl::Low,
                _ => Lvl::Normal,
            };
            state_tag(ui, &p, d.state.label(), lvl, 160.0);
            widgets::kv_table(
                ui,
                &p,
                "fpd",
                &[
                    ("Fuel remaining".into(), format!("{:.1}", d.fuel_h), "h", widgets::grade(d.fuel_h, 24.0, 4.0, true)),
                    ("Run hours".into(), format!("{:.1}", d.run_hours), "h", Lvl::Normal),
                    (
                        "Bus".into(),
                        if e.elec.class3[i] { "ENERGISED".into() } else { "DEAD".into() },
                        "",
                        if e.elec.class3[i] { Lvl::Normal } else { Lvl::High },
                    ),
                ],
            );
            ui.horizontal(|ui| {
                if ui.button(t!("START")).clicked() {
                    st.cmd(Command::DieselStart(i));
                }
                if ui.button(t!("STOP (return to standby)")).clicked() {
                    st.cmd(Command::DieselStop(i));
                }
                if ui.button(t!("SURVEILLANCE TEST")).clicked() {
                    st.cmd(Command::Surveillance(if i == 0 { SurvTest::EdgA } else { SurvTest::EdgB }));
                }
            });
            wo_line(ui, e, WorkTarget::Component(if i == 0 { Comp::DieselA } else { Comp::DieselB }));
        }
        Faceplate::DsTrain(i) => {
            let s = e.conf.ds_trains[i];
            state_tag(ui, &p, s.label(), if s == toksim_core::plant::confinement::TrainState::Failed { Lvl::Emerg } else { Lvl::Normal }, 160.0);
            ui.label(tf!("supply: essential train {}  {}", if i == 0 { "A" } else { "B" }, if e.elec.class3[i] { "energised" } else { "DEAD" }));
            ui.horizontal(|ui| {
                if ui.button(t!("START")).clicked() {
                    st.cmd(Command::DsTrainStart(i));
                }
                if ui.button(t!("STOP")).clicked() {
                    st.cmd(Command::DsTrainStop(i));
                }
                if ui.button(t!("SURVEILLANCE TEST")).clicked() {
                    st.cmd(Command::Surveillance(if i == 0 { SurvTest::DsA } else { SurvTest::DsB }));
                }
            });
            wo_line(ui, e, WorkTarget::Component(if i == 0 { Comp::DetritiationA } else { Comp::DetritiationB }));
        }
        Faceplate::Hcd(h) => {
            let s = match h {
                Hcd::Nbi => &e.nbi.sys,
                Hcd::Ecrh => &e.ecrh.sys,
                Hcd::Icrh => &e.icrh.sys,
            };
            state_tag(ui, &p, s.state.label(), if s.state == toksim_core::plant::heating::HcdState::Tripped { Lvl::High } else { Lvl::Normal }, 160.0);
            if !s.trip_reason.is_empty() {
                ui.label(RichText::new(tf!("last trip: {}", s.trip_reason)).font(style::mono(10.5)));
            }
            widgets::kv_table(
                ui,
                &p,
                "fph",
                &[
                    ("Available".into(), format!("{:.1}", s.available()), "MW", Lvl::Normal),
                    ("Programme request".into(), format!("{:.1}", s.p_request), "MW", Lvl::Normal),
                    ("Delivered".into(), format!("{:.2}", s.p), "MW", Lvl::Normal),
                    ("Mode".into(), if s.manual { "MANUAL".into() } else { "PROGRAMME".into() }, "", if s.manual { Lvl::Low } else { Lvl::Normal }),
                ],
            );
            let mut en = s.enabled;
            if ui.checkbox(&mut en, t!("enabled")).changed() {
                st.cmd(Command::HcdEnable(h, en));
            }
            let mut man = s.manual;
            if ui.checkbox(&mut man, t!("manual power")).changed() {
                st.cmd(Command::HcdManual(h, man));
            }
            let mut pw = s.p_manual;
            let r = ui.add(egui::Slider::new(&mut pw, 0.0..=s.p_max.max(0.1)).text("MW manual"));
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                st.cmd(Command::HcdManualPower(h, pw));
            }
            if h == Hcd::Ecrh {
                let mut rho = e.ecrh.rho_target;
                let r = ui.add(egui::Slider::new(&mut rho, 0.0..=0.9).text("mirror target rho"));
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    st.cmd(Command::EcrhRho(rho));
                }
            }
            if ui.button(t!("RESET TRIP")).clicked() {
                st.cmd(Command::HcdResetTrip(h));
            }
        }
        Faceplate::Loop(t) => {
            let l = e.pcs.get(t);
            ui.label(t!(l.description));
            widgets::kv_table(
                ui,
                &p,
                "fpl",
                &[
                    ("Mode".into(), l.mode.label().into(), "", if l.mode == LoopMode::Man { Lvl::Low } else { Lvl::Normal }),
                    ("Active".into(), if l.active { "YES".into() } else { "no".into() }, "", Lvl::Normal),
                    ("Setpoint".into(), fmt(l.sp), &l.pv_unit, Lvl::Normal),
                    ("Process value".into(), fmt(l.pv), &l.pv_unit, Lvl::Normal),
                    ("Output".into(), fmt(l.out), &l.out_unit, Lvl::Normal),
                    ("Integral".into(), fmt(l.integ), "", Lvl::Normal),
                ],
            );
            ui.horizontal(|ui| {
                if ui.selectable_label(l.mode == LoopMode::Auto, t!("AUTO")).clicked() {
                    st.cmd(Command::LoopMode(t, LoopMode::Auto));
                }
                if ui.selectable_label(l.mode == LoopMode::Man, t!("MAN")).clicked() {
                    st.cmd(Command::LoopMode(t, LoopMode::Man));
                }
            });
            let mut mo = l.man_out;
            let r = ui.add(egui::Slider::new(&mut mo, l.out_min..=l.out_max).text("manual output"));
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                st.cmd(Command::LoopManOut(t, mo));
            }
            ui.label(RichText::new(t!("Tuning (engineer)")).color(p.ink2));
            let (mut kp, mut ki) = (l.kp, l.ki);
            ui.horizontal(|ui| {
                ui.label("Kp");
                let sp = kp.abs() * 0.01 + 1e-4;
                let a = ui.add(egui::DragValue::new(&mut kp).speed(sp).update_while_editing(false));
                ui.label("Ki");
                let sp = ki.abs() * 0.01 + 1e-4;
                let b = ui.add(egui::DragValue::new(&mut ki).speed(sp).update_while_editing(false));
                if (a.changed() && !a.dragged()) || a.drag_stopped() || (b.changed() && !b.dragged()) || b.drag_stopped() {
                    st.cmd(Command::LoopGains(t, kp, ki));
                }
            });
        }
        Faceplate::CoolingLoop(i) => {
            let lp = if i == 0 { &e.fw } else { &e.divc };
            widgets::kv_table(
                ui,
                &p,
                "fpc",
                &[
                    ("Coolant".into(), lp.coolant.clone(), "", Lvl::Normal),
                    ("Flow".into(), format!("{:.0}", lp.flow * 100.0), "%", widgets::grade(lp.flow, 0.9, 0.6, true)),
                    ("Pressure".into(), format!("{:.2} / {:.2}", lp.pressure, lp.p_design), "MPa", Lvl::Normal),
                    ("Inventory".into(), format!("{:.1} / {:.1}", lp.inventory, lp.inventory_design), "t", Lvl::Normal),
                    ("Component temperature".into(), format!("{:.0}", lp.component_temp), "C", widgets::grade(lp.component_temp, 450.0, 600.0, false)),
                    ("Isolation".into(), if lp.isolated { "ISOLATED".into() } else { "open".into() }, "", if lp.isolated { Lvl::Med } else { Lvl::Normal }),
                ],
            );
            ui.horizontal(|ui| {
                if ui.button(t!("ISOLATE LOOP")).clicked() {
                    st.cmd(Command::LoopIsolate(i, true));
                }
                if ui.button(t!("OPEN ISOLATION")).clicked() {
                    st.cmd(Command::LoopIsolate(i, false));
                }
            });
            for k in 0..2 {
                if ui.small_button(tf!("{} faceplate", lp.pumps[k].tag)).clicked() {
                    st.open(Faceplate::Pump(i, k));
                }
            }
        }
        Faceplate::Tf => {
            let m = &e.mag;
            state_tag(
                ui,
                &p,
                m.tf_state.label(),
                if m.tf_state == toksim_core::plant::magnets::TfState::FastDischarge { Lvl::High } else { Lvl::Normal },
                180.0,
            );
            widgets::kv_table(
                ui,
                &p,
                "fpt",
                &[
                    ("Field".into(), format!("{:.3}", m.b0()), "T", Lvl::Normal),
                    ("Margin".into(), format!("{:.2}", m.tf_margin()), "K", Lvl::Normal),
                    (
                        "Converter supply".into(),
                        if m.ps_powered { "AVAILABLE".into() } else { "LOST".into() },
                        "",
                        if m.ps_powered { Lvl::Normal } else { Lvl::High },
                    ),
                    ("Quench detection".into(), if e.techspec.qds_known_bad { "INOPERABLE".into() } else { "OPERABLE".into() }, "", Lvl::Normal),
                ],
            );
            ui.label(RichText::new(t!("Permissives: class IV available, cryostat vacuum, coils undamaged")).color(p.ink2).font(style::prop(11.0)));
            ui.horizontal(|ui| {
                if ui.button(t!("ENERGISE")).clicked() {
                    st.cmd(Command::TfEnergise);
                }
                if ui.button(t!("DE-ENERGISE")).clicked() {
                    st.cmd(Command::TfDeenergise);
                }
                if ui.button(t!("QDS SURVEILLANCE")).clicked() {
                    st.cmd(Command::Surveillance(SurvTest::Qds));
                }
            });
        }
        Faceplate::GasValve => {
            let v = &e.fuel.d2;
            state_tag(ui, &p, if v.stuck_open { "FAILED OPEN" } else { "NORMAL" }, if v.stuck_open { Lvl::High } else { Lvl::Normal }, 160.0);
            widgets::kv_table(
                ui,
                &p,
                "fpv",
                &[
                    ("Command".into(), format!("{:.2}", v.cmd), "Pa m3/s", Lvl::Normal),
                    ("Flow".into(), format!("{:.2}", v.q), "Pa m3/s", Lvl::Normal),
                    ("Capacity".into(), format!("{:.0}", v.q_max), "Pa m3/s", Lvl::Normal),
                ],
            );
            wo_line(ui, e, WorkTarget::Component(Comp::D2Valve));
        }
        Faceplate::Pellet => {
            let pi = &e.fuel.pellets;
            state_tag(ui, &p, if pi.jammed { "JAMMED" } else { "READY" }, if pi.jammed { Lvl::Med } else { Lvl::Normal }, 160.0);
            widgets::kv_table(
                ui,
                &p,
                "fpp",
                &[
                    ("Frequency".into(), format!("{:.1}", pi.freq), "Hz", Lvl::Normal),
                    ("Command".into(), format!("{:.1}", pi.freq_cmd), "Hz", Lvl::Normal),
                    ("Pellets fired".into(), format!("{}", pi.count), "", Lvl::Normal),
                    ("Speed".into(), format!("{:.0}", pi.speed), "m/s", Lvl::Normal),
                ],
            );
            wo_line(ui, e, WorkTarget::Component(Comp::PelletInjector));
        }
        Faceplate::Vessel => {
            let vv = &e.vessel;
            let (txt, l) = if vv.breached {
                ("BOUNDARY BREACHED", Lvl::Emerg)
            } else if vv.vented {
                ("VENTED", Lvl::Med)
            } else if vv.pressure() > 1.0 {
                ("PRESSURISED", Lvl::High)
            } else {
                ("UNDER VACUUM", Lvl::Normal)
            };
            state_tag(ui, &p, txt, l, 200.0);
            widgets::kv_table(
                ui,
                &p,
                "fpvv",
                &[
                    ("Total pressure".into(), format!("{:.3e}", vv.pressure()), "Pa", widgets::grade(vv.pressure(), 1e-3, 1.0, false)),
                    ("Steam / H2 partial".into(), format!("{:.2e} / {:.2e}", vv.p_steam, vv.p_h2), "Pa", Lvl::Normal),
                    (
                        "H2 / O2 fraction".into(),
                        format!("{:.2} / {:.2}", vv.h2_fraction() * 100.0, vv.o2_fraction() * 100.0),
                        "%",
                        widgets::grade(vv.h2_fraction(), 0.02, 0.04, false),
                    ),
                    ("Air in-leak".into(), format!("{:.2e}", vv.air_leak), "Pa m3/s", if vv.air_leak > 0.0 { Lvl::High } else { Lvl::Normal }),
                    ("Water in vessel".into(), format!("{:.0}", vv.water_mass), "kg", Lvl::Normal),
                    ("Wall temperature".into(), format!("{:.0}", vv.wall_temp), "C", Lvl::Normal),
                    (
                        "VVPSS".into(),
                        if vv.vvpss_operable { "OPERABLE".into() } else { "INOPERABLE".into() },
                        "",
                        if vv.vvpss_operable { Lvl::Normal } else { Lvl::High },
                    ),
                    (
                        "Rupture disk".into(),
                        if vv.rupture_disk_open { "BURST".into() } else { "INTACT".into() },
                        "",
                        if vv.rupture_disk_open { Lvl::High } else { Lvl::Normal },
                    ),
                    ("Suppression tank".into(), format!("{:.0}", vv.tank_mass), "kg", Lvl::Normal),
                    ("Relief flow".into(), format!("{:.2}", vv.relief_flow), "kg/s", Lvl::Normal),
                    ("Boundary integrity".into(), format!("{:.0}", vv.integrity * 100.0), "%", widgets::grade(vv.integrity, 0.9, 0.6, true)),
                    ("Dust mobilised".into(), format!("{:.2}", vv.dust_mobilised), "kg", if vv.dust_mobilised > 0.0 { Lvl::Med } else { Lvl::Normal }),
                    ("Deflagrations".into(), format!("{}", vv.deflagrations), "", if vv.deflagrations > 0 { Lvl::Emerg } else { Lvl::Normal }),
                ],
            );
            wo_line(ui, e, WorkTarget::PumpDown);
        }
    }
}
