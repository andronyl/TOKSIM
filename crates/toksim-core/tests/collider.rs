//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! HCR-18 collider: fill cycle and machine protection.
use toksim_core::collider::{BeamMode, ColCommand, ColMalfunction, Collider, SectorState};
use toksim_core::engine::info::Role;

fn run(c: &mut Collider, secs: f64) {
    for _ in 0..(secs / toksim_core::collider::DT).round() as usize {
        c.step(true);
    }
}

fn cmd(c: &mut Collider, x: ColCommand) {
    c.command(x.clone(), "op", Role::Instructor).unwrap_or_else(|e| panic!("{x:?}: {e}"));
}

fn until(c: &mut Collider, mode: BeamMode, max: f64) {
    let mut t = 0.0;
    while c.mode != mode && t < max {
        run(c, 1.0);
        t += 1.0;
    }
    assert_eq!(c.mode, mode, "did not reach {mode:?}; at {:?}, permit: {}", c.mode, c.bis_reason);
}

fn to_stable(c: &mut Collider) {
    cmd(c, ColCommand::Inject);
    until(c, BeamMode::PrepareRamp, 900.0);
    cmd(c, ColCommand::StartRamp);
    until(c, BeamMode::FlatTop, 1200.0);
    cmd(c, ColCommand::StartSqueeze);
    until(c, BeamMode::Adjust, 1200.0);
    run(c, 70.0);
    cmd(c, ColCommand::DeclareStableBeams);
}

#[test]
fn full_fill_cycle_produces_luminosity_and_physics() {
    let mut c = Collider::new(1);
    to_stable(&mut c);
    run(&mut c, 600.0);
    let v = &c.v;
    println!("E={} beta*={} L={:?} pileup={:.0} stored={:.0} MJ loss={:.3}", v.energy, v.beta_star, v.lumi, v.pileup, v.stored_mj, v.loss);
    assert!(v.lumi[0] > 0.5 && v.lumi[0] < 3.0, "GPD-A lumi {}", v.lumi[0]);
    assert!((v.lumi[0] - v.lumi[2]).abs() < 0.05);
    assert!(v.lumi[3] <= 0.41 && v.lumi[1] <= 0.051, "levelled");
    assert!(v.stored_mj > 250.0 && v.stored_mj < 400.0, "both beams");
    assert!(v.pileup > 10.0 && v.pileup < 120.0);
    run(&mut c, 3600.0);
    let g = &c.exps[0];
    println!("delivered {:.2} recorded {:.2} pb-1 events {:?}", g.delivered, g.recorded, g.events);
    assert!(g.recorded > 10.0 && g.recorded < g.delivered);
    assert!(g.events[0] > 1e4, "Z events {}", g.events[0]);
    assert!(g.h_mumu.iter().sum::<f64>() > 1e3);
    // luminosity decays over the fill
    let l0 = c.v.lumi[0];
    run(&mut c, 3600.0);
    assert!(c.v.lumi[0] < l0);
    cmd(&mut c, ColCommand::Dump);
    run(&mut c, 1000.0);
    assert!(!c.beam_present());
    assert_eq!(c.mode, BeamMode::NoBeam);
    assert!(c.dumps >= 1);
}

#[test]
fn bad_splice_burns_during_the_ramp() {
    let mut c = Collider::new(2);
    cmd(&mut c, ColCommand::Inject_(ColMalfunction::BadSplice));
    cmd(&mut c, ColCommand::Inject);
    until(&mut c, BeamMode::PrepareRamp, 900.0);
    cmd(&mut c, ColCommand::StartRamp);
    run(&mut c, 900.0);
    assert_eq!(c.sectors[2].state, SectorState::Damaged);
    assert!(!c.beam_present(), "beam dumped");
    assert!(c.dumps >= 1 && c.uncontrolled_losses == 0);
    run(&mut c, 60.0);
    assert!(c.v.o2_min < 19.5, "ODH {}", c.v.o2_min);
    assert!(c.alarms.alarms.contains_key("HCR-ODH"));
}

#[test]
fn dump_failure_destroys_a_sector() {
    let mut c = Collider::new(3);
    to_stable(&mut c);
    run(&mut c, 60.0);
    cmd(&mut c, ColCommand::Inject_(ColMalfunction::DumpFail));
    cmd(&mut c, ColCommand::Inject_(ColMalfunction::RfTrip));
    run(&mut c, 120.0);
    assert!(c.uncontrolled_losses >= 1);
    assert!(c.sectors.iter().any(|s| s.state == SectorState::Damaged));
}

#[test]
fn raised_blm_thresholds_let_ufos_quench_magnets() {
    let mut c = Collider::new(4);
    to_stable(&mut c);
    cmd(&mut c, ColCommand::BlmFactor(10.0));
    cmd(&mut c, ColCommand::Inject_(ColMalfunction::UfoStorm));
    run(&mut c, 1800.0);
    assert!(c.sectors.iter().map(|s| s.quenches).sum::<u32>() >= 1, "quenches");
    assert!(!c.beam_present());
}

#[test]
fn injection_needs_experiment_handshake_and_access() {
    let mut c = Collider::new(5);
    cmd(&mut c, ColCommand::ExpAuto(0, false));
    cmd(&mut c, ColCommand::ExpHv(0, true));
    run(&mut c, 70.0);
    assert!(c.command(ColCommand::Inject, "op", Role::Operator).is_err());
    cmd(&mut c, ColCommand::ExpHv(0, false));
    cmd(&mut c, ColCommand::ExpReady(0, true));
    run(&mut c, 1.0);
    cmd(&mut c, ColCommand::AccessMode(true));
    run(&mut c, 1.0);
    assert!(c.command(ColCommand::Inject, "op", Role::Operator).is_err());
    cmd(&mut c, ColCommand::AccessMode(false));
    cmd(&mut c, ColCommand::Patrol);
    run(&mut c, 610.0);
    cmd(&mut c, ColCommand::Inject);
}

#[test]
fn every_collider_malfunction_is_finite() {
    for m in ColMalfunction::ALL {
        let mut c = Collider::new(6);
        cmd(&mut c, ColCommand::Inject);
        run(&mut c, 300.0);
        cmd(&mut c, ColCommand::Inject_(m));
        run(&mut c, 300.0);
        let v = &c.v;
        for x in [v.energy, v.loss, v.lumi_total, v.sector_temp_max, v.o2_min, v.stored_mj] {
            assert!(x.is_finite(), "{m:?}");
        }
    }
}

#[test]
fn collider_state_round_trips() {
    let mut c = Collider::new(7);
    cmd(&mut c, ColCommand::Inject);
    run(&mut c, 100.0);
    let j = serde_json::to_string(&c).unwrap();
    let mut d: Collider = serde_json::from_str(&j).unwrap();
    d.post_load();
    run(&mut c, 50.0);
    run(&mut d, 50.0);
    assert_eq!(c.beams[0].n_bunches, d.beams[0].n_bunches);
    assert!((c.v.loss - d.v.loss).abs() < 1e-9);
}

#[test]
#[ignore = "statistics run over many fills; run on demand"]
fn fill_statistics() {
    let mut c = Collider::new(42);
    for fill in 0..8 {
        if c.mode != BeamMode::NoBeam {
            until(&mut c, BeamMode::NoBeam, 3000.0);
        }
        if c.command(ColCommand::Inject, "op", Role::Instructor).is_err() {
            println!("fill {fill}: cannot inject: {}", c.bis_reason);
            break;
        }
        until(&mut c, BeamMode::PrepareRamp, 900.0);
        cmd(&mut c, ColCommand::StartRamp);
        until(&mut c, BeamMode::FlatTop, 1200.0);
        cmd(&mut c, ColCommand::StartSqueeze);
        until(&mut c, BeamMode::Adjust, 1200.0);
        run(&mut c, 70.0);
        cmd(&mut c, ColCommand::DeclareStableBeams);
        let t0 = c.t;
        while c.beam_present() && c.t - t0 < 16.0 * 3600.0 {
            run(&mut c, 10.0);
        }
        let why = c.log.entries.iter().rev().find(|e| e.source == "LBDS" || e.source == "BIS").map(|e| e.text.clone()).unwrap_or_default();
        println!(
            "fill {fill}: stable {:.1} h, L0->end, recorded {:.0} pb-1, end: {}",
            (c.t - t0) / 3600.0,
            c.exps[0].recorded,
            if c.beam_present() { "still in".into() } else { why }
        );
        if c.beam_present() {
            cmd(&mut c, ColCommand::Dump);
        }
    }
}
