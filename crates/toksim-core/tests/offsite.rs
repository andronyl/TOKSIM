//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Off-site emergency response: zones, orders, doses, calls, traffic and ferries.
use toksim_core::geo;
use toksim_core::offsite::*;
use toksim_core::site::env::{Environment, Release, SourceId};

fn inputs(t: f64) -> Inputs {
    Inputs { t, hour: 10.0, told: [Some(0.0), None, None, None], ..Default::default() }
}

fn run(o: &mut OffsiteResponse, env: &Environment, from: f64, secs: f64, f: impl Fn(&mut Inputs)) -> f64 {
    let mut t = from;
    while t < from + secs {
        t += 1.0;
        let mut i = inputs(t);
        f(&mut i);
        o.step(&i, env);
    }
    t
}

fn ge(i: &mut Inputs) {
    i.recommended = 3;
    i.declared = 3;
    i.told = [Some(0.0), Some(1.0), Some(1.0), Some(1.0)];
}

#[test]
fn zones_and_people() {
    let o = OffsiteResponse::new();
    assert!(o.communities.len() >= 20);
    assert!(o.zone_pop(Zone::Paz) > 1000, "PAZ {}", o.zone_pop(Zone::Paz));
    assert!(o.zone_pop(Zone::Upz) > 30000, "UPZ {}", o.zone_pop(Zone::Upz));
    assert!(o.zone_pop(Zone::Outside) > 0);
    for c in &o.communities {
        assert_eq!(c.iodine == Iodine::Distributed, c.zone == Zone::Paz, "{}", c.name);
        assert_eq!(c.home, c.pop);
    }
    assert_eq!(o.ferries.len(), 2);
    assert!(!o.active());
}

#[test]
fn quiet_day_stays_quiet() {
    let mut o = OffsiteResponse::new();
    let env = Environment::default();
    run(&mut o, &env, 0.0, 3600.0, |_| {});
    assert!(o.orders.is_empty());
    assert!(o.vehicles.is_empty());
    assert!(o.max_dose() < 1e-6);
    assert!(o.calls.is_empty());
}

#[test]
fn general_emergency_evacuates_the_paz() {
    let mut o = OffsiteResponse::new();
    let env = Environment::default();
    let t = run(&mut o, &env, 0.0, 700.0, ge);
    assert_eq!(o.known_class(), 3);
    assert!(o.orders.iter().any(|x| x.action == Action::Evacuate), "orders {:?}", o.orders);
    for c in o.communities.iter().filter(|c| c.zone == Zone::Paz) {
        assert_eq!(c.action, Action::Evacuate, "{}", c.name);
        assert_eq!(c.iodine, Iodine::Taken);
    }
    for c in o.communities.iter().filter(|c| c.zone == Zone::Upz) {
        assert_eq!(c.action, Action::Shelter, "{}", c.name);
    }
    run(&mut o, &env, t, 1800.0, ge);
    assert!(!o.vehicles.is_empty(), "evacuees on the road");
    assert!(o.vehicles.iter().all(|v| v.x.is_finite() && v.y.is_finite()));
    run(&mut o, &env, t + 1800.0, 6.0 * 3600.0, ge);
    let paz = o.zone_pop(Zone::Paz);
    let left = o.zone_left(Zone::Paz);
    assert!(f64::from(left) > 0.9 * f64::from(paz), "{left} of {paz} left");
    assert!(f64::from(o.zone_safe(Zone::Paz)) > 0.5 * f64::from(paz), "{} safe", o.zone_safe(Zone::Paz));
    // people are conserved
    for c in &o.communities {
        assert_eq!(c.home + c.transit + c.safe, c.pop, "{}", c.name);
    }
    let paz_home: u32 = o.communities.iter().filter(|c| c.zone == Zone::Paz).map(|c| c.home).sum();
    assert_eq!(paz_home, 0, "nobody left behind in the PAZ");
}

#[test]
fn unreported_emergency_is_found_on_the_data_link() {
    let mut o = OffsiteResponse::new();
    let env = Environment::default();
    run(&mut o, &env, 0.0, 1500.0, |i| i.recommended = 2);
    assert_eq!(o.known_class(), 0);
    run(&mut o, &env, 1500.0, 600.0, |i| i.recommended = 2);
    assert!(o.known_class() >= 2);
    assert!(o.late_notifications >= 1);
    assert!(o.calls.iter().any(|c| c.incoming && c.agency == Agency::Regulator));
}

/// A release blowing from the site towards Mano.
fn plume_to(name: &str) -> Environment {
    let g = geo::geo();
    let p = g.place(name).unwrap();
    let (dx, dy) = (p.x - geo::SITE.0, p.y - geo::SITE.1);
    let towards = dx.atan2(dy).to_degrees();
    let mut env = Environment::default();
    env.met.dir = (towards + 180.0).rem_euclid(360.0);
    env.met.speed = 2.0;
    env.met.stability = 4;
    env.set_release(SourceId::SmrStack, Release { noble: 5.0e15, iodine: 2.0e13, tritium: 0.0 });
    env
}

#[test]
fn oil1_at_a_post_orders_evacuation() {
    let mut o = OffsiteResponse::new();
    let env = plume_to("Sawata");
    let i = o.find("Sawata").unwrap();
    assert_eq!(o.communities[i].zone, Zone::Upz);
    run(&mut o, &env, 0.0, 900.0, ge);
    let c = &o.communities[i];
    assert!(c.post_usv_h > OIL1, "post {:.0} uSv/h", c.post_usv_h);
    assert_eq!(c.action, Action::Evacuate, "{}", c.action.label());
    assert!(o.orders.iter().any(|x| x.why.contains("OIL1")));
    assert!(c.dose_msv > 0.0 && c.dose_msv.is_finite());
    assert!(o.ines_suggested(0, &env) <= 7);
}

#[test]
fn sheltering_and_iodine_cut_the_dose() {
    let env = plume_to("Sawata");
    let i = OffsiteResponse::new().find("Sawata").unwrap();
    let mut a = OffsiteResponse::new();
    let mut b = OffsiteResponse::new();
    b.communities[i].action = Action::Shelter;
    b.communities[i].iodine = Iodine::Taken;
    // known class 0: no orders change the actions
    run(&mut a, &env, 0.0, 3600.0, |_| {});
    run(&mut b, &env, 0.0, 3600.0, |_| {});
    assert!(b.communities[i].dose_msv < 0.7 * a.communities[i].dose_msv);
    assert!(b.communities[i].thyroid_msv < 0.2 * a.communities[i].thyroid_msv);
}

#[test]
fn projection_grid_points_downwind() {
    let env = plume_to("Sawata");
    let (grid, _) = OffsiteResponse::projection_grid(&env, 24);
    assert_eq!(grid.len(), 24 * 24);
    assert!(grid.iter().all(|x| x.is_finite() && *x >= 0.0));
    let g = geo::geo();
    let saw = g.place("Sawata").unwrap();
    let ogi = g.place("Ogi").unwrap();
    assert!(OffsiteResponse::projected_7d(&env, saw.x, saw.y) > 10.0 * OffsiteResponse::projected_7d(&env, ogi.x, ogi.y) + 1e-9);
}

#[test]
fn calls_and_requests() {
    let mut o = OffsiteResponse::new();
    let env = Environment::default();
    let t = run(&mut o, &env, 0.0, 400.0, ge);
    let ringing: Vec<u64> = o.ringing().map(|c| c.id).collect();
    assert!(!ringing.is_empty(), "the city office calls");
    o.command(OffCommand::Answer(ringing[0]), "ecc", t, 5).unwrap();
    assert!(o.command(OffCommand::Answer(ringing[0]), "ecc", t, 5).is_err());
    let buses = o.buses_free;
    o.command(OffCommand::Call(Agency::Prefecture, CallKind::RequestBuses), "ecc", t, 5).unwrap();
    assert!(o.command(OffCommand::Call(Agency::Prefecture, CallKind::RequestBuses), "ecc", t, 5).is_err());
    o.command(OffCommand::Call(Agency::Prefecture, CallKind::RequestIodine), "ecc", t, 5).unwrap();
    o.command(OffCommand::Call(Agency::Police, CallKind::RequestTrafficControl), "ecc", t, 5).unwrap();
    o.command(OffCommand::Call(Agency::Ferry, CallKind::RequestFerry), "ecc", t, 5).unwrap();
    assert_eq!(o.ferries.len(), 3);
    assert!(o.command(OffCommand::Call(Agency::Press, CallKind::RequestBuses), "ecc", t, 5).is_err());
    o.command(OffCommand::ReportInes(5), "ecc", t, 5).unwrap();
    assert_eq!(o.ines_reported.map(|x| x.0), Some(5));
    let t2 = run(&mut o, &env, t, 3.2 * 3600.0, ge);
    assert!(o.buses_free + o.vehicles.iter().filter(|v| v.kind == VehicleKind::Bus).count() as u32 > buses, "mainland buses arrived");
    assert!(o.communities.iter().filter(|c| c.zone == Zone::Upz).all(|c| c.iodine != Iodine::None));
    assert!(o.calls.iter().any(|c| c.missed), "unanswered calls ring out");
    let _ = t2;
}

#[test]
fn ferries_sail_and_stop_in_rough_seas() {
    let mut o = OffsiteResponse::new();
    let env = Environment::default();
    let t = run(&mut o, &env, 0.0, 4.0 * 3600.0, |_| {});
    assert!(o.ferries.iter().all(|f| f.x.is_finite()));
    let moved = o.ferries.iter().any(|f| matches!(f.state, FerryState::Outbound | FerryState::Inbound | FerryState::Mainland));
    assert!(moved, "{:?}", o.ferries.iter().map(|f| f.state).collect::<Vec<_>>());
    run(&mut o, &env, t, 60.0, |i| i.wave_m = 5.5);
    assert!(o.ferries.iter().all(|f| f.suspended));
}

#[test]
fn quake_and_tsunami_close_roads_and_snow_slows_them() {
    let mut o = OffsiteResponse::new();
    let env = Environment::default();
    run(&mut o, &env, 0.0, 1.0, |i| i.quake = Some(6.2));
    let quake = o.closures.iter().filter(|c| c.cause.contains("earthquake")).count();
    assert!(quake > 0);
    run(&mut o, &env, 1.0, 2.0, |i| i.tsunami = Some((8.0, true)));
    let tsu = o.closures.iter().filter(|c| c.cause.contains("tsunami")).count();
    assert!(tsu > 0);
    let occ = vec![0.0; geo::geo().edges.len()];
    let open = (0..geo::geo().edges.len()).find(|e| traffic::edge_factor(&o, &occ, *e, false) > 0.0).unwrap();
    let f0 = traffic::edge_factor(&o, &occ, open, false);
    o.snow_cm = 30.0;
    assert!(traffic::edge_factor(&o, &occ, open, false) < 0.7 * f0);
    o.snow_cm = 60.0;
    let pass = geo::geo().edges.iter().position(|e| e.max_elev > 350.0);
    if let Some(p) = pass {
        assert_eq!(traffic::edge_factor(&o, &occ, p, false), 0.0);
    }
}

#[test]
fn evacuation_is_slower_in_snow() {
    let env = Environment::default();
    let mut a = OffsiteResponse::new();
    let mut b = OffsiteResponse::new();
    run(&mut a, &env, 0.0, 3.0 * 3600.0, ge);
    run(&mut b, &env, 0.0, 3.0 * 3600.0, |i| {
        ge(i);
        i.snow_cm = 50.0;
    });
    assert!(b.zone_safe(Zone::Paz) < a.zone_safe(Zone::Paz), "{} vs {}", b.zone_safe(Zone::Paz), a.zone_safe(Zone::Paz));
}

#[test]
fn serde_round_trip() {
    let mut o = OffsiteResponse::new();
    let env = Environment::default();
    run(&mut o, &env, 0.0, 2000.0, ge);
    let js = serde_json::to_string(&o).unwrap();
    let back: OffsiteResponse = serde_json::from_str(&js).unwrap();
    assert_eq!(back.vehicles.len(), o.vehicles.len());
    assert_eq!(back.orders.len(), o.orders.len());
    for (a, b) in back.communities.iter().zip(&o.communities) {
        assert_eq!((a.home, a.transit, a.safe, a.action, a.iodine), (b.home, b.transit, b.safe, b.action, b.iodine));
        assert!((a.dose_msv - b.dose_msv).abs() < 1e-12);
    }
}

#[test]
fn site_wires_the_ecc_to_the_authorities() {
    use toksim_core::config::resolve;
    use toksim_core::engine::Engine;
    use toksim_core::engine::info::Role;
    use toksim_core::site::{Desk, Operator, Site, SiteCommand, UtilCommand};
    let mut cfg = resolve("large-sc-tokamak").unwrap();
    cfg.pulse.flattop = 30.0;
    let mut s = Site::new(Engine::new(cfg, 1, false), 1);
    let ecc = Operator { name: "ecc".into(), role: Role::Supervisor, desk: Desk::Supervisor, team: String::new() };
    let smr = Operator { name: "ro".into(), role: Role::Operator, desk: Desk::Smr, team: String::new() };
    assert!(s.command(SiteCommand::Off(OffCommand::ReportInes(2)), &smr).is_err(), "desk check");
    assert!(s.command(SiteCommand::Off(OffCommand::Call(Agency::Regulator, CallKind::Notify(3))), &ecc).is_err(), "not declared");
    s.command(SiteCommand::Util(UtilCommand::Declare(3)), &ecc).unwrap();
    s.command(SiteCommand::Util(UtilCommand::Check(toksim_core::site::ecc::EccTask::Art15)), &ecc).unwrap();
    s.advance(700.0);
    assert_eq!(s.off.known_class(), 3);
    assert!(s.off.communities.iter().filter(|c| c.zone == Zone::Paz).all(|c| c.action == Action::Evacuate));
    s.advance(300.0);
    assert!(!s.off.vehicles.is_empty());
}
