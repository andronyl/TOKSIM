//! Accumulated component condition (100 % = as built).
use serde::{Deserialize, Serialize};

use crate::physics::constants::SECONDS_PER_YEAR;
use crate::physics::plasma::DisruptionInfo;

/// Accumulated damage to in-vessel components.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComponentHealth {
    /// First wall.
    pub first_wall: f64,
    /// Divertor.
    pub divertor: f64,
    /// Vessel.
    pub vessel: f64,
    /// TF coil coils.
    pub tf_coils: f64,
    /// Fluence.
    pub fluence: f64,
    /// Disruptions.
    pub disruptions: u32,
    /// Unmitigated.
    pub unmitigated: u32,
    /// Runaways.
    pub runaways: u32,
    /// Vdes.
    pub vdes: u32,
}

impl Default for ComponentHealth {
    fn default() -> Self {
        Self { first_wall: 100.0, divertor: 100.0, vessel: 100.0, tf_coils: 100.0, fluence: 0.0, disruptions: 0, unmitigated: 0, runaways: 0, vdes: 0 }
    }
}

/// Damage summary from a disruption, used for accident progression.
#[derive(Clone, Debug, Default)]
pub struct DisruptionDamage {
    /// First wall loss.
    pub fw_loss: f64,
    /// Divertor loss.
    pub div_loss: f64,
    /// Vessel loss.
    pub vessel_loss: f64,
    /// localised runaway energy deposition \[MJ\]
    pub re_energy: f64,
    /// halo-current force factor (0..~2)
    pub halo: f64,
}

impl ComponentHealth {
    /// Dpa.
    pub fn dpa(&self) -> f64 {
        self.fluence / SECONDS_PER_YEAR * 10.0
    }
    /// Apply the disruption.
    pub fn apply_disruption(&mut self, d: &DisruptionInfo, a_fw: f64, w_th: f64, ip_max: f64) -> DisruptionDamage {
        let mut dmg = DisruptionDamage::default();
        self.disruptions += 1;
        let fw0 = self.first_wall;
        let dv0 = self.divertor;
        let vs0 = self.vessel;
        if d.mitigated {
            self.first_wall -= 0.05 * w_th / a_fw.max(1.0) * 10.0;
        } else {
            self.unmitigated += 1;
            let eps = 0.5 * w_th / (0.1 * a_fw).max(1.0);
            self.first_wall -= (2.0 * eps).min(15.0);
            self.divertor -= eps.min(10.0);
        }
        if d.vde {
            self.vdes += 1;
            let f = d.ip0 / 15.0;
            self.vessel -= 2.0 * f * if d.mitigated { 0.5 } else { 1.0 };
            dmg.halo = (d.ip0 / ip_max.max(1.0)) * if d.mitigated { 0.4 } else { 1.0 } * 1.5;
        }
        if d.re {
            self.runaways += 1;
            self.first_wall -= 5.0 * (d.ip0 / 15.0).powi(2);
            // magnetic energy converted to runaway kinetic energy, deposited locally
            dmg.re_energy = 0.5 * 10.0 * (d.i_re_peak.max(0.55 * d.ip0)).powi(2) * 0.25;
        }
        self.clamp();
        dmg.fw_loss = fw0 - self.first_wall;
        dmg.div_loss = dv0 - self.divertor;
        dmg.vessel_loss = vs0 - self.vessel;
        dmg
    }
    /// Clamp.
    pub fn clamp(&mut self) {
        for v in [&mut self.first_wall, &mut self.divertor, &mut self.vessel, &mut self.tf_coils] {
            *v = v.clamp(0.0, 100.0);
        }
    }
}
