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
#[allow(unused_imports)]
use crate::i18n::{t, tf};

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
            (format!("warmest sector {:5.2} K", tmax), grade(tmax, 2.05, 2.15, false)),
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
            match iso.in_core(slot) {
                Some(x) => {
                    ui.label(RichText::new(tf!("T{:04} {}", x.id, t!(x.product.label()))).font(style::mono(11.5)));
                    ui.label(RichText::new(tf!("{:8.0} GBq", x.gbq)).font(style::mono(11.5)));
                    let left = (x.unload_at - s.t()) / 3600.0;
                    ui.label(RichText::new(tf!("{left:5.1} h to unload")).font(style::mono(11.0)).color(p.ink2));
                    if ui.small_button(t!("UNLOAD")).clicked() {
                        u(st, UtilCommand::IsoUnload(slot));
                    }
                    ui.label("");
                }
                None => {
                    ui.label(RichText::new(t!("empty")).color(p.ink2));
                    ui.label("");
                    ui.label("");
                    for pr in Product::ALL {
                        if ui.small_button(tf!("LOAD {}", t!(pr.label()))).clicked() {
                            u(st, UtilCommand::IsoLoad(slot, pr));
                        }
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

pub fn services(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let sv = &s.u.svc;
    let w = &sv.weather;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tf!("ambient {:.1} C  RH {:.0} %  wet bulb {:.1} C  rain {:.0} mm/h", w.temp, w.humidity, w.wet_bulb(), w.rain))
                .font(style::mono(12.0)),
        );
        if s.u.events.heatwave {
            state_tag(ui, &p, "HEATWAVE", Lvl::Med, 100.0);
        }
        if s.u.events.storm > 0.0 {
            state_tag(ui, &p, "THUNDERSTORM", Lvl::Med, 120.0);
        }
    });
    ui.columns(3, |cols| {
        let [a, b, c] = cols else { return };
        widgets::header(a, &p, "COOLING TOWERS");
        egui::Grid::new("ct").num_columns(3).show(a, |ui| {
            for (i, cell) in sv.towers.iter().enumerate() {
                ui.label(RichText::new(&cell.tag).font(style::mono(11.5)));
                state_tag(
                    ui,
                    &p,
                    if cell.failed {
                        "FAILED"
                    } else if cell.fans {
                        "FANS ON"
                    } else {
                        "FANS OFF"
                    },
                    lvl_of(cell.failed, Lvl::High),
                    80.0,
                );
                if !cell.failed && ui.small_button(if cell.fans { "STOP" } else { "START" }).clicked() {
                    u(st, UtilCommand::TowerFans(i, !cell.fans));
                }
                ui.end_row();
            }
        });
        widgets::analog(a, &p, "Cold water", Some(sv.cw_temp), "C", (10.0, 45.0), (15.0, 26.0), (Some(28.0), Some(36.0)), false);
        widgets::analog(
            a,
            &p,
            "Heat load / capacity",
            Some(sv.heat_load / sv.capacity.max(1.0) * 100.0),
            "%",
            (0.0, 150.0),
            (30.0, 85.0),
            (Some(90.0), Some(100.0)),
            false,
        );
        widgets::analog(a, &p, "Basin level", Some(sv.basin * 100.0), "%", (0.0, 100.0), (60.0, 95.0), (Some(40.0), Some(30.0)), true);
        widgets::header(a, &p, "WATER TREATMENT");
        widgets::kv_table(
            a,
            &p,
            "wt",
            &[
                ("Conductivity".into(), format!("{:.0}", sv.conductivity), "uS/cm", grade(sv.conductivity, 2000.0, 3000.0, false)),
                ("Legionella".into(), format!("{:.0}", sv.legionella), "CFU/L", grade(sv.legionella, 100.0, 1000.0, false)),
                ("SBR-1 condenser".into(), format!("{:.0}", s.smr.cw_factor * 100.0), "%", grade(s.smr.cw_factor, 0.6, 0.2, true)),
            ],
        );
        a.horizontal(|ui| {
            let mut m = sv.makeup_on;
            if ui.checkbox(&mut m, t!("make-up")).changed() {
                u(st, UtilCommand::Makeup(m));
            }
            let mut bi = sv.biocide;
            if ui.checkbox(&mut bi, t!("biocide dosing")).changed() {
                u(st, UtilCommand::Biocide(bi));
            }
        });
        widgets::header(b, &p, "FIRE PROTECTION");
        widgets::kv_table(
            b,
            &p,
            "fire",
            &[
                ("Fire main".into(), format!("{:.1}", sv.fire_main_bar), "bar", grade(sv.fire_main_bar, 6.0, 3.0, true)),
                ("Fire water tank".into(), format!("{:.0}", sv.fire_tank * 100.0), "%", grade(sv.fire_tank, 0.5, 0.2, true)),
                ("Electric fire pump".into(), (if sv.fire_pump_elec { "RUNNING" } else { "standby" }).into(), "", Lvl::Normal),
                ("Diesel fire pump".into(), (if sv.fire_pump_diesel { "RUNNING" } else { "standby" }).into(), "", Lvl::Normal),
                (
                    "Site fire brigade".into(),
                    match sv.brigade {
                        BrigadeState::Station => "at station".into(),
                        BrigadeState::Responding => format!("responding, ETA {:.0} s", sv.brigade_timer),
                        BrigadeState::OnScene => format!("on scene: {}", sv.brigade_target),
                        BrigadeState::Returning => "returning".into(),
                    },
                    "",
                    lvl_of(sv.brigade != BrigadeState::Station, Lvl::Low),
                ),
            ],
        );
        if b.button(t!("TURN OUT FIRE BRIGADE")).clicked() {
            u(st, UtilCommand::CallBrigade);
        }
        for f in sv.fires.iter() {
            b.label(
                RichText::new(tf!("{} {}  size {:.0} %", if f.out { "OUT " } else { "FIRE" }, t!(f.loc.label()), f.size * 100.0))
                    .font(style::mono(11.0))
                    .color(if f.out { p.ink2 } else { style::HIGH }),
            );
        }
        for z in s.tok.fire.zones.iter().filter(|z| z.state != toksim_core::plant::fire::FireState::None) {
            b.label(RichText::new(tf!("LSC {}  {}", t!(z.zone.label()), t!(z.state.label()))).font(style::mono(11.0)));
        }
        widgets::header(c, &p, "LOW AREAS / FLOODING");
        egui::Grid::new("fl").num_columns(4).show(c, |ui| {
            for f in &sv.floods {
                ui.label(RichText::new(t!(f.area.label())).font(style::prop(10.5)));
                ui.label(RichText::new(tf!("{:.2} m", f.level)).font(style::mono(11.0)).color(if f.level > 0.3 { style::HIGH } else { p.ink }));
                let mut pumps = f.pumps_on;
                if ui.checkbox(&mut pumps, if f.pump_failed { "pumps (FAILED)" } else { "pumps" }).changed() {
                    u(st, UtilCommand::SumpPumps(f.area, pumps));
                }
                let mut bar = f.barrier;
                if ui.checkbox(&mut bar, t!("barrier")).changed() {
                    u(st, UtilCommand::FloodBarrier(f.area, bar));
                }
                ui.end_row();
            }
        });
        let _ = Area::ALL;
        widgets::header(c, &p, "ELECTRICAL LOAD");
        c.label(RichText::new(tf!("services feeder {:.1} MW", sv.p_elec)).font(style::mono(11.0)));
    });
}

// ======================================================================== environment

fn dose_color(v: f32) -> Color32 {
    if v < 0.02 {
        return Color32::TRANSPARENT;
    }
    // log scale 0.02 .. 200 uSv/h
    let x = ((v.max(0.02).log10() + 1.7) / 4.0).clamp(0.0, 1.0);
    let (r, g, b) = if x < 0.5 { (255.0 * x * 2.0, 200.0, 40.0) } else { (255.0, 200.0 * (1.0 - (x - 0.5) * 2.0), 40.0) };
    Color32::from_rgba_unmultiplied(r as u8, g as u8, b as u8, (60.0 + 140.0 * x) as u8)
}

pub fn environment(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let en = &s.u.env;
    let m = &en.met;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tf!("wind {:.0} deg  {:.1} m/s   stability {}   {:.1} C   rain {:.0} mm/h", m.dir, m.speed, STAB[m.stability], m.temp, m.rain))
                .font(style::mono(12.0)),
        );
        state_tag(ui, &p, &format!("FENCE MAX {:.2} uSv/h", en.max_gamma), grade(en.max_gamma, 0.5, 1.0, false), 170.0);
        state_tag(ui, &p, &format!("DOSE {:.4} mSv", en.max_dose), grade(en.max_dose, 0.01, 0.1, false), 140.0);
    });
    // map (recomputed every 2 s)
    let t = s.t();
    let stale = st.env_map.as_ref().is_none_or(|(t0, _)| (t - t0).abs() > 2.0);
    if stale {
        st.env_map = Some((t, en.map(48, 3200.0)));
    }
    let avail = ui.available_size();
    let side = (avail.y * 0.98).min(avail.x * 0.6).max(300.0);
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::hover());
        let pa = ui.painter_at(rect);
        pa.rect_filled(rect, 0.0, p.surface);
        let ext = 3200.0;
        let to = |x: f64, y: f64| egui::pos2(rect.left() + ((x + ext) / (2.0 * ext)) as f32 * side, rect.top() + ((ext - y) / (2.0 * ext)) as f32 * side);
        if let Some((_, map)) = &st.env_map {
            let n = 48;
            let cs = side / n as f32;
            for j in 0..n {
                for i in 0..n {
                    let c = dose_color(map[j * n + i]);
                    if c != Color32::TRANSPARENT {
                        pa.rect_filled(
                            egui::Rect::from_min_size(egui::pos2(rect.left() + i as f32 * cs, rect.top() + j as f32 * cs), Vec2::splat(cs + 0.5)),
                            0.0,
                            c,
                        );
                    }
                }
            }
        }
        // fence ring and range rings
        for r in [950.0, 2000.0, 3000.0] {
            pa.circle_stroke(to(0.0, 0.0), (r / (2.0 * ext)) as f32 * side, Stroke::new(if r == 950.0 { 1.5 } else { 0.7 }, p.axis));
        }
        pa.text(to(0.0, 950.0), Align2::CENTER_BOTTOM, t!("site fence"), style::mono(9.0), p.ink2);
        // facilities
        for (lab, x, y) in [
            ("LSC", 160.0, -120.0),
            ("HCR-18 ring", 0.0, -450.0),
            ("SBR-1", -320.0, 180.0),
            ("TRITIUM", 330.0, 60.0),
            ("HOT CELLS", -220.0, 330.0),
            ("CRYO", 120.0, 250.0),
        ] {
            pa.rect_filled(egui::Rect::from_center_size(to(x, y), Vec2::splat(7.0)), 0.0, p.equip);
            pa.text(to(x, y) + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, t!(lab), style::mono(9.5), p.ink);
        }
        pa.circle_stroke(to(0.0, -450.0), (430.0 / (2.0 * ext)) as f32 * side, Stroke::new(1.0, p.equip));
        for src in SourceId::ALL {
            let r = en.release(src);
            if r.noble + r.iodine + r.tritium > 0.0 {
                let (x, y, _) = src.pos();
                pa.circle_filled(to(x, y), 5.0, style::HIGH);
            }
        }
        // monitors
        for mo in &en.monitors {
            let lv = if mo.failed { Lvl::Low } else { grade(mo.gamma.max(mo.air_t / 1e4), 0.5, 1.0, false) };
            let c = lv.color().unwrap_or(p.pipe);
            pa.circle_filled(to(mo.x, mo.y), 4.5, c);
            pa.text(to(mo.x, mo.y) + Vec2::new(5.0, -5.0), Align2::LEFT_BOTTOM, &mo.tag, style::mono(8.5), p.ink2);
        }
        // assembly points
        for (k, (name, x, y)) in ASSEMBLY.iter().enumerate() {
            let chosen = s.u.ecc.muster.ordered.is_some() && s.u.ecc.muster.point == k;
            pa.rect_stroke(
                egui::Rect::from_center_size(to(*x, *y), Vec2::splat(10.0)),
                0.0,
                Stroke::new(if chosen { 3.0 } else { 1.5 }, style::LOW),
                egui::StrokeKind::Inside,
            );
            pa.text(to(*x, *y) + Vec2::new(0.0, 8.0), Align2::CENTER_TOP, name.split_whitespace().next().unwrap_or(""), style::mono(9.0), p.ink2);
        }
        // wind arrow (towards)
        let c0 = egui::pos2(rect.right() - 50.0, rect.top() + 50.0);
        let a = (m.dir + 180.0).to_radians() as f32;
        let d = Vec2::new(a.sin(), -a.cos()) * 30.0;
        pa.circle_stroke(c0, 34.0, Stroke::new(1.0, p.axis));
        pa.arrow(c0 - d, d * 2.0, Stroke::new(2.5, p.ink));
        pa.text(c0 + Vec2::new(0.0, 38.0), Align2::CENTER_TOP, tf!("{:.0} deg {:.1} m/s", m.dir, m.speed), style::mono(9.5), p.ink2);
        pa.text(
            rect.left_bottom() + Vec2::new(6.0, -6.0),
            Align2::LEFT_BOTTOM,
            t!("dose rate uSv/h (cloud + inhalation)  0.02 .. 200, log scale"),
            style::mono(9.0),
            p.ink2,
        );
        ui.vertical(|ui| {
            widgets::header(ui, &p, "FENCE-LINE AND OFF-SITE MONITORS");
            egui::ScrollArea::vertical().id_salt("mon").max_height(side * 0.5).show(ui, |ui| {
                egui::Grid::new("mons").num_columns(5).striped(true).show(ui, |ui| {
                    for h in ["Monitor", "gamma uSv/h", "H-3 Bq/m3", "I Bq/m3", "dose mSv"] {
                        ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(10.0)));
                    }
                    ui.end_row();
                    for mo in &en.monitors {
                        ui.label(RichText::new(&mo.tag).font(style::mono(10.5)));
                        ui.label(
                            RichText::new(if mo.failed { "FAILED".into() } else { format!("{:.3}", mo.gamma) })
                                .font(style::mono(10.5))
                                .color(if mo.gamma > 1.0 { style::HIGH } else { p.ink }),
                        );
                        ui.label(RichText::new(fmt(mo.air_t)).font(style::mono(10.5)));
                        ui.label(RichText::new(fmt(mo.air_i)).font(style::mono(10.5)));
                        ui.label(RichText::new(tf!("{:.5}", mo.dose)).font(style::mono(10.5)));
                        ui.end_row();
                    }
                });
            });
            widgets::header(ui, &p, "ENVIRONMENTAL SAMPLING");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("skind").width(110.0).selected_text(t!(st.sample_kind.label())).show_ui(ui, |ui| {
                    for k in SampleKind::ALL {
                        ui.selectable_value(&mut st.sample_kind, k, t!(k.label()));
                    }
                });
                let names: Vec<String> = en.monitors.iter().map(|m| m.tag.clone()).collect();
                egui::ComboBox::from_id_salt("smon").width(80.0).selected_text(names.get(st.sample_mon).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut st.sample_mon, i, t!(n));
                    }
                });
                if ui.button(t!("TAKE SAMPLE")).clicked() {
                    let (k, mo) = (st.sample_kind, st.sample_mon);
                    u(st, UtilCommand::TakeSample(k, mo));
                }
            });
            egui::ScrollArea::vertical().id_salt("smp").max_height(160.0).show(ui, |ui| {
                for x in en.samples.iter().rev().take(40) {
                    let mo = &en.monitors[x.monitor];
                    let v = match x.value {
                        Some(v) => format!("{v:.3} {}", x.kind.unit()),
                        None => format!("lab, {:.1} h", ((x.ready - s.t()) / 3600.0).max(0.0)),
                    };
                    let hi = x.value.is_some_and(|v| v > x.kind.action_level());
                    ui.label(RichText::new(tf!("S{:04} {:12} {:7} {}", x.id, t!(x.kind.label()), mo.tag, v)).font(style::mono(10.5)).color(if hi {
                        style::HIGH
                    } else {
                        p.ink
                    }));
                }
            });
            widgets::kv_table(
                ui,
                &p,
                "rel",
                &[
                    ("Released H-3".into(), fmt(en.released_t_bq), "Bq", Lvl::Normal),
                    ("Released iodine".into(), fmt(en.released_i_bq), "Bq", Lvl::Normal),
                    ("Released noble gas".into(), fmt(en.released_ng_bq), "Bq", Lvl::Normal),
                ],
            );
        });
    });
}

// ======================================================================== HSN-1 spallation source

pub fn sns(ui: &mut Ui, s: &Site, st: &mut St) {
    use toksim_core::site::sns::{P_MAX_MW, TARGET_LIFE_MWH};
    let p = st.pal;
    let n = &s.u.sns;
    ui.horizontal(|ui| {
        let (txt, l) = if n.beam_on && n.p_beam > 0.01 {
            ("BEAM ON TARGET", Lvl::Normal)
        } else if n.beam_on && n.injector_busy {
            ("PAUSED: HCR-18 FILL", Lvl::Low)
        } else if n.trip_reason.is_empty() {
            ("BEAM OFF", Lvl::Normal)
        } else {
            ("BEAM TRIPPED", Lvl::High)
        };
        state_tag(ui, &p, txt, l, 170.0);
        ui.label(RichText::new(tf!("{:.2} MW  (set {:.2})   {:.0} MWh delivered", n.p_beam, n.p_set, n.delivered_mwh)).font(style::mono(12.0)));
        if !n.trip_reason.is_empty() {
            ui.label(RichText::new(tf!("last trip: {}", n.trip_reason)).color(style::HIGH));
        }
    });
    let h = (ui.available_height() * 0.5).max(280.0);
    let mut c = Canvas::with_height(ui, &p, Vec2::new(ui.available_width(), h), 400.0);
    let beam = n.p_beam > 0.01;
    c.text(40.0, 40.0, "HCR-18 INJECTOR (linac + booster)", 10.5, p.ink2, Align2::LEFT_CENTER);
    c.pipe(&[(40.0, 60.0), (300.0, 60.0)], n.injector_ok);
    c.pipe(&[(300.0, 60.0), (300.0, 20.0), (600.0, 20.0)], n.injector_busy);
    c.text(610.0, 20.0, "to HCR-18 (fills)", 9.5, p.ink2, Align2::LEFT_CENTER);
    c.pipe(&[(300.0, 60.0), (520.0, 60.0), (520.0, 160.0)], beam);
    c.block(
        440.0,
        160.0,
        170.0,
        110.0,
        "TARGET (W, water)",
        &[
            (format!("{:5.0} C", n.target_t), grade(n.target_t, 140.0, 160.0, false)),
            (format!("flow {:3.0} %", n.target_flow * 100.0), grade(n.target_flow, 0.8, 0.6, true)),
            (format!("life {:3.0} %", n.target_mwh / TARGET_LIFE_MWH * 100.0), grade(n.target_mwh / TARGET_LIFE_MWH, 0.9, 1.0, false)),
            (format!("water {:5.0} GBq", n.water_gbq), grade(n.water_gbq, 500.0, 2000.0, false)),
        ],
        None,
    );
    c.block(
        250.0,
        280.0,
        170.0,
        100.0,
        "COLD MODERATOR (H2)",
        &[
            (format!("{:5.1} K", n.moderator_t), grade(n.moderator_t, 24.0, 26.0, false)),
            (format!("cryo {:4.1}/{:4.1} kW", s.u.cryo.alloc_sns, n.cryo_demand), lvl_of(n.cryo_supply < 0.99, Lvl::Med)),
        ],
        Some(Disp::UtilCryo),
    );
    let pos = |i: usize| (680.0 + (i % 2) as f32 * 160.0, 120.0 + (i / 2) as f32 * 90.0);
    for (i, b) in n.beamlines.iter().enumerate() {
        let (x, y) = pos(i);
        c.pipe(&[(610.0, 215.0), (650.0, 215.0), (650.0, y + 40.0), (x, y + 40.0)], b.shutter && beam);
    }
    for (i, b) in n.beamlines.iter().enumerate() {
        let (x, y) = pos(i);
        c.block(
            x,
            y,
            150.0,
            80.0,
            &format!("{} {}", b.tag, if b.cold { "cold" } else { "thermal" }),
            &[
                (b.instrument.split_whitespace().take(2).collect::<Vec<_>>().join(" "), Lvl::Normal),
                (format!("shutter {}", if b.shutter { "OPEN" } else { "closed" }), Lvl::Normal),
                (format!("expts {}  {:.0}%", b.experiments, b.counts / 5.0e3), Lvl::Normal),
            ],
            None,
        );
    }
    c.text(
        40.0,
        380.0,
        &format!("hall {}  dose {:.2} uSv/h", if n.hall_open { "OPEN" } else { "locked" }, n.hall_dose),
        11.0,
        if n.hall_dose > 25.0 { style::EMERG } else { p.ink },
        Align2::LEFT_CENTER,
    );
    c.finish(st);
    ui.columns(2, |cols| {
        let (a, b) = cols.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "BEAM");
        a.horizontal(|ui| {
            if ui.button(if n.beam_on { "BEAM OFF" } else { "BEAM ON" }).clicked() {
                u(st, UtilCommand::SnsBeam(!n.beam_on));
            }
            let mut pw = n.p_set;
            ui.label(t!("power"));
            if ui.add(egui::Slider::new(&mut pw, 0.0..=P_MAX_MW).suffix(" MW")).changed() {
                u(st, UtilCommand::SnsPower(pw));
            }
        });
        a.horizontal(|ui| {
            if ui.button(if n.hall_open { "SEARCH AND LOCK HALL" } else { "OPEN HALL FOR ACCESS" }).clicked() {
                u(st, UtilCommand::SnsHall(!n.hall_open));
            }
            if ui.button(t!("EXCHANGE TARGET")).clicked() {
                u(st, UtilCommand::SnsTargetExchange);
            }
        });
        widgets::header(b, &p, "INSTRUMENT SHUTTERS");
        egui::Grid::new("bls").num_columns(3).show(b, |ui| {
            for (i, bl) in n.beamlines.iter().enumerate() {
                ui.label(RichText::new(tf!("{} {}", bl.tag, t!(bl.instrument))).font(style::prop(11.0)));
                ui.label(RichText::new(tf!("{} experiments", bl.experiments)).font(style::mono(10.5)).color(p.ink2));
                if ui.small_button(if bl.shutter { "CLOSE" } else { "OPEN" }).clicked() {
                    u(st, UtilCommand::SnsShutter(i, !bl.shutter));
                }
                ui.end_row();
            }
        });
    });
}
