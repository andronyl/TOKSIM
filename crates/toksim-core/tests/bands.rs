//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Parity with the Python reference model: late flat-top means for each
//! scenario (seeds 3-5, 100 s flat-top), Python values from TOKSIM 1.
use toksim_core::config::resolve;
use toksim_core::engine::{Command, Engine, Phase};
use toksim_core::plant::magnets::TfState;

struct Stats {
    pfus: f64,
    q: f64,
    w: f64,
    nbar: f64,
    te0: f64,
    flat: f64,
    reason: String,
}

fn run(name: &str, seed: u64) -> Stats {
    let mut cfg = resolve(name).unwrap();
    cfg.pulse.flattop = 100.0;
    let mut e = Engine::new(cfg, seed, false);
    e.command(Command::TfEnergise).unwrap();
    let mut started = 0;
    let (mut s_p, mut s_w, mut s_n, mut s_t, mut qs) = (0.0, 0.0, 0.0, 0.0, Vec::new());
    let mut n: f64 = 0.0;
    while e.t < 3000.0 {
        e.step();
        if e.mag.tf_state == TfState::AtField
            && e.phase == Phase::Idle
            && e.pulses.iter().all(|p| p.reason.starts_with("breakdown failed"))
            && started < 3
            && e.start_pulse().is_ok()
        {
            started += 1;
        }
        if e.phase == Phase::FlatTop && e.phase_t > 50.0 && e.step_count.is_multiple_of(10) {
            s_p += e.v.p_fus;
            s_w += e.v.w_th;
            s_n += e.v.nbar;
            s_t += e.v.te0;
            qs.push(e.v.q_plasma);
            n += 1.0;
        }
        if e.pulses.last().is_some_and(|p| !p.reason.starts_with("breakdown failed")) {
            break;
        }
    }
    qs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = e.pulses.last().unwrap();
    Stats {
        pfus: s_p / n.max(1.0),
        q: qs.get(qs.len() / 2).copied().unwrap_or(0.0),
        w: s_w / n.max(1.0),
        nbar: s_n / n.max(1.0),
        te0: s_t / n.max(1.0),
        flat: p.t_flattop,
        reason: p.reason.clone(),
    }
}

fn check(name: &str, pfus: f64, q: f64, w: f64, nbar: f64, te0: f64) {
    let mut acc = [0.0; 5];
    for seed in 3..=5 {
        let s = run(name, seed);
        assert!(!s.reason.contains("disruption"), "{name} seed {seed}: {}", s.reason);
        eprintln!("{name} seed {seed}: pfus {:.1} q {:.2} w {:.1} nbar {:.3} te0 {:.2} flat {:.1} {}", s.pfus, s.q, s.w, s.nbar, s.te0, s.flat, s.reason);
        for (a, v) in acc.iter_mut().zip([s.pfus, s.q, s.w, s.nbar, s.te0]) {
            *a += v / 3.0;
        }
    }
    let within = |v: f64, r: f64, tol: f64| (v / r - 1.0).abs() <= tol;
    assert!(within(acc[0], pfus, 0.10), "{name} P_fus {:.1} vs {pfus}", acc[0]);
    assert!(within(acc[1], q, 0.20), "{name} Q {:.2} vs {q}", acc[1]);
    assert!(within(acc[2], w, 0.08), "{name} W {:.1} vs {w}", acc[2]);
    assert!(within(acc[3], nbar, 0.03), "{name} nbar {:.3} vs {nbar}", acc[3]);
    assert!(within(acc[4], te0, 0.08), "{name} Te0 {:.2} vs {te0}", acc[4]);
}

#[test]
fn large_sc_tokamak_matches_reference() {
    check("large-sc-tokamak", 456.0, 9.7, 319.0, 1.010, 21.1);
}

/// The compact scenario gained strike-point sweeping (divertor_spread 60 -> 110) and
/// seeding during ramp-up in TOKSIM 2.  The TOKSIM 1 reference (143 MW) contained
/// tungsten contamination from divertor melting at flat-top entry; these values are the
/// clean-divertor operating point (matches TOKSIM 1 before melt-driven W influx: ~180 MW, Q ~7).
#[test]
fn compact_hts_matches_reference() {
    check("compact-hts", 180.0, 7.0, 27.2, 3.155, 29.3);
}

#[test]
fn demo_class_matches_reference() {
    check("demo-class", 1389.0, 13.8, 1031.0, 0.580, 35.7);
}

#[test]
fn pilot_plant_matches_reference() {
    check("pilot-plant-hts", 233.0, 4.6, 92.1, 1.270, 26.6);
}
