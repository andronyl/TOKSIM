//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! After-action review: recording, replay data, ideal response and report.
use toksim_core::aar::{self, MarkKind, Recorder, Recording};
use toksim_core::engine::info::Role;
use toksim_core::scenario;
use toksim_core::site::{Desk, Operator, Site, SiteCommand};
use toksim_core::smr::{ModeSwitch, SmrCommand};

fn op() -> Operator {
    Operator { name: "trainee".into(), role: Role::Supervisor, desk: Desk::Supervisor, team: String::new() }
}

fn advance(s: &mut Site, rec: &mut Recorder, secs: f64) {
    for _ in 0..(secs / 0.01).round() as usize {
        s.step();
        rec.observe(s);
    }
}

fn scram_run() -> Recording {
    let mut s = scenario::start("T3-SBR-SCRAM", 5).unwrap();
    let mut rec = Recorder::new(&s, 2.0);
    let mut sd = false;
    while s.t() - s.scenario.as_ref().unwrap().t0 < 400.0 {
        advance(&mut s, &mut rec, 2.0);
        if s.smr.tripped && s.smr.rods.all_in() && !sd {
            s.command(SiteCommand::PointCall(SmrCommand::Mode(ModeSwitch::Shutdown).point_and_call().unwrap_or_default()), &op()).unwrap();
            s.command(SiteCommand::Smr(SmrCommand::Mode(ModeSwitch::Shutdown)), &op()).unwrap();
            sd = true;
        }
        if s.smr.ann.bell {
            s.command(SiteCommand::Smr(SmrCommand::AnnSilence), &op()).unwrap();
            s.command(SiteCommand::Smr(SmrCommand::AnnAck), &op()).unwrap();
        }
    }
    rec.finish(&s)
}

#[test]
fn records_frames_marks_and_the_ideal_response() {
    let r = scram_run();
    assert_eq!(r.scenario.as_deref(), Some("T3-SBR-SCRAM"));
    assert!(r.frames.len() > 150, "{} frames", r.frames.len());
    assert!(r.frames.iter().all(|f| f.v.len() == aar::CHANNELS.len() && f.v.iter().all(|x| x.is_finite())));
    assert!(r.marks.iter().any(|m| m.kind == MarkKind::Command && m.text.contains("SHUTDOWN")), "mode switch command recorded");
    assert!(r.marks.iter().any(|m| m.kind == MarkKind::Log && m.text.to_lowercase().contains("scram")));
    assert!(r.marks.windows(2).all(|w| w[0].t <= w[1].t), "timeline sorted");
    // no duplicates of the same command
    let n = r.marks.iter().filter(|m| m.kind == MarkKind::Command && m.text.contains("SHUTDOWN")).count();
    assert_eq!(n, 1);
    assert!(r.ideal.len() >= 4);
    for i in r.ideal.iter().take(3) {
        assert!(i.on_time(), "{i:?}");
    }
    assert!(r.summary.iter().any(|l| l.contains("point-and-call: 1 confirmed")), "{:?}", r.summary);
    assert!(r.score.is_some());
}

#[test]
fn replay_data_and_round_trip() {
    let r = scram_run();
    let d = r.duration();
    assert!(d > 390.0 && d < 420.0, "{d}");
    let i = r.frame_at(r.t0 + 100.0).unwrap();
    assert!(r.frames[i].t <= r.t0 + 100.0 && r.frames[i + 1].t > r.t0 + 100.0);
    assert_eq!(r.frame_at(-1e9), Some(0));
    assert_eq!(r.frame_at(1e12), Some(r.frames.len() - 1));
    let aprm = r.series(0);
    assert!(aprm.first().unwrap().1 > 90.0 && aprm.last().unwrap().1 < 5.0, "APRM falls after the scram");
    assert!(r.marks_until(r.t0 + 30.0).all(|m| m.t <= r.t0 + 30.0));
    let js = r.to_json().unwrap();
    let back = Recording::from_json(&js).unwrap();
    assert_eq!((back.frames.len(), back.marks.len(), &back.ideal, &back.title), (r.frames.len(), r.marks.len(), &r.ideal, &r.title));
    assert!(back.frames.iter().zip(&r.frames).all(|(a, b)| (a.t - b.t).abs() < 1e-9 && a.v == b.v));
    let newer = js.replacen("\"version\":1", "\"version\":99", 1);
    assert!(Recording::from_json(&newer).is_err());
    assert!(Recording::from_json("{not json").is_err());
}

#[test]
fn markdown_report_in_two_languages() {
    let r = scram_run();
    let en = aar::report::markdown(&r, &|s| s.to_string(), true);
    assert!(en.starts_with("# Shift report"));
    for h in ["## Ideal response", "## Key parameters", "## Timeline", "on time", "SBR-1 APRM"] {
        assert!(en.contains(h), "missing {h}");
    }
    let ja = |s: &str| -> String {
        match s {
            "Shift report" => "運転報告書".into(),
            "Ideal response" => "模範対応".into(),
            "on time" => "期限内".into(),
            other => other.to_string(),
        }
    };
    let jp = aar::report::markdown(&r, &ja, true);
    assert!(jp.starts_with("# 運転報告書"));
    assert!(jp.contains("## 模範対応") && jp.contains("期限内"));
    let full = aar::report::markdown(&r, &|s| s.to_string(), false);
    assert!(full.len() >= en.len());
    assert_eq!(aar::report::elapsed(3725.0), "+1:02:05");
}

#[test]
fn free_play_recording() {
    use toksim_core::config::resolve;
    use toksim_core::engine::Engine;
    let mut cfg = resolve("large-sc-tokamak").unwrap();
    cfg.pulse.flattop = 30.0;
    let mut s = Site::new(Engine::new(cfg, 1, false), 1);
    let mut rec = Recorder::new(&s, 5.0);
    advance(&mut s, &mut rec, 60.0);
    let r = rec.finish(&s);
    assert_eq!(r.title, "free play");
    assert!(r.ideal.is_empty());
    assert!((12..=14).contains(&r.frames.len()), "{}", r.frames.len());
}

#[test]
fn every_scenario_has_an_ideal_response() {
    for d in scenario::scenarios() {
        let ideal = aar::ideal_for(d.id);
        assert!(!ideal.is_empty() || d.steps.is_empty(), "{}", d.id);
    }
}
