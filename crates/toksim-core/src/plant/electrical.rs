//! Site electrical distribution: off-site grid, main transformers, normal (class IV)
//! and essential (class III, diesel-backed) buses, emergency diesel generators,
//! batteries / UPS (class II), load shedding and station blackout.
use serde::{Deserialize, Serialize};

use crate::Severity;

/// State of an emergency diesel generator.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum DieselState {
    /// Standby.
    Standby,
    /// Starting.
    Starting,
    /// Running.
    Running,
    /// Failed.
    Failed,
    /// Tagged out.
    TaggedOut,
}

impl DieselState {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            DieselState::Standby => "STANDBY",
            DieselState::Starting => "STARTING",
            DieselState::Running => "RUNNING",
            DieselState::Failed => "FAILED",
            DieselState::TaggedOut => "TAGGED OUT",
        }
    }
}

/// An emergency diesel generator.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Diesel {
    /// Tag.
    pub tag: String,
    /// Current state.
    pub state: DieselState,
    /// Timer \[s\].
    pub timer: f64,
    /// Fuel \[h\].
    pub fuel_h: f64,
    /// Whether fail to start.
    pub fail_to_start: bool,
    /// Run hours.
    pub run_hours: f64,
}

/// The tokamak's electrical supplies: grid, class IV/III/II buses and diesels.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Electrical {
    /// Whether grid.
    pub grid: bool,
    /// Main tx.
    pub main_tx: [bool; 2],
    /// Whether class4.
    pub class4: bool,
    /// Class3.
    pub class3: [bool; 2],
    /// Class3 lost.
    pub class3_lost: [bool; 2],
    /// Diesels.
    pub diesels: [Diesel; 2],
    /// Battery.
    pub battery: f64,
    /// Battery hours.
    pub battery_hours: f64,
    /// Whether class2.
    pub class2: bool,
    /// Whether station blackout.
    pub sbo: bool,
    /// Station blackout time.
    pub sbo_time: f64,
    /// switchyard frequency/voltage disturbance (s remaining)
    pub disturbance: f64,
    /// Load \[MW\].
    pub load_mw: f64,
    /// When the tokamak is part of the research site, the site electrical
    /// network decides whether its feeder is energised (grid or SMR island).
    #[serde(default)]
    pub site_feed: Option<bool>,
    /// pulsed-power feeder (heating systems and coil power supplies)
    #[serde(default = "yes")]
    pub pulse_feed: bool,
}

fn yes() -> bool {
    true
}

impl Default for Electrical {
    fn default() -> Self {
        let d = |t: &str| Diesel { tag: t.into(), state: DieselState::Standby, timer: 0.0, fuel_h: 72.0, fail_to_start: false, run_hours: 0.0 };
        Self {
            grid: true,
            main_tx: [true, true],
            class4: true,
            class3: [true, true],
            class3_lost: [false, false],
            diesels: [d("EDG-A"), d("EDG-B")],
            battery: 1.0,
            battery_hours: 4.0,
            class2: true,
            sbo: false,
            sbo_time: 0.0,
            disturbance: 0.0,
            load_mw: 0.0,
            site_feed: None,
            pulse_feed: true,
        }
    }
}

impl Electrical {
    /// Offsite.
    pub fn offsite(&self) -> bool {
        match self.site_feed {
            Some(f) => f && (self.main_tx[0] || self.main_tx[1]),
            None => self.grid_400kv(),
        }
    }

    /// The 154 kV connection itself (switchyard, main transformers).
    pub fn grid_400kv(&self) -> bool {
        self.grid && (self.main_tx[0] || self.main_tx[1]) && self.disturbance <= 0.0
    }

    /// Advance the model by one time step.
    pub fn step(&mut self, dt: f64) -> Vec<(Severity, String)> {
        let mut ev = Vec::new();
        let was4 = self.class4;
        if self.disturbance > 0.0 {
            self.disturbance -= dt;
        }
        self.class4 = self.offsite();
        if was4 && !self.class4 {
            ev.push((Severity::Alarm, "class IV buses de-energised - load shedding".into()));
        } else if !was4 && self.class4 {
            ev.push((Severity::Info, "class IV buses re-energised from off-site supply".into()));
        }
        for i in 0..2 {
            let d = &mut self.diesels[i];
            let need = !self.class4 && !self.class3_lost[i];
            match d.state {
                DieselState::Standby if need => {
                    d.state = DieselState::Starting;
                    d.timer = 12.0;
                    ev.push((Severity::Warn, format!("{} auto-start on bus undervoltage", d.tag)));
                }
                DieselState::Starting => {
                    d.timer -= dt;
                    if d.timer <= 0.0 {
                        if d.fail_to_start {
                            d.state = DieselState::Failed;
                            ev.push((Severity::Alarm, format!("{} FAILED TO START", d.tag)));
                        } else {
                            d.state = DieselState::Running;
                            ev.push((Severity::Info, format!("{} running - essential bus train {} energised", d.tag, if i == 0 { "A" } else { "B" })));
                        }
                    }
                }
                DieselState::Running => {
                    d.fuel_h -= dt / 3600.0;
                    d.run_hours += dt / 3600.0;
                    if d.fuel_h <= 0.0 {
                        d.state = DieselState::Failed;
                        ev.push((Severity::Alarm, format!("{} stopped - fuel exhausted", d.tag)));
                    } else if self.class4 {
                        // returned to standby by the operator after off-site power restoration
                    }
                }
                _ => {}
            }
            let was3 = self.class3[i];
            self.class3[i] = !self.class3_lost[i] && (self.class4 || self.diesels[i].state == DieselState::Running);
            if was3 && !self.class3[i] {
                ev.push((Severity::Alarm, format!("essential bus train {} de-energised", if i == 0 { "A" } else { "B" })));
            }
        }
        let was_sbo = self.sbo;
        self.sbo = !self.class3[0] && !self.class3[1];
        if self.sbo {
            self.sbo_time += dt;
            self.battery -= dt / (self.battery_hours * 3600.0);
            if !was_sbo {
                ev.push((Severity::Alarm, "STATION BLACKOUT - all AC power lost, I&C on batteries".into()));
            }
        } else {
            self.sbo_time = 0.0;
            self.battery = (self.battery + dt / (8.0 * 3600.0)).min(1.0);
        }
        self.battery = self.battery.max(0.0);
        let was2 = self.class2;
        self.class2 = self.battery > 0.0 || !self.sbo;
        if was2 && !self.class2 {
            ev.push((Severity::Alarm, "batteries exhausted - class II UPS lost".into()));
        }
        ev
    }

    /// Return running diesels to standby once off-site power is back (operator action).
    pub fn reset_diesels(&mut self) {
        if self.class4 {
            for d in &mut self.diesels {
                if d.state == DieselState::Running {
                    d.state = DieselState::Standby;
                }
            }
        }
    }
}
