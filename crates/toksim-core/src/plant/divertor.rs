//! Two-point-inspired 0-D divertor/SOL model with impurity-seeded detachment.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::config::Config;
use crate::physics::geometry as geo;
use crate::physics::radiation::Species;
use crate::physics::scalings as sc;

/// Divertor detachment state.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum DetachState {
    /// Attached.
    Attached,
    /// Partial.
    Partial,
    /// Detached.
    Detached,
}

impl DetachState {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            DetachState::Attached => "ATTACHED",
            DetachState::Partial => "PARTIAL",
            DetachState::Detached => "DETACHED",
        }
    }
}

/// The divertor: heat flux, target temperature, detachment and erosion.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Divertor {
    r0: f64,
    a: f64,
    kappa: f64,
    /// Spread.
    pub spread: f64,
    /// Limit heat flux.
    pub q_limit: f64,
    /// Time of cool \[s\].
    pub t_cool: f64,
    /// Lambda heat flux.
    pub lambda_q: f64,
    /// A wet.
    pub a_wet: f64,
    /// Radiated fraction.
    pub f_rad: f64,
    /// Peak heat flux.
    pub q_peak: f64,
    /// Time of surface \[s\].
    pub t_surf: f64,
    /// Electron temperature target.
    pub te_target: f64,
    /// Detached.
    pub detached: DetachState,
    /// Whether MARFE.
    pub marfe: bool,
    /// Seed efficiency.
    pub seed_eff: f64,
    /// Seed inv.
    pub seed_inv: f64,
    /// Source energy.
    pub w_source: f64,
    /// Erosion.
    pub erosion: f64,
    /// Recryst time.
    pub recryst_time: f64,
    /// Melt events.
    pub melt_events: u32,
    melting: bool,
    /// cumulative thermal fatigue cycles (ELMs + pulses), drives cassette cracking
    pub fatigue: f64,
    /// coolant available to the targets (0..1)
    pub cooling: f64,
}

impl Divertor {
    /// Create a new divertor.
    pub fn new(cfg: &Config) -> Self {
        let b = &cfg.blanket;
        Self {
            r0: cfg.machine.r0,
            a: cfg.machine.a,
            kappa: cfg.machine.kappa,
            spread: b.divertor_spread,
            q_limit: b.divertor_q_limit,
            t_cool: b.divertor_t_cool,
            lambda_q: 1e-3,
            a_wet: 1.0,
            f_rad: 0.0,
            q_peak: 0.0,
            t_surf: b.divertor_t_cool,
            te_target: 0.0,
            detached: DetachState::Attached,
            marfe: false,
            seed_eff: 0.0,
            seed_inv: 0.0,
            w_source: 0.0,
            erosion: 0.0,
            recryst_time: 0.0,
            melt_events: 0,
            melting: false,
            fatigue: 0.0,
            cooling: 1.0,
        }
    }

    fn seed_effect(sp: Species) -> f64 {
        match sp {
            Species::N => 1.0,
            Species::Ne => 1.3,
            Species::Ar => 1.8,
            Species::Kr => 2.2,
            _ => 1.0,
        }
    }

    /// Advance the model by one time step.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, dt: f64, p_sep: f64, ip: f64, n_sep: f64, seed_rate: f64, sp: Species, elm_energy: f64, elm_hif: f64) -> Vec<(Severity, String)> {
        let bp = geo::poloidal_field(ip.max(0.05), self.a, self.kappa);
        self.lambda_q = sc::eich_lambda_q(bp);
        self.a_wet = 2.0 * std::f64::consts::PI * (self.r0 - 0.3 * self.a) * self.lambda_q * self.spread;
        let psr = p_sep.max(0.0) / self.r0;
        let s_req = (psr.max(0.5) / 10.0).powf(1.6) / (n_sep / 0.4).max(0.15).powi(2);
        self.seed_inv += (seed_rate - self.seed_inv) * (dt / 2.0).min(1.0);
        let x = self.seed_inv * Self::seed_effect(sp) / s_req.max(1e-6);
        self.seed_eff = x;
        let f_base = (0.15 + 0.35 * (n_sep / 0.4).max(0.0).powi(2) / (1.0 + psr / 10.0)).min(0.5);
        self.f_rad = f_base + (0.97 - f_base) * (1.0 - (-x).exp());
        let p_target = p_sep.max(0.0) * (1.0 - self.f_rad);
        self.q_peak = 0.67 * p_target / self.a_wet.max(1e-3) + 0.05 * p_sep.max(0.0) * self.f_rad / (self.a_wet * 4.0).max(1e-3);
        let par = p_target.max(0.0) / self.r0;
        self.te_target = (2.0 + 90.0 * (par / 10.0).powf(1.2) / (n_sep / 0.4).max(0.15).powi(2)).min(250.0);
        self.detached = if self.f_rad > 0.9 || self.te_target < 5.0 {
            DetachState::Detached
        } else if self.f_rad > 0.75 || self.te_target < 15.0 {
            DetachState::Partial
        } else {
            DetachState::Attached
        };
        self.marfe = x > 3.5 && p_sep > 1.0;
        let cooling = self.cooling.max(0.05);
        let target_t = self.t_cool + 95.0 * self.q_peak / cooling.sqrt();
        self.t_surf += (target_t - self.t_surf) * (dt / 1.5).min(1.0);
        let sputter = ((self.te_target - 8.0) / 30.0).max(0.0).powf(1.5);
        self.w_source = 3.0e-4 * (self.r0 / 6.2) * sputter * self.q_peak.max(0.0) / 10.0;
        self.erosion += sputter * self.q_peak * dt * 0.02;
        if self.t_surf > 1300.0 {
            self.recryst_time += dt;
        }
        let mut ev = Vec::new();
        if elm_energy > 0.0 {
            self.fatigue += (elm_hif / 20.0).powi(2);
            if elm_hif > 40.0 {
                self.melt_events += 1;
                ev.push((Severity::Alarm, format!("ELM heat impact {elm_hif:.0} MJ m^-2 s^-0.5 > 40: W surface melting")));
            }
        }
        let melting = self.t_surf > 3420.0;
        if melting && !self.melting {
            self.melt_events += 1;
            ev.push((Severity::Alarm, "divertor target surface melting (steady state)".into()));
        }
        self.melting = melting;
        ev
    }
}
