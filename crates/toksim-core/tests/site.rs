//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use toksim_core::config::resolve;
use toksim_core::engine::Engine;
use toksim_core::engine::info::Role;
use toksim_core::site::{Desk, Operator, Site, SiteCommand};
use toksim_core::smr::SmrCommand;

fn site() -> Site {
    let mut cfg = resolve("large-sc-tokamak").unwrap();
    cfg.pulse.flattop = 30.0;
    Site::new(Engine::new(cfg, 1, false), 1)
}

#[test]
fn grid_loss_hits_every_facility() {
    let mut s = site();
    s.advance(20.0);
    assert!(s.smr.v.gen_online && s.col.v.grid);
    let inst = Operator { name: "inst".into(), role: Role::Instructor, desk: Desk::Instructor, team: String::new() };
    // island scheme disarmed: the site bus goes dead
    s.command(SiteCommand::Util(toksim_core::site::UtilCommand::IslandArm(false)), &inst).unwrap();
    s.command(SiteCommand::SiteGridLoss, &inst).unwrap();
    s.advance(30.0);
    assert!(s.u.elec.dead, "site bus dead");
    assert!(!s.col.v.grid, "collider lost supply");
    assert!(!s.smr.elec.grid);
    assert!(s.smr.tripped || s.smr.house_load, "SMR trips or goes to house load");
    assert!(!s.tok.elec.class4, "tokamak on diesels");
    assert!(s.col.sectors.iter().all(|x| x.state != toksim_core::collider::SectorState::On));
}

#[test]
fn desks_restrict_commands() {
    let mut s = site();
    let exp = Operator { name: "shifter".into(), role: Role::Operator, desk: Desk::Experiments, team: String::new() };
    assert!(s.command(SiteCommand::Smr(SmrCommand::ManualScram), &exp).is_err());
    assert!(s.command(SiteCommand::Col(toksim_core::collider::ColCommand::Dump), &exp).is_err());
    assert!(s.command(SiteCommand::Col(toksim_core::collider::ColCommand::ExpResync(0)), &exp).is_ok());
    assert!(s.command(SiteCommand::Chat { to: None, text: "ready for injection".into(), team: None }, &exp).is_ok());
    assert!(s.command(SiteCommand::Announce("test".into()), &exp).is_err());
    let smr = Operator { name: "ro".into(), role: Role::Operator, desk: Desk::Smr, team: String::new() };
    assert!(s.command(SiteCommand::Smr(SmrCommand::AnnAck), &smr).is_ok());
    assert_eq!(s.comms.chat.len(), 1);
}

#[test]
fn site_step_is_fast_and_serialises() {
    let mut s = site();
    let t0 = std::time::Instant::now();
    s.advance(60.0);
    let us = t0.elapsed().as_secs_f64() / 6000.0 * 1e6;
    println!("site step {us:.1} us");
    assert!(us < 400.0);
    let j = serde_json::to_vec(&s).unwrap();
    println!("site state {} kB", j.len() / 1024);
    let mut b: Site = serde_json::from_slice(&j).unwrap();
    b.tok.post_load();
    b.col.post_load();
    b.smr.post_load();
    b.advance(1.0);
}
