//! Property tests: invariants that must hold for any input, not just the
//! cases the scenario tests happen to visit.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use toksim_core::config::{dump_toml, from_toml_str, resolve};
use toksim_core::engine::trend::Trend;
use toksim_core::engine::{Command, Engine, Role};
use toksim_core::rr::{ResearchReactor, Rod, RrCommand};
use toksim_core::site::ecc::EccTask;
use toksim_core::smr::props::Kinetics;

fn cases(n: u32) -> ProptestConfig {
    ProptestConfig { cases: n, ..ProptestConfig::default() }
}

proptest! {
    #![proptest_config(cases(64))]

    /// Point kinetics stays finite and non-negative for any reactivity history
    /// within +-0.9 $ (prompt critical is 1 $).
    #[test]
    fn kinetics_stays_physical(rhos in prop::collection::vec(-0.06f64..0.0058, 1..40)) {
        let mut k = Kinetics::equilibrium(1.0, true);
        for rho in rhos {
            for _ in 0..50 {
                k.step(rho, 0.01);
            }
            prop_assert!(k.n.is_finite() && k.n >= 0.0, "n = {}", k.n);
            prop_assert!(k.c.iter().all(|c| c.is_finite() && *c >= 0.0));
            prop_assert!(k.xenon.is_finite() && k.xenon >= 0.0);
        }
    }

    /// A historian survives a round trip through its binary format.
    #[test]
    fn trend_round_trip(rows in prop::collection::vec(prop::collection::vec(-1e6f32..1e6, 3), 1..200)) {
        let mut tr = Trend::with_channels(1000, 3);
        for (i, r) in rows.iter().enumerate() {
            let vals: Vec<f64> = r.iter().map(|&x| f64::from(x)).collect();
            tr.append_row(i as f64 * 0.1, &vals);
        }
        let b = tr.to_bytes(usize::MAX);
        let back = Trend::from_bytes(&b, 3).unwrap();
        prop_assert_eq!(back.len(), tr.len());
        for i in 0..tr.len() {
            prop_assert_eq!(back.row(i), tr.row(i));
        }
    }

    /// Arbitrary bytes are rejected, never a panic.
    #[test]
    fn trend_rejects_garbage(b in prop::collection::vec(any::<u8>(), 0..512), nch in 0usize..8) {
        let _ = Trend::from_bytes(&b, nch);
    }

    /// Arbitrary TOML text is rejected or accepted, never a panic.
    #[test]
    fn config_parser_never_panics(text in "\\PC{0,400}") {
        let _ = from_toml_str(&text, "fuzz");
    }

    /// The research reactor accepts or refuses any command sequence and keeps
    /// its state physical.
    #[test]
    fn research_reactor_any_commands(cmds in prop::collection::vec((0u8..8, 0usize..3, -0.2f64..1.2), 1..30)) {
        let mut r = ResearchReactor::new(7);
        for (k, i, x) in cmds {
            let rod = [Rod::Safety, Rod::Shim, Rod::Reg][i];
            let c = match k {
                0 => RrCommand::Scram,
                1 => RrCommand::ScramReset,
                2 => RrCommand::RodStep(rod, x - 0.5),
                3 => RrCommand::Auto(x > 0.5),
                4 => RrCommand::Demand(x * 2000.0),
                5 => RrCommand::Fire,
                6 => RrCommand::PulsePreset(x * 3.0),
                _ => RrCommand::Pump(x > 0.5),
            };
            let _ = r.command(c, "prop", Role::Instructor);
            for _ in 0..20 {
                r.step();
            }
            prop_assert!(r.v.power_kw.is_finite() && r.v.power_kw >= 0.0, "power {}", r.v.power_kw);
        }
    }
}

proptest! {
    #![proptest_config(cases(12))]

    /// The tokamak accepts or refuses any sequence of operator commands without
    /// panicking, and its state stays finite.
    #[test]
    fn engine_any_commands(cmds in prop::collection::vec(0u8..12, 1..25)) {
        let mut e = Engine::new(resolve("compact-hts").unwrap(), 3, false);
        e.info.role = Role::Instructor;
        for k in cmds {
            let c = match k {
                0 => Command::TfEnergise,
                1 => Command::TfDeenergise,
                2 => Command::StartPulse,
                3 => Command::SoftStop,
                4 => Command::FastShutdown,
                5 => Command::DmsArm(true),
                6 => Command::DmsFire,
                7 => Command::AckAll,
                8 => Command::ResetProtection,
                9 => Command::VentVessel,
                10 => Command::PumpDownVessel,
                _ => Command::SetAutoCycle(true),
            };
            let _ = e.command(c);
            e.advance(2.0);
            prop_assert!(e.v.ip.is_finite() && e.v.p_fus.is_finite() && e.v.w_th.is_finite());
        }
    }
}

/// Every built-in configuration survives a TOML round trip unchanged.
#[test]
fn config_round_trip() {
    for name in ["large-sc-tokamak", "compact-hts", "pilot-plant-hts", "demo-class"] {
        let cfg = resolve(name).unwrap();
        let text = dump_toml(&cfg);
        let back = from_toml_str(&text, name).unwrap();
        assert_eq!(dump_toml(&back), text, "{name}");
    }
}

/// Checklist task keys round-trip through text and serde.
#[test]
fn ecc_task_keys_round_trip() {
    for t in EccTask::ALL {
        assert_eq!(EccTask::from_key(t.key()), Some(t));
        let j = serde_json::to_string(&t).unwrap();
        assert_eq!(j, format!("\"{}\"", t.key()));
        assert_eq!(serde_json::from_str::<EccTask>(&j).unwrap(), t);
    }
}

/// Found by the `historian` fuzz target: a forged row count made the length
/// check wrap around and the decoder read past the buffer.
#[test]
fn historian_row_count_cannot_overflow() {
    let b: [u8; 35] = [84, 79, 75, 72, 73, 83, 84, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 84, 49, 10, 215, 223, 215, 193, 100, 42, 0, 226, 226];
    for nch in [0, 3, 76] {
        assert!(Trend::from_bytes(&b, nch).is_err());
    }
    let mut forged = b"TOKHIST1".to_vec();
    forged.extend_from_slice(&0u32.to_le_bytes());
    forged.extend_from_slice(&1u32.to_le_bytes());
    forged.extend_from_slice(&(u64::MAX / 4).to_le_bytes());
    assert!(Trend::from_bytes(&forged, 0).is_err());
}
