//! Tritium fuel cycle inventories.
use serde::{Deserialize, Serialize};

use crate::config::{Config, SiteCfg};

/// grams of tritium per 1e20 atoms
pub const T_GRAM_PER_1E20: f64 = 1.0e20 * 3.01604928 * 1.66053906660e-24;
/// tritium decay constant \[1/s\] (12.32 y half-life)
pub const T_DECAY: f64 = std::f64::consts::LN_2 / (12.32 * 3.15576e7);

/// The tokamak's tritium plant: storage, processing and inventory.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TritiumPlant {
    s: SiteCfg,
    /// Storage.
    pub storage: f64,
    /// In vessel.
    pub in_vessel: f64,
    /// Processing.
    pub processing: f64,
    /// Blanket.
    pub blanket: f64,
    /// tritium in primary cooling water / coolant (HTO) \[g\]
    pub coolant: f64,
    /// Burned.
    pub burned: f64,
    /// Bred.
    pub bred: f64,
    /// Fed.
    pub fed: f64,
    /// Whether processing is healthy.
    pub processing_ok: bool,
    /// Burn rate.
    pub burn_rate: f64,
    /// Feed rate.
    pub feed_rate: f64,
    /// Breed rate.
    pub breed_rate: f64,
    /// leak from processing into the tritium building \[g/s\]
    pub process_leak: f64,
}

impl TritiumPlant {
    /// Create a new tritium plant.
    pub fn new(cfg: &Config) -> Self {
        Self {
            storage: cfg.site.t_storage,
            in_vessel: 0.0,
            processing: 0.0,
            blanket: 0.0,
            coolant: 0.0,
            burned: 0.0,
            bred: 0.0,
            fed: 0.0,
            processing_ok: true,
            burn_rate: 0.0,
            feed_rate: 0.0,
            breed_rate: 0.0,
            process_leak: 0.0,
            s: cfg.site.clone(),
        }
    }
    /// Advance the model by one time step.
    pub fn step(&mut self, dt: f64, t_feed_atoms20: f64, s_fus20: f64, tbr: f64, permeation: f64) {
        let s = &self.s;
        let mut feed = t_feed_atoms20 * T_GRAM_PER_1E20;
        let burn = s_fus20 * T_GRAM_PER_1E20;
        feed = feed.min(self.storage.max(0.0) / dt);
        self.feed_rate = feed;
        self.burn_rate = burn;
        self.breed_rate = tbr * burn;
        self.storage -= feed * dt;
        let retained = s.t_retention * feed * dt;
        self.in_vessel += retained;
        let exhaust = (feed * dt - burn * dt - retained).max(0.0);
        self.processing += exhaust;
        if self.processing_ok {
            let ret = self.processing * (dt / s.t_process_time).min(1.0);
            self.processing -= ret;
            self.storage += ret;
        }
        let leak = self.process_leak.min(self.processing / dt.max(1e-9));
        self.processing -= leak * dt;
        self.blanket += self.breed_rate * dt;
        let ext = self.blanket * (dt / s.t_extract_time).min(1.0);
        self.blanket -= ext;
        self.storage += ext;
        // permeation from in-vessel inventory into coolant (HTO)
        let perm = permeation * self.in_vessel * 1e-6 * dt;
        self.in_vessel -= perm;
        self.coolant += perm;
        self.burned += burn * dt;
        self.bred += self.breed_rate * dt;
        self.fed += feed * dt;
        // radioactive decay of all inventories
        let k = 1.0 - T_DECAY * dt;
        self.storage *= k;
        self.in_vessel *= k;
        self.processing *= k;
        self.blanket *= k;
        self.coolant *= k;
    }
    /// Total.
    pub fn total(&self) -> f64 {
        self.storage + self.in_vessel + self.processing + self.blanket + self.coolant
    }
}
