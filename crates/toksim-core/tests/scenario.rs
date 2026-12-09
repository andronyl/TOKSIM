//! Training and challenge scenarios: every one sets up, runs and scores, and
//! scripted operators can pass the ones with a known correct response.
use toksim_core::collider::BeamMode;
use toksim_core::engine::info::Role;
use toksim_core::engine::{Command, Phase};
use toksim_core::scenario::{self, Kind, ScenarioRun};
use toksim_core::site::{Desk, Operator, Site, SiteCommand};
use toksim_core::smr::{Makeup, RodMode, SmrCommand, TurbineState, ValveMode};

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
    let s = scenario::start("T4-SMR-STARTUP", 1).unwrap();
    assert!(s.smr.v.n < 1e-5 && s.smr.rods_sb < 0.01 && !s.smr.tripped);
    let s = scenario::start("C1-SMR-PORV", 1).unwrap();
    assert!(s.smr.porv_stuck, "PORV not stuck");
}

#[test]
fn smr_trip_training_can_be_completed() {
    let mut s = scenario::start("T3-SMR-TRIP", 3).unwrap();
    s.advance(5.0);
    smr(&mut s, SmrCommand::ReactorTrip);
    s.advance(30.0);
    if s.smr.tdafw_trip {
        smr(&mut s, SmrCommand::TdafwReset);
    }
    smr(&mut s, SmrCommand::AnnSilence);
    smr(&mut s, SmrCommand::AnnAck);
    s.advance(900.0);
    report(&s);
    let r = run(&s);
    assert!(r.is_finished(), "not finished at step {}", r.step);
    assert!(r.score().grade <= 'B', "grade {:?}", r.score());
}

#[test]
fn stuck_porv_challenge_can_be_passed() {
    let mut s = scenario::start("C1-SMR-PORV", 4).unwrap();
    s.advance(60.0);
    smr(&mut s, SmrCommand::PorvBlock(false));
    s.advance(3560.0);
    report(&s);
    let r = run(&s);
    assert!(r.is_finished());
    assert_eq!(r.score().grade, 'A', "{:?}", r.score());
}

#[test]
fn stuck_porv_ignored_loses_points() {
    let mut s = scenario::start("C1-SMR-PORV", 4).unwrap();
    s.advance(3620.0);
    report(&s);
    let r = run(&s);
    assert!(r.is_finished());
    assert!(r.score().points <= 70 && r.objective_ok(0) == Some(false), "{:?}", r.score());
}

#[test]
fn sgtr_challenge_can_be_passed() {
    let mut s = scenario::start("C3-SMR-SGTR", 5).unwrap();
    s.advance(120.0);
    smr(&mut s, SmrCommand::ReactorTrip);
    s.advance(60.0);
    // isolate SG A
    smr(&mut s, SmrCommand::Msiv(0, false));
    smr(&mut s, SmrCommand::AfwAuto(0, false));
    smr(&mut s, SmrCommand::AfwValve(0, 0.0));
    smr(&mut s, SmrCommand::FwAuto(0, false));
    smr(&mut s, SmrCommand::FwValve(0, 0.0));
    // cool down with the intact generator, then depressurise to SG A pressure
    smr(&mut s, SmrCommand::SgPorv(1, ValveMode::Open));
    for i in 0..300 {
        s.advance(10.0);
        let p_sg = s.smr.v.sg_p[0];
        if i % 6 == 0 { println!(
            "t={:5.0} P={:5.2} psgA={:4.2} psgB={:4.2} sub={:5.1} sgtr={:5.2} pzr={:.2} lvlA={:.2} lvlB={:.2} si={} hpi={:.1} porv={:?} tav={:.1}",
            s.t(), s.smr.v.p, s.smr.v.sg_p[0], s.smr.v.sg_p[1], s.smr.v.subcool, s.smr.w_sgtr, s.smr.v.pzr_level, s.smr.v.sg_level[0], s.smr.v.sg_level[1], s.smr.si, s.smr.w_hpi, s.smr.porv, s.smr.v.t_avg
        ); }
        // cooldown: stop once the RCS is 30 C subcooled at SG A pressure
        if s.smr.v.subcool > 35.0 {
            smr(&mut s, SmrCommand::SgPorv(1, ValveMode::Closed));
        } else if s.smr.v.subcool < 25.0 {
            smr(&mut s, SmrCommand::SgPorv(1, ValveMode::Open));
        }
        // SI termination criteria (EOP-1): subcooled, pressuriser level, heat sink
        if s.smr.v.subcool > 20.0 && s.smr.v.pzr_level > 0.10 && s.smr.si {
            s.command(SiteCommand::Smr(SmrCommand::SiReset), &op()).ok();
            // block the low-pressure SI signal (no automatic P-11 block on this plant)
            s.command(SiteCommand::Smr(SmrCommand::Bypass("SI".into(), true)), &op()).ok();
        }
        if !s.smr.si {
            s.command(SiteCommand::Smr(SmrCommand::Hpi(0, false)), &op()).ok();
            s.command(SiteCommand::Smr(SmrCommand::Hpi(1, false)), &op()).ok();
        }
        // depressurise to SG A pressure on the PORV, hold with charging
        let mode = if s.smr.v.p > p_sg + 0.05 && s.smr.v.subcool > 15.0 && s.smr.v.pzr_level < 0.7 { ValveMode::Open } else { ValveMode::Closed };
        s.command(SiteCommand::Smr(SmrCommand::Porv(mode)), &op()).ok();
    }
    s.advance(1800.0);
    report(&s);
    let r = run(&s);
    assert!(r.is_finished());
    assert!(r.objective_ok(0) == Some(true) && r.objective_ok(1) == Some(true), "isolation and leak");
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

/// The full start-up procedure, scripted: shows the training scenario is
/// achievable with the plant model.
#[test]
fn smr_startup_from_hot_standby_is_achievable() {
    let mut s = scenario::start("T4-SMR-STARTUP", 8).unwrap();
    let st = |s: &Site| {
        let v = &s.smr.v;
        format!(
            "t={:6.0} n={:.2e} sur={:5.2} rods={:.2}/{:.2} B={:4.0} rho={:6.1} Tavg={:5.1} Tref={:5.1} Pe={:4.1} sg={:.2}/{:.2} turb={:?} step={}",
            s.t(),
            v.n,
            v.sur,
            v.rods_sb,
            v.rods_cb,
            v.boron,
            v.rho,
            v.t_avg,
            v.t_ref,
            v.p_e,
            v.sg_level[0],
            v.sg_level[1],
            s.smr.turbine,
            s.scenario.as_ref().unwrap().step
        )
    };
    smr(&mut s, SmrCommand::ShutdownBanks(true));
    s.advance(120.0);
    smr(&mut s, SmrCommand::RodStep(120));
    s.advance(240.0);
    // approach to criticality
    while s.smr.v.sur < 0.2 && s.smr.rods_cb < 0.95 {
        smr(&mut s, SmrCommand::RodStep(3));
        s.advance(90.0);
    }
    println!("{}", st(&s));
    // power ascension at ~0.5 dpm to 3 %
    while s.smr.v.n < 0.03 && !s.smr.tripped {
        if s.smr.v.sur < 0.3 {
            smr(&mut s, SmrCommand::RodStep(2));
        }
        s.advance(20.0);
    }
    println!("{}", st(&s));
    // heat up to Tref with rods, then turbine
    smr(&mut s, SmrCommand::TurbineLatch);
    for i in 0..700 {
        for _ in 0..15 {
            s.advance(1.0);
            if s.t() > 1860.0 && s.t() < 1890.0 {
                println!("DBG {} fw={:.1}/{:.1} afw={:.1} steam={:.1}/{:.1} dump={:.2} tv={:.3} mfw={:?} psg={:.2}", st(&s), s.smr.sg[0].w_fw, s.smr.sg[1].w_fw, s.smr.sg[0].w_afw, s.smr.sg[0].w_steam, s.smr.sg[1].w_steam, s.smr.dump_pos, s.smr.tv, s.smr.mfw, s.smr.v.sg_p[0]);
            }
        }
        if s.smr.tripped {
            break;
        }
        let v = &s.smr.v;
        let err = v.t_avg - v.t_ref;
        let n_cap = v.p_e / 48.0 + 0.06;
        if s.smr.rod_mode == RodMode::Manual {
            if v.n > n_cap * 2.0 || err > 1.0 || v.sur > 0.6 {
                smr(&mut s, SmrCommand::RodStep(-1));
            } else if err < -0.8 && v.sur < 0.2 {
                smr(&mut s, SmrCommand::RodStep(if err < -3.0 { 3 } else { 1 }));
            }
        }
        if s.smr.turbine == TurbineState::Online {
            let pe = s.smr.v.p_e;
            if pe < 25.0 && err.abs() < 1.5 && s.smr.v.sur.abs() < 0.3 {
                smr(&mut s, SmrCommand::TurbineLoad(pe + 0.5));
            }
            if pe > 8.0 && !s.smr.mfw[0] {
                smr(&mut s, SmrCommand::MfwPump(0, true));
                smr(&mut s, SmrCommand::FwAuto(0, true));
                smr(&mut s, SmrCommand::FwAuto(1, true));
            }
            if s.smr.rods_cb > 0.92 && s.smr.v.boron > 50.0 {
                smr(&mut s, SmrCommand::Makeup(Makeup::Dilute, 2.0));
            }
            if pe > 24.0 && err.abs() < 1.5 && s.smr.rod_mode == RodMode::Manual {
                smr(&mut s, SmrCommand::RodMode(RodMode::Auto));
            }
        }
        if i % 2 == 0 && i < 120 || i % 20 == 0 {
            println!("{}", st(&s));
        }
        if run(&s).is_finished() || s.smr.tripped {
            break;
        }
    }
    println!("{}", st(&s));
    report(&s);
    let r = run(&s);
    assert!(!s.smr.tripped, "tripped: {:?}", s.smr.log.entries.iter().rev().take(12).map(|e| format!("{:.0} {}", e.t, e.text)).collect::<Vec<_>>());
    assert!(r.step >= 8, "stalled at step {}", r.step + 1);
}

#[test]
fn station_blackout_is_survivable_with_tdafw() {
    let mut s = scenario::start("C2-SMR-SBO", 9).unwrap();
    s.advance(120.0);
    smr(&mut s, SmrCommand::TdafwReset);
    s.advance(10.0);
    smr(&mut s, SmrCommand::AfwTd(true));
    // cool down on the SG PORVs to reduce RCS pressure and seal leakage and let the accumulators in
    s.advance(600.0);
    smr(&mut s, SmrCommand::SgPorv(0, ValveMode::Open));
    smr(&mut s, SmrCommand::SgPorv(1, ValveMode::Open));
    for _ in 0..36 {
        s.advance(300.0);
        let v = &s.smr.v;
        println!(
            "t={:6.0} P={:5.2} Tcet={:5.1} sg={:.2}/{:.2} psg={:.2} unc={:.2} pzr={:.2} acc={:.0} afw_td={} dc={}",
            s.t(),
            v.p,
            v.t_cet,
            v.sg_level[0],
            v.sg_level[1],
            v.sg_p[0],
            v.uncovered,
            v.pzr_level,
            s.smr.w_acc,
            s.smr.afw_td,
            s.smr.dc
        );
        println!("     porv={:?}/{:?} open={}/{} w_afw={:.1}/{:.1} afwv={:.2} cst={:.2} steam={:.1} bus1e={} edg={:?}", s.smr.sg[0].porv, s.smr.sg[1].porv, s.smr.sg[0].porv_open, s.smr.sg[1].porv_open, s.smr.sg[0].w_afw, s.smr.sg[1].w_afw, s.smr.sg[0].afw_valve, s.smr.cst, s.smr.sg[0].w_steam, s.smr.bus_1e, s.smr.edg);
        println!("     q_sg={:.1}/{:.1} MW decay={:.4} n={:.2e} flow={:.3} Tsg={:.1} Tc={:.1} m_rcs={:.0} void={:.2} safety={}", s.smr.sg[0].q / 1e6, s.smr.sg[1].q / 1e6, s.smr.kin.decay(), s.smr.kin.n, s.smr.flow, s.smr.sg[0].t, s.smr.t_c, s.smr.m_rcs, s.smr.v.void_frac, s.smr.sg[0].safety_open);
        if run(&s).is_finished() {
            break;
        }
    }
    report(&s);
    let r = run(&s);
    assert!(r.is_finished());
    assert!(r.objective_ok(2) == Some(true), "core uncovered");
}

// ============================================================ site-wide scenarios

fn util(s: &mut Site, c: toksim_core::site::UtilCommand) -> Result<String, String> {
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
    assert!(r.objective_ok(0) == Some(true) && r.objective_ok(1) == Some(true), "pulse done, SMR-1 on line");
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
        util(&mut s, U::Check(k.into())).unwrap();
    }
    let mut point = usize::MAX;
    let mut sampled = 0.0;
    while !run(&s).is_finished() {
        // muster point: the one with the least plume on it (from the plume model)
        let best = (0..ASSEMBLY.len()).min_by(|a, b| s.u.env.dose_rate_at(ASSEMBLY[*a].1, ASSEMBLY[*a].2).total_cmp(&s.u.env.dose_rate_at(ASSEMBLY[*b].1, ASSEMBLY[*b].2))).unwrap();
        if best != point {
            util(&mut s, U::Muster(best)).unwrap();
            point = best;
        }
        if s.t() - sampled > 1800.0 {
            let k = s.u.env.downwind_monitor(toksim_core::site::env::SourceId::TritiumStack);
            util(&mut s, U::TakeSample(toksim_core::site::env::SampleKind::AirFilter, k)).unwrap();
            sampled = s.t();
        }
        let _ = util(&mut s, U::Check("followup".into()));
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
    use toksim_core::smr::{SmrCommand as C, ValveMode};
    let mut s = scenario::start("S4-EARTHQUAKE", 14).unwrap();
    s.advance(70.0);
    assert!(s.u.events.seismic.is_some());
    util(&mut s, U::Declare(1)).unwrap();
    let best = (0..ASSEMBLY.len()).min_by(|a, b| s.u.env.dose_rate_at(ASSEMBLY[*a].1, ASSEMBLY[*a].2).total_cmp(&s.u.env.dose_rate_at(ASSEMBLY[*b].1, ASSEMBLY[*b].2))).unwrap();
    util(&mut s, U::Muster(best)).unwrap();
    let _ = s.command(SiteCommand::Util(U::IsolateBed(1)), &eng());
    for k in ["pa", "ecc", "regulator", "followup"] {
        let _ = util(&mut s, U::Check(k.into()));
    }
    // SMR-1: make sure there is a heat sink
    if s.smr.tdafw_trip {
        let _ = s.command(SiteCommand::Smr(C::TdafwReset), &op());
    }
    let _ = s.command(SiteCommand::Smr(C::AfwTd(true)), &op());
    s.advance(600.0);
    let _ = s.command(SiteCommand::Smr(C::SgPorv(0, ValveMode::Auto)), &op());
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
        // back off SMR-1 if the cooling water gets near the condenser limit
        if s.u.svc.cw_temp > 35.5 && s.smr.load_sp > 30.0 {
            let l = s.smr.load_sp - 2.0;
            s.command(SiteCommand::Smr(toksim_core::smr::SmrCommand::TurbineLoad(l)), &op()).unwrap();
        }
        if s.u.svc.legionella > 500.0 {
            let _ = util(&mut s, U::Biocide(true));
        }
    }
    report(&s);
    println!("cw {:.1} C, SMR-1 {:.1} MWe", s.u.svc.cw_temp, s.smr.p_e);
    assert!(run(&s).score().grade <= 'B', "{:?}", run(&s).score());
}

#[test]
fn heatwave_ignored_trips_smr1() {
    let mut s = scenario::start("S5-HEATWAVE", 15).unwrap();
    run_to_end(&mut s);
    report(&s);
    println!("cw {:.1} C", s.u.svc.cw_temp);
    assert_eq!(run(&s).objective_ok(1), Some(false), "SMR-1 lost on condenser vacuum");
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
