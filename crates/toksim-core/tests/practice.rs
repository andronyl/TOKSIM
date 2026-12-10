//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Japanese operating practice: KY before work, the handover meeting and
//! point-and-call confirmation.
use toksim_core::config::resolve;
use toksim_core::engine::Engine;
use toksim_core::engine::info::Role;
use toksim_core::rr::RrCommand;
use toksim_core::site::practice::{Hazard, Topic, job_hazards};
use toksim_core::site::{Desk, Operator, Site, SiteCommand, UtilCommand};
use toksim_core::smr::SmrCommand;

fn site() -> Site {
    let mut cfg = resolve("large-sc-tokamak").unwrap();
    cfg.pulse.flattop = 30.0;
    Site::new(Engine::new(cfg, 3, false), 3)
}

fn op(name: &str, desk: Desk, role: Role) -> Operator {
    Operator { name: name.into(), role, desk, team: String::new() }
}

#[test]
fn ky_is_required_and_scored() {
    let mut s = site();
    let ss = op("ss", Desk::Supervisor, Role::Supervisor);
    s.command(SiteCommand::Util(UtilCommand::PlanJob(5)), &ss).unwrap();
    let id = s.u.ops.jobs[0].id;
    assert!(s.command(SiteCommand::Util(UtilCommand::ReleaseJob(id)), &ss).is_err());
    assert!(s.command(SiteCommand::Util(UtilCommand::Ky(id, vec![], "x".into())), &ss).is_err(), "no hazards named");
    assert!(s.command(SiteCommand::Util(UtilCommand::Ky(id, vec![Hazard::Pressure], " ".into())), &ss).is_err(), "no countermeasure");
    let r = s.command(SiteCommand::Util(UtilCommand::Ky(id, vec![Hazard::Pressure], "vent before opening".into())), &ss).unwrap();
    assert!(r.contains("not named"), "{r}");
    let ky = s.u.ops.jobs[0].ky.clone().unwrap();
    assert_eq!(ky.missed, vec![Hazard::Cryogenic, Hazard::OxygenDeficiency]);
    assert_eq!(s.u.practice.ky_held, 1);
    assert_eq!(s.u.practice.ky_missed, 2);
    s.command(SiteCommand::Util(UtilCommand::ReleaseJob(id)), &ss).unwrap();
    assert!(s.command(SiteCommand::Util(UtilCommand::Ky(id, vec![Hazard::Pressure], "again".into())), &ss).is_err(), "KY before release only");
}

#[test]
fn a_full_ky_brings_no_accidents() {
    let mut s = site();
    let ss = op("ss", Desk::Supervisor, Role::Supervisor);
    s.command(SiteCommand::Util(UtilCommand::PlanJob(5)), &ss).unwrap();
    let id = s.u.ops.jobs[0].id;
    let all = job_hazards(5, 0.0);
    s.command(SiteCommand::Util(UtilCommand::Ky(id, all, "vent, warm, ventilate, O2 monitor worn".into())), &ss).unwrap();
    s.command(SiteCommand::Util(UtilCommand::ReleaseJob(id)), &ss).unwrap();
    s.advance(2.0 * 3600.0);
    assert_eq!(s.u.practice.near_misses + s.u.practice.injuries, 0);
}

#[test]
fn snow_adds_a_hazard_outdoors() {
    assert!(job_hazards(7, 20.0).contains(&Hazard::SlipSnow));
    assert!(!job_hazards(7, 0.0).contains(&Hazard::SlipSnow));
    assert!(!job_hazards(8, 50.0).contains(&Hazard::SlipSnow), "indoor job");
    for k in 0..12 {
        assert!(!job_hazards(k, 0.0).is_empty());
    }
}

#[test]
fn handover_meeting() {
    let mut s = site();
    s.advance(10.0);
    let out = op("tanaka", Desk::Supervisor, Role::Supervisor);
    let inc = op("suzuki", Desk::Supervisor, Role::Supervisor);
    assert!(s.command(SiteCommand::Util(UtilCommand::HandoverComplete), &inc).is_err(), "no meeting");
    s.command(SiteCommand::Util(UtilCommand::HandoverStart), &out).unwrap();
    assert!(s.command(SiteCommand::Util(UtilCommand::HandoverStart), &out).is_err());
    let m = s.u.practice.meeting.clone().unwrap();
    assert_eq!(m.items.len(), 7);
    assert!(m.items.iter().any(|i| i.topic == Topic::PlantStatus && i.text.contains("SBR-1")));
    assert!(s.command(SiteCommand::Util(UtilCommand::HandoverComplete), &inc).is_err(), "items not confirmed");
    for i in 0..m.items.len() {
        s.command(SiteCommand::Util(UtilCommand::HandoverAck(i)), &inc).unwrap();
    }
    assert!(s.command(SiteCommand::Util(UtilCommand::HandoverComplete), &out).is_err(), "the incoming supervisor completes it");
    s.command(SiteCommand::Util(UtilCommand::HandoverComplete), &inc).unwrap();
    assert!(s.u.practice.meeting.is_none());
    let done = s.u.practice.meetings.last().unwrap();
    assert_eq!(done.incoming.as_deref(), Some("suzuki"));
    assert!(s.u.practice.last_handover > 0.0);
    // the meeting survives a save
    let js = serde_json::to_string(&s.u.practice).unwrap();
    let back: toksim_core::site::practice::Practice = serde_json::from_str(&js).unwrap();
    assert_eq!(back, s.u.practice);
}

#[test]
fn point_and_call_is_counted() {
    let mut s = site();
    let ro = op("ro", Desk::Smr, Role::Operator);
    let phrase = SmrCommand::ManualScram.point_and_call().expect("scram has a call");
    // without the call: still executed, but counted
    s.command(SiteCommand::Smr(SmrCommand::ManualScram), &ro).unwrap();
    assert_eq!(s.u.practice.pc_skipped, 1);
    // with the call
    let mut s = site();
    s.command(SiteCommand::PointCall(phrase.clone()), &ro).unwrap();
    s.command(SiteCommand::Smr(SmrCommand::ManualScram), &ro).unwrap();
    assert_eq!((s.u.practice.pc_done, s.u.practice.pc_skipped), (1, 0));
    // a call by somebody else, or too old, does not count
    let mut s = site();
    s.command(SiteCommand::PointCall(phrase.clone()), &op("other", Desk::Supervisor, Role::Supervisor)).unwrap();
    s.command(SiteCommand::Smr(SmrCommand::ManualScram), &ro).unwrap();
    assert_eq!(s.u.practice.pc_skipped, 1);
    let mut s = site();
    let rr = op("rr", Desk::ResearchReactor, Role::Supervisor);
    let c = RrCommand::Mode(toksim_core::rr::RrMode::Steady);
    s.command(SiteCommand::PointCall(c.point_and_call().unwrap()), &rr).unwrap();
    s.advance(90.0);
    s.command(SiteCommand::Rr(c), &rr).unwrap();
    assert_eq!(s.u.practice.pc_skipped, 1, "call older than a minute");
    assert!(s.u.practice.pc_rate() < 1.0);
}
