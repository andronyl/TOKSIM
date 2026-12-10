//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Record a scripted run of the SBR-1 turbine trip exercise and save it as an
//! after-action review recording (for the manual's screenshots and demos).
//! Usage: cargo run --release --example aar_demo -- out.json
use toksim_core::aar::Recorder;
use toksim_core::engine::info::Role;
use toksim_core::site::{Desk, Operator, SiteCommand};
use toksim_core::smr::{ModeSwitch, SmrCommand};

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "aar_demo.json".into());
    let Ok(mut s) = toksim_core::scenario::start("T3-SBR-SCRAM", 5) else { return };
    let op = Operator { name: "suzuki".into(), role: Role::Supervisor, desk: Desk::Supervisor, team: String::new() };
    let mut rec = Recorder::new(&s, 5.0);
    let mut sd = false;
    while s.scenario.as_ref().is_some_and(|r| !r.is_finished() && s.t() - r.t0 < 900.0) {
        for _ in 0..200 {
            s.step();
            rec.observe(&s);
        }
        if s.smr.tripped && s.smr.rods.all_in() && !sd && s.t() - s.smr.trip_time > 20.0 {
            let ph = SmrCommand::Mode(ModeSwitch::Shutdown).point_and_call().unwrap_or_default();
            let _ = s.command(SiteCommand::PointCall(ph), &op);
            let _ = s.command(SiteCommand::Smr(SmrCommand::Mode(ModeSwitch::Shutdown)), &op);
            sd = true;
        }
        if s.smr.ann.bell && s.t() - s.smr.trip_time > 40.0 {
            let _ = s.command(SiteCommand::Smr(SmrCommand::AnnSilence), &op);
            let _ = s.command(SiteCommand::Smr(SmrCommand::AnnAck), &op);
        }
    }
    let r = rec.finish(&s);
    match r.to_json() {
        Ok(js) => {
            if let Err(e) = std::fs::write(&out, js) {
                eprintln!("{e}");
            } else {
                println!("{} frames, {} marks -> {out}", r.frames.len(), r.marks.len());
            }
        }
        Err(e) => eprintln!("{e}"),
    }
}
