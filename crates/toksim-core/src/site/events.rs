//! Site-wide events: storms and lightning, earthquakes, heatwaves, flooding
//! and SCADA (cyber) outages. These are instructor malfunctions and scenario
//! hooks; their effects on the plants are applied by `Utilities`.
use serde::{Deserialize, Serialize};

use crate::rng::Rng;
use crate::site::Desk;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SiteEvent {
    /// thunderstorm for the given number of minutes
    Storm(f64),
    Lightning,
    /// earthquake with the given peak ground acceleration [g]
    Earthquake(f64),
    Heatwave(bool),
    Flood(bool),
    /// SCADA outage at a desk
    Cyber(Desk),
    CyberRestore(Desk),
    /// wind veers to the given direction [deg, from]
    WindShift(f64),
}

impl SiteEvent {
    pub fn label(&self) -> String {
        match self {
            SiteEvent::Storm(m) => format!("thunderstorm ({m:.0} min)"),
            SiteEvent::Lightning => "lightning strike on the 400 kV line".into(),
            SiteEvent::Earthquake(g) => format!("earthquake, PGA {g:.2} g"),
            SiteEvent::Heatwave(true) => "heatwave".into(),
            SiteEvent::Heatwave(false) => "heatwave ends".into(),
            SiteEvent::Flood(true) => "flash flood".into(),
            SiteEvent::Flood(false) => "flood water receding".into(),
            SiteEvent::Cyber(d) => format!("SCADA outage at the {} desk", d.label()),
            SiteEvent::CyberRestore(d) => format!("SCADA restored at the {} desk", d.label()),
            SiteEvent::WindShift(d) => format!("wind veering to {d:.0} deg"),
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

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SiteEvents {
    /// storm time left [s]
    pub storm: f64,
    pub next_strike: f64,
    /// 400 kV line tripped by lightning: auto-reclose at this time
    pub reclose_at: Option<f64>,
    /// switchyard damage: 400 kV back at this time
    pub repair_at: Option<f64>,
    pub seismic: Option<(f64, f64)>,
    pub seismic_alarm: bool,
    pub heatwave: bool,
    pub flood: bool,
    /// desks without SCADA displays, with outage start time
    pub scada_out: Vec<(Desk, f64)>,
    pub history: Vec<(f64, String)>,
    pub strikes: u32,
    pub rng: Rng,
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
        }
    }
}

impl SiteEvents {
    pub fn scada_lost(&self, desk: Desk) -> bool {
        self.scada_out.iter().any(|(d, _)| *d == desk)
    }
}
