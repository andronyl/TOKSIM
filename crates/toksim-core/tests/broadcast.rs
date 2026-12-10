//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The emergency broadcast bar goes on air for a general emergency, a tsunami
//! warning or JMA intensity 6-, and clears when the emergency ends.
use toksim_core::broadcast::{self, Trigger};
use toksim_core::config::resolve;
use toksim_core::engine::Engine;
use toksim_core::engine::info::Role;
use toksim_core::site::events::SiteEvent;
use toksim_core::site::{Desk, Operator, Site, SiteCommand, UtilCommand};

fn site() -> Site {
    let mut cfg = resolve("large-sc-tokamak").unwrap();
    cfg.pulse.flattop = 30.0;
    Site::new(Engine::new(cfg, 9, false), 9)
}

fn ss() -> Operator {
    Operator { name: "ss".into(), role: Role::Instructor, desk: Desk::Supervisor, team: String::new() }
}

#[test]
fn quiet_site_is_off_air() {
    let mut s = site();
    s.advance(30.0);
    assert!(!s.bc.active);
    assert!(s.bc.headlines.is_empty());
}

#[test]
fn general_emergency_puts_it_on_air_and_stand_down_clears_it() {
    let mut s = site();
    s.advance(5.0);
    s.command(SiteCommand::Util(UtilCommand::Declare(2)), &ss()).unwrap();
    s.advance(5.0);
    assert!(!s.bc.active, "site area emergency alone is not on air");
    s.command(SiteCommand::Util(UtilCommand::Declare(3)), &ss()).unwrap();
    s.advance(3.0);
    assert!(s.bc.active);
    assert_eq!(s.bc.triggers, vec![Trigger::GeneralEmergency]);
    assert_eq!(s.bc.serial, 1, "chime once");
    assert!(s.bc.headlines[0].ja.contains("全面緊急事態") && s.bc.headlines[0].en.contains("General emergency"));
    assert!(s.bc.bulletin_en.starts_with("This is an emergency bulletin from TSB"));
    assert!(!s.bc.bulletin_ja.is_empty());
    assert!(!s.bc.posts.is_empty());
    let b0 = s.bc.bulletin_serial;
    s.advance(broadcast::BULLETIN_EVERY + 5.0);
    assert!(s.bc.bulletin_serial > b0, "bulletins repeat");
    s.command(SiteCommand::Util(UtilCommand::Declare(0)), &ss()).unwrap();
    s.advance(3.0);
    assert!(!s.bc.active, "cleared when the emergency ends");
    assert!(s.bc.headlines.is_empty());
}

#[test]
fn tsunami_warning_puts_it_on_air() {
    let mut s = site();
    s.advance(5.0);
    s.site_event(SiteEvent::Tsunami(0.5, 20.0));
    s.advance(3.0);
    assert!(!s.bc.active, "an advisory is not enough");
    let mut s = site();
    s.advance(5.0);
    s.site_event(SiteEvent::Tsunami(5.0, 20.0));
    s.advance(3.0);
    assert!(s.bc.active);
    assert!(s.bc.triggers.contains(&Trigger::Tsunami));
    assert!(s.bc.coasts.iter().any(|c| c.region == "Sado" && c.class == 3));
    assert!(s.bc.headlines.iter().any(|h| h.ja.contains("大津波警報")));
    // the tsunami passes and the warning is lifted
    let mut on = true;
    for _ in 0..40 {
        s.advance(600.0);
        if !s.bc.active {
            on = false;
            break;
        }
    }
    assert!(!on, "warning lifted, bar cleared");
}

#[test]
fn shindo_6_lower_puts_it_on_air() {
    let mut s = site();
    s.advance(5.0);
    s.site_event(SiteEvent::Earthquake(0.08));
    s.advance(3.0);
    assert!(!s.bc.active, "shindo 5 is not enough");
    let mut s = site();
    s.advance(5.0);
    s.site_event(SiteEvent::Earthquake(0.45));
    s.advance(3.0);
    assert!(s.bc.active);
    assert!(s.bc.triggers.contains(&Trigger::Earthquake));
    assert!(s.bc.intensity.iter().any(|p| p.name == "Sado" && p.i >= 5.5));
    let niigata = s.bc.intensity.iter().find(|p| p.name == "Niigata").unwrap().i;
    let sado = s.bc.intensity.iter().find(|p| p.name == "Sado").unwrap().i;
    assert!(niigata < sado);
    s.advance(broadcast::QUAKE_HOLD + 10.0);
    assert!(!s.bc.active || s.bc.triggers.iter().all(|t| *t != Trigger::Earthquake));
}

#[test]
fn survives_a_save() {
    let mut s = site();
    s.command(SiteCommand::Util(UtilCommand::Declare(3)), &ss()).unwrap();
    s.advance(3.0);
    let js = serde_json::to_string(&s.bc).unwrap();
    let back: broadcast::Broadcast = serde_json::from_str(&js).unwrap();
    assert_eq!(back.headlines, s.bc.headlines);
    assert_eq!(back.active, s.bc.active);
}
