//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use toksim_core::config::resolve;
use toksim_core::engine::{CHANNELS, Command, Engine, Malfunction, NCH, Phase, Role};
use toksim_core::physics::plasma::{Actuators, Plasma};
use toksim_core::physics::radiation::Species;
use toksim_core::physics::reactivity::sigv_dt;
use toksim_core::plant::magnets::TfState;

fn to_flattop(name: &str, seed: u64) -> Engine {
    let mut e = Engine::new(resolve(name).unwrap(), seed, false);
    e.command(Command::TfEnergise).unwrap();
    while e.t < 400.0 {
        e.step();
        if e.mag.tf_state == TfState::AtField && e.phase == Phase::Idle && e.pulses.is_empty() {
            e.start_pulse().unwrap();
        }
        if e.phase == Phase::FlatTop && e.phase_t > 2.0 {
            break;
        }
    }
    assert_eq!(e.phase, Phase::FlatTop);
    e
}

#[test]
fn dt_reactivity_reference() {
    assert!((sigv_dt(10.0) / 1.136e-22 - 1.0).abs() < 0.02);
}

#[test]
fn channel_table_consistent() {
    assert_eq!(CHANNELS.len(), NCH);
    assert_eq!(CHANNELS[0].0, "ip");
    assert_eq!(CHANNELS[60].0, "rho_ec");
}

#[test]
fn precheck_blocks_without_field() {
    let mut e = Engine::new(resolve("compact-hts").unwrap(), 1, false);
    assert!(e.command(Command::StartPulse).is_err());
    assert!(e.precheck().iter().any(|(n, ok)| n.contains("TF coils") && !ok));
}

#[test]
fn commands_rejected_in_wrong_phase() {
    let mut e = to_flattop("compact-hts", 3);
    let ph = e.phase;
    assert!(e.command(Command::StartPulse).is_err());
    assert!(e.command(Command::TfDeenergise).is_err());
    assert!(e.command(Command::VentVessel).is_err());
    assert_eq!(e.phase, ph);
    let mut idle = Engine::new(resolve("compact-hts").unwrap(), 1, false);
    assert!(idle.command(Command::DmsFire).is_err());
}

#[test]
fn role_permissions_enforced() {
    let mut e = Engine::new(resolve("compact-hts").unwrap(), 1, false);
    assert!(e.command(Command::InjectMalfunction(Malfunction::Grid)).is_err());
    assert!(e.command(Command::LoopGains(toksim_core::control::pcs::LoopTag::Ne, 1.0, 1.0)).is_err());
    e.command(Command::Login(Role::Instructor)).unwrap();
    assert!(e.command(Command::InjectMalfunction(Malfunction::Grid)).is_ok());
    assert!(!e.info.audit.is_empty());
}

#[test]
fn vs_fault_causes_vde_disruption() {
    let mut e = to_flattop("compact-hts", 3);
    e.inject_malfunction(Malfunction::VsPs);
    e.advance(5.0);
    assert!(e.pulses.last().is_some_and(|p| p.reason.contains("disruption")), "{:?}", e.pulses.last().map(|p| &p.reason));
}

#[test]
fn loca_pressurises_vessel_and_drafts_report() {
    let mut e = to_flattop("large-sc-tokamak", 3);
    e.inject_malfunction(Malfunction::LocaInLarge);
    e.advance(120.0);
    assert!(!e.plasma_alive());
    assert!(e.vessel.pressure() > 50.0e3);
    assert!(e.info.reports.iter().any(|r| r.title.contains("loss of coolant")));
    assert!(e.work.open().count() >= 1);
}

#[test]
fn all_malfunctions_are_safe_to_insert() {
    for m in Malfunction::ALL {
        let mut e = to_flattop("compact-hts", 4);
        e.inject_malfunction(m);
        e.advance(30.0);
        for c in CHANNELS {
            let v = (c.2)(&e.v);
            assert!(v.is_finite(), "{m:?}: channel {} not finite", c.0);
        }
        e.clear_malfunctions();
        e.advance(1.0);
    }
}

#[test]
fn extreme_inputs_stay_finite() {
    let cfg = resolve("large-sc-tokamak").unwrap();
    let mut p = Plasma::new(&cfg, 1);
    p.initiate(1.0, 0.01, 5.3, 0.5, Species::Ne);
    for i in 0..300 {
        let act = Actuators { p_ec: 500.0, p_nbi: 200.0, b0: (5.3 - f64::from(i) * 0.02).max(0.05), ..Default::default() };
        p.step(0.01, &act);
        for x in p.te.iter().chain(p.ti.iter()).chain(p.ne.iter()) {
            assert!(x.is_finite());
        }
        if !p.alive {
            assert!(!p.terminated_reason.is_empty());
            break;
        }
    }
}

#[test]
fn deterministic_same_seed() {
    let run = || {
        let mut e = Engine::new(resolve("compact-hts").unwrap(), 9, false);
        e.command(Command::TfEnergise).unwrap();
        e.advance(31.0);
        let _ = e.start_pulse();
        e.advance(30.0);
        (e.t, e.v.w_th, e.v.p_fus, e.log.serial)
    };
    assert_eq!(run(), run());
}

#[test]
fn persistence_roundtrip_resumes() {
    let mut e = to_flattop("compact-hts", 5);
    let dir = std::env::temp_dir().join(format!("toksim-test-{}", std::process::id()));
    let path = dir.join("plant.toksim");
    e.save_json(&path).unwrap();
    let mut e2 = Engine::load_json(&path).unwrap();
    e.advance(2.0);
    e2.advance(2.0);
    assert!((e.v.w_th - e2.v.w_th).abs() < 1e-9 * e.v.w_th.max(1.0));
    assert_eq!(e.log.serial, e2.log.serial);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn trend_memory_bounded_and_keeps_start() {
    let mut tr = toksim_core::engine::Trend::new(1000);
    let s = toksim_core::engine::Snapshot::default();
    for i in 0..100_000 {
        tr.append(f64::from(i) * 0.1, &s);
    }
    assert!(tr.len() <= 1000);
    assert_eq!(tr.t[0], 0.0);
    assert!(tr.stride.is_power_of_two());
    let env = tr.envelope(0, 0.0, 10000.0, 200);
    assert!(!env.is_empty() && env.len() <= 400);
}

#[test]
fn archive_failure_is_logged_not_fatal() {
    // point the data directory at a file so directory creation fails
    let f = std::env::temp_dir().join(format!("toksim-nodir-{}", std::process::id()));
    std::fs::write(&f, b"x").unwrap();
    // SAFETY: this test is the only one in its binary touching the environment.
    #[allow(unsafe_code)]
    unsafe {
        std::env::set_var("XDG_DATA_HOME", &f);
    }
    let mut cfg = resolve("compact-hts").unwrap();
    cfg.pulse.flattop = 3.0;
    let mut e = Engine::new(cfg, 3, true);
    e.command(Command::TfEnergise).unwrap();
    while e.t < 300.0 && e.pulses.is_empty() {
        e.step();
        if e.mag.tf_state == TfState::AtField && e.phase == Phase::Idle {
            let _ = e.start_pulse();
        }
    }
    assert!(!e.pulses.is_empty());
    assert!(e.log.entries.iter().any(|l| l.text.contains("pulse archive write failed")));
    let _ = std::fs::remove_file(f);
}

#[test]
fn work_order_lifecycle_restores_component() {
    let mut e = Engine::new(resolve("compact-hts").unwrap(), 1, false);
    e.apply_failure(toksim_core::plant::reliability::Comp::PelletInjector, None);
    assert!(e.fuel.pellets.jammed);
    let id = e.work.open().next().unwrap().id;
    e.command(Command::Login(Role::Supervisor)).unwrap();
    e.command(Command::WorkRelease(id)).unwrap();
    e.advance(6.0 * 3600.0 / 100.0); // not enough
    assert!(e.fuel.pellets.jammed);
    e.command(Command::Login(Role::Instructor)).unwrap();
    e.command(Command::CompleteAllWork).unwrap();
    assert!(!e.fuel.pellets.jammed);
}

#[test]
fn historian_file_roundtrip() {
    let e = to_flattop("compact-hts", 7);
    let dir = std::env::temp_dir().join(format!("toksim-hist-{}", std::process::id()));
    let path = dir.join("plant.hist");
    e.trend.save_bin(&path, 500).unwrap();
    let tr = toksim_core::engine::Trend::load_bin(&path, toksim_core::engine::snapshot::NCH).unwrap();
    assert!(tr.len() <= 501 && tr.len() > 10);
    assert_eq!(tr.t[0], e.trend.t[0]);
    assert_eq!(tr.t.last(), e.trend.t.last());
    assert_eq!(tr.row(tr.len() - 1)[3], e.trend.row(e.trend.len() - 1)[3]);
    std::fs::write(&path, b"garbage").unwrap();
    assert!(toksim_core::engine::Trend::load_bin(&path, toksim_core::engine::snapshot::NCH).is_err());
    let _ = std::fs::remove_dir_all(dir);
}
