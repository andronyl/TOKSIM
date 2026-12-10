//! Site utilities displays: the site electrical one-line and load-shedding
//! panel, the central cryoplant, the tritium facility and waste store, isotope
//! production, cooling water / fire / flood services and the environment map.
use eframe::egui::{self, Align2, Color32, RichText, Stroke, Ui, Vec2};
use toksim_core::site::cryo::{CompState, CryoPriority, DEWAR_MAX};
use toksim_core::site::ecc::ASSEMBLY;
use toksim_core::site::elec::{Dispatch, GovMode};
use toksim_core::site::env::{STAB, SampleKind, SourceId};
use toksim_core::site::isotopes::{Position, Product, SLOTS};
use toksim_core::site::services::{Area, BrigadeState};
use toksim_core::site::tritium::BedState;
use toksim_core::site::{Site, SiteCommand, UtilCommand};
use toksim_core::smr::TurbineState;

use super::mimic::{Canvas, Eq};
use super::style;
use super::widgets::{self, Lvl, fmt, grade, state_tag};
use super::{Disp, St};
mod env;
#[allow(unused_imports)]
use crate::i18n::{t, tf};
#[allow(unused_imports)]
pub use env::*;

fn u(st: &mut St, c: UtilCommand) {
    st.site(SiteCommand::Util(c));
}

fn lvl_of(b: bool, l: Lvl) -> Lvl {
    if b { l } else { Lvl::Normal }
}

// ======================================================================== electrical

pub fn electrical(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let e = &s.u.elec;
    ui.horizontal(|ui| {
        let (txt, l) = if e.dead {
            ("SITE BUS DEAD", Lvl::Emerg)
        } else if e.island {
            ("ISLANDED ON SBR-1", Lvl::High)
        } else {
            ("GRID CONNECTED", Lvl::Normal)
        };
        state_tag(ui, &p, txt, l, 170.0);
        let fl = if e.dead { Lvl::Emerg } else { grade((e.f_filt - 50.0).abs(), 0.2, 0.5, false) };
        state_tag(ui, &p, &format!("{:.3} Hz", e.f_filt), fl, 100.0);
        state_tag(ui, &p, &format!("RoCoF {:+.2} Hz/s", e.rocof), grade(e.rocof.abs(), 0.25, e.rocof_set, false), 140.0);
        ui.label(
            RichText::new(tf!("load {:.1} MW   SBR-1 {:.1} MWe   import {:+.1} MW   price {:.0} EUR/MWh", e.p_load, e.p_smr, e.p_import, e.price))
                .font(style::mono(12.0)),
        );
    });
    ui.add_space(4.0);
    let h = (ui.available_height() * 0.58).max(330.0);
    let mut c = Canvas::with_height(ui, &p, Vec2::new(ui.available_width(), h), 470.0);
    let live = !e.dead;
    // grid and incomer
    c.text(60.0, 22.0, "154 kV GRID", 11.0, if e.grid_avail { p.ink } else { style::EMERG }, Align2::LEFT_BOTTOM);
    c.pipe(&[(60.0, 30.0), (200.0, 30.0)], e.grid_avail);
    c.pipe(&[(130.0, 30.0), (130.0, 70.0)], e.grid_avail);
    c.text(140.0, 50.0, "SGT-1 400/33 kV", 9.5, p.ink2, Align2::LEFT_CENTER);
    c.breaker(130.0, 82.0, e.grid_cb, "CB-400");
    // SBR-1 generator
    let gen_on = s.smr.turbine == TurbineState::Online && !e.dead;
    c.pipe(&[(860.0, 70.0), (860.0, 104.0)], gen_on);
    c.breaker(860.0, 82.0, gen_on, "GCB SBR-1");
    c.text(860.0, 40.0, &format!("SBR-1 G  {:.1} MWe", s.smr.p_e), 11.0, p.ink, Align2::CENTER_CENTER);
    c.text(
        860.0,
        56.0,
        &format!(
            "gov {}  {}",
            if e.gov == GovMode::Droop { "DROOP" } else { "BLOCKED" },
            if e.dispatch == Dispatch::LoadFollow { "LOAD-FOLLOW" } else { "MANUAL" }
        ),
        9.5,
        p.ink2,
        Align2::CENTER_CENTER,
    );
    // flywheel MG
    let fw = &e.flywheel;
    c.pipe(&[(560.0, 70.0), (560.0, 104.0)], fw.available() && live);
    c.breaker(560.0, 82.0, fw.available(), "MG-1");
    c.text(560.0, 40.0, &format!("FLYWHEEL MG  {:+.0} MW", fw.p_out), 11.0, if fw.available() { p.ink } else { style::HIGH }, Align2::CENTER_CENTER);
    c.text(
        560.0,
        56.0,
        &format!(
            "{:.0} % speed{}",
            fw.speed() * 100.0,
            if fw.failed {
                "  FAILED"
            } else if !fw.in_service {
                "  OUT OF SERVICE"
            } else {
                ""
            }
        ),
        9.5,
        p.ink2,
        Align2::CENTER_CENTER,
    );
    // 33 kV bus
    c.pipe(&[(40.0, 104.0), (960.0, 104.0)], live);
    c.pipe(&[(130.0, 88.0), (130.0, 104.0)], e.grid_cb && e.grid_avail);
    c.text(40.0, 96.0, "33 kV SITE BUS", 10.0, if live { p.ink2 } else { style::EMERG }, Align2::LEFT_BOTTOM);
    // feeders
    let n = e.feeders.len() as f32;
    for (i, f) in e.feeders.iter().enumerate() {
        let x = 60.0 + i as f32 * (880.0 / (n - 1.0));
        let on = f.closed && live;
        c.pipe(&[(x, 104.0), (x, 190.0)], on);
        c.breaker(x, 140.0, f.closed, "");
        c.text(x, 205.0, f.id.tag(), 10.5, p.ink, Align2::CENTER_TOP);
        c.text(x, 222.0, &format!("{:.1} MW", f.load), 10.5, if on { p.ink } else { p.ink2 }, Align2::CENTER_TOP);
        let short: String = f.id.label().split_whitespace().take(2).collect::<Vec<_>>().join(" ");
        c.text(x, 238.0, &short, 9.0, p.ink2, Align2::CENTER_TOP);
        if let Some(why) = &f.tripped_by {
            c.text(x, 254.0, "TRIPPED", 9.0, style::HIGH, Align2::CENTER_TOP);
            c.text(x, 268.0, why, 8.5, p.ink2, Align2::CENTER_TOP);
        }
        if f.shed_on_island {
            c.text(x, 120.0, "ISL", 8.5, style::MED, Align2::CENTER_CENTER);
        }
        if f.ufls_stage > 0 {
            c.text(x, 165.0, &format!("UF{}", f.ufls_stage), 8.5, p.ink2, Align2::CENTER_CENTER);
        }
    }
    // balance strip
    c.block(
        40.0,
        300.0,
        440.0,
        160.0,
        "POWER BALANCE",
        &[
            (format!("site load        {:7.1} MW", e.p_load), Lvl::Normal),
            (format!("SBR-1            {:7.1} MWe", e.p_smr), Lvl::Normal),
            (format!("LSC generation   {:7.1} MWe", e.p_tokgen), Lvl::Normal),
            (format!("grid import      {:+7.1} MW", e.p_import), Lvl::Normal),
            (format!("pulse load       {:7.1} MW (unbuffered {:.1})", e.p_pulse, e.p_unbuffered), lvl_of(!fw.available() && e.p_pulse > 20.0, Lvl::Med)),
            (format!("SBR-1 load swing {:7.1} MW", e.smr_swing), grade(e.smr_swing, 3.0, 6.0, false)),
            (format!("island margin    {:+7.1} MW", 50.0 - e.island_load_estimate()), lvl_of(50.0 - e.island_load_estimate() < 0.0, Lvl::Low)),
        ],
        None,
    );
    c.block(
        520.0,
        300.0,
        440.0,
        160.0,
        "PROTECTION / ENERGY",
        &[
            (format!("island scheme    {}", if e.island_armed { "ARMED" } else { "DISARMED" }), lvl_of(!e.island_armed, Lvl::Low)),
            (format!("UFLS operated    stage {}", e.ufls_done), lvl_of(e.ufls_done > 0, Lvl::High)),
            (format!("RoCoF relay      {:.2} Hz/s", e.rocof_set), lvl_of(e.rocof_set > 0.6, Lvl::Low)),
            (format!("gen trips {}  islandings {}  collapses {}", e.smr_gen_trips, e.islandings, e.collapses), Lvl::Normal),
            (format!("import {:.0} MWh   export {:.0} MWh", e.energy_import_mwh, e.energy_export_mwh), Lvl::Normal),
            (format!("net electricity cost  EUR {:.0}", e.cost_eur), Lvl::Normal),
        ],
        None,
    );
    c.finish(st);

    // ---- controls
    ui.columns(2, |cols| {
        let (a, b) = cols.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "LOAD-SHEDDING PANEL");
        egui::Grid::new("feeders").num_columns(6).striped(true).spacing([6.0, 2.0]).show(a, |ui| {
            for h in ["Feeder", "", "MW", "Breaker", "Island", "UFLS"] {
                ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(10.5)));
            }
            ui.end_row();
            for f in &e.feeders {
                ui.label(RichText::new(f.id.tag()).font(style::mono(11.0)));
                ui.label(RichText::new(t!(f.id.label())).font(style::prop(10.5)));
                ui.label(RichText::new(tf!("{:.1}", f.load)).font(style::mono(11.0)));
                if f.closed {
                    if ui.small_button(t!("OPEN")).clicked() {
                        u(st, UtilCommand::Feeder(f.id, false));
                    }
                } else if ui.small_button(t!("CLOSE")).clicked() {
                    u(st, UtilCommand::Feeder(f.id, true));
                }
                let mut shed = f.shed_on_island;
                if ui.checkbox(&mut shed, t!("shed")).changed() {
                    u(st, UtilCommand::ShedOnIsland(f.id, shed));
                }
                let mut stage = f.ufls_stage;
                egui::ComboBox::from_id_salt(("ufls", f.id.tag())).width(48.0).selected_text(if stage == 0 { "-".into() } else { stage.to_string() }).show_ui(
                    ui,
                    |ui| {
                        for k in 0..=3u8 {
                            if ui.selectable_value(&mut stage, k, if k == 0 { "never".to_string() } else { format!("stage {k}") }).changed() {
                                u(st, UtilCommand::UflsStage(f.id, k));
                            }
                        }
                    },
                );
                ui.end_row();
            }
        });
        widgets::header(b, &p, "GRID / GENERATION");
        b.horizontal_wrapped(|ui| {
            if e.grid_cb {
                if ui.button(t!("OPEN CB-400 (island)")).clicked() {
                    u(st, UtilCommand::OpenGrid);
                }
            } else if ui.button(t!("CLOSE CB-400 (sync check)")).clicked() {
                u(st, UtilCommand::CloseGrid);
            }
            let mut armed = e.island_armed;
            if ui.checkbox(&mut armed, t!("island scheme armed")).changed() {
                u(st, UtilCommand::IslandArm(armed));
            }
        });
        b.horizontal_wrapped(|ui| {
            ui.label(t!("SBR-1 dispatch"));
            if ui.selectable_label(e.dispatch == Dispatch::Manual, t!("MANUAL")).clicked() {
                u(st, UtilCommand::Dispatch(Dispatch::Manual));
            }
            if ui.selectable_label(e.dispatch == Dispatch::LoadFollow, t!("LOAD-FOLLOW")).clicked() {
                u(st, UtilCommand::Dispatch(Dispatch::LoadFollow));
            }
            let mut imp = e.import_sp;
            ui.label(t!("import set point"));
            if ui.add(egui::DragValue::new(&mut imp).range(-40.0..=300.0).suffix(" MW").speed(1.0)).changed() {
                u(st, UtilCommand::ImportSetpoint(imp));
            }
        });
        b.horizontal_wrapped(|ui| {
            ui.label(t!("governor"));
            if ui.selectable_label(e.gov == GovMode::Droop, t!("DROOP 4 %")).clicked() {
                u(st, UtilCommand::Governor(GovMode::Droop));
            }
            if ui.selectable_label(e.gov == GovMode::Blocked, t!("LOAD LIMIT")).clicked() {
                u(st, UtilCommand::Governor(GovMode::Blocked));
            }
            let mut r = e.rocof_set;
            ui.label(t!("RoCoF relay"));
            if ui.add(egui::DragValue::new(&mut r).range(0.2..=2.0).speed(0.05).suffix(" Hz/s")).changed() {
                u(st, UtilCommand::RocofSetting(r));
            }
        });
        b.horizontal_wrapped(|ui| {
            ui.label(t!("flywheel MG"));
            if fw.in_service {
                if ui.button(t!("TAKE OUT OF SERVICE")).clicked() {
                    u(st, UtilCommand::FlywheelService(false));
                }
            } else if ui.button(t!("RETURN TO SERVICE")).clicked() {
                u(st, UtilCommand::FlywheelService(true));
            }
        });
        b.add_space(4.0);
        widgets::bar(b, &p, fw.energy / fw.e_max, &format!("flywheel {:.0} / {:.0} MJ", fw.energy, fw.e_max), 300.0);
        b.add_space(2.0);
        widgets::bar(b, &p, (e.p_load / 300.0).min(1.0), &format!("site load {:.0} MW", e.p_load), 300.0);
    });
}

// ======================================================================== cryoplant

pub fn cryo(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let c = &s.u.cryo;
    let total = c.demand_col + c.demand_tok;
    ui.horizontal(|ui| {
        state_tag(ui, &p, &format!("CAPACITY {:.0} kW", c.capacity), lvl_of(c.capacity + c.dewar_kw < total, Lvl::High), 150.0);
        state_tag(ui, &p, &format!("DEMAND {total:.0} kW"), Lvl::Normal, 130.0);
        state_tag(ui, &p, c.priority.label(), Lvl::Normal, 140.0);
        state_tag(ui, &p, &format!("HALL O2 {:.1} %", c.hall_o2), grade(c.hall_o2, 19.5, 18.0, true), 120.0);
        if !c.powered {
            state_tag(ui, &p, "FEEDER F-05 DEAD", Lvl::Emerg, 140.0);
        }
    });
    let h = (ui.available_height() * 0.55).max(300.0);
    let mut cv = Canvas::with_height(ui, &p, Vec2::new(ui.available_width(), h), 420.0);
    cv.text(40.0, 20.0, "COMPRESSOR STATION", 11.0, p.ink2, Align2::LEFT_CENTER);
    for (i, k) in c.comps.iter().enumerate() {
        let x = 90.0 + i as f32 * 110.0;
        let st_ = match k.state {
            CompState::Running => Eq::Running,
            CompState::Starting => Eq::Running,
            CompState::Stopped => Eq::Stopped,
            CompState::Tripped => Eq::Tripped,
        };
        cv.pipe(&[(x, 60.0), (x, 120.0), (520.0, 120.0)], k.state == CompState::Running);
        cv.pump(x, 60.0, &k.tag, st_, None);
        cv.text(x, 96.0, &format!("{:.0} C", k.t_dis), 9.5, if k.t_dis > 105.0 { style::HIGH } else { p.ink2 }, Align2::CENTER_CENTER);
    }
    // purifier and cold box
    cv.pipe(&[(520.0, 120.0), (600.0, 120.0)], c.running() > 0);
    cv.block(
        600.0,
        70.0,
        170.0,
        110.0,
        "PURIFIER",
        &[
            (format!("bed 1 {:5.0} %{}", c.purifier[0] * 100.0, if c.purifier_online == 0 { " ON" } else { "" }), grade(c.purifier[0], 0.8, 0.95, false)),
            (format!("bed 2 {:5.0} %{}", c.purifier[1] * 100.0, if c.purifier_online == 1 { " ON" } else { "" }), grade(c.purifier[1], 0.8, 0.95, false)),
        ],
        None,
    );
    cv.pipe(&[(770.0, 120.0), (820.0, 120.0)], c.running() > 0);
    cv.block(
        820.0,
        60.0,
        150.0,
        150.0,
        "COLD BOX",
        &[
            (format!("impurity {:4.0} %", c.contamination * 100.0), grade(c.contamination, 0.3, 0.6, false)),
            (if c.regen > 0.0 { format!("REGEN {:.0} min", c.regen / 60.0) } else { "on line".into() }, lvl_of(c.regen > 0.0, Lvl::Low)),
            (format!("cooling {:4.0} %", c.cooling * 100.0), grade(c.cooling, 0.85, 0.6, true)),
        ],
        None,
    );
    // distribution
    cv.pipe(&[(895.0, 210.0), (895.0, 250.0), (200.0, 250.0), (200.0, 290.0)], c.alloc_tok > 0.0);
    cv.pipe(&[(895.0, 250.0), (700.0, 250.0), (700.0, 290.0)], c.alloc_col > 0.0);
    let col_ok = c.alloc_col + 0.1 >= c.demand_col;
    let tok_ok = c.alloc_tok + 0.1 >= c.demand_tok;
    cv.block(
        60.0,
        290.0,
        300.0,
        120.0,
        "LSC TF / PF COILS (4.5 K)",
        &[
            (format!("demand {:6.1} kW", c.demand_tok), Lvl::Normal),
            (format!("alloc  {:6.1} kW", c.alloc_tok), lvl_of(!tok_ok, Lvl::High)),
            (format!("TF conductor {:5.2} K", s.tok.mag.tf_temp), grade(s.tok.mag.tf_temp, 4.8, 5.3, false)),
            (format!("TF {}", s.tok.mag.tf_state.label()), Lvl::Normal),
        ],
        Some(Disp::Magnets),
    );
    let tmax = s.col.sectors.iter().map(|x| x.temp).fold(0.0, f64::max);
    cv.block(
        560.0,
        290.0,
        300.0,
        120.0,
        "HCR-18 SECTORS (1.9 K)",
        &[
            (format!("demand {:6.1} kW", c.demand_col), Lvl::Normal),
            (format!("alloc  {:6.1} kW", c.alloc_col), lvl_of(!col_ok, Lvl::High)),
            (format!("warmest sector {tmax:5.2} K"), grade(tmax, 2.05, 2.15, false)),
        ],
        Some(Disp::ColMagnets),
    );
    cv.block(
        380.0,
        290.0,
        160.0,
        120.0,
        "DEWAR",
        &[
            (format!("{:6.0} L", c.dewar_l), grade(c.dewar_l / DEWAR_MAX, 0.2, 0.05, true)),
            (format!("support {}", if c.dewar_support { "ON" } else { "OFF" }), Lvl::Normal),
            (format!("draw {:4.1} kW", c.dewar_kw), lvl_of(c.dewar_kw > 0.0, Lvl::Low)),
        ],
        None,
    );
    cv.finish(st);
    ui.columns(2, |cols| {
        let (a, b) = cols.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "COMPRESSORS");
        egui::Grid::new("comps").num_columns(5).striped(true).show(a, |ui| {
            for (i, k) in c.comps.iter().enumerate() {
                ui.label(RichText::new(&k.tag).font(style::mono(11.5)));
                ui.label(RichText::new(tf!("{:?}", k.state).to_uppercase()).font(style::mono(11.0)).color(if k.state == CompState::Tripped {
                    style::HIGH
                } else {
                    p.ink
                }));
                ui.label(RichText::new(tf!("{:.0} h", k.hours)).font(style::mono(10.5)).color(p.ink2));
                ui.horizontal(|ui| {
                    if ui.small_button(t!("START")).clicked() {
                        u(st, UtilCommand::CompStart(i));
                    }
                    if ui.small_button(t!("STOP")).clicked() {
                        u(st, UtilCommand::CompStop(i));
                    }
                    if k.state == CompState::Tripped && ui.small_button(t!("RESET")).clicked() {
                        u(st, UtilCommand::CompReset(i));
                    }
                });
                ui.label(RichText::new(&k.trip_reason).font(style::prop(10.5)).color(p.ink2));
                ui.end_row();
            }
        });
        widgets::header(b, &p, "ALLOCATION AND INVENTORY");
        b.horizontal(|ui| {
            ui.label(t!("protect:"));
            for pr in [CryoPriority::Balanced, CryoPriority::Collider, CryoPriority::Tokamak] {
                if ui.selectable_label(c.priority == pr, t!(pr.label())).clicked() {
                    u(st, UtilCommand::CryoPriority(pr));
                }
            }
        });
        b.horizontal_wrapped(|ui| {
            let mut d = c.dewar_support;
            if ui.checkbox(&mut d, t!("dewar support")).changed() {
                u(st, UtilCommand::DewarSupport(d));
            }
            if ui.button(t!("SWITCH PURIFIER")).clicked() {
                u(st, UtilCommand::SwitchPurifier);
            }
            if ui.button(t!("REGENERATE COLD BOX")).clicked() {
                u(st, UtilCommand::RegenerateColdBox);
            }
            if ui.button(t!("ORDER HELIUM (1500 kg)")).clicked() {
                u(st, UtilCommand::OrderHelium);
            }
        });
        widgets::kv_table(
            b,
            &p,
            "heinv",
            &[
                ("Magnet circuits".into(), format!("{:.0}", c.circuit_kg), "kg", grade(c.circuit_kg / toksim_core::site::cryo::CIRCUIT_NOM, 0.97, 0.9, true)),
                ("Gas storage".into(), format!("{:.0}", c.storage_kg), "kg", grade(c.storage_kg, 500.0, 100.0, true)),
                ("Leak rate".into(), format!("{:.1}", c.leak_kg_h), "kg/h", grade(c.leak_kg_h, 2.0, 20.0, false)),
                ("Deliveries pending".into(), format!("{}", c.orders.len()), "", Lvl::Normal),
                ("Helium bought".into(), format!("{:.0}", c.helium_bought_kg), "kg", Lvl::Normal),
                ("Electrical load".into(), format!("{:.1}", c.p_elec), "MW", Lvl::Normal),
            ],
        );
    });
}

// ======================================================================== tritium

pub fn tritium(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let tr = &s.u.trit;
    ui.columns(2, |cols| {
        let (a, b) = cols.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "STORAGE BEDS / ISOTOPE SEPARATION / FUEL SUPPLY");
        egui::Grid::new("beds").num_columns(5).striped(true).show(a, |ui| {
            for (i, bd) in tr.beds.iter().enumerate() {
                ui.label(RichText::new(&bd.tag).font(style::mono(11.5)));
                ui.label(RichText::new(tf!("{:8.1} g", bd.grams)).font(style::mono(11.5)));
                ui.label(RichText::new(tf!("{:4.0} C", bd.temp)).font(style::mono(11.0)).color(p.ink2));
                state_tag(ui, &p, &format!("{:?}", bd.state).to_uppercase(), lvl_of(bd.state == BedState::Leaking, Lvl::High), 90.0);
                if ui.small_button(t!("ISOLATE")).clicked() {
                    u(st, UtilCommand::IsolateBed(i));
                }
                ui.end_row();
            }
        });
        widgets::kv_table(
            a,
            &p,
            "iss",
            &[
                ("ISS hold-up".into(), format!("{:.1}", tr.iss_g), "g", Lvl::Normal),
                ("LSC exhaust waiting".into(), format!("{:.2}", tr.exhaust_g), "g", grade(tr.exhaust_g, 20.0, 100.0, false)),
                ("LSC fuel storage".into(), format!("{:.0}", s.tok.trit.storage), "g", grade(s.tok.trit.storage, 500.0, 100.0, true)),
                ("Supplied to LSC".into(), format!("{:.1}", tr.supplied_g), "g", Lvl::Normal),
                ("Recovered by ISS".into(), format!("{:.1}", tr.recovered_g), "g", Lvl::Normal),
            ],
        );
        a.horizontal_wrapped(|ui| {
            let mut sup = tr.supply_on;
            if ui.checkbox(&mut sup, t!("LSC fuel supply line")).changed() {
                u(st, UtilCommand::TritSupply(sup));
            }
            let mut iss = tr.iss_on;
            if ui.checkbox(&mut iss, t!("ISS running")).changed() {
                u(st, UtilCommand::Iss(iss));
            }
            for k in 0..2 {
                let mut on = tr.ads_on[k];
                if ui.checkbox(&mut on, tf!("ADS train {}", ['A', 'B'][k])).changed() {
                    u(st, UtilCommand::Ads(k, on));
                }
            }
        });
        widgets::header(a, &p, "FACILITY AIR / STACK");
        widgets::kv_table(
            a,
            &p,
            "tair",
            &[
                ("Hall air".into(), format!("{:.2}", tr.room_dac()), "DAC", grade(tr.room_dac(), 1.0, 10.0, false)),
                ("Stack release".into(), fmt(tr.stack_g_s * toksim_core::site::tritium::BQ_PER_G), "Bq/s", grade(tr.stack_g_s * 3.57e14, 1e8, 1e9, false)),
                ("Stack total".into(), format!("{:.4}", tr.stack_total_g), "g", Lvl::Normal),
                ("SBR-1 coolant H-3".into(), fmt(tr.smr_coolant_bq), "Bq", Lvl::Normal),
                ("SBR-1 effluent H-3".into(), fmt(tr.smr_release_bq_s), "Bq/s", Lvl::Normal),
            ],
        );
        widgets::header(b, &p, "NUCLEAR MATERIAL ACCOUNTANCY");
        widgets::kv_table(
            b,
            &p,
            "acc",
            &[
                ("Book inventory".into(), format!("{:.2}", tr.book_g), "g", Lvl::Normal),
                ("Measured (last balance)".into(), format!("{:.2}", tr.measured_g), "g", Lvl::Normal),
                ("MUF".into(), format!("{:+.2}", tr.muf_g), "g", grade(tr.muf_g.abs(), 5.0, 20.0, false)),
                ("Next balance in".into(), format!("{:.0}", ((tr.last_balance + tr.balance_period - s.t()) / 60.0).max(0.0)), "min", Lvl::Normal),
            ],
        );
        if b.button(t!("REQUEST SPECIAL BALANCE")).clicked() {
            u(st, UtilCommand::TritBalance);
        }
        egui::ScrollArea::vertical().id_salt("bal").max_height(120.0).show(b, |ui| {
            for (t, book, meas) in tr.balances.iter().rev().take(20) {
                ui.label(
                    RichText::new(tf!(
                        "{}  book {:8.2}  measured {:8.2}  MUF {:+6.2}",
                        s.tok.plant_clock(*t).get(5..16).unwrap_or(""),
                        book,
                        meas,
                        book - meas
                    ))
                    .font(style::mono(10.5)),
                );
            }
        });
        widgets::header(b, &p, "RADIOACTIVE WASTE STORE");
        let w = &tr.waste;
        widgets::bar(b, &p, w.fill(), &format!("{:.0} / {:.0} drums ({:.0} %)", w.drums(), w.capacity, w.fill() * 100.0), 320.0);
        widgets::kv_table(
            b,
            &p,
            "waste",
            &[
                ("LLW drums".into(), format!("{:.0}", w.llw_drums), "", Lvl::Normal),
                ("ILW drums".into(), format!("{:.0}", w.ilw_drums), "", Lvl::Normal),
                ("Tritiated drums".into(), format!("{:.0}", w.trit_drums), "", Lvl::Normal),
                ("Activity".into(), fmt(w.activity_gbq), "GBq", Lvl::Normal),
                ("Shipments".into(), format!("{} ({:.0} drums)", w.shipments, w.shipped_drums), "", Lvl::Normal),
            ],
        );
        if b.button(t!("SHIP CONSIGNMENT")).clicked() {
            u(st, UtilCommand::ShipWaste);
        }
    });
}

// ======================================================================== isotopes

pub fn isotopes(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let iso = &s.u.iso;
    ui.horizontal(|ui| {
        state_tag(ui, &p, if iso.auto { "PROGRAMME AUTO" } else { "PROGRAMME MANUAL" }, Lvl::Normal, 150.0);
        let mut a = iso.auto;
        if ui.checkbox(&mut a, t!("automatic programme")).changed() {
            u(st, UtilCommand::IsoAuto(a));
        }
        ui.label(
            RichText::new(tf!("SBR-1 flux {:.0} %   delivered {:.0} GBq   revenue EUR {:.0}", s.smr.kin.n * 100.0, iso.delivered_gbq, iso.revenue))
                .font(style::mono(12.0)),
        );
        if iso.hotcell_decon > 0.0 {
            state_tag(ui, &p, &format!("HOT CELL DECON {:.1} h", iso.hotcell_decon / 3600.0), Lvl::High, 180.0);
        }
    });
    widgets::header(ui, &p, "IRRADIATION POSITIONS (SBR-1 REFLECTOR)");
    egui::Grid::new("slots").num_columns(6).striped(true).show(ui, |ui| {
        for slot in 0..SLOTS {
            ui.label(RichText::new(tf!("R{}", slot + 1)).font(style::mono(12.0)));
            if let Some(x) = iso.in_core(slot) {
                ui.label(RichText::new(tf!("T{:04} {}", x.id, t!(x.product.label()))).font(style::mono(11.5)));
                ui.label(RichText::new(tf!("{:8.0} GBq", x.gbq)).font(style::mono(11.5)));
                let left = (x.unload_at - s.t()) / 3600.0;
                ui.label(RichText::new(tf!("{left:5.1} h to unload")).font(style::mono(11.0)).color(p.ink2));
                if ui.small_button(t!("UNLOAD")).clicked() {
                    u(st, UtilCommand::IsoUnload(slot));
                }
                ui.label("");
            } else {
                ui.label(RichText::new(t!("empty")).color(p.ink2));
                ui.label("");
                ui.label("");
                for pr in Product::ALL {
                    if ui.small_button(tf!("LOAD {}", t!(pr.label()))).clicked() {
                        u(st, UtilCommand::IsoLoad(slot, pr));
                    }
                }
            }
            ui.end_row();
        }
    });
    ui.columns(2, |cols| {
        let (a, b) = cols.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "TARGETS");
        egui::ScrollArea::vertical().id_salt("tg").max_height(260.0).show(a, |ui| {
            for x in iso.targets.iter().rev() {
                let pos = match x.pos {
                    Position::Core(k) => format!("R{}", k + 1),
                    Position::Pool => "POOL".into(),
                    Position::HotCell => "HOT CELL".into(),
                    Position::Shipped => "SHIPPED".into(),
                    Position::Failed => "FAILED".into(),
                };
                ui.label(
                    RichText::new(tf!(
                        "T{:04} {:7} {:9} {:9.0} GBq  EOI {:8.0}  delivered {:8.0}",
                        x.id,
                        t!(x.product.label()),
                        pos,
                        x.gbq,
                        x.eoi_gbq,
                        x.delivered_gbq
                    ))
                    .font(style::mono(10.5))
                    .color(if x.pos == Position::Failed { style::HIGH } else { p.ink }),
                );
            }
        });
        widgets::header(b, &p, "SCHEDULE");
        egui::ScrollArea::vertical().id_salt("sch").max_height(260.0).show(b, |ui| {
            for e in iso.schedule.iter().filter(|e| !e.done) {
                ui.label(
                    RichText::new(tf!("{}  {:7} -> R{}", s.tok.plant_clock(e.at).get(5..16).unwrap_or(""), t!(e.product.label()), e.slot + 1))
                        .font(style::mono(10.5)),
                );
            }
        });
    });
}

// ======================================================================== services
