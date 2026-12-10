//! Golden scenario regression: every training scenario is started with a fixed
//! seed and run unattended for a few minutes of plant time; a trace of key
//! plant values is compared with the recorded one in `tests/golden/`.
//!
//! A difference means the plant now behaves differently. If that is intended,
//! re-record with `UPDATE_GOLDEN=1 cargo test --release --test golden` and
//! review the diff of the golden files like any other change.
//!
//! The traces are exact to six significant figures. Transcendental functions
//! come from the platform's maths library, so CI compares them on Linux only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fmt::Write;
use toksim_core::scenario;

/// Plant time to run each scenario for [s].
const RUN: f64 = 180.0;
/// Trace interval [s].
const EVERY: f64 = 15.0;

fn sig(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return format!("{x}");
    }
    format!("{x:.5e}")
}

fn trace(id: &str) -> String {
    let mut s = scenario::start(id, 7).unwrap();
    let mut out = String::new();
    writeln!(out, "# {id}: t  tok.ip tok.p_fus  smr.aprm smr.level smr.p smr.core_damage  rr.kw  util.freq util.p_load  ecc.declared boundary_mSv  alarms")
        .unwrap();
    let mut t = 0.0;
    while t <= RUN {
        let alarms = s.tok.alarms.alarms.values().filter(|a| a.active).count() + s.u.alarms.alarms.values().filter(|a| a.active).count();
        writeln!(
            out,
            "{t:5.0}  {} {}  {} {} {} {}  {}  {} {}  {} {}  {alarms}",
            sig(s.tok.v.ip),
            sig(s.tok.v.p_fus),
            sig(s.smr.v.aprm),
            sig(s.smr.v.level),
            sig(s.smr.v.p),
            sig(s.smr.v.core_damage),
            sig(s.rr.v.power_kw),
            sig(s.u.v.freq),
            sig(s.u.v.p_load),
            s.u.ecc.declared,
            sig(s.boundary_dose()),
        )
        .unwrap();
        s.advance(EVERY);
        t += EVERY;
    }
    out
}

#[test]
fn scenarios_match_their_golden_traces() {
    if !cfg!(target_os = "linux") {
        eprintln!("golden traces are compared on Linux only (platform maths libraries differ in the last bits)");
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    let mut failed = Vec::new();
    for def in scenario::scenarios() {
        let got = trace(def.id);
        let path = dir.join(format!("{}.txt", def.id));
        if update {
            std::fs::write(&path, &got).unwrap();
            continue;
        }
        let want = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("no golden trace {} (record with UPDATE_GOLDEN=1)", path.display()));
        if got != want {
            let first = got.lines().zip(want.lines()).find(|(a, b)| a != b).map(|(a, b)| format!("\n  got:  {a}\n  want: {b}")).unwrap_or_default();
            failed.push(format!("{}{first}", def.id));
        }
    }
    assert!(failed.is_empty(), "plant behaviour changed in {} scenario(s):\n{}", failed.len(), failed.join("\n"));
}
