//! Site-wide events: storms and lightning, earthquakes (JMA seismic
//! intensity), heavy snow, typhoons, tsunamis, heatwaves, flooding and SCADA
//! (cyber) outages. These are instructor malfunctions and scenario
//! hooks; their effects on the plants are applied by `Utilities`.
use serde::{Deserialize, Serialize};

use crate::rng::Rng;
use crate::site::Desk;

/// An external event affecting the site.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SiteEvent {
    /// thunderstorm for the given number of minutes
    Storm(f64),
    /// Lightning strike on the 154 kV line.
    Lightning,
    /// earthquake with the given peak ground acceleration \[g\]
    Earthquake(f64),
    /// Heatwave.
    Heatwave(bool),
    /// Flash flood.
    Flood(bool),
    /// SCADA outage at a desk
    Cyber(Desk),
    /// Cyber restore.
    CyberRestore(Desk),
    /// wind veers to the given direction \[deg, from\]
    WindShift(f64),
    /// heavy snow with a north-westerly gale for the given number of hours
    SnowStorm(f64),
    /// typhoon passing for the given number of hours
    Typhoon(f64),
    /// tsunami: run-up height at the site \[m\], arrival after \[min\]
    Tsunami(f64, f64),
}

/// Tsunami warning class for an expected height \[m\] (advisory, warning,
/// major warning).
pub fn tsunami_class(h: f64) -> u8 {
    if h < 0.2 {
        0
    } else if h <= 1.0 {
        1
    } else if h <= 3.0 {
        2
    } else {
        3
    }
}

/// JMA warning label for a tsunami of height `h` \[m\].
pub fn tsunami_label(h: f64) -> &'static str {
    match tsunami_class(h) {
        0 => "no tsunami",
        1 => "TSUNAMI ADVISORY",
        2 => "TSUNAMI WARNING",
        _ => "MAJOR TSUNAMI WARNING",
    }
}

/// A tsunami warning and its arrival.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tsunami {
    /// expected run-up at the site \[m\]
    pub height: f64,
    /// Warned at.
    pub warned_at: f64,
    /// Arrive at.
    pub arrive_at: f64,
    /// surges end
    pub until: f64,
    /// Whether it is arrived.
    pub arrived: bool,
}

impl SiteEvent {
    /// Display label.
    pub fn label(&self) -> String {
        match self {
            SiteEvent::Storm(m) => format!("thunderstorm ({m:.0} min)"),
            SiteEvent::Lightning => "lightning strike on the 154 kV line".into(),
            SiteEvent::Earthquake(g) => {
                format!("earthquake, JMA seismic intensity {} (PGA {:.0} gal)", super::climate::shindo(super::climate::jma_intensity(*g)), g * 980.665)
            }
            SiteEvent::Heatwave(true) => "heatwave".into(),
            SiteEvent::Heatwave(false) => "heatwave ends".into(),
            SiteEvent::Flood(true) => "flash flood".into(),
            SiteEvent::Flood(false) => "flood water receding".into(),
            SiteEvent::Cyber(d) => format!("SCADA outage at the {} desk", d.label()),
            SiteEvent::CyberRestore(d) => format!("SCADA restored at the {} desk", d.label()),
            SiteEvent::WindShift(d) => format!("wind veering to {d:.0} deg"),
            SiteEvent::SnowStorm(h) => format!("heavy snow and north-westerly gale ({h:.0} h)"),
            SiteEvent::Typhoon(h) => format!("typhoon passing ({h:.0} h)"),
            SiteEvent::Tsunami(m, a) => format!("{}: {m:.1} m expected at the site, arrival in {a:.0} min", tsunami_label(*m)),
        }
    }

    /// The instructor menu.
    pub fn menu() -> Vec<SiteEvent> {
        vec![
            SiteEvent::Storm(60.0),
            SiteEvent::Lightning,
            SiteEvent::Earthquake(0.06),
            SiteEvent::Earthquake(0.12),
            SiteEvent::Earthquake(0.25),
            SiteEvent::Earthquake(0.45),
            SiteEvent::Earthquake(0.8),
            SiteEvent::SnowStorm(6.0),
            SiteEvent::Typhoon(8.0),
            SiteEvent::Tsunami(0.8, 15.0),
            SiteEvent::Tsunami(5.0, 20.0),
            SiteEvent::Tsunami(18.0, 25.0),
            SiteEvent::Heatwave(true),
            SiteEvent::Heatwave(false),
            SiteEvent::Flood(true),
            SiteEvent::Flood(false),
            SiteEvent::Cyber(Desk::Smr),
            SiteEvent::Cyber(Desk::Collider),
            SiteEvent::Cyber(Desk::Tokamak),
            SiteEvent::Cyber(Desk::Utilities),
            SiteEvent::WindShift(90.0),
            SiteEvent::WindShift(270.0),
        ]
    }
}

/// External events in progress: earthquakes, tsunami, storms, heatwaves.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SiteEvents {
    /// storm time left \[s\]
    pub storm: f64,
    /// Next strike.
    pub next_strike: f64,
    /// 154 kV line tripped by lightning: auto-reclose at this time
    pub reclose_at: Option<f64>,
    /// switchyard damage: 154 kV back at this time
    pub repair_at: Option<f64>,
    /// Seismic, if any.
    pub seismic: Option<(f64, f64)>,
    /// Whether seismic alarm.
    pub seismic_alarm: bool,
    /// Whether heatwave.
    pub heatwave: bool,
    /// Whether flood.
    pub flood: bool,
    /// desks without SCADA displays, with outage start time
    pub scada_out: Vec<(Desk, f64)>,
    /// History.
    pub history: Vec<(f64, String)>,
    /// Strikes.
    pub strikes: u32,
    /// Random number generator.
    pub rng: Rng,
    /// heavy snow time left \[s\]
    #[serde(default)]
    pub snowstorm: f64,
    /// typhoon time left \[s\]
    #[serde(default)]
    pub typhoon: f64,
    /// Tsunami, if any.
    #[serde(default)]
    pub tsunami: Option<Tsunami>,
    /// seawater intake capacity 0..1 (tsunami debris) and when it is cleared
    #[serde(default = "one")]
    pub intake: f64,
    /// Intake clear at.
    #[serde(default)]
    pub intake_clear_at: f64,
    /// salt-contamination flashovers on the 154 kV insulators
    #[serde(default)]
    pub flashovers: u32,
}

fn one() -> f64 {
    1.0
}

impl Default for SiteEvents {
    fn default() -> Self {
        Self {
            storm: 0.0,
            next_strike: 0.0,
            reclose_at: None,
            repair_at: None,
            seismic: None,
            seismic_alarm: false,
            heatwave: false,
            flood: false,
            scada_out: Vec::new(),
            history: Vec::new(),
            strikes: 0,
            rng: Rng::new(0xE7E7, 17),
            snowstorm: 0.0,
            typhoon: 0.0,
            tsunami: None,
            intake: 1.0,
            intake_clear_at: 0.0,
            flashovers: 0,
        }
    }
}

impl SiteEvents {
    /// Scada lost.
    pub fn scada_lost(&self, desk: Desk) -> bool {
        self.scada_out.iter().any(|(d, _)| *d == desk)
    }

    /// JMA seismic intensity of the last earthquake within `window` s.
    pub fn recent_intensity(&self, t: f64, window: f64) -> Option<f64> {
        self.seismic.filter(|(t0, _)| t - t0 < window).map(|(_, g)| super::climate::jma_intensity(g))
    }

    /// A tsunami warning (class 2 or 3) is in force.
    pub fn tsunami_warning(&self) -> Option<Tsunami> {
        self.tsunami.filter(|ts| tsunami_class(ts.height) >= 2)
    }
}
