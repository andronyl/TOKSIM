//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! SRR-1 research reactor: steady state, pulsing, protection, malfunctions,
//! persistence and the isotope link to the laboratory.
use toksim_core::config::resolve;
use toksim_core::engine::Engine;
use toksim_core::engine::info::Role;
use toksim_core::rr::*;
use toksim_core::site::isotopes::Product;
use toksim_core::site::{Desk, Operator, Site, SiteCommand};

fn run(r: &mut ResearchReactor, secs: f64) {
    for _ in 0..(secs / DT).round() as usize {
        r.step();
    }
}

fn op(r: &mut ResearchReactor, c: RrCommand) -> toksim_core::error::CmdResult {
    r.command(c, "op", Role::Instructor)
}

fn finite(r: &ResearchReactor) -> bool {
    [r.power_mw(), r.rho, r.t_fuel, r.t_pool, r.level, r.pool_activity, r.ar41_bq_s, r.v.period].iter().all(|x| x.is_finite())
}

/// Shut down with rods in, ready for a pulse at source power.
fn pulse_ready() -> ResearchReactor {
    let mut r = ResearchReactor::new(3);
    op(&mut r, RrCommand::Mode(RrMode::Pulse)).unwrap();
    op(&mut r, RrCommand::Pump(true)).unwrap();
    for _ in 0..20 {
        run(&mut r, 1.0);
        if r.rho > -1.0 {
            break;
        }
        op(&mut r, RrCommand::RodStep(Rod::Safety, 0.05)).unwrap();
    }
    for _ in 0..200 {
        run(&mut r, 2.0);
        if r.rho > -0.03 {
            break;
        }
        let _ = op(&mut r, RrCommand::RodStep(Rod::Shim, 0.01));
    }
    assert!(r.rho > -0.1 && r.rho < 0.2, "just subcritical: {:.3}", r.rho);
    r
}

#[test]
fn shut_down_reactor_stays_shut_down() {
    let mut r = ResearchReactor::new(1);
    run(&mut r, 120.0);
    assert!(r.rho < -2.0, "shutdown margin {:.2}", r.rho);
    assert!(r.indicated_kw() < 0.01);
    assert!(!r.scrammed || r.scram_why.is_empty() || r.indicated_kw() < 0.01);
}

#[test]
fn steady_state_at_two_megawatts_under_automatic_control() {
    let mut r = ResearchReactor::at_power(1, 2000.0);
    run(&mut r, 600.0);
    assert!(!r.scrammed, "scram: {}", r.scram_why);
    assert!((r.indicated_kw() - 2000.0).abs() < 100.0, "power {:.0} kW", r.indicated_kw());
    assert!(r.t_fuel > 150.0 && r.t_fuel < 400.0, "fuel {:.0} C", r.t_fuel);
    assert!(r.t_pool < 45.0, "pool {:.1} C", r.t_pool);
    assert!(r.mwh > 0.3);
    assert!(finite(&r));
}

#[test]
fn demand_change_is_followed() {
    let mut r = ResearchReactor::at_power(2, 2000.0);
    run(&mut r, 60.0);
    op(&mut r, RrCommand::Demand(1000.0)).unwrap();
    run(&mut r, 400.0);
    assert!(!r.scrammed, "scram: {}", r.scram_why);
    assert!((r.indicated_kw() - 1000.0).abs() < 80.0, "power {:.0} kW", r.indicated_kw());
}

#[test]
fn approach_to_critical_from_cold() {
    let mut r = ResearchReactor::new(4);
    op(&mut r, RrCommand::Mode(RrMode::Steady)).unwrap();
    op(&mut r, RrCommand::Pump(true)).unwrap();
    for _ in 0..20 {
        op(&mut r, RrCommand::RodStep(Rod::Safety, 0.05)).unwrap();
    }
    let mut crit = false;
    for _ in 0..600 {
        run(&mut r, 5.0);
        if r.indicated_kw() > 10.0 {
            crit = true;
            break;
        }
        if r.v.period <= 0.0 || r.v.period > 60.0 {
            let _ = op(&mut r, RrCommand::RodStep(Rod::Shim, 0.02));
        }
    }
    assert!(crit, "reached 10 kW: {:.4} kW, rods {:?}", r.indicated_kw(), r.rods);
    assert!(!r.scrammed, "{}", r.scram_why);
    // withdrawal interlock on a short period
    let mut r2 = r.clone();
    r2.v.period = 5.0;
    assert!(op(&mut r2, RrCommand::RodStep(Rod::Shim, 0.05)).is_err());
}

#[test]
fn two_dollar_pulse() {
    let mut r = pulse_ready();
    op(&mut r, RrCommand::PulsePreset(2.0)).unwrap();
    op(&mut r, RrCommand::Fire).unwrap();
    run(&mut r, 20.0);
    let p = r.last_pulse;
    assert!(p.peak_mw > 500.0 && p.peak_mw < 3000.0, "peak {:.0} MW", p.peak_mw);
    assert!(p.fwhm_ms > 5.0 && p.fwhm_ms < 30.0, "FWHM {:.1} ms", p.fwhm_ms);
    assert!(p.energy_mj > 5.0 && p.energy_mj < 40.0, "energy {:.1} MJ", p.energy_mj);
    assert!(p.peak_fuel > 100.0 && p.peak_fuel < 600.0, "fuel {:.0} C", p.peak_fuel);
    assert!(r.scrammed && r.scram_why == "end of pulse", "{}", r.scram_why);
    assert!(r.rods.iter().all(|x| *x < 0.01));
    assert_eq!(r.pulses, 1);
    assert!(finite(&r));
}

#[test]
fn bigger_pulse_is_sharper_and_hotter() {
    let mut a = pulse_ready();
    let mut b = a.clone();
    op(&mut a, RrCommand::PulsePreset(1.5)).unwrap();
    op(&mut b, RrCommand::PulsePreset(3.0)).unwrap();
    op(&mut a, RrCommand::Fire).unwrap();
    op(&mut b, RrCommand::Fire).unwrap();
    run(&mut a, 2.0);
    run(&mut b, 2.0);
    run(&mut a, 15.0);
    run(&mut b, 15.0);
    assert!(b.last_pulse.peak_mw > 3.0 * a.last_pulse.peak_mw, "{} vs {}", b.last_pulse.peak_mw, a.last_pulse.peak_mw);
    assert!(b.last_pulse.fwhm_ms < a.last_pulse.fwhm_ms);
    assert!(b.last_pulse.peak_fuel > a.last_pulse.peak_fuel);
}

#[test]
fn pulse_interlocks() {
    let mut r = ResearchReactor::at_power(5, 500.0);
    assert!(op(&mut r, RrCommand::Fire).is_err(), "not in pulse mode");
    assert!(op(&mut r, RrCommand::Mode(RrMode::Pulse)).is_err(), "pulse mode above 1 kW");
    op(&mut r, RrCommand::PulsePreset(9.0)).unwrap();
    assert!(r.pulse_preset <= 3.2);
    assert!(op(&mut r, RrCommand::RodStep(Rod::Transient, 0.1)).is_err());
    // operators may not fire: supervisor only
    let mut p = pulse_ready();
    assert!(p.command(RrCommand::Fire, "ro", Role::Operator).is_err());
    assert!(p.command(RrCommand::Fire, "ss", Role::Supervisor).is_ok());
}

#[test]
fn manual_scram_and_reset() {
    let mut r = ResearchReactor::at_power(6, 2000.0);
    op(&mut r, RrCommand::Scram).unwrap();
    assert!(op(&mut r, RrCommand::ScramReset).is_err(), "rods still falling");
    run(&mut r, 120.0);
    assert!(r.indicated_kw() < 20.0, "{:.1} kW", r.indicated_kw());
    op(&mut r, RrCommand::ScramReset).unwrap();
    assert!(!r.scrammed);
    assert!(op(&mut r, RrCommand::RodStep(Rod::Shim, 0.05)).is_ok());
}

#[test]
fn pump_trip_at_power_scrams() {
    let mut r = ResearchReactor::at_power(7, 2000.0);
    op(&mut r, RrCommand::Inject(RrMalfunction::PumpTrip)).unwrap();
    run(&mut r, 10.0);
    assert!(r.scrammed);
    assert!(r.scram_why.contains("flow"), "{}", r.scram_why);
}

#[test]
fn pool_leak_alarms_then_scrams() {
    let mut r = ResearchReactor::at_power(8, 1000.0);
    op(&mut r, RrCommand::Inject(RrMalfunction::PoolLeak)).unwrap();
    let mut alarmed = false;
    for _ in 0..400 {
        run(&mut r, 10.0);
        alarmed |= r.alarms.is_active("RR-POOL-LO");
        if r.scrammed {
            break;
        }
    }
    assert!(alarmed, "pool level alarm");
    assert!(r.scrammed && r.scram_why.contains("pool level"), "{}", r.scram_why);
}

#[test]
fn loss_of_power_drops_the_rods() {
    let mut r = ResearchReactor::at_power(9, 2000.0);
    r.powered = false;
    run(&mut r, 5.0);
    assert!(r.scrammed);
    assert!(r.rods[..3].iter().all(|x| *x < 0.01));
}

#[test]
fn shim_rod_drop_reduces_power() {
    let mut r = ResearchReactor::at_power(10, 2000.0);
    op(&mut r, RrCommand::Inject(RrMalfunction::ShimRodDrop)).unwrap();
    run(&mut r, 60.0);
    assert!(r.indicated_kw() < 500.0, "{:.0} kW", r.indicated_kw());
}

#[test]
fn beam_area_interlock() {
    let mut r = ResearchReactor::at_power(11, 2000.0);
    op(&mut r, RrCommand::AreaClear(1, false)).unwrap();
    assert!(op(&mut r, RrCommand::Shutter(1, true)).is_err());
    op(&mut r, RrCommand::AreaClear(1, true)).unwrap();
    op(&mut r, RrCommand::Shutter(1, true)).unwrap();
    let ar0 = r.ar41_bq_s;
    run(&mut r, 30.0);
    assert!(r.ports[1].flux > 0.0);
    assert!(r.ar41_bq_s >= ar0);
}

#[test]
fn every_malfunction_stays_finite() {
    for m in RrMalfunction::ALL {
        let mut r = ResearchReactor::at_power(12, 2000.0);
        op(&mut r, RrCommand::Inject(m)).unwrap();
        run(&mut r, 300.0);
        assert!(finite(&r), "{m:?}");
        assert!(r.t_fuel < 700.0, "{m:?}: fuel {:.0}", r.t_fuel);
        op(&mut r, RrCommand::Clear).unwrap();
        run(&mut r, 10.0);
        assert!(finite(&r), "{m:?} cleared");
    }
}

#[test]
fn serde_round_trip() {
    let mut r = ResearchReactor::at_power(13, 1500.0);
    op(&mut r, RrCommand::Load(0, Product::I131)).unwrap();
    run(&mut r, 30.0);
    let js = serde_json::to_string(&r).unwrap();
    let mut back: ResearchReactor = serde_json::from_str(&js).unwrap();
    back.post_load();
    run(&mut r, 20.0);
    run(&mut back, 20.0);
    assert!((r.power_mw() - back.power_mw()).abs() < 1e-9);
    assert!((r.positions[0].gbq - back.positions[0].gbq).abs() < 1e-6);
}

#[test]
fn isotopes_reach_the_laboratory() {
    let mut cfg = resolve("large-sc-tokamak").unwrap();
    cfg.pulse.flattop = 30.0;
    let mut s = Site::new(Engine::new(cfg, 1, false), 1);
    s.rr = ResearchReactor::at_power(14, 2000.0);
    let ro = Operator { name: "rr".into(), role: Role::Supervisor, desk: Desk::ResearchReactor, team: String::new() };
    let smr = Operator { name: "ro".into(), role: Role::Operator, desk: Desk::Smr, team: String::new() };
    assert!(s.command(SiteCommand::Rr(RrCommand::Load(0, Product::I131)), &smr).is_err(), "desk check");
    s.command(SiteCommand::Rr(RrCommand::Load(0, Product::I131)), &ro).unwrap();
    s.command(SiteCommand::Rr(RrCommand::Load(1, Product::Sm153)), &ro).unwrap();
    s.advance(600.0);
    assert!(s.rr.positions[0].gbq > 0.0);
    let before = s.u.iso.targets.len();
    s.command(SiteCommand::Rr(RrCommand::Unload(0)), &ro).unwrap();
    s.command(SiteCommand::Rr(RrCommand::Unload(1)), &ro).unwrap();
    s.advance(1.0);
    assert_eq!(s.u.iso.targets.len(), before + 2);
    assert!(s.u.iso.targets.iter().any(|t| t.product == Product::I131 && t.gbq > 0.0));
    assert!(s.u.iso.targets.iter().any(|t| t.product == Product::Sm153 && t.gbq > 0.0));
}

#[test]
fn site_stack_release_follows_power() {
    let mut cfg = resolve("large-sc-tokamak").unwrap();
    cfg.pulse.flattop = 30.0;
    let mut s = Site::new(Engine::new(cfg, 2, false), 2);
    s.rr = ResearchReactor::at_power(15, 2000.0);
    s.advance(30.0);
    assert!(s.rr.ar41_bq_s > 1e5);
    assert!(!s.rr.scrammed, "{}", s.rr.scram_why);
}
