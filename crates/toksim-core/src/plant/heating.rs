//! Auxiliary heating and current drive: NBI, ECRH, ICRH.
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::rng::Rng;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum HcdState {
    Off,
    Standby,
    Ready,
    Injecting,
    Tripped,
}

impl HcdState {
    pub fn label(self) -> &'static str {
        match self {
            HcdState::Off => "OFF",
            HcdState::Standby => "STANDBY",
            HcdState::Ready => "READY",
            HcdState::Injecting => "INJECTING",
            HcdState::Tripped => "TRIPPED",
        }
    }
}

/// Generic multi-unit RF / beam system with ramp limits, trips and auto-reset.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HeatingSystem {
    pub name: String,
    pub p_max: f64,
    pub units: u32,
    pub units_ok: u32,
    pub ramp_rate: f64,
    pub eff: f64,
    pub standby_frac: f64,
    pub reset_time: f64,
    pub enabled: bool,
    pub manual: bool,
    pub p_manual: f64,
    pub p_request: f64,
    pub p: f64,
    pub state: HcdState,
    pub trip_timer: f64,
    pub trip_reason: String,
    pub trip_count: u32,
    pub energy: f64,
    /// power supply available (electrical bus energised)
    pub powered: bool,
    /// locked out by isolation / permit-to-work
    pub tagged_out: bool,
}

impl HeatingSystem {
    #[allow(clippy::too_many_arguments)]
    pub fn new(name: &str, p_max: f64, units: u32, ramp_rate: f64, eff: f64, standby_frac: f64, reset_time: f64) -> Self {
        Self {
            name: name.into(),
            p_max,
            units: units.max(1),
            units_ok: units.max(1),
            ramp_rate,
            eff,
            standby_frac,
            reset_time,
            enabled: true,
            manual: false,
            p_manual: 0.0,
            p_request: 0.0,
            p: 0.0,
            state: if p_max > 0.0 { HcdState::Standby } else { HcdState::Off },
            trip_timer: 0.0,
            trip_reason: String::new(),
            trip_count: 0,
            energy: 0.0,
            powered: true,
            tagged_out: false,
        }
    }
    pub fn installed(&self) -> bool {
        self.p_max > 0.0
    }
    pub fn available(&self) -> f64 {
        if !self.powered || self.tagged_out {
            return 0.0;
        }
        self.p_max * f64::from(self.units_ok) / f64::from(self.units)
    }
    pub fn setpoint(&self) -> f64 {
        if !self.enabled || self.p_max <= 0.0 {
            return 0.0;
        }
        (if self.manual { self.p_manual } else { self.p_request }).min(self.available())
    }
    pub fn trip(&mut self, reason: &str) -> bool {
        if self.state == HcdState::Tripped || self.p_max <= 0.0 {
            return false;
        }
        self.state = HcdState::Tripped;
        self.trip_timer = self.reset_time;
        self.trip_reason = reason.into();
        self.trip_count += 1;
        self.p = 0.0;
        true
    }
    pub fn step(&mut self, dt: f64, plasma_ok: bool) -> Vec<String> {
        let mut ev = Vec::new();
        if self.p_max <= 0.0 {
            self.state = HcdState::Off;
            self.p = 0.0;
            return ev;
        }
        if self.state == HcdState::Tripped {
            self.trip_timer -= dt;
            self.p = 0.0;
            if self.trip_timer <= 0.0 && self.powered {
                self.state = HcdState::Standby;
                ev.push(format!("{} trip reset ({})", self.name, self.trip_reason));
            }
            return ev;
        }
        if !self.enabled || !self.powered || self.tagged_out {
            self.state = HcdState::Off;
            self.p = (self.p - self.ramp_rate * dt * 4.0).max(0.0);
            if !self.powered {
                self.p = 0.0;
            }
            return ev;
        }
        let sp = if plasma_ok { self.setpoint() } else { 0.0 };
        if sp > self.p {
            self.p = sp.min(self.p + self.ramp_rate * dt);
        } else {
            self.p = sp.max(self.p - self.ramp_rate * 2.0 * dt);
        }
        self.state = if self.p > 0.01 {
            HcdState::Injecting
        } else if plasma_ok {
            HcdState::Ready
        } else {
            HcdState::Standby
        };
        self.energy += self.p * dt;
        ev
    }
    pub fn wallplug(&self) -> f64 {
        if self.state == HcdState::Off || !self.powered {
            return 0.0;
        }
        self.standby_frac * self.p_max / self.eff + self.p / self.eff
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Nbi {
    pub sys: HeatingSystem,
    pub energy_kev: f64,
    pub shine_limit: f64,
    pub shine: f64,
    shine_timer: f64,
}

impl Nbi {
    pub fn new(cfg: &Config) -> Self {
        let h = &cfg.heating;
        Self {
            sys: HeatingSystem::new("NBI", h.nbi_max, h.nbi_units, 15.0, h.nbi_eff, h.standby_frac, 20.0),
            energy_kev: h.nbi_energy,
            shine_limit: h.nbi_shine_limit,
            shine: 0.0,
            shine_timer: 0.0,
        }
    }
    pub fn check(&mut self, dt: f64, shine: f64) -> Option<String> {
        self.shine = shine;
        if self.sys.p > 0.5 && shine > self.shine_limit {
            self.shine_timer += dt;
            if self.shine_timer > 0.1 {
                self.shine_timer = 0.0;
                let reason = format!("shine-through {:.0}% > {:.0}%", shine * 100.0, self.shine_limit * 100.0);
                if self.sys.trip(&reason) {
                    return Some("NBI shine-through interlock: beams tripped".into());
                }
            }
        } else {
            self.shine_timer = 0.0;
        }
        None
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ecrh {
    pub sys: HeatingSystem,
    pub freq: f64,
    pub rho_target: f64,
    pub rho: f64,
    pub rho_auto: Option<f64>,
    pub absorb: f64,
    stray_timer: f64,
}

impl Ecrh {
    pub fn new(cfg: &Config) -> Self {
        let h = &cfg.heating;
        Self {
            sys: HeatingSystem::new("ECRH", h.ecrh_max, h.ecrh_units, 20.0, h.ecrh_eff, h.standby_frac, 8.0),
            freq: h.ecrh_freq,
            rho_target: cfg.pulse.ecrh_rho,
            rho: cfg.pulse.ecrh_rho,
            rho_auto: None,
            absorb: 1.0,
            stray_timer: 0.0,
        }
    }
    pub fn steer(&mut self, dt: f64) {
        let tgt = self.rho_auto.unwrap_or(self.rho_target).clamp(0.0, 0.9);
        let step = 0.25 * dt;
        self.rho += (tgt - self.rho).clamp(-step, step);
    }
    pub fn check(&mut self, dt: f64, absorb: f64) -> Option<String> {
        self.absorb = absorb;
        if self.sys.p > 0.5 && absorb < 0.85 {
            self.stray_timer += dt;
            if self.stray_timer > 0.3 {
                self.stray_timer = 0.0;
                if self.sys.trip(&format!("stray radiation, absorption {:.0}%", absorb * 100.0)) {
                    return Some("ECRH stray-radiation interlock: gyrotrons tripped".into());
                }
            }
        } else {
            self.stray_timer = 0.0;
        }
        None
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Icrh {
    pub sys: HeatingSystem,
    pub coupling: f64,
    pub vswr: f64,
}

impl Icrh {
    pub fn new(cfg: &Config) -> Self {
        let h = &cfg.heating;
        Self { sys: HeatingSystem::new("ICRH", h.icrh_max, 2, 10.0, h.icrh_eff, h.standby_frac, 2.0), coupling: 1.0, vswr: 1.0 }
    }
    pub fn check(&mut self, dt: f64, coupling: f64, rng: &mut Rng) -> Option<String> {
        self.coupling = coupling;
        self.vswr = 1.0 + 1.6 * (1.0 - coupling);
        if self.sys.p > 1.0 {
            let rate = 0.004 * (self.sys.p / self.sys.p_max.max(1.0)) * (1.0 + 4.0 * (self.vswr - 1.5).max(0.0));
            if rng.random() < rate * dt && self.sys.trip("antenna arc detected (VSWR)") {
                return Some("ICRH arc detection trip".into());
            }
        }
        None
    }
}
