//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Training and challenge scenarios: every one sets up, runs and scores, and
//! scripted operators can pass the ones with a known correct response.
use toksim_core::collider::BeamMode;
use toksim_core::engine::info::Role;
use toksim_core::engine::{Command, Phase};
use toksim_core::scenario::{self, Kind, ScenarioRun};
use toksim_core::site::{Desk, Operator, Site, SiteCommand};
use toksim_core::smr::{ModeSwitch, PortTarget, PortableKind, RhrMode, SmrCommand, TurbineState, ValveMode};

fn op() -> Operator {
    Operator { name: "trainee".into(), role: Role::Supervisor, desk: Desk::Supervisor, team: String::new() }
}

fn smr(s: &mut Site, c: SmrCommand) {
    s.command(SiteCommand::Smr(c.clone()), &op()).unwrap_or_else(|e| panic!("{c:?}: {e}"));
}

fn run(s: &Site) -> &ScenarioRun {
    s.scenario.as_ref().unwrap()
}

fn report(s: &Site) {
    let r = s.scenario.as_ref().unwrap();
    let d = r.def().unwrap();
    let sc = r.score();
    println!("{} step {}/{} score {}/{} {} failed {:?}", d.id, r.step, d.steps.len(), sc.points, sc.max, sc.grade, r.failed);
    for (i, o) in d.objectives.iter().enumerate() {
        println!("   {:?} {:?} {}", r.objective_ok(i), r.obj[i], o.text);
    }
    for (t, e) in &r.events {
        println!("   {t:7.0} {e}");
    }
}

fn finish(s: &mut Site) {
    let mut r = s.scenario.take().unwrap();
    r.abandon(s);
    s.scenario = Some(r);
}

#[test]
fn every_scenario_sets_up_and_scores() {
    assert!(scenario::scenarios().len() >= 10);
    for d in scenario::scenarios() {
        let t = std::time::Instant::now();
        let mut s = scenario::start(d.id, 7).unwrap();
        let setup = t.elapsed();
        s.advance(60.0);
        let r = run(&s);
        assert_eq!(r.id, d.id);
        assert!(r.last_eval >= 58.0, "{} not evaluated: {}", d.id, r.last_eval);
        if d.kind == Kind::Training {
            assert!(!d.steps.is_empty());
        }
        // round trip through JSON (saved plant and multiplayer mirror)
        let js = serde_json::to_string(&s).unwrap();
        let back: Site = serde_json::from_str(&js).unwrap();
        let (a, b) = (back.scenario.as_ref().unwrap(), s.scenario.as_ref().unwrap());
        assert_eq!((&a.id, a.step, a.events.len(), a.obj.len()), (&b.id, b.step, b.events.len(), b.obj.len()));
        finish(&mut s);
        report(&s);
        let sc = run(&s).score();
        assert!(sc.max == 100, "{} objectives sum to {}", d.id, sc.max);
        println!("  setup {setup:?}");
    }
}

#[test]
fn setups_reach_their_start_conditions() {
    let s = scenario::start("C5-HCR-ACCESS", 1).unwrap();
    assert!(s.col.v.breach || s.col.mode == BeamMode::StableBeams, "collider at {:?}", s.col.mode);
    let s = scenario::start("C6-LSC-FLOW", 1).unwrap();
    assert!(matches!(s.tok.phase, Phase::FlatTop | Phase::RampDown), "tokamak at {:?}", s.tok.phase);
    let s = scenario::start("T4-SBR-STARTUP", 1).unwrap();
    assert!(s.smr.mode == ModeSwitch::Startup && s.smr.aprm() < 5.0 && !s.smr.tripped);
    let s = scenario::start("C10-SBR-MELT", 1).unwrap();
    assert!(s.smr.sa.core_damage >= 0.03 && s.smr.sa.samg, "melt in progress at hand-over");
    assert!((s.smr.t - s.tok.t).abs() < 1.0);
}

#[test]
fn tokamak_loss_of_flow_needs_a_manual_shutdown() {
    let mut s = scenario::start("C6-LSC-FLOW", 6).unwrap();
    s.advance(3.0);
    s.command(SiteCommand::Tok(Command::FastShutdown), &op()).unwrap();
    s.advance(600.0);
    report(&s);
    let r = run(&s);
    assert!(r.is_finished());
    assert!(r.objective_ok(0) == Some(true), "shutdown objective");
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

#[test]
fn first_pulse_training_completes() {
    let mut s = scenario::start("T1-LSC-PULSE", 2).unwrap();
    s.command(SiteCommand::Tok(Command::TfEnergise), &op()).unwrap();
    let mut stopped = false;
    for _ in 0..1700 {
        s.advance(1.0);
        if s.tok.mag.tf_state == toksim_core::plant::magnets::TfState::AtField && s.tok.phase == Phase::Idle && s.tok.pulses.is_empty() {
            let _ = s.command(SiteCommand::Tok(Command::StartPulse), &op());
        }
        if !stopped && s.tok.phase == Phase::FlatTop && s.tok.phase_t > 65.0 {
            s.command(SiteCommand::Tok(Command::SoftStop), &op()).unwrap();
            stopped = true;
        }
        if run(&s).is_finished() {
            break;
        }
    }
    report(&s);
    let r = run(&s);
    assert!(r.is_finished(), "step {}", r.step);
    assert_eq!(r.score().grade, 'A');
}

// ============================================================ site-wide scenarios

fn util(s: &mut Site, c: toksim_core::site::UtilCommand) -> toksim_core::error::CmdResult {
    s.command(SiteCommand::Util(c), &op())
}

fn eng() -> Operator {
    Operator { name: "engineer".into(), role: Role::Engineer, desk: Desk::Utilities, team: String::new() }
}

fn elapsed(s: &Site) -> f64 {
    s.t() - run(s).t0
}

fn run_to_end(s: &mut Site) {
    while !run(s).is_finished() {
        s.advance(10.0);
    }
}

#[test]
fn flywheel_failed_pulse_can_be_passed() {
    use toksim_core::site::UtilCommand as U;
    let mut s = scenario::start("S1-FLYWHEEL", 11).unwrap();
    s.command(SiteCommand::Util(U::Governor(toksim_core::site::elec::GovMode::Blocked)), &eng()).unwrap();
    s.command(SiteCommand::Util(U::RocofSetting(1.3)), &eng()).unwrap();
    s.command(SiteCommand::Tok(Command::StartPulse), &op()).unwrap();
    run_to_end(&mut s);
    report(&s);
    let r = run(&s);
    assert!(r.objective_ok(0) == Some(true) && r.objective_ok(1) == Some(true), "pulse done, SBR-1 on line");
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

#[test]
fn flywheel_failed_pulse_without_precautions_loses_smr1() {
    let mut s = scenario::start("S1-FLYWHEEL", 11).unwrap();
    s.command(SiteCommand::Tok(Command::StartPulse), &op()).unwrap();
    run_to_end(&mut s);
    report(&s);
    assert_eq!(run(&s).objective_ok(1), Some(false));
}

#[test]
fn cryoplant_trip_can_be_passed() {
    use toksim_core::site::UtilCommand as U;
    use toksim_core::site::cryo::CompState;
    let mut s = scenario::start("S2-CRYO-TRIP", 12).unwrap();
    s.advance(65.0);
    util(&mut s, U::CryoPriority(toksim_core::site::cryo::CryoPriority::Collider)).unwrap();
    // the TF coils are not needed today: ramp them down to cut the tokamak's load
    s.command(SiteCommand::Tok(Command::TfDeenergise), &op()).ok();
    for _ in 0..120 {
        s.advance(10.0);
        for i in 0..4 {
            match s.u.cryo.comps[i].state {
                CompState::Tripped => {
                    let _ = util(&mut s, U::CompReset(i));
                }
                CompState::Stopped => {
                    let _ = util(&mut s, U::CompStart(i));
                }
                _ => {}
            }
        }
        if elapsed(&s) > 600.0 {
            break;
        }
    }
    println!("cap {:.0} dem {:.0} dewar {:.0} L", s.u.cryo.capacity, s.u.cryo.demand_col + s.u.cryo.demand_tok, s.u.cryo.dewar_l);
    run_to_end(&mut s);
    report(&s);
    let r = run(&s);
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

#[test]
fn tritium_release_with_wind_shift_can_be_passed() {
    use toksim_core::site::UtilCommand as U;
    use toksim_core::site::ecc::ASSEMBLY;
    let mut s = scenario::start("S3-TRITIUM-WIND", 13).unwrap();
    s.advance(20.0);
    s.command(SiteCommand::Util(U::IsolateBed(1)), &eng()).unwrap();
    util(&mut s, U::Declare(1)).unwrap();
    for k in ["pa", "ecc", "regulator"] {
        util(&mut s, U::Check(toksim_core::site::ecc::EccTask::from_key(k).unwrap())).unwrap();
    }
    let mut point = usize::MAX;
    let mut sampled = 0.0;
    while !run(&s).is_finished() {
        // muster point: the one with the least plume on it (from the plume model)
        let best = (0..ASSEMBLY.len())
            .min_by(|a, b| s.u.env.dose_rate_at(ASSEMBLY[*a].1, ASSEMBLY[*a].2).total_cmp(&s.u.env.dose_rate_at(ASSEMBLY[*b].1, ASSEMBLY[*b].2)))
            .unwrap();
        if best != point {
            util(&mut s, U::Muster(best)).unwrap();
            point = best;
        }
        if s.t() - sampled > 1800.0 {
            let k = s.u.env.downwind_monitor(toksim_core::site::env::SourceId::TritiumStack);
            util(&mut s, U::TakeSample(toksim_core::site::env::SampleKind::AirFilter, k)).unwrap();
            sampled = s.t();
        }
        let _ = util(&mut s, U::Check(toksim_core::site::ecc::EccTask::Followup));
        s.advance(20.0);
    }
    report(&s);
    println!("muster dose {:.6} mSv, fence {:.6} mSv", s.u.ecc.muster.dose_msv, s.u.env.max_dose);
    assert!(run(&s).score().grade <= 'B', "{:?}", run(&s).score());
}

#[test]
fn earthquake_can_be_managed() {
    use toksim_core::site::UtilCommand as U;
    use toksim_core::site::ecc::ASSEMBLY;
    let mut s = scenario::start("S4-EARTHQUAKE", 14).unwrap();
    s.advance(70.0);
    assert!(s.u.events.seismic.is_some());
    util(&mut s, U::Declare(1)).unwrap();
    let best = (0..ASSEMBLY.len())
        .min_by(|a, b| s.u.env.dose_rate_at(ASSEMBLY[*a].1, ASSEMBLY[*a].2).total_cmp(&s.u.env.dose_rate_at(ASSEMBLY[*b].1, ASSEMBLY[*b].2)))
        .unwrap();
    util(&mut s, U::Muster(best)).unwrap();
    let _ = s.command(SiteCommand::Util(U::IsolateBed(1)), &eng());
    for k in ["pa", "ecc", "regulator", "followup"] {
        let _ = util(&mut s, U::Check(toksim_core::site::ecc::EccTask::from_key(k).unwrap()));
    }
    // SBR-1: mode switch to SHUTDOWN after the seismic scram; RCIC and the diesels look after the core
    let _ = s.command(SiteCommand::Smr(SmrCommand::Mode(ModeSwitch::Shutdown)), &op());
    s.advance(600.0);
    run_to_end(&mut s);
    report(&s);
    assert!(run(&s).score().grade <= 'B', "{:?}", run(&s).score());
}

#[test]
fn heatwave_peak_can_be_passed() {
    use toksim_core::site::UtilCommand as U;
    let mut s = scenario::start("S5-HEATWAVE", 15).unwrap();
    s.advance(5.0);
    util(&mut s, U::TowerFans(3, true)).unwrap();
    while !run(&s).is_finished() {
        s.advance(30.0);
        // back off SBR-1 if the cooling water gets near the condenser limit
        // a BWR cuts power with recirculation flow (the bypass would still load the condenser)
        if s.u.svc.cw_temp > 34.5 && s.smr.flow > 0.55 {
            for i in 0..2 {
                let d = (s.smr.recirc[i].demand - 0.03).max(0.5);
                s.command(SiteCommand::Smr(toksim_core::smr::SmrCommand::RecircSpeed(i, d)), &op()).unwrap();
            }
        }
        if s.u.svc.legionella > 500.0 {
            let _ = util(&mut s, U::Biocide(true));
        }
    }
    report(&s);
    println!("cw {:.1} C, SBR-1 {:.1} MWe", s.u.svc.cw_temp, s.smr.p_e);
    assert!(run(&s).score().grade <= 'B', "{:?}", run(&s).score());
}

#[test]
fn heatwave_ignored_trips_smr1() {
    let mut s = scenario::start("S5-HEATWAVE", 15).unwrap();
    run_to_end(&mut s);
    report(&s);
    println!("cw {:.1} C", s.u.svc.cw_temp);
    assert_eq!(run(&s).objective_ok(1), Some(false), "SBR-1 lost on condenser vacuum");
}

#[test]
fn island_recovery_can_be_passed() {
    use toksim_core::site::UtilCommand as U;
    use toksim_core::site::elec::FeederId;
    let mut s = scenario::start("S6-ISLAND", 16).unwrap();
    assert!(s.u.elec.island, "islanded at start");
    util(&mut s, U::Feeder(FeederId::Offices, false)).unwrap();
    util(&mut s, U::Feeder(FeederId::Isotopes, false)).unwrap();
    let mut resynced = false;
    while !run(&s).is_finished() {
        s.advance(5.0);
        if s.u.elec.island && s.u.elec.f_filt < 49.85 && s.u.cryo.running() > 2 {
            let _ = util(&mut s, U::CompStop(3));
        }
        if !resynced && s.u.elec.grid_avail && s.u.elec.island && (s.u.elec.f_filt - 50.0).abs() < 0.1 && util(&mut s, U::CloseGrid).is_ok() {
            resynced = true;
        }
        if resynced {
            for f in FeederId::ALL {
                if !s.u.elec.feeder(f).closed {
                    let _ = util(&mut s, U::Feeder(f, true));
                    break;
                }
            }
            if s.u.cryo.comps[3].state == toksim_core::site::cryo::CompState::Stopped {
                let _ = util(&mut s, U::CompStart(3));
            }
        }
    }
    report(&s);
    let r = run(&s);
    assert_eq!(r.objective_ok(1), Some(true), "island held");
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

#[test]
fn cryoplant_trip_ignored_loses_points() {
    let mut s = scenario::start("S2-CRYO-TRIP", 12).unwrap();
    run_to_end(&mut s);
    report(&s);
    assert!(run(&s).score().points <= 70, "{:?}", run(&s).score());
}

// ============================================================ SBR-1 (BWR) scenarios

fn smr_eng() -> Operator {
    Operator { name: "sbr-engineer".into(), role: Role::Engineer, desk: Desk::Smr, team: String::new() }
}

fn smr_try(s: &mut Site, c: SmrCommand) -> toksim_core::error::CmdResult {
    s.command(SiteCommand::Smr(c), &smr_eng())
}

#[test]
fn sbr_scram_training_completes() {
    let mut s = scenario::start("T3-SBR-SCRAM", 21).unwrap();
    let mut done_sd = false;
    while !run(&s).is_finished() && elapsed(&s) < 1700.0 {
        s.advance(2.0);
        if s.smr.tripped && !done_sd && s.smr.rods.all_in() {
            smr(&mut s, SmrCommand::Mode(ModeSwitch::Shutdown));
            done_sd = true;
        }
        if s.smr.ann.bell {
            smr(&mut s, SmrCommand::AnnSilence);
            smr(&mut s, SmrCommand::AnnAck);
        }
    }
    finish(&mut s);
    report(&s);
    let r = run(&s);
    assert_eq!(r.step, r.def().unwrap().steps.len(), "all steps");
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

#[test]
fn sbr_startup_training_is_achievable() {
    let mut s = scenario::start("T4-SBR-STARTUP", 22).unwrap();
    smr(&mut s, SmrCommand::TurbineLatch);
    let mut last_rod = 0.0;
    while !run(&s).is_finished() && elapsed(&s) < 3.0 * 3600.0 - 60.0 {
        s.advance(5.0);
        let e = elapsed(&s);
        if s.smr.turbine == TurbineState::Latched && (s.smr.turb_speed - 1500.0).abs() < 5.0 {
            smr(&mut s, SmrCommand::GeneratorSync);
        }
        // rods up to about 12 %, then RUN
        if s.smr.mode == ModeSwitch::Startup && s.smr.aprm() > 6.0 {
            smr(&mut s, SmrCommand::Mode(ModeSwitch::Run));
        }
        if s.smr.turbine == TurbineState::Online {
            let target = (s.smr.load_sp + 0.15).min(29.0);
            if s.smr.p_e > s.smr.load_sp - 1.5 {
                smr(&mut s, SmrCommand::TurbineLoad(target));
            }
        }
        // withdraw on the sequence, slowly, while the reactor makes less steam than the turbine wants
        let want_more = s.smr.mode == ModeSwitch::Startup || s.smr.w_steam.bypass > 0.0 || s.smr.p < 6.95 || s.smr.p_e < s.smr.load_sp - 1.0;
        let short_of_load = s.smr.turbine == TurbineState::Online && s.smr.p_e < s.smr.load_sp - 1.0;
        if (want_more || short_of_load) && e - last_rod > 40.0 && s.smr.v.sur < 0.3 && !in_exclusion(&s) {
            let next = (0..12).find(|&g| s.smr.rods.pos[g] < 48.0 && s.smr.rwm_check(g, s.smr.rods.pos[g] + 2.0).is_ok());
            if let Some(g) = next {
                smr(&mut s, SmrCommand::RodSelect(g));
                if smr_try(&mut s, SmrCommand::RodWithdraw).is_ok() {
                    last_rod = e;
                }
            }
        }
        if s.smr.w_steam.total() > 0.3 * 96.4 && !s.smr.fwc.three_element {
            smr(&mut s, SmrCommand::FwThreeElement(true));
        }
        if s.smr.p_e > 15.0 && !s.smr.fw[1].running {
            smr(&mut s, SmrCommand::FwPump(1, true));
        }
        if s.smr.p_e > 20.0 && s.smr.flow < 0.6 {
            let d = s.smr.flow_demand + 0.02;
            smr(&mut s, SmrCommand::FlowDemand(d));
            smr(&mut s, SmrCommand::RecircSpeed(0, d));
            smr(&mut s, SmrCommand::RecircSpeed(1, d));
        }
    }
    finish(&mut s);
    report(&s);
    println!("pe {:.1} aprm {:.1} flow {:.2} rods {:?}", s.smr.p_e, s.smr.aprm(), s.smr.flow, s.smr.rods.pos);
    let r = run(&s);
    assert_eq!(r.objective_ok(2), Some(true), "no scram");
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

fn in_exclusion(s: &Site) -> bool {
    s.smr.v.stability >= 0.9
}

#[test]
fn stuck_srv_challenge_can_be_passed() {
    let mut s = scenario::start("C1-SBR-SRV", 23).unwrap();
    while elapsed(&s) < 40.0 {
        s.advance(1.0);
    }
    assert!(s.smr.srv.iter().any(|v| v.stuck));
    for i in 0..2 {
        smr(&mut s, SmrCommand::RhrPump(i, true));
        smr(&mut s, SmrCommand::RhrLineup(i, RhrMode::Spc));
    }
    smr(&mut s, SmrCommand::ManualScram);
    s.advance(30.0);
    smr(&mut s, SmrCommand::Mode(ModeSwitch::Shutdown));
    smr(&mut s, SmrCommand::Cooldown(Some(50.0)));
    run_to_end(&mut s);
    report(&s);
    println!("p {:.2} pool {:.1}", s.smr.p, s.smr.cont.pool_t);
    assert!(run(&s).score().grade <= 'B', "{:?}", run(&s).score());
}

#[test]
fn sbo_challenge_can_be_passed() {
    let mut s = scenario::start("C2-SBR-SBO", 24).unwrap();
    s.advance(120.0);
    assert!(!s.smr.elec.bus_1e[0] && !s.smr.elec.bus_1e[1], "SBO");
    smr(&mut s, SmrCommand::LoadShed(true));
    smr(&mut s, SmrCommand::Deploy(PortableKind::PowerTruckSmall, PortTarget::Bus1e));
    smr(&mut s, SmrCommand::Deploy(PortableKind::FireEngine, PortTarget::RpvInjection));
    smr(&mut s, SmrCommand::Mode(ModeSwitch::Shutdown));
    while !run(&s).is_finished() {
        s.advance(30.0);
        // RCIC holds level; restart it if it tripped on high level
        if s.smr.level < 3.6 && !s.smr.eccs.rcic.running {
            let _ = smr_try(&mut s, SmrCommand::Rcic(true));
        }
    }
    report(&s);
    println!("level {:.2} batt {:.2} truck {}", s.smr.level, s.smr.elec.battery, s.smr.elec.truck_kva);
    let r = run(&s);
    assert_eq!(r.objective_ok(3), Some(true), "core stayed covered");
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

#[test]
fn recirc_trip_challenge_can_be_passed() {
    let mut s = scenario::start("C3-SBR-RPT", 25).unwrap();
    while elapsed(&s) < 42.0 {
        s.advance(1.0);
    }
    for g in [11, 10, 9] {
        smr(&mut s, SmrCommand::RodDriveIn(g));
    }
    s.advance(240.0);
    for i in 0..2 {
        smr(&mut s, SmrCommand::RecircReset(i));
        smr(&mut s, SmrCommand::RecircSpeed(i, 0.55));
        smr(&mut s, SmrCommand::RecircPump(i, true));
    }
    run_to_end(&mut s);
    report(&s);
    println!("flow {:.2} aprm {:.1} stability {:.2}", s.smr.flow, s.smr.aprm(), s.smr.v.stability);
    let r = run(&s);
    assert_eq!(r.objective_ok(2), Some(true), "no OPRM scram");
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

#[test]
fn recirc_trip_ignored_ends_in_an_oprm_scram() {
    let mut s = scenario::start("C3-SBR-RPT", 25).unwrap();
    run_to_end(&mut s);
    report(&s);
    assert_eq!(run(&s).objective_ok(2), Some(false));
}

#[test]
fn atws_challenge_can_be_passed() {
    let mut s = scenario::start("C8-SBR-ATWS", 26).unwrap();
    while elapsed(&s) < 40.0 {
        s.advance(1.0);
    }
    assert!(s.smr.tripped && !s.smr.rods.all_in(), "ATWS");
    smr(&mut s, SmrCommand::AdsInhibit(true));
    smr(&mut s, SmrCommand::Slc(0, true));
    smr(&mut s, SmrCommand::Slc(1, true));
    for i in 0..2 {
        smr(&mut s, SmrCommand::FwPump(i, false));
        smr(&mut s, SmrCommand::RhrPump(i, true));
        smr(&mut s, SmrCommand::RhrLineup(i, RhrMode::Spc));
    }
    smr_try(&mut s, SmrCommand::Bypass("sdv_hi".into(), true)).unwrap();
    smr_try(&mut s, SmrCommand::ScramReset).unwrap();
    s.advance(150.0);
    smr(&mut s, SmrCommand::ManualScram);
    s.advance(30.0);
    println!("rods in {} aprm {:.1} boron {:.0}", s.smr.rods.all_in(), s.smr.aprm(), s.smr.boron);
    smr_try(&mut s, SmrCommand::Bypass("sdv_hi".into(), false)).unwrap();
    smr(&mut s, SmrCommand::Mode(ModeSwitch::Shutdown));
    run_to_end(&mut s);
    report(&s);
    println!("pool {:.1} p {:.2}", s.smr.cont.pool_t, s.smr.p);
    assert!(run(&s).score().grade <= 'B', "{:?}", run(&s).score());
}

#[test]
fn loss_of_feedwater_challenge_can_be_passed() {
    let mut s = scenario::start("C9-SBR-LOFW", 27).unwrap();
    while elapsed(&s) < 120.0 {
        s.advance(5.0);
    }
    smr(&mut s, SmrCommand::RcicReset);
    smr(&mut s, SmrCommand::Mode(ModeSwitch::Shutdown));
    while !run(&s).is_finished() {
        s.advance(20.0);
        if s.smr.level < 3.6 && !s.smr.eccs.rcic.running && !s.smr.eccs.rcic.tripped {
            let _ = smr_try(&mut s, SmrCommand::Rcic(true));
        }
    }
    report(&s);
    println!("level {:.2} p {:.2}", s.smr.level, s.smr.p);
    let r = run(&s);
    assert_eq!(r.objective_ok(1), Some(true), "core covered");
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

#[test]
fn melt_in_progress_can_be_recovered() {
    let mut s = scenario::start("C10-SBR-MELT", 28).unwrap();
    smr(&mut s, SmrCommand::Deploy(PortableKind::PowerTruckSmall, PortTarget::Bus1e));
    smr(&mut s, SmrCommand::Deploy(PortableKind::FireEngine, PortTarget::RpvInjection));
    smr(&mut s, SmrCommand::Deploy(PortableKind::FireEngine, PortTarget::DwSpray));
    smr(&mut s, SmrCommand::FpCrosstie(true));
    let mut opened = false;
    while !run(&s).is_finished() {
        s.advance(20.0);
        if !opened {
            let ok = (0..3).all(|i| smr_try(&mut s, SmrCommand::Srv(i, ValveMode::Open)).is_ok());
            opened = ok;
        }
        if s.smr.cont.p_dw > 0.45 && !s.smr.cont.fcvs_open && smr_try(&mut s, SmrCommand::Fcvs(true)).is_err() {
            let _ = smr_try(&mut s, SmrCommand::FcvsManual);
        }
        if s.smr.rb_h2_frac() > 0.02 && !s.smr.cont.rb_vent {
            let _ = smr_try(&mut s, SmrCommand::RbVent(true));
        }
    }
    report(&s);
    println!("cd {:.2} p {:.2} level {:.2} w_alt {:.1} release {:.2e}", s.smr.sa.core_damage, s.smr.p, s.smr.level, s.smr.eccs.w_alt, s.smr.source.env[0]);
    let r = run(&s);
    assert_eq!(r.objective_ok(2), Some(true), "no vessel failure");
    assert!(r.score().grade <= 'C', "{:?}", r.score());
}

fn rr(s: &mut Site, c: toksim_core::rr::RrCommand) {
    s.command(SiteCommand::Rr(c.clone()), &op()).unwrap_or_else(|e| panic!("{c:?}: {e}"));
}

#[test]
fn srr_pulse_training_completes() {
    use toksim_core::rr::{RrCommand as R, RrMode};
    let mut s = scenario::start("T5-SRR-PULSE", 31).unwrap();
    rr(&mut s, R::Shutter(0, false));
    rr(&mut s, R::PulsePreset(2.0));
    s.advance(20.0);
    rr(&mut s, R::Fire);
    s.advance(30.0);
    while s.rr.rods.iter().take(3).any(|x| *x > 0.01) {
        s.advance(1.0);
    }
    rr(&mut s, R::ScramReset);
    rr(&mut s, R::Mode(RrMode::Steady));
    s.advance(30.0);
    finish(&mut s);
    report(&s);
    let r = run(&s);
    assert_eq!(r.step, r.def().unwrap().steps.len(), "all steps");
    assert!(s.rr.last_pulse.peak_mw > 500.0, "{:?}", s.rr.last_pulse);
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

#[test]
fn srr_pulse_with_shutter_open_loses_points() {
    use toksim_core::rr::RrCommand as R;
    let mut s = scenario::start("T5-SRR-PULSE", 32).unwrap();
    rr(&mut s, R::PulsePreset(2.0));
    rr(&mut s, R::Fire);
    s.advance(30.0);
    finish(&mut s);
    let r = run(&s);
    assert_eq!(r.objective_ok(2), Some(false), "shutter objective lost");
}

#[test]
fn srr_pool_leak_challenge_can_be_passed() {
    use toksim_core::rr::RrCommand as R;
    let mut s = scenario::start("C11-SRR-LEAK", 33).unwrap();
    let mut acted = false;
    while !run(&s).is_finished() {
        s.advance(5.0);
        if !acted && (s.rr.alarms.is_active("RR-POOL-LO") || s.rr.level < 6.95) {
            rr(&mut s, R::Scram);
            rr(&mut s, R::Pump(false));
            rr(&mut s, R::Makeup(true));
            rr(&mut s, R::AckAll);
            acted = true;
        }
    }
    report(&s);
    let r = run(&s);
    assert!(acted, "leak seen");
    assert!(r.failed.is_none());
    assert!(r.score().grade <= 'B', "{:?}", r.score());
    assert!(s.rr.level > 6.8, "level {:.2}", s.rr.level);
}

#[test]
fn srr_pool_leak_ignored_scrams_on_low_level() {
    let mut s = scenario::start("C11-SRR-LEAK", 34).unwrap();
    s.advance(3600.0);
    assert!(s.rr.scrammed && s.rr.scram_why.contains("pool level"), "{}", s.rr.scram_why);
    assert!(run(&s).score().grade >= 'D', "{:?}", run(&s).score());
}

#[test]
fn offsite_response_challenge_can_be_passed() {
    use toksim_core::offsite::{Agency, CallKind, OffCommand};
    use toksim_core::site::UtilCommand as U;
    let mut s = scenario::start("C12-SBR-OFFSITE", 41).unwrap();
    let off = |s: &mut Site, c: OffCommand| s.command(SiteCommand::Off(c.clone()), &op()).unwrap_or_else(|e| panic!("{c:?}: {e}"));
    let mut declared = 0;
    let mut requested = false;
    while !run(&s).is_finished() {
        s.advance(10.0);
        let cls = s.emergency().1;
        if cls > declared {
            util(&mut s, U::Declare(cls)).unwrap();
            declared = cls;
            for k in ["regulator", "art10", "art15", "ecc", "pa"] {
                let _ = util(&mut s, U::Check(toksim_core::site::ecc::EccTask::from_key(k).unwrap()));
            }
        }
        if !requested && declared >= 2 {
            off(&mut s, OffCommand::Call(Agency::Prefecture, CallKind::RequestBuses));
            off(&mut s, OffCommand::Call(Agency::Prefecture, CallKind::RequestIodine));
            off(&mut s, OffCommand::Call(Agency::Police, CallKind::RequestTrafficControl));
            requested = true;
        }
        let ring: Vec<u64> = s.off.ringing().map(|c| c.id).collect();
        for id in ring {
            off(&mut s, OffCommand::Answer(id));
        }
        if s.off.ines_reported.map(|x| x.0) != Some(s.off.ines_max) && s.off.ines_max > 0 {
            let l = s.off.ines_max;
            off(&mut s, OffCommand::ReportInes(l));
        }
    }
    report(&s);
    for l in s.off.summary() {
        println!("   {l}");
    }
    let r = run(&s);
    assert!(r.score().grade <= 'B', "{:?}", r.score());
}

#[test]
fn offsite_response_ignored_is_found_by_the_regulator() {
    let mut s = scenario::start("C12-SBR-OFFSITE", 42).unwrap();
    s.advance(3600.0);
    assert!(s.off.late_notifications > 0);
    assert!(s.off.known_class() >= 2);
}
