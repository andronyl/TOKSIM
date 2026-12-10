//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Diagnostic: run SBR-1 through a few transients and print the state.
use toksim_core::smr::{DT, PortTarget, PortableKind, Smr, SmrCommand, SmrMalfunction};

fn show(s: &Smr, tag: &str) {
    println!(
        "{tag:>10} t={:7.1} n={:.4} q={:6.1}MW p={:.3} lvl={:+.2} void={:.3} osc={:+.4} flow={:.3} fw={:5.1} st={:5.1} tcv={:.3} bp={:.3} pe={:5.1} tf={:5.0} tw={:5.1} rho={:+7.1} srv={:.1} trip={} fo={} mode={:?} pool={:.1} pdw={:.4} mcpr={:.2}",
        s.t,
        s.kin.n,
        s.q_core() / 1e6,
        s.p,
        s.level,
        s.void,
        s.osc.0,
        s.flow,
        s.w_fw,
        s.w_steam.total(),
        s.tv,
        s.bp_pos,
        s.p_e,
        s.t_fuel,
        s.t_w,
        s.rho_pcm,
        s.w_steam.srv,
        s.tripped,
        s.first_out,
        s.mode,
        s.cont.pool_t,
        s.cont.p_dw,
        s.limits().0
    );
}

fn run(s: &mut Smr, secs: f64, every: f64, tag: &str) {
    let n = (secs / DT) as usize;
    let k = ((every / DT) as usize).max(1);
    for i in 0..n {
        s.step(true);
        if i % k == 0 {
            show(s, tag);
        }
    }
}

fn main() {
    let which = std::env::args().nth(1).unwrap_or_else(|| "steady".into());
    match which.as_str() {
        "steady" => {
            let mut s = Smr::new(1);
            show(&s, "init");
            run(&mut s, 300.0, 30.0, "steady");
        }
        "ttrip" => {
            let mut s = Smr::new(1);
            run(&mut s, 10.0, 10.0, "pre");
            s.inject(SmrMalfunction::TurbineTrip);
            run(&mut s, 120.0, 2.0, "ttrip");
        }
        "rpt" => {
            let mut s = Smr::new(1);
            run(&mut s, 10.0, 10.0, "pre");
            s.inject(SmrMalfunction::RecircTrip);
            run(&mut s, 240.0, 2.0, "rpt");
        }
        "msiv" => {
            let mut s = Smr::new(1);
            run(&mut s, 10.0, 10.0, "pre");
            s.inject(SmrMalfunction::MsivClosure);
            run(&mut s, 120.0, 2.0, "msiv");
        }
        "atws" => {
            let mut s = Smr::new(1);
            run(&mut s, 10.0, 10.0, "pre");
            s.inject(SmrMalfunction::AtwsHydraulic);
            s.inject(SmrMalfunction::MsivClosure);
            run(&mut s, 600.0, 10.0, "atws");
        }
        "sbo" => {
            let mut s = Smr::new(1);
            s.inject(SmrMalfunction::Sbo);
            run(&mut s, 4.0 * 3600.0, 300.0, "sbo");
        }
        "rptrods" => {
            let mut s = Smr::new(1);
            run(&mut s, 10.0, 10.0, "pre");
            s.inject(SmrMalfunction::RecircTrip);
            run(&mut s, 15.0, 5.0, "rpt");
            for g in [11usize, 10] {
                let _ = s.command(SmrCommand::RodDriveIn(g), "op", toksim_core::engine::info::Role::Engineer);
            }
            run(&mut s, 240.0, 5.0, "rods");
        }
        "melt" => {
            let mut s = Smr::new(10);
            s.inject(SmrMalfunction::Sbo);
            s.inject(SmrMalfunction::RcicTrip);
            s.inject(SmrMalfunction::HpcfFail);
            let _ = s.command(SmrCommand::Deploy(PortableKind::FireEngine, PortTarget::RpvInjection), "op", toksim_core::engine::info::Role::Engineer);
            for _ in 0..(8 * 12) {
                for _ in 0..(300.0 / DT) as usize {
                    s.step(false);
                }
                show(&s, "melt");
                println!(
                    "   dc={} batt={:.2} srv={:?} msiv={:?} alt={:.1} lvl={:.2} edg={:?} bus={:?}",
                    s.elec.dc,
                    s.elec.battery,
                    s.srv.iter().map(|x| x.open).collect::<Vec<_>>(),
                    s.msiv,
                    s.eccs.w_alt,
                    s.level,
                    s.elec.edg,
                    s.elec.bus_1e
                );
            }
        }
        "hsb" => {
            let mut s = Smr::hot_standby(1);
            show(&s, "init");
            run(&mut s, 300.0, 30.0, "hsb");
        }
        "cold" => {
            let mut s = Smr::cold_shutdown(1);
            show(&s, "init");
            run(&mut s, 300.0, 60.0, "cold");
        }
        _ => {}
    }
}
