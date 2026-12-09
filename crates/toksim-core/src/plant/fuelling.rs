//! Fuelling, impurity seeding and exhaust pumping hardware.
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::physics::plasma::Pellet;
use crate::physics::radiation::Species;

pub const PA_M3_TO_ATOMS20: f64 = 4.95;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GasValve {
    pub name: String,
    pub q_max: f64,
    pub tau: f64,
    pub cmd: f64,
    pub q: f64,
    pub stuck_open: bool,
    pub stuck_closed: bool,
    pub manual: bool,
    pub q_manual: f64,
}

impl GasValve {
    pub fn new(name: &str, q_max: f64, tau: f64) -> Self {
        Self { name: name.into(), q_max, tau, cmd: 0.0, q: 0.0, stuck_open: false, stuck_closed: false, manual: false, q_manual: 0.0 }
    }
    pub fn step(&mut self, dt: f64) -> f64 {
        let mut cmd = if self.manual { self.q_manual } else { self.cmd };
        if self.stuck_open {
            cmd = self.q_max;
        }
        if self.stuck_closed {
            cmd = 0.0;
        }
        let cmd = cmd.clamp(0.0, self.q_max);
        self.q += (cmd - self.q) * (dt / self.tau).min(1.0);
        self.q
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PelletInjector {
    pub size: f64,
    pub f_max: f64,
    pub speed: f64,
    pub freq_cmd: f64,
    pub manual: bool,
    pub freq_manual: f64,
    pub enabled: bool,
    pub jammed: bool,
    pub tfrac: f64,
    pub count: u64,
    phase: f64,
    pub freq: f64,
}

impl PelletInjector {
    pub fn new(cfg: &Config) -> Self {
        let f = &cfg.fuelling;
        Self {
            size: f.pellet_size,
            f_max: f.pellet_max_hz,
            speed: f.pellet_speed,
            freq_cmd: 0.0,
            manual: false,
            freq_manual: 0.0,
            enabled: true,
            jammed: false,
            tfrac: 0.5,
            count: 0,
            phase: 0.0,
            freq: 0.0,
        }
    }
    pub fn step(&mut self, dt: f64) -> Vec<Pellet> {
        let mut f = (if self.manual { self.freq_manual } else { self.freq_cmd }).clamp(0.0, self.f_max);
        if !self.enabled || self.jammed {
            f = 0.0;
        }
        self.freq = f;
        self.phase += f * dt;
        let mut fired = Vec::new();
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            fired.push(Pellet { atoms: self.size, tfrac: self.tfrac, speed: self.speed });
            self.count += 1;
        }
        fired
    }
}

#[derive(Clone, Debug, Default)]
pub struct FuelOut {
    pub gas_atoms: f64,
    pub tfrac: f64,
    pub seed_atoms: f64,
    pub pellets: Vec<Pellet>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fuelling {
    pub d2: GasValve,
    pub t2: GasValve,
    pub seed: GasValve,
    pub seed_species: Species,
    pub pellets: PelletInjector,
    pub pump_nominal: f64,
    pub pump_avail: f64,
    /// torus cryopumps available fraction (failures, regeneration)
    pub cryopumps: f64,
    pub prefill_pa: f64,
}

impl Fuelling {
    pub fn new(cfg: &Config) -> Self {
        let f = &cfg.fuelling;
        Self {
            d2: GasValve::new("GV-D2", f.gas_max, 0.15),
            t2: GasValve::new("GV-T2", f.gas_max * 0.5, 0.15),
            seed: GasValve::new("GV-SEED", f.seed_max / PA_M3_TO_ATOMS20 * 2.0, 0.3),
            seed_species: cfg.pulse.seed_species,
            pellets: PelletInjector::new(cfg),
            pump_nominal: f.pump_speed,
            pump_avail: 1.0,
            cryopumps: 1.0,
            prefill_pa: 0.0,
        }
    }
    pub fn step(&mut self, dt: f64) -> FuelOut {
        let q_d = self.d2.step(dt);
        let q_t = self.t2.step(dt);
        let q_s = self.seed.step(dt);
        let pellets = self.pellets.step(dt);
        FuelOut {
            gas_atoms: (q_d + q_t) * PA_M3_TO_ATOMS20,
            tfrac: if q_d + q_t > 1e-9 { q_t / (q_d + q_t) } else { 0.5 },
            seed_atoms: q_s * PA_M3_TO_ATOMS20 * 0.5,
            pellets,
        }
    }
    pub fn pump(&self) -> f64 {
        self.pump_nominal * self.pump_avail * self.cryopumps.max(0.05)
    }
}
