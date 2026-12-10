//! Cryostat vacuum, helium inventory and relief to the building (oxygen
//! deficiency hazard).
use serde::{Deserialize, Serialize};

use crate::Severity;

/// The cryostat and its quench line.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cryostat {
    /// Volume \[m^3\].
    pub volume: f64,
    /// Pressure.
    pub pressure: f64,
    /// Helium inside.
    pub he_inside: f64,
    /// Air leak.
    pub air_leak: f64,
    /// Whether burst open.
    pub burst_open: bool,
    /// Burst setpoint.
    pub burst_setpoint: f64,
    /// quench line to the quench tanks available (otherwise He vents into the cryostat)
    pub quench_line_ok: bool,
    /// Helium released.
    pub he_released: f64,
    /// Helium to building rate.
    pub he_to_building_rate: f64,
    /// Quench tank.
    pub quench_tank: f64,
    hi_logged: bool,
}

impl Cryostat {
    /// Create a new cryostat.
    pub fn new(plasma_volume: f64) -> Self {
        Self {
            volume: (plasma_volume * 20.0).max(500.0),
            pressure: 1.0e-4,
            he_inside: 0.0,
            air_leak: 0.0,
            burst_open: false,
            burst_setpoint: 120.0e3,
            quench_line_ok: true,
            he_released: 0.0,
            he_to_building_rate: 0.0,
            quench_tank: 0.0,
            hi_logged: false,
        }
    }

    /// Whether vacuum is healthy.
    pub fn vacuum_ok(&self) -> bool {
        self.pressure < 1.0e-2
    }

    /// `he_vent`: helium leaving the magnet cold mass \[kg/s\].
    pub fn step(&mut self, dt: f64, he_vent: f64, arc: bool) -> Vec<(Severity, String)> {
        let mut ev = Vec::new();
        let into_cryostat = if self.quench_line_ok && !arc { 0.0 } else { he_vent };
        self.quench_tank += (he_vent - into_cryostat) * dt;
        self.he_inside += into_cryostat * dt;
        let t_k = 80.0;
        let p_he = self.he_inside * 2077.0 * t_k / self.volume;
        let p_air = (self.pressure - p_he).max(0.0) + self.air_leak * dt / self.volume;
        self.pressure = (p_he + p_air).max(1.0e-4);
        if !self.burst_open && self.pressure > self.burst_setpoint {
            self.burst_open = true;
            ev.push((Severity::Alarm, format!("cryostat burst disk open at {:.0} kPa - helium venting to tokamak building", self.pressure / 1e3)));
        }
        self.he_to_building_rate = 0.0;
        if self.burst_open && self.he_inside > 0.0 {
            let out = self.he_inside * (dt / 20.0).min(1.0);
            self.he_inside -= out;
            self.he_released += out;
            self.he_to_building_rate = out / dt.max(1e-9);
        }
        if self.pressure > 1.0e3 && !self.hi_logged {
            self.hi_logged = true;
            ev.push((Severity::Alarm, format!("cryostat vacuum lost ({:.1} kPa) - thermal shield heat load high", self.pressure / 1e3)));
        }
        ev
    }

    /// Restore.
    pub fn restore(&mut self) {
        self.pressure = 1.0e-4;
        self.he_inside = 0.0;
        self.air_leak = 0.0;
        self.burst_open = false;
        self.hi_logged = false;
    }
}
