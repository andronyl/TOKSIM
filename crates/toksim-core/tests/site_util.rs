//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Site utilities: electrical network, cryoplant, tritium, isotopes, services,
//! environment, emergency organisation, events and operations.
use toksim_core::config::resolve;
use toksim_core::engine::info::Role;
use toksim_core::engine::{Command, Engine, Phase};
use toksim_core::plant::magnets::TfState;
use toksim_core::site::cryo::{CompState, CryoFault, CryoPriority};
use toksim_core::site::elec::{FeederId, GovMode};
use toksim_core::site::env::{SampleKind, SourceId, chi_q};
use toksim_core::site::events::SiteEvent;
use toksim_core::site::isotopes::{IsoFault, Position};
use toksim_core::site::services::{Area, SiteFireLoc};
use toksim_core::site::tritium::TritFault;
use toksim_core::site::uview::UtilView;
use toksim_core::site::{Desk, Operator, Site, SiteCommand, UtilCommand};
use toksim_core::smr::TurbineState;

fn site() -> Site {
    Site::new(Engine::new(resolve("large-sc-tokamak").unwrap(), 1, false), 1)
}

fn op(desk: Desk, role: Role) -> Operator {
    Operator { name: "t".into(), role, desk, team: "blue".into() }
}

fn util(s: &mut Site, c: UtilCommand) -> String {
    s.command(SiteCommand::Util(c.clone()), &op(Desk::Instructor, Role::Instructor)).unwrap_or_else(|e| panic!("{c:?}: {e}"))
}

fn finite(v: &UtilView) -> bool {
    let j = serde_json::to_value(v).unwrap();
    fn walk(x: &serde_json::Value) -> bool {
        match x {
            serde_json::Value::Number(n) => n.as_f64().is_some_and(f64::is_finite),
            serde_json::Value::Array(a) => a.iter().all(walk),
            serde_json::Value::Object(o) => o.values().all(walk),
            _ => true,
        }
    }
    walk(&j)
}

fn pulse(s: &mut Site, max: f64) {
    s.tok.command(Command::TfEnergise).ok();
    let t0 = s.t();
    while s.t() - t0 < max {
        s.advance(1.0);
        if s.tok.mag.tf_state == TfState::AtField && s.tok.phase == Phase::Idle && s.tok.pulses.is_empty() {
            s.tok.start_pulse().unwrap();
        }
        if !s.tok.pulses.is_empty() && matches!(s.tok.phase, Phase::Dwell | Phase::Idle) {
            break;
        }
    }
}

#[test]
fn site_steady_state_is_quiet_and_balanced() {
    let mut s = site();
    s.advance(3.0 * 3600.0);
    let u = &s.u;
    println!("load {:.1} import {:.1} smr {:.1} f {:.3}", u.elec.p_load, u.elec.p_import, u.elec.p_smr, u.elec.f_filt);
    println!("alarms {:?}", u.alarms.alarms.keys().collect::<Vec<_>>());
    assert!((u.elec.f_filt - 50.0).abs() < 0.05);
    assert!(u.elec.p_load > 80.0 && u.elec.p_load < 200.0);
    assert!(u.elec.p_smr > 45.0, "SBR-1 on line at full output");
    assert!(u.elec.p_import > 0.0, "site imports from the grid");
    assert!(u.cryo.capacity >= u.cryo.demand_col + u.cryo.demand_tok, "cryoplant keeps up");
    assert!(s.col.sectors.iter().all(|x| x.temp < 2.0));
    assert!(u.trit.muf_g.abs() < 2.0, "MUF {}", u.trit.muf_g);
    assert!(u.env.max_gamma < 0.2);
    assert_eq!(u.ecc.recommended, 0);
    assert!(u.alarms.alarms.is_empty(), "standing site alarms {:?}", u.alarms.alarms.keys().collect::<Vec<_>>());
    assert!(!s.tok.alarms.alarms.contains_key("CRYO-COMP"), "the site cryoplant share is not a tokamak compressor fault");
    assert!(finite(&u.v));
}

#[test]
fn site_round_trips_through_json() {
    let mut s = site();
    s.advance(120.0);
    util(&mut s, UtilCommand::CompStop(3));
    let js = serde_json::to_string(&s).unwrap();
    let mut b: Site = serde_json::from_str(&js).unwrap();
    b.post_load();
    assert_eq!(b.u.cryo.comps[3].state, CompState::Stopped);
    assert!(!b.u.alarms.defs.is_empty());
    s.advance(30.0);
    b.advance(30.0);
    assert!((s.u.elec.p_load - b.u.elec.p_load).abs() < 1.0);
    assert!((s.smr.p_e - b.smr.p_e).abs() < 0.5);
}

#[test]
fn grid_loss_islands_the_site_on_smr1_and_resynchronises() {
    let mut s = site();
    s.advance(60.0);
    s.command(SiteCommand::SiteGridLoss, &op(Desk::Instructor, Role::Instructor)).unwrap();
    s.advance(120.0);
    let e = &s.u.elec;
    println!("island {} dead {} f {:.3} load {:.1} smr {:.1} ufls {}", e.island, e.dead, e.f_filt, e.p_load, s.smr.p_e, e.ufls_done);
    assert!(e.island && !e.dead, "islanded");
    assert!((e.f_filt - 50.0).abs() < 0.3, "frequency held: {}", e.f_filt);
    assert_eq!(s.smr.turbine, TurbineState::Online);
    assert!(!s.smr.tripped);
    assert!(!s.col.v.grid, "collider shed");
    assert!(s.u.cryo.powered && s.u.trit.powered && s.u.svc.powered, "essential site services kept");
    // grid back: resynchronise
    s.command(SiteCommand::SiteGridRestore, &op(Desk::Instructor, Role::Instructor)).unwrap();
    s.advance(10.0);
    let r = s.command(SiteCommand::Util(UtilCommand::CloseGrid), &op(Desk::Utilities, Role::Supervisor));
    assert!(r.is_ok(), "{r:?}");
    s.advance(10.0);
    assert!(!s.u.elec.island && s.u.elec.connected());
    s.command(SiteCommand::Util(UtilCommand::Feeder(FeederId::ColMagnets, true)), &op(Desk::Utilities, Role::Operator)).unwrap();
    s.advance(10.0);
    assert!(s.col.grid);
}

#[test]
fn island_with_too_much_load_collapses() {
    let mut s = site();
    s.advance(60.0);
    for f in FeederId::ALL {
        util(&mut s, UtilCommand::ShedOnIsland(f, false));
        util(&mut s, UtilCommand::UflsStage(f, 0));
    }
    s.command(SiteCommand::SiteGridLoss, &op(Desk::Instructor, Role::Instructor)).unwrap();
    s.advance(60.0);
    println!("{:?}", s.u.log.entries.iter().rev().take(4).map(|e| e.text.clone()).collect::<Vec<_>>());
    assert!(s.u.elec.dead, "island collapsed");
    assert!(s.u.elec.collapses >= 1);
    assert_eq!(s.smr.turbine, TurbineState::Tripped);
    assert!(!s.tok.elec.class4);
}

#[test]
fn ufls_saves_an_overloaded_island() {
    let mut s = site();
    s.advance(60.0);
    // nothing pre-selected, but the UFLS stages are in service
    for f in FeederId::ALL {
        util(&mut s, UtilCommand::ShedOnIsland(f, false));
    }
    s.command(SiteCommand::SiteGridLoss, &op(Desk::Instructor, Role::Instructor)).unwrap();
    s.advance(120.0);
    println!("ufls {} f {:.2} dead {}", s.u.elec.ufls_done, s.u.elec.f_filt, s.u.elec.dead);
    assert!(s.u.elec.ufls_done >= 1, "UFLS operated");
    assert!(!s.u.elec.dead, "island survived on UFLS");
}

#[test]
fn flywheel_buffers_pulses_and_without_it_smr1_trips() {
    let mut s = site();
    s.advance(30.0);
    pulse(&mut s, 900.0);
    assert!(!s.tok.pulses.is_empty());
    assert_eq!(s.smr.turbine, TurbineState::Online, "SBR-1 rides through a buffered pulse");
    assert_eq!(s.u.elec.smr_gen_trips, 0);

    let mut s = site();
    s.advance(30.0);
    util(&mut s, UtilCommand::FlywheelFail);
    pulse(&mut s, 900.0);
    assert!(s.u.elec.smr_gen_trips >= 1, "unbuffered pulse trips SBR-1 on RoCoF");
    assert!(s.smr.tripped, "reactor trip follows the turbine trip");

    // mitigated: governor blocked, RoCoF relay raised under a temporary modification
    let mut s = site();
    s.advance(30.0);
    util(&mut s, UtilCommand::FlywheelFail);
    util(&mut s, UtilCommand::Governor(GovMode::Blocked));
    util(&mut s, UtilCommand::RocofSetting(1.3));
    pulse(&mut s, 900.0);
    assert_eq!(s.u.elec.smr_gen_trips, 0);
    assert_eq!(s.smr.turbine, TurbineState::Online);
}

#[test]
fn load_following_tracks_site_demand() {
    let mut s = site();
    s.advance(30.0);
    util(&mut s, UtilCommand::ImportSetpoint(90.0));
    util(&mut s, UtilCommand::Dispatch(toksim_core::site::elec::Dispatch::LoadFollow));
    s.advance(1800.0);
    let want = (s.u.elec.p_load - 90.0).clamp(15.0, 50.0);
    println!(
        "load {:.1} smr {:.1} want {:.1} flow {:.2} aprm {:.1} bp {:.2} trip {} fo {} turb {:?} p {:.2}",
        s.u.elec.p_load,
        s.smr.p_e,
        want,
        s.smr.flow,
        s.smr.aprm(),
        s.smr.bp_pos,
        s.smr.tripped,
        s.smr.first_out,
        s.smr.turbine,
        s.smr.p
    );
    assert!((s.smr.p_e - want).abs() < 4.0);
    assert!(!s.smr.tripped);
}

#[test]
fn cryoplant_deficit_forces_a_choice() {
    let mut s = site();
    s.tok.command(Command::TfEnergise).unwrap();
    s.advance(120.0);
    util(&mut s, UtilCommand::DewarSupport(false));
    util(&mut s, UtilCommand::CompStop(2));
    util(&mut s, UtilCommand::CompStop(3));
    util(&mut s, UtilCommand::CryoPriority(CryoPriority::Tokamak));
    s.advance(1200.0);
    println!(
        "cap {:.0} dcol {:.0} dtok {:.0} sector T {:.2} tf {:.2}",
        s.u.cryo.capacity, s.u.cryo.demand_col, s.u.cryo.demand_tok, s.col.sectors[0].temp, s.tok.mag.tf_temp
    );
    assert!(s.u.cryo.capacity < s.u.cryo.demand_col + s.u.cryo.demand_tok);
    assert!(s.col.sectors.iter().any(|x| x.temp > 2.0), "collider warms when the tokamak is protected");
    assert!(s.tok.mag.tf_temp < 4.7, "tokamak protected");
    assert!(s.u.alarms.alarms.contains_key("CRYO-DEFICIT"));
}

#[test]
fn cryoplant_faults_stay_finite() {
    for f in CryoFault::ALL {
        let mut s = site();
        s.advance(10.0);
        util(&mut s, UtilCommand::CryoFault(f));
        s.advance(3.0 * 3600.0);
        assert!(finite(&s.u.v), "{f:?}");
        println!("{f:?}: cap {:.0} contam {:.2} circuit {:.0} o2 {:.1}", s.u.cryo.capacity, s.u.cryo.contamination, s.u.cryo.circuit_kg, s.u.cryo.hall_o2);
    }
    let mut s = site();
    util(&mut s, UtilCommand::CryoFault(CryoFault::HeliumLeak));
    s.advance(600.0);
    assert!(s.u.cryo.hall_o2 < 20.5);
    util(&mut s, UtilCommand::CryoFault(CryoFault::CompressorTrip));
    s.advance(5.0);
    assert!(s.u.alarms.alarms.contains_key("CRYO-COMP-TRIP"));
}

#[test]
fn tritium_leak_detected_isolated_and_accounted() {
    let mut s = site();
    s.advance(60.0);
    util(&mut s, UtilCommand::TritFault(TritFault::BedLeak));
    s.advance(1800.0);
    let dac = s.u.trit.room_dac();
    println!("room {:.3} g, {:.2} DAC, stack {:.2e} g/s", s.u.trit.room_g, dac, s.u.trit.stack_g_s);
    assert!(s.u.trit.room_g > 0.0);
    s.command(SiteCommand::Util(UtilCommand::IsolateBed(1)), &op(Desk::Utilities, Role::Operator)).unwrap();
    s.advance(3600.0);
    assert!(!s.u.trit.has(TritFault::BedLeak));
    assert!(s.u.trit.muf_g.abs() < 3.0, "recovered by the ADS: MUF {}", s.u.trit.muf_g);
    // permeation: invisible except in the balance
    let mut s = site();
    util(&mut s, UtilCommand::TritFault(TritFault::Permeation));
    s.advance(14.0 * 3600.0);
    println!("MUF after permeation {:.2}", s.u.trit.muf_g);
    assert!(s.u.trit.muf_g > 5.0);
    assert!(s.u.alarms.alarms.contains_key("TRIT-MUF"));
    for f in TritFault::ALL {
        let mut s = site();
        util(&mut s, UtilCommand::TritFault(f));
        s.advance(3600.0);
        assert!(finite(&s.u.v), "{f:?}");
    }
}

#[test]
fn lsc_is_fuelled_from_the_site_beds() {
    let mut s = site();
    s.tok.trit.storage = 1000.0;
    let beds = s.u.trit.bed_total();
    s.advance(1800.0);
    assert!(s.tok.trit.storage > 1050.0, "supply line tops up the LSC: {}", s.tok.trit.storage);
    assert!(s.u.trit.bed_total() < beds);
}

#[test]
fn isotopes_are_produced_decay_corrected_and_targets_can_fail() {
    let mut s = site();
    s.command(SiteCommand::Util(UtilCommand::IsoLoad(0, toksim_core::site::isotopes::Product::Mo99)), &op(Desk::Smr, Role::Operator)).unwrap();
    s.advance(48.0 * 3600.0);
    let x = s.u.iso.targets.iter().find(|x| x.pos == Position::Core(0)).unwrap();
    println!("Mo-99 after 48 h: {:.0} GBq", x.gbq);
    assert!(x.gbq > 3000.0 && x.gbq < 16000.0);
    s.command(SiteCommand::Util(UtilCommand::IsoUnload(0)), &op(Desk::Smr, Role::Operator)).unwrap();
    s.advance(20.0 * 3600.0);
    let shipped = s.u.iso.targets.iter().find(|x| x.pos == Position::Shipped).expect("shipped");
    assert!(shipped.delivered_gbq < shipped.eoi_gbq, "decay-corrected");
    assert!(s.u.iso.revenue > 0.0);
    // failure in core raises SBR-1 coolant activity
    s.command(SiteCommand::Util(UtilCommand::IsoLoad(1, toksim_core::site::isotopes::Product::Lu177)), &op(Desk::Smr, Role::Operator)).unwrap();
    s.advance(24.0 * 3600.0);
    let before = s.smr.ext_activity;
    util(&mut s, UtilCommand::IsoFault(IsoFault::TargetFailure));
    s.advance(10.0);
    assert!(s.smr.ext_activity > before + 1.0);
    util(&mut s, UtilCommand::IsoFault(IsoFault::HandlingIncident));
    s.advance(10.0);
    assert!(s.u.iso.hotcell_decon > 0.0);
    assert!(finite(&s.u.v));
}

#[test]
fn heatwave_derates_smr1_and_the_cryoplant() {
    let mut s = site();
    // August
    s.tok.plant_time += 200.0 * 86400.0;
    s.advance(3600.0);
    let pe = s.smr.p_e;
    util(&mut s, UtilCommand::Event(SiteEvent::Heatwave(true)));
    s.advance(8.0 * 3600.0);
    println!("ambient {:.1} cw {:.1} smr {:.1} -> {:.1} cryo cap {:.0}", s.u.svc.weather.temp, s.u.svc.cw_temp, pe, s.smr.p_e, s.u.cryo.capacity);
    assert!(s.u.svc.cw_temp > 26.0);
    assert!(s.smr.p_e < pe - 1.0, "SBR-1 output falls with warm cooling water");
    // legionella grows without biocide in warm water
    util(&mut s, UtilCommand::Biocide(false));
    s.advance(24.0 * 3600.0);
    assert!(s.u.svc.legionella > 200.0);
}

#[test]
fn plume_model_and_monitors() {
    // downwind beats crosswind, and nothing upwind
    let down = chi_q(0.0, -1000.0, 0.0, 0.0, 50.0, 5.0, 0.0, 3);
    let cross = chi_q(400.0, -1000.0, 0.0, 0.0, 50.0, 5.0, 0.0, 3);
    let up = chi_q(0.0, 1000.0, 0.0, 0.0, 50.0, 5.0, 0.0, 3);
    assert!(down > cross && cross > 0.0 && up == 0.0);
    // a stable night-time plume stays more concentrated far out
    let f = chi_q(0.0, -3000.0, 0.0, 0.0, 50.0, 2.0, 0.0, 5);
    let a = chi_q(0.0, -3000.0, 0.0, 0.0, 50.0, 2.0, 0.0, 0);
    assert!(f > a);
    // a tritium release reaches the downwind fence monitor
    let mut s = site();
    s.u.env.met.dir = 270.0;
    s.u.env.met.dir_target = 270.0;
    util(&mut s, UtilCommand::TritFault(TritFault::AdsFanFail));
    util(&mut s, UtilCommand::TritFault(TritFault::BedLeak));
    s.advance(3600.0);
    let k = s.u.env.downwind_monitor(SourceId::TritiumStack);
    let m = &s.u.env.monitors[k];
    println!("downwind {} air_t {:.2e} Bq/m3, release {:.2e} Bq/s", m.tag, m.air_t, s.u.env.release(SourceId::TritiumStack).tritium);
    assert!(m.air_t > 0.0);
    assert!(m.x > 0.0, "plume goes east with a west wind");
    let r = util(&mut s, UtilCommand::TakeSample(SampleKind::Water, k));
    assert!(r.contains("result in"));
    s.advance(7.0 * 3600.0);
    assert!(s.u.env.samples.iter().any(|x| x.kind == SampleKind::Water && x.value.is_some()));
}

#[test]
fn emergency_control_centre() {
    let mut s = site();
    let ss = op(Desk::Supervisor, Role::Supervisor);
    assert!(s.command(SiteCommand::Util(UtilCommand::Declare(2)), &op(Desk::Utilities, Role::Supervisor)).is_err(), "only the supervisor desk classifies");
    s.command(SiteCommand::Util(UtilCommand::Declare(2)), &ss).unwrap();
    assert!(s.u.ecc.checklist.len() >= 6);
    s.command(SiteCommand::Util(UtilCommand::Muster(1)), &ss).unwrap();
    s.command(SiteCommand::Util(UtilCommand::Check(toksim_core::site::ecc::EccTask::Regulator)), &ss).unwrap();
    s.advance(20.0 * 60.0);
    assert!(s.u.ecc.muster.accounted > 0);
    assert!(s.u.ecc.overdue(s.t()) > 0, "the items not done are overdue");
    assert!(s.u.alarms.alarms.contains_key("ECC-OVERDUE"));
}

#[test]
fn earthquake_trips_the_site() {
    let mut s = site();
    s.advance(60.0);
    util(&mut s, UtilCommand::Event(SiteEvent::Earthquake(0.18)));
    s.advance(30.0);
    assert!(s.smr.tripped, "seismic reactor trip");
    assert_eq!(s.u.cryo.running(), 0, "compressors tripped");
    assert!(s.u.alarms.alarms.contains_key("SEISMIC"));
    assert!(!s.u.elec.grid_avail, "switchyard damaged");
    assert!(s.u.ecc.recommended >= 1);
    s.advance(3.0 * 3600.0);
    assert!(s.u.elec.grid_avail, "repaired");
    assert!(finite(&s.u.v));
}

#[test]
fn storms_cyber_floods_and_fires() {
    let mut s = site();
    util(&mut s, UtilCommand::Event(SiteEvent::Storm(30.0)));
    s.advance(1900.0);
    assert!(s.u.events.strikes >= 3);
    assert!(s.u.events.storm <= 0.0);
    // SCADA outage blocks remote control at that desk
    util(&mut s, UtilCommand::Event(SiteEvent::Cyber(Desk::Utilities)));
    let uo = op(Desk::Utilities, Role::Engineer);
    assert!(s.command(SiteCommand::Util(UtilCommand::CompStart(3)), &uo).is_err());
    assert!(s.command(SiteCommand::Util(UtilCommand::ScadaRestore(Desk::Utilities)), &uo).is_err(), "forensics first");
    s.advance(610.0);
    s.command(SiteCommand::Util(UtilCommand::ScadaRestore(Desk::Utilities)), &uo).unwrap();
    // flood with failed pumps reaches the SBR-1 AFW pumps
    util(&mut s, UtilCommand::PumpFail(Area::SmrBasement));
    util(&mut s, UtilCommand::Event(SiteEvent::Flood(true)));
    s.advance(3600.0);
    assert!(s.smr.faults.contains(&toksim_core::smr::SmrMalfunction::HpcfFail));
    // a site fire: the brigade attends and puts it out
    util(&mut s, UtilCommand::SiteFire(SiteFireLoc::WasteStore));
    s.advance(40.0 * 60.0);
    assert!(s.u.svc.brigade_calls >= 1);
    assert_eq!(s.u.svc.active_fires(), 0);
    assert!(finite(&s.u.v));
}

#[test]
fn every_site_event_is_finite() {
    for ev in SiteEvent::menu() {
        let mut s = site();
        s.advance(10.0);
        util(&mut s, UtilCommand::Event(ev));
        s.advance(2.0 * 3600.0);
        assert!(finite(&s.u.v), "{ev:?}");
        assert!(s.smr.p_e.is_finite() && s.tok.v.ip.is_finite());
    }
}

#[test]
fn maintenance_plan_handover_and_schedule() {
    let mut s = site();
    let ss = op(Desk::Supervisor, Role::Supervisor);
    s.advance(10.0);
    s.command(SiteCommand::Util(UtilCommand::PlanJob(0)), &ss).unwrap();
    let id = s.u.ops.jobs[0].id;
    assert!(s.command(SiteCommand::Util(UtilCommand::ReleaseJob(id)), &ss).is_err(), "KY first");
    use toksim_core::site::practice::Hazard;
    s.command(SiteCommand::Util(UtilCommand::Ky(id, vec![Hazard::Pinch, Hazard::HeavyLift, Hazard::Electrical], "lock out the MG, sling checked".into())), &ss)
        .unwrap();
    s.command(SiteCommand::Util(UtilCommand::ReleaseJob(id)), &ss).unwrap();
    s.advance(600.0);
    assert_eq!(s.u.ops.jobs[0].state, toksim_core::plant::maintenance::WoState::Released, "waits for the flywheel to be released");
    s.command(SiteCommand::Util(UtilCommand::FlywheelService(false)), &ss).unwrap();
    s.advance(3.0 * 3600.0);
    assert_eq!(s.u.ops.jobs[0].state, toksim_core::plant::maintenance::WoState::Completed);
    // handover
    s.command(SiteCommand::Util(UtilCommand::Handover("flywheel back after the bearing check".into())), &op(Desk::Smr, Role::Operator)).unwrap();
    let h = s.u.ops.handovers.last().unwrap();
    assert!(h.text.contains("SBR-1") && h.text.contains("flywheel back"));
    assert_eq!(h.team, "blue");
    // schedule and budget
    assert!(!s.u.ops.blocks.is_empty());
    assert!(s.u.ops.budget.staff > 0.0);
    assert!(s.u.elec.cost_eur > 0.0);
}

#[test]
fn smr1_burns_up_and_stays_critical() {
    let mut s = site();
    let bu0 = s.smr.fuel.burnup;
    s.advance(2.0 * 3600.0);
    assert!(s.smr.fuel.burnup > bu0);
    assert_eq!(s.smr.boron, 0.0);
    assert!(!s.smr.tripped && s.smr.kin.n > 0.9);
}

#[test]
fn spallation_source_runs_shares_the_injector_and_protects_itself() {
    use toksim_core::collider::ColCommand;
    use toksim_core::site::sns::SnsFault;
    let mut s = site();
    s.advance(600.0);
    let n = &s.u.sns;
    println!("HSN-1 {:.2} MW target {:.0} C moderator {:.1} K", n.p_beam, n.target_t, n.moderator_t);
    assert!(n.p_beam > 0.7 && n.beam_on);
    assert!(n.target_t < 140.0 && n.moderator_t < 22.0);
    assert!(n.beamlines.iter().all(|b| b.counts > 0.0), "every instrument counting");
    assert!(s.u.cryo.alloc_sns >= s.u.cryo.demand_sns - 0.01, "moderator refrigeration served first");
    assert!(s.u.elec.feeder(FeederId::Sns).load > 5.0);
    // a collider fill takes the injector: HSN-1 pauses, then comes back
    s.command(SiteCommand::Col(ColCommand::Inject), &op(Desk::Collider, Role::Supervisor)).unwrap();
    s.advance(30.0);
    assert!(s.u.sns.injector_busy && s.u.sns.p_beam < 0.05, "beam to the collider");
    for _ in 0..90 {
        s.advance(10.0);
        if !s.u.sns.injector_busy {
            break;
        }
    }
    s.advance(120.0);
    assert!(s.u.sns.p_beam > 0.5, "HSN-1 back after the fill: {}", s.u.sns.p_beam);
    // cold moderator without refrigeration trips the beam
    util(&mut s, UtilCommand::SnsFault(SnsFault::ModeratorRefrigerator));
    s.advance(900.0);
    assert!(!s.u.sns.beam_on && s.u.sns.trip_reason.contains("moderator"), "{}", s.u.sns.trip_reason);
    assert!(s.u.alarms.alarms.contains_key("SNS-TRIP"));
    // hall access is interlocked
    let c = op(Desk::Collider, Role::Supervisor);
    util(&mut s, UtilCommand::ClearSiteFaults);
    s.advance(1200.0);
    s.command(SiteCommand::Util(UtilCommand::SnsBeam(true)), &c).unwrap();
    assert!(s.command(SiteCommand::Util(UtilCommand::SnsHall(true)), &c).is_err(), "no access with beam on");
    assert!(finite(&s.u.v));
}

#[test]
fn spallation_faults_and_target_leak() {
    use toksim_core::site::sns::SnsFault;
    for f in SnsFault::ALL {
        let mut s = site();
        s.advance(60.0);
        util(&mut s, UtilCommand::SnsFault(f));
        s.advance(1800.0);
        assert!(finite(&s.u.v), "{f:?}");
    }
    let mut s = site();
    s.u.env.met.dir = 315.0;
    s.u.env.met.dir_target = 315.0;
    util(&mut s, UtilCommand::SnsFault(SnsFault::TargetLeak));
    s.advance(2.0 * 3600.0);
    println!("water {:.0} GBq release {:.2e} Bq/s", s.u.sns.water_gbq, s.u.sns.release_bq_s);
    assert!(s.u.sns.water_gbq > 500.0);
    assert!(s.u.env.release(SourceId::SnsStack).tritium > 0.0);
    // target cooling trip
    let mut s = site();
    s.advance(60.0);
    util(&mut s, UtilCommand::SnsFault(SnsFault::TargetCoolingTrip));
    s.advance(60.0);
    assert!(!s.u.sns.beam_on);
}
