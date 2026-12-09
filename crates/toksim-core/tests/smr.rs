//! SMR-1 behaviour: steady state, trips, accidents.
use toksim_core::engine::info::Role;
use toksim_core::smr::{Smr, SmrCommand, SmrMalfunction};

fn run(s: &mut Smr, secs: f64, grid: bool) {
    let n = (secs / toksim_core::smr::DT).round() as usize;
    for _ in 0..n {
        s.step(grid);
    }
}

fn status(s: &Smr) -> String {
    let v = &s.v;
    format!(
        "t={:7.0} n={:6.3} P={:6.2} Tavg={:6.1} Th={:6.1} pzr={:5.1}% void={:4.1}% sgA={:4.1}% sgB={:4.1}% Psg={:4.2} Pe={:5.1} rods={:4.2} B={:5.0} rho={:7.1} flow={:4.2} m={:6.0} unc={:4.2} Tcl={:6.0} cd={:4.2} Pc={:5.3} H2={:4.1}% trip={} si={} dose={:.3}",
        s.t,
        v.n,
        v.p,
        v.t_avg,
        v.t_hot,
        v.pzr_level * 100.0,
        v.void_frac * 100.0,
        v.sg_level[0] * 100.0,
        v.sg_level[1] * 100.0,
        v.sg_p[0],
        v.p_e,
        v.rods_cb,
        v.boron,
        v.rho,
        v.flow,
        s.m_rcs,
        v.uncovered,
        v.t_clad,
        v.core_damage,
        v.cont_p,
        v.h2_frac * 100.0,
        s.tripped,
        s.si,
        v.dose_msv
    )
}

#[test]
fn steady_state_at_rated_power() {
    let mut s = Smr::new(1);
    for _ in 0..6 {
        run(&mut s, 100.0, true);
        println!("{}", status(&s));
    }
    let v = &s.v;
    assert!(!s.tripped, "tripped: {:?}", s.log.entries.back());
    assert!((v.n - 1.0).abs() < 0.03, "n {}", v.n);
    assert!((v.p - 15.5).abs() < 0.3, "p {}", v.p);
    assert!((v.t_avg - 307.0).abs() < 2.0, "tavg {}", v.t_avg);
    assert!((v.p_e - 48.0).abs() < 3.0, "pe {}", v.p_e);
    for i in 0..2 {
        assert!((v.sg_level[i] - 0.5).abs() < 0.12, "sg {} {}", i, v.sg_level[i]);
    }
    assert!((v.pzr_level - 0.6).abs() < 0.12, "pzr {}", v.pzr_level);
}

fn scenario(name: &str, m: Option<SmrMalfunction>, cmds: &[SmrCommand], secs: f64, every: f64, grid: bool) -> Smr {
    let mut s = Smr::new(7);
    run(&mut s, 60.0, true);
    if let Some(m) = m {
        s.command(SmrCommand::Inject(m), "inst", Role::Instructor).unwrap();
    }
    for c in cmds {
        let _ = s.command(c.clone(), "op", Role::Instructor);
    }
    println!("--- {name}");
    let mut t = 0.0;
    while t < secs {
        run(&mut s, every, grid);
        t += every;
        println!("{}", status(&s));
    }
    s
}

#[test]
#[ignore]
fn explore() {
    let which = std::env::var("SMR_CASE").unwrap_or_default();
    let secs: f64 = std::env::var("SMR_SECS").ok().and_then(|x| x.parse().ok()).unwrap_or(1800.0);
    let every: f64 = std::env::var("SMR_EVERY").ok().and_then(|x| x.parse().ok()).unwrap_or(60.0);
    let s = match which.as_str() {
        "trip" => scenario("manual trip", None, &[SmrCommand::ReactorTrip], secs, every, true),
        "porv" => scenario("stuck PORV", Some(SmrMalfunction::PorvStuck), &[SmrCommand::Porv(toksim_core::smr::ValveMode::Open)], secs, every, true),
        "lbloca" => scenario("large LOCA", Some(SmrMalfunction::LargeLoca), &[], secs, every, true),
        "sbloca" => scenario("small LOCA", Some(SmrMalfunction::SmallLoca), &[], secs, every, true),
        "sbo" => scenario("SBO", Some(SmrMalfunction::Sbo), &[], secs, every, false),
        "sgtr" => scenario("SGTR", Some(SmrMalfunction::Sgtr), &[], secs, every, true),
        "atws" => scenario("ATWS loss of feed", Some(SmrMalfunction::Atws), &[SmrCommand::Inject(SmrMalfunction::LossOfFeed)], secs, every, true),
        "mslb" => scenario("MSLB", Some(SmrMalfunction::SteamLineBreak), &[], secs, every, true),
        "dilution" => scenario("dilution", Some(SmrMalfunction::Dilution), &[], secs, every, true),
        "eject" => scenario("rod ejection", Some(SmrMalfunction::RodEjection), &[], secs, every, true),
        _ => scenario("steady", None, &[], secs, every, true),
    };
    for e in s.log.entries.iter().filter(|e| e.severity >= toksim_core::Severity::Warn).take(60) {
        println!("{:8.1} {:10} {}", e.t, e.source, e.text);
    }
}

#[test]
fn manual_trip_settles_at_no_load() {
    let mut s = Smr::new(3);
    run(&mut s, 30.0, true);
    s.command(SmrCommand::ReactorTrip, "op", Role::Operator).unwrap();
    run(&mut s, 900.0, true);
    assert!(s.tripped && !s.si, "si {}", s.si);
    assert!((s.v.t_avg - 291.0).abs() < 5.0, "tavg {}", s.v.t_avg);
    assert!(s.v.p > 12.5 && s.v.p < 16.5, "p {}", s.v.p);
    assert!(s.v.n < 1e-3);
    assert_eq!(s.ann.first_out.map(|i| toksim_core::smr::annunciator::windows()[i].id), Some("F-10"));
}

#[test]
fn stuck_porv_shows_the_tmi_signature() {
    // PORV sticks open; the pre-1980 SI logic (pressure AND level) does not
    // actuate because steam voids push the pressuriser level up
    let mut s = Smr::new(5);
    run(&mut s, 30.0, true);
    s.command(SmrCommand::Inject(SmrMalfunction::PorvStuck), "i", Role::Instructor).unwrap();
    s.command(SmrCommand::Porv(toksim_core::smr::ValveMode::Open), "op", Role::Operator).unwrap();
    run(&mut s, 2.0, true);
    s.command(SmrCommand::Porv(toksim_core::smr::ValveMode::Auto), "op", Role::Operator).unwrap();
    run(&mut s, 400.0, true);
    assert!(!s.v.porv_demand, "PORV light should be OFF");
    assert!(s.v.porv_actual, "PORV still open");
    assert!(s.v.p < 9.0, "p {}", s.v.p);
    assert!(s.v.pzr_level > 0.9, "pzr level {}", s.v.pzr_level);
    assert!(s.v.void_frac > 0.1, "void {}", s.v.void_frac);
    assert!(!s.si, "SI must not actuate on pressure alone");
    // closing the block valve and starting HPI by hand recovers the plant
    s.command(SmrCommand::PorvBlock(false), "op", Role::Operator).unwrap();
    s.command(SmrCommand::Hpi(0, true), "op", Role::Operator).unwrap();
    s.command(SmrCommand::Hpi(1, true), "op", Role::Operator).unwrap();
    run(&mut s, 1200.0, true);
    assert_eq!(s.core_damage, 0.0);
    assert!(s.v.subcool > 0.0 || s.v.void_frac < 0.05, "subcool {} void {}", s.v.subcool, s.v.void_frac);
}

#[test]
fn large_loca_is_terminated_by_eccs() {
    let mut s = Smr::new(9);
    run(&mut s, 30.0, true);
    s.command(SmrCommand::Inject(SmrMalfunction::LargeLoca), "i", Role::Instructor).unwrap();
    run(&mut s, 1500.0, true);
    assert!(s.si && s.tripped);
    assert!(s.v.acc_flow >= 0.0 && s.acc_m[0] < 25_000.0, "accumulators discharged");
    assert_eq!(s.core_damage, 0.0, "clad {}", s.t_clad);
    assert!(s.v.uncovered < 0.01);
    assert!(s.cont.sump > 1.0e4 && !s.cont.failed);
}

#[test]
fn station_blackout_progresses_to_core_damage() {
    let mut s = Smr::new(11);
    run(&mut s, 30.0, true);
    s.command(SmrCommand::Inject(SmrMalfunction::Sbo), "i", Role::Instructor).unwrap();
    s.command(SmrCommand::Inject(SmrMalfunction::TdafwTrip), "i", Role::Instructor).unwrap();
    run(&mut s, 4.0 * 3600.0, false);
    assert!(!s.bus_1e && !s.dc);
    assert!(s.core_damage > 0.3, "core damage {}", s.core_damage);
    assert!(s.v.h2_frac > 0.01);
    assert!(s.source.env[1] > 0.0, "some release");
    assert!(s.info.reports.iter().any(|r| r.title.contains("blackout")));
}

#[test]
fn every_malfunction_is_finite() {
    for m in SmrMalfunction::ALL {
        let mut s = Smr::new(13);
        run(&mut s, 5.0, true);
        s.command(SmrCommand::Inject(m), "i", Role::Instructor).unwrap();
        run(&mut s, 300.0, true);
        let v = &s.v;
        for x in [v.n, v.p, v.t_avg, v.t_clad, v.cont_p, v.sg_level[0], v.dose_msv, s.m_rcs] {
            assert!(x.is_finite(), "{m:?}: non-finite");
        }
        assert!(v.p > 0.0 && v.p < 25.0, "{m:?}: p {}", v.p);
    }
}

#[test]
fn smr_state_round_trips() {
    let mut s = Smr::new(2);
    run(&mut s, 20.0, true);
    let j = serde_json::to_string(&s).unwrap();
    let mut b: Smr = serde_json::from_str(&j).unwrap();
    b.post_load();
    run(&mut s, 10.0, true);
    run(&mut b, 10.0, true);
    assert!((s.v.p - b.v.p).abs() < 1e-9 && (s.v.n - b.v.n).abs() < 1e-9);
}

#[test]
fn annunciator_is_quiet_in_normal_operation() {
    let mut s = Smr::new(1);
    let (mut on, mut n, mut first) = (0u64, 0u64, None);
    for i in 0..(2 * 3600 * 100) {
        s.step(true);
        if s.ann.buzzer {
            on += 1;
            if first.is_none() {
                first = Some(i as f64 / 100.0);
            }
        }
        n += 1;
    }
    let ws = toksim_core::smr::annunciator::windows();
    let lit: Vec<_> = s.ann.state.iter().enumerate().filter(|(_, x)| **x != toksim_core::smr::annunciator::WinState::Normal).map(|(i, x)| format!("{} {:?}", ws[i].id, x)).collect();
    let duty = on as f64 / n as f64;
    println!("buzzer on {:.2} % of 2 h, first at {:?} s; windows {:?}", duty * 100.0, first, lit);
    // a new plant starts with a reset board: only the standing windows are lit
    assert!(duty < 0.01, "ringback buzzer on {:.1} % of the time", duty * 100.0);
}

#[test]
fn hot_standby_is_stable_and_can_be_taken_critical() {
    let mut s = Smr::hot_standby(3);
    for _ in 0..6 {
        run(&mut s, 300.0, true);
        println!("{}", status(&s));
    }
    assert!(!s.tripped, "tripped: {:?}", s.log.entries.back());
    assert!(s.v.n < 1e-4, "n {}", s.v.n);
    assert!((s.v.p - 15.5).abs() < 0.5, "p {}", s.v.p);
    assert!((s.v.t_avg - 291.0).abs() < 3.0, "tavg {}", s.v.t_avg);
    let alerting: Vec<String> = toksim_core::smr::annunciator::windows()
        .iter()
        .zip(&s.ann.state)
        .filter(|(_, st)| **st != toksim_core::smr::annunciator::WinState::Normal)
        .map(|(w, st)| format!("{} {:?}", w.id, st))
        .collect();
    println!("windows: {alerting:?}");
    // only the standing and nuisance windows are lit (B-12 heat trace comes and goes)
    for w in &alerting {
        assert!(["B-12", "B-17", "C-11", "D-16"].iter().any(|id| w.starts_with(&format!("{id} "))), "unexpected window {w}");
    }
    s.command(SmrCommand::ShutdownBanks(true), "test", Role::Supervisor).unwrap();
    run(&mut s, 120.0, true);
    s.command(SmrCommand::RodStep(120), "test", Role::Operator).unwrap();
    run(&mut s, 240.0, true);
    let mut crit = false;
    for _ in 0..40 {
        s.command(SmrCommand::RodStep(3), "test", Role::Operator).unwrap();
        // let the prompt jump settle before reading the startup rate
        run(&mut s, 90.0, true);
        println!("{} sur={:.2}", status(&s), s.v.sur);
        if s.v.sur > 0.15 {
            crit = true;
            break;
        }
    }
    // hold the rods and watch power climb on a stable positive period
    let n0 = s.v.n;
    run(&mut s, 300.0, true);
    println!("{} sur={:.2} n0={n0:e} n={:e}", status(&s), s.v.sur, s.v.n);
    assert!(s.v.n > 3.0 * n0, "power not rising: {n0:e} -> {:e}", s.v.n);
    assert!(!s.tripped, "tripped on the approach");
    for e in s.log.entries.iter().rev().take(12) {
        println!("  {:.0} {}", e.t, e.text);
    }
    assert!(crit, "never went supercritical");
}

#[test]
fn refuelling_outage_from_full_power_to_a_new_cycle() {
    use toksim_core::smr::ValveMode;
    let mut s = Smr::new(5);
    let sup = |s: &mut Smr, c: SmrCommand| s.command(c.clone(), "crew", Role::Supervisor).unwrap_or_else(|e| panic!("{c:?}: {e}"));
    run(&mut s, 60.0, true);
    let cycle = s.fuel.cycle;
    assert!(s.command(SmrCommand::OutageStart, "crew", Role::Supervisor).is_err(), "not at power");
    sup(&mut s, SmrCommand::ReactorTrip);
    sup(&mut s, SmrCommand::TurbineTrip);
    run(&mut s, 30.0, true);
    sup(&mut s, SmrCommand::OutageStart);
    sup(&mut s, SmrCommand::OutageAdvance);
    // borate
    sup(&mut s, SmrCommand::EmergencyBoration(true));
    for _ in 0..240 {
        run(&mut s, 60.0, true);
        if s.boron >= 2000.0 {
            break;
        }
    }
    println!("boron {:.0}", s.boron);
    sup(&mut s, SmrCommand::EmergencyBoration(false));
    sup(&mut s, SmrCommand::OutageAdvance);
    // cool down on the SG PORVs, depressurise with sprays, heaters off
    sup(&mut s, SmrCommand::DumpCooldown(true));
    sup(&mut s, SmrCommand::Heaters(ValveMode::Closed));
    sup(&mut s, SmrCommand::Spray(ValveMode::Open));
    let _ = s.command(SmrCommand::Bypass("SI".into(), true), "crew", Role::Engineer);
    for i in 0..400 {
        run(&mut s, 60.0, true);
        if i % 20 == 0 {
            println!("{} rhr={} cond={:?}", status(&s), s.rhr, s.outage_condition());
        }
        if s.t_c < 240.0 && s.rcps[1].running {
            sup(&mut s, SmrCommand::Rcp(1, false));
        }
        if s.p < 3.0 && s.t_c < 177.0 {
            break;
        }
    }
    let r = s.command(SmrCommand::OutageAdvance, "crew", Role::Supervisor);
    assert!(r.is_ok(), "{r:?} {}", status(&s));
    sup(&mut s, SmrCommand::Rhr(true));
    for _ in 0..600 {
        run(&mut s, 60.0, true);
        if s.t_c < 60.0 {
            break;
        }
    }
    println!("{} rhr={} q_rhr={:.1} MW", status(&s), s.rhr, s.q_rhr / 1e6);
    sup(&mut s, SmrCommand::OutageAdvance);
    // vent, refuel and reassemble run on the clock
    for _ in 0..30 {
        run(&mut s, 3600.0, true);
        if s.fuel.outage.as_ref().map(|o| o.step) == Some(toksim_core::smr::fuel::OutageStep::HeatUp) {
            break;
        }
    }
    assert_eq!(s.fuel.outage.as_ref().unwrap().step, toksim_core::smr::fuel::OutageStep::HeatUp);
    for _ in 0..12 {
        run(&mut s, 3600.0, true);
        if s.outage_condition().0 {
            break;
        }
    }
    sup(&mut s, SmrCommand::OutageAdvance);
    run(&mut s, 600.0, true);
    println!("{}", status(&s));
    assert_eq!(s.fuel.cycle, cycle + 1);
    assert!(s.fuel.outage.is_none() && s.fuel.burnup < 0.01);
    assert!((s.v.t_avg - 291.0).abs() < 4.0 && (s.v.p - 15.5).abs() < 0.6);
    assert!(s.v.n < 1e-4 && !s.tripped, "subcritical in hot standby, trip reset");
    assert!(s.boron > 1000.0);
}

#[test]
fn fuel_cycle_advance_dilutes_and_stays_critical() {
    let mut s = Smr::new(6);
    s.command(SmrCommand::RodMode(toksim_core::smr::RodMode::Auto), "i", Role::Supervisor).unwrap();
    run(&mut s, 120.0, true);
    let b = s.boron;
    s.command(SmrCommand::AdvanceFuel(200.0), "i", Role::Instructor).unwrap();
    run(&mut s, 600.0, true);
    println!("{}", status(&s));
    assert!(s.boron < b - 300.0);
    assert!((s.v.n - 1.0).abs() < 0.05, "still at power: {}", s.v.n);
}
