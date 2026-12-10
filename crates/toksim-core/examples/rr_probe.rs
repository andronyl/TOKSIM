//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Diagnostic: SRR-1 to power and a pulse.
use toksim_core::engine::info::Role;
use toksim_core::rr::{ResearchReactor, Rod, RrCommand, RrMode};

fn show(r: &ResearchReactor, tag: &str) {
    println!(
        "{tag:>8} t={:7.2} P={:10.3} kW rho={:+6.3}$ Tf={:6.1} Tp={:5.1} lvl={:4.2} rods={:?} per={:8.1} scram={} {}",
        r.t,
        r.power_mw() * 1e3,
        r.rho,
        r.t_fuel,
        r.t_pool,
        r.level,
        r.rods.map(|x| (x * 100.0).round()),
        r.v.period,
        r.scrammed,
        r.scram_why
    );
}

fn main() {
    let mut r = ResearchReactor::new(1);
    let op = |r: &mut ResearchReactor, c| r.command(c, "op", Role::Supervisor).unwrap();
    op(&mut r, RrCommand::Mode(RrMode::Steady));
    op(&mut r, RrCommand::Pump(true));
    op(&mut r, RrCommand::Diffuser(true));
    for _ in 0..20 {
        let _ = r.command(RrCommand::RodStep(Rod::Safety, 0.05), "op", Role::Operator);
    }
    // approach to critical on the shim
    for k in 0..400 {
        for _ in 0..500 {
            r.step();
        }
        if r.v.period <= 0.0 || r.v.period > 60.0 {
            let _ = r.command(RrCommand::RodStep(Rod::Shim, 0.02), "op", Role::Operator);
        }
        if r.power_mw() > 0.05 {
            break;
        }
        if k % 20 == 0 {
            show(&r, "approach");
        }
    }
    op(&mut r, RrCommand::Demand(2000.0));
    op(&mut r, RrCommand::Auto(true));
    for _ in 0..80 {
        for _ in 0..1000 {
            r.step();
        }
        if r.rods[2] > 0.9 && r.power_mw() < 1.9 {
            let _ = r.command(RrCommand::RodStep(Rod::Shim, 0.02), "op", Role::Operator);
        }
        show(&r, "power");
    }
    // pulse: scram, reset at low power, pulse mode
    op(&mut r, RrCommand::Scram);
    for _ in 0..(600 * 100) {
        r.step();
    }
    show(&r, "down");
    op(&mut r, RrCommand::ScramReset);
    op(&mut r, RrCommand::Mode(RrMode::Pulse));
    op(&mut r, RrCommand::PulsePreset(2.0));
    // bring to just critical at low power with the shim
    for _ in 0..200 {
        for _ in 0..500 {
            r.step();
        }
        if r.rho < -0.02 {
            let _ = r.command(RrCommand::RodStep(Rod::Shim, 0.01), "op", Role::Operator);
        }
        if r.rho > -0.02 {
            break;
        }
    }
    show(&r, "ready");
    let m = r.command(RrCommand::Fire, "op", Role::Supervisor);
    println!("{m:?}");
    for _ in 0..20 {
        for _ in 0..10 {
            r.step();
        }
        show(&r, "pulse");
    }
    for _ in 0..2000 {
        r.step();
    }
    show(&r, "after");
    println!("{:?}", r.last_pulse);
}
