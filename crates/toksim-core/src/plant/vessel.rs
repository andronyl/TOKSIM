//! Vacuum vessel: vacuum pumping, air and water ingress, steam pressurisation,
//! vacuum vessel pressure suppression system (VVPSS), hydrogen production by
//! steam reaction with hot plasma-facing materials, dust, and deflagration.
use serde::{Deserialize, Serialize};

use crate::Severity;

/// Vacuum vessel rupture disk burst pressure \[Pa\].
pub const RUPTURE_DISK_PA: f64 = 150.0e3;
/// Vacuum vessel design pressure \[Pa\].
pub const DESIGN_PA: f64 = 200.0e3;
const R_WATER: f64 = 461.5;
const R_H2: f64 = 4124.0;

/// Saturation pressure of water \[Pa\] (Magnus/Tetens form, adequate to ~250 C).
pub fn psat_water(t_c: f64) -> f64 {
    let t = t_c.clamp(-20.0, 370.0);
    if t < 100.0 {
        611.2 * (17.62 * t / (243.12 + t)).exp()
    } else {
        // extend with Antoine-like fit for higher temperatures
        101325.0 * ((t - 100.0) / 28.0).exp().min(220.0e5 / 101325.0)
    }
}

/// The vacuum vessel: pressure, leaks, pumping and venting.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VacuumVessel {
    /// Volume \[m^3\].
    pub volume: f64,
    /// partial pressure of permanent gases (air, D2, He) \[Pa\]
    pub p_gas: f64,
    /// Steam power.
    pub p_steam: f64,
    /// Hydrogen power.
    pub p_h2: f64,
    /// Base pressure.
    pub base_pressure: f64,
    /// Pump speed.
    pub pump_speed: f64,
    /// air leak into the vessel \[Pa m^3/s\]
    pub air_leak: f64,
    /// non-condensable, non-air gas ingress (helium coolant) \[Pa m^3/s\]
    pub inert_leak: f64,
    /// coolant leak into the vessel \[kg/s\]
    pub water_leak: f64,
    /// Water mass.
    pub water_mass: f64,
    /// Water total.
    pub water_total: f64,
    /// Hydrogen mass.
    pub h2_mass: f64,
    /// Air in.
    pub air_in: f64,
    /// Dust.
    pub dust: f64,
    /// Dust mobilised.
    pub dust_mobilised: f64,
    /// Wall temperature.
    pub wall_temp: f64,
    /// Whether rupture disk open.
    pub rupture_disk_open: bool,
    /// Whether vvpss operable.
    pub vvpss_operable: bool,
    /// Tank mass.
    pub tank_mass: f64,
    /// Integrity.
    pub integrity: f64,
    /// Whether it is breached.
    pub breached: bool,
    /// Whether it is vented.
    pub vented: bool,
    /// Deflagrations.
    pub deflagrations: u32,
    /// Relief flow.
    pub relief_flow: f64,
    /// leak from the vessel atmosphere to the vault (breach / open ports) \[fraction/s\]
    pub outleak: f64,
    hi_logged: bool,
}

impl VacuumVessel {
    /// Create a new vacuum vessel.
    pub fn new(plasma_volume: f64) -> Self {
        let volume = (plasma_volume * 1.7).max(30.0);
        Self {
            volume,
            p_gas: 1.0e-6,
            p_steam: 0.0,
            p_h2: 0.0,
            base_pressure: 1.0e-6,
            pump_speed: 0.06 * volume,
            air_leak: 0.0,
            inert_leak: 0.0,
            water_leak: 0.0,
            water_mass: 0.0,
            water_total: 0.0,
            h2_mass: 0.0,
            air_in: 0.0,
            dust: 2.0 * (volume / 1400.0),
            dust_mobilised: 0.0,
            wall_temp: 100.0,
            rupture_disk_open: false,
            vvpss_operable: true,
            tank_mass: 0.0,
            integrity: 1.0,
            breached: false,
            vented: false,
            deflagrations: 0,
            relief_flow: 0.0,
            outleak: 0.0,
            hi_logged: false,
        }
    }

    /// Pressure.
    pub fn pressure(&self) -> f64 {
        self.p_gas + self.p_steam + self.p_h2
    }

    /// Pulse permissive: high vacuum.
    pub fn vacuum_ok(&self) -> bool {
        self.pressure() < 1.0e-3 && !self.vented && !self.breached
    }

    /// Hydrogen fraction.
    pub fn h2_fraction(&self) -> f64 {
        let p = self.pressure().max(1e-9);
        self.p_h2 / p
    }

    /// Oxygen fraction.
    pub fn o2_fraction(&self) -> f64 {
        let p = self.pressure().max(1e-9);
        0.21 * self.p_gas.min(self.air_in / self.volume) / p
    }

    /// Advance; returns events. `cryopumps` = available cryopump fraction, `roughing` =
    /// roughing/forevacuum pumps powered.
    pub fn step(&mut self, dt: f64, cryopumps: f64, roughing: bool, plasma_on: bool) -> Vec<(Severity, String)> {
        let mut ev = Vec::new();
        let t_k = self.wall_temp + 273.15;
        // permanent gas balance; cryopumps lose capacity above ~0.5 Pa
        let s_eff = if self.p_gas < 0.5 { self.pump_speed * cryopumps } else { self.pump_speed * 0.01 } + if roughing { 0.002 * self.volume } else { 0.0 };
        let s_eff = if self.vented { 0.0 } else { s_eff };
        self.air_in += self.air_leak * dt;
        self.p_gas += (self.air_leak + self.inert_leak - s_eff * (self.p_gas - self.base_pressure).max(0.0)) / self.volume * dt;
        if self.vented {
            self.p_gas += (101_325.0 - self.p_gas) * (dt / 60.0).min(1.0);
        }
        self.p_gas = self.p_gas.max(self.base_pressure);
        // water: flashes to steam up to saturation at wall temperature
        let w_in = self.water_leak * dt;
        self.water_mass += w_in;
        self.water_total += w_in;
        let m_vap_max = psat_water(self.wall_temp) * self.volume / (R_WATER * t_k);
        let m_vap = self.water_mass.min(m_vap_max);
        // condensation/pumping of vapour by cryopanels when pressure is low
        if self.p_steam < 1.0 && !self.vented {
            self.water_mass -= (self.water_mass * 0.02 * cryopumps * dt).min(self.water_mass);
        }
        self.p_steam = m_vap * R_WATER * t_k / self.volume;
        // hydrogen from steam reacting with hot W/Be
        let h2_rate = if self.p_steam > 100.0 {
            1.0e-4 * (self.p_steam / 1.0e5) * ((self.wall_temp - 600.0) / 80.0).exp().min(50.0) * (self.volume / 1400.0)
        } else {
            0.0
        };
        self.h2_mass += h2_rate * dt;
        if s_eff > 0.0 && self.p_gas < 0.5 {
            self.h2_mass -= self.h2_mass * (s_eff / self.volume) * dt;
        }
        self.p_h2 = self.h2_mass * R_H2 * t_k / self.volume;
        let p = self.pressure();
        // VVPSS rupture disks
        self.relief_flow = 0.0;
        if !self.rupture_disk_open && p > RUPTURE_DISK_PA && self.vvpss_operable {
            self.rupture_disk_open = true;
            ev.push((Severity::Alarm, format!("VVPSS rupture disk burst at {:.0} kPa - vessel relieving to suppression tank", p / 1e3)));
        }
        if self.rupture_disk_open {
            let excess = (p - 105.0e3).max(0.0);
            let frac = (excess / p.max(1.0) * dt * 2.0).min(0.5);
            let dm = self.water_mass * frac;
            self.water_mass -= dm;
            self.tank_mass += dm;
            self.h2_mass -= self.h2_mass * frac;
            self.p_gas -= self.p_gas * frac * 0.5;
            self.relief_flow = dm / dt.max(1e-9);
        }
        if p > DESIGN_PA * 1.5 && !self.breached {
            self.breached = true;
            self.integrity = (self.integrity - 0.5).max(0.0);
            ev.push((Severity::Alarm, format!("VACUUM VESSEL OVERPRESSURE {:.0} kPa - primary confinement boundary failed", p / 1e3)));
        }
        if p > 1.0e3 && !self.hi_logged {
            self.hi_logged = true;
            ev.push((Severity::Alarm, format!("vacuum vessel pressure {:.1} kPa - loss of vacuum", p / 1e3)));
        }
        if p < 10.0 {
            self.hi_logged = false;
        }
        // deflagration: H2 > 4 %, O2 > 5 %, ignition source (hot surfaces / plasma / arcs)
        let h2f = self.h2_fraction();
        let o2f = self.o2_fraction();
        if h2f > 0.04 && o2f > 0.05 && (self.wall_temp > 450.0 || plasma_on) && p > 1.0e3 {
            self.deflagrations += 1;
            let burned = self.h2_mass * 0.9;
            self.h2_mass -= burned;
            self.water_mass += burned * 9.0;
            self.p_gas += p * 2.5;
            self.integrity = (self.integrity - 0.35).max(0.0);
            self.dust_mobilised = (self.dust_mobilised + self.dust * 0.5).min(self.dust);
            if self.integrity < 0.5 {
                self.breached = true;
            }
            ev.push((
                Severity::Alarm,
                format!("HYDROGEN DEFLAGRATION in vacuum vessel (H2 {:.1} %, O2 {:.1} %) - vessel structure damaged", h2f * 100.0, o2f * 100.0),
            ));
        }
        // dust mobilisation by air ingress
        if self.p_gas > 1.0e3 {
            self.dust_mobilised = (self.dust_mobilised + self.dust * 0.001 * dt).min(self.dust);
        }
        self.outleak = if self.breached {
            0.02
        } else if self.vented {
            0.001
        } else {
            0.0
        };
        ev
    }

    /// Re-establish vacuum after repair (pump-down and bake-out are modelled as part of the work).
    pub fn restore(&mut self) {
        self.p_gas = self.base_pressure;
        self.p_steam = 0.0;
        self.p_h2 = 0.0;
        self.water_mass = 0.0;
        self.h2_mass = 0.0;
        self.air_in = 0.0;
        self.air_leak = 0.0;
        self.inert_leak = 0.0;
        self.water_leak = 0.0;
        self.rupture_disk_open = false;
        self.tank_mass = 0.0;
        self.vented = false;
        self.breached = false;
        self.integrity = self.integrity.max(0.95);
        self.dust_mobilised = 0.0;
        self.hi_logged = false;
    }
}
