//! Plasma control system: feedback loops and supervisory settings.
use serde::{Deserialize, Serialize};

use super::pid::Pid;
use crate::config::Config;
use crate::physics::geometry::{greenwald_density, plasma_volume};
use crate::physics::scalings::tau_ipb98y2;

/// A control loop of the plasma control system.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LoopTag {
    /// Plasma current.
    Ip,
    /// Line-averaged density.
    Ne,
    /// Tritium fraction.
    Ft,
    /// Fusion power.
    Pfus,
    /// Divertor heat flux.
    Qdiv,
}

impl LoopTag {
    /// Every variant, in display order.
    pub const ALL: [LoopTag; 5] = [LoopTag::Ip, LoopTag::Ne, LoopTag::Ft, LoopTag::Pfus, LoopTag::Qdiv];
    /// Index.
    pub fn index(self) -> usize {
        self as usize
    }
}

/// The plasma control system: its loops, protection and mitigation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pcs {
    /// Loops.
    pub loops: Vec<Pid>,
    /// Whether NTM control.
    pub ntm_control: bool,
    /// Whether sawtooth control.
    pub saw_control: bool,
    /// Whether disruption mitigation armed.
    pub dms_armed: bool,
    /// Whether disruption mitigation auto.
    pub dms_auto: bool,
    /// Disruption mitigation threshold.
    pub dms_threshold: f64,
    /// Whether disruption mitigation fired.
    pub dms_fired: bool,
    /// Nom time constant.
    pub tau_nom: f64,
}

impl Pcs {
    /// Create a new pcs.
    pub fn new(cfg: &Config, lp_nominal: f64) -> Self {
        let f = &cfg.fuelling;
        let m = &cfg.machine;
        let pu = &cfg.pulse;
        let h = &cfg.heating;
        let vol = plasma_volume(m.r0, m.a, m.kappa, m.delta);
        let kp_ip = 1.0e6 * lp_nominal;
        let p_nom = (h.nbi_max + h.ecrh_max + h.icrh_max).max(5.0);
        let n_nom = pu.density_fg * greenwald_density(pu.ip_flattop, m.a);
        let kappa_a = vol / (2.0 * std::f64::consts::PI.powi(2) * m.r0 * m.a * m.a);
        let tau_nom = (m.h98 * tau_ipb98y2(pu.ip_flattop, m.b0, p_nom, n_nom * 10.0, 2.5, m.r0, m.a / m.r0, kappa_a)).clamp(0.2, 4.0);
        let fuel_max = f.gas_max * 4.95 + f.pellet_size * f.pellet_max_hz;
        let mut loops = vec![
            Pid::new("IP", "Plasma current -> CS loop voltage", kp_ip, kp_ip / 4.0, -cfg.magnets.cs_vmax, cfg.magnets.cs_vmax, "MA", "V"),
            Pid::new("NE", "Line-avg density -> fuelling rate", 5.5 * vol / tau_nom, 4.0 * vol / (tau_nom * tau_nom), 0.0, fuel_max, "1e20/m3", "1e20/s"),
            Pid::new("FT", "Tritium fraction -> T2 fuelling ratio", 1.5, 0.6, 0.0, 1.0, "-", "-"),
            Pid::new("PFUS", "Fusion power -> auxiliary heating scale", 0.6, 0.15, 0.0, 1.0, "MW", "-"),
            Pid::new("QDIV", "Divertor peak heat flux -> impurity seeding", 0.25 * f.seed_max, 0.06 * f.seed_max, 0.0, f.seed_max, "MW/m2", "1e20/s"),
        ];
        loops[3].normalise = true;
        loops[4].normalise = true;
        loops[4].reverse = true;
        Self { loops, ntm_control: true, saw_control: false, dms_armed: true, dms_auto: true, dms_threshold: 0.85, dms_fired: false, tau_nom }
    }
    /// Values of a channel from `t_from` on.
    pub fn get(&self, t: LoopTag) -> &Pid {
        &self.loops[t.index()]
    }
    /// Mutable access to the get.
    pub fn get_mut(&mut self, t: LoopTag) -> &mut Pid {
        &mut self.loops[t.index()]
    }
    /// Reset the Pulse number.
    pub fn reset_pulse(&mut self) {
        for l in &mut self.loops {
            l.reset();
            l.active = false;
        }
        self.dms_fired = false;
    }
}
