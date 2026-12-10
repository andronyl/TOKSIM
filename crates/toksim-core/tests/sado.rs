//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Sado Island setting: geography, JST clock, climate and site events.
use toksim_core::clock;
use toksim_core::engine::Engine;
use toksim_core::geo::{self, Geo, PlaceKind};
use toksim_core::site::Site;
use toksim_core::site::climate;
use toksim_core::site::events::{SiteEvent, tsunami_class};

#[test]
fn island_geography_loads() {
    let g = geo::geo();
    for town in ["Ryotsu", "Sawata", "Aikawa", "Ogi", "Mano", "Kanai"] {
        let p = g.place(town).unwrap_or_else(|| panic!("{town} missing"));
        assert!(g.dem.is_land(p.x, p.y), "{town} not on land");
        assert!(g.dem.height(p.x, p.y) > 0.0);
    }
    assert!(g.coast.iter().any(|r| r.len() > 1000), "main coastline ring");
    assert!(g.edges.len() > 800, "road network {}", g.edges.len());
    assert!(g.ferries.len() >= 2);
    // the site is on the coast: land at the centre, sea 2 km west
    assert!(g.dem.is_land(geo::SITE.0, geo::SITE.1));
    assert!(!g.dem.is_land(geo::SITE.0 - 2500.0, geo::SITE.1));
    assert!((g.dem.height(geo::SITE.0, geo::SITE.1) - geo::SITE_GRADE).abs() < 0.5);
    // Kinpoku-san, the highest summit, is over 1000 m on the terrain
    let k = g.places.iter().find(|p| p.kind == PlaceKind::Peak && p.n > 1100).unwrap();
    assert!(g.dem.height(k.x, k.y) > 800.0);
}

#[test]
fn zones_and_routes() {
    let g = geo::geo();
    let nish = g.place("Nishimikawa").unwrap();
    let ryo = g.place("Ryotsu").unwrap();
    assert_eq!(Geo::zone(nish.x, nish.y), 0, "Nishimikawa is in the PAZ");
    assert_eq!(Geo::zone(ryo.x, ryo.y), 1, "Ryotsu is in the UPZ");
    let wash = g.place("Washizaki").unwrap();
    assert_eq!(Geo::zone(wash.x, wash.y), 2, "Washizaki is outside the UPZ");
    let a = g.nearest_node(geo::SITE.0, geo::SITE.1);
    let b = g.nearest_node(ryo.x, ryo.y);
    let r = g.route(a, b, &|_| 1.0).expect("site to Ryotsu by road");
    let len: f64 = r.iter().map(|(k, _)| g.edges[*k].len).sum();
    assert!(len > 20_000.0 && len < 45_000.0, "route length {len}");
    // closing every road makes it unreachable
    assert!(g.route(a, b, &|_| 0.0).is_none());
}

#[test]
fn jst_clock_and_season() {
    assert_eq!(clock::iso(0.0), "2031-01-14 06:00:00");
    assert_eq!(clock::ja(0.0), "2031年1月14日 06:00:00");
    assert!((clock::hour(3600.0) - 7.0).abs() < 1e-6);
    assert_eq!(clock::month(0.0), 1);
    assert!(climate::monsoon(clock::day_of_year(0.0)) > 0.8, "deep winter monsoon at the start");
    let s = Site::new(Engine::new(toksim_core::config::Config::default(), 1, false), 1);
    assert!(s.clock().starts_with("2031-01-14 06:00"));
}

#[test]
fn winter_weather_snows() {
    let mut s = Site::new(Engine::new(toksim_core::config::Config::default(), 3, false), 3);
    s.site_event(SiteEvent::SnowStorm(2.0));
    for _ in 0..(1800 * 100) {
        s.step();
    }
    let w = &s.u.svc.weather;
    assert!(w.temp < 6.0, "winter temperature {}", w.temp);
    assert!(w.snow_cm > 20.0, "snow lying {}", w.snow_cm);
    assert!(s.u.env.met.speed > 9.0, "gale {}", s.u.env.met.speed);
    assert!(w.wave_m > 2.0, "rough sea {}", w.wave_m);
}

#[test]
fn earthquake_reports_jma_intensity_and_tsunami_arrives() {
    let mut s = Site::new(Engine::new(toksim_core::config::Config::default(), 5, false), 5);
    assert!(SiteEvent::Earthquake(0.25).label().contains("6-"));
    s.site_event(SiteEvent::Earthquake(0.25));
    assert!(s.u.events.recent_intensity(s.t(), 60.0).unwrap() >= 5.5);
    assert_eq!(tsunami_class(5.0), 3);
    s.site_event(SiteEvent::Tsunami(5.0, 1.0));
    assert!(s.u.events.tsunami_warning().is_some());
    for _ in 0..(90 * 100) {
        s.step();
    }
    assert!(s.u.events.tsunami.unwrap().arrived);
    assert!(s.u.events.intake < 1.0, "debris on the intake");
    for v in [s.u.svc.weather.temp, s.u.env.met.speed, s.smr.kin.n] {
        assert!(v.is_finite());
    }
}
