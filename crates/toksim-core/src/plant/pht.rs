//! Primary heat transport and power conversion.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::config::{BlanketCfg, Config};

/// State of the turbine generator.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum TurbineState {
    /// Not installed.
    NotInstalled,
    /// Turning gear.
    TurningGear,
    /// Online.
    Online,
    /// Steam bypass.
    SteamBypass,
    /// Tripped.
    Tripped,
}

impl TurbineState {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            TurbineState::NotInstalled => "NOT INSTALLED",
            TurbineState::TurningGear => "TURNING GEAR",
            TurbineState::Online => "ONLINE",
            TurbineState::SteamBypass => "STEAM BYPASS",
            TurbineState::Tripped => "TRIPPED",
        }
    }
}

/// Primary heat transport: steam generators and the turbine.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrimaryHeatTransport {
    b: BlanketCfg,
    /// Time of in \[s\].
    pub t_in: f64,
    /// Time of output \[s\].
    pub t_out: f64,
    /// Flow fraction.
    pub flow_frac: f64,
    /// Flow cp.
    pub flow_cp: f64,
    /// Thermal power.
    pub p_th: f64,
    /// Removed power.
    pub p_removed: f64,
    /// Turbine state.
    pub turbine_state: TurbineState,
    /// Gross power.
    pub p_gross: f64,
    /// Eta.
    pub eta: f64,
    /// Gross energy.
    pub e_gross: f64,
    /// heat sink available (secondary / cooling towers)
    pub heat_sink: f64,
}

impl PrimaryHeatTransport {
    /// Create a new primary heat transport.
    pub fn new(cfg: &Config) -> Self {
        let b = cfg.blanket.clone();
        Self {
            t_in: b.t_in,
            t_out: b.t_in,
            flow_frac: 1.0,
            flow_cp: b.p_th_design / (b.t_out_design - b.t_in).max(1.0),
            p_th: 0.0,
            p_removed: 0.0,
            turbine_state: if b.conversion { TurbineState::TurningGear } else { TurbineState::NotInstalled },
            p_gross: 0.0,
            eta: 0.0,
            e_gross: 0.0,
            heat_sink: 1.0,
            b,
        }
    }
    /// Time of maximum \[s\].
    pub fn t_max(&self) -> f64 {
        self.b.t_out_design + 0.25 * (self.b.t_out_design - self.b.t_in)
    }
    /// Advance the model by one time step.
    pub fn step(&mut self, dt: f64, p_th: f64) -> Vec<(Severity, String)> {
        let b = &self.b;
        self.p_th = p_th;
        let fc = self.flow_cp * self.flow_frac.max(0.0);
        // with a degraded heat sink the return temperature rises
        let t_in_eff = b.t_in + (1.0 - self.heat_sink).max(0.0) * (self.t_out - b.t_in);
        self.p_removed = fc * (self.t_out - t_in_eff);
        self.t_out += (p_th - self.p_removed) / b.heat_capacity * dt;
        self.t_out = self.t_out.max(b.t_in);
        let mut ev = Vec::new();
        if b.conversion {
            let min_load = 0.25 * b.p_th_design;
            if self.turbine_state != TurbineState::Tripped {
                if self.turbine_state != TurbineState::Online && self.p_removed > min_load * 1.05 {
                    self.turbine_state = TurbineState::Online;
                    ev.push((Severity::Info, "turbine-generator synchronised to grid".to_string()));
                } else if self.turbine_state == TurbineState::Online && self.p_removed < min_load * 0.9 {
                    self.turbine_state = TurbineState::SteamBypass;
                    ev.push((Severity::Warn, "turbine below minimum load - steam bypass, generator unloaded".to_string()));
                }
            }
            let target = if self.turbine_state == TurbineState::Online {
                let x = (self.t_out - b.t_in) / (b.t_out_design - b.t_in).max(1.0);
                self.eta = b.eta_design * (0.6 + 0.4 * x).clamp(0.5, 1.05);
                self.eta * self.p_removed
            } else {
                self.eta = 0.0;
                0.0
            };
            self.p_gross += (target - self.p_gross) * (dt / 8.0).min(1.0);
            self.e_gross += self.p_gross * dt / 3600.0;
        }
        ev
    }
    /// Pump power.
    pub fn pump_power(&self) -> f64 {
        self.b.pump_frac * self.b.p_th_design * (0.3 + 0.7 * self.flow_frac.powi(3)) + self.b.pump_frac * self.p_th
    }
    /// Reset the turbine.
    pub fn reset_turbine(&mut self) {
        if self.b.conversion && self.turbine_state == TurbineState::Tripped {
            self.turbine_state = TurbineState::TurningGear;
        }
    }
}
