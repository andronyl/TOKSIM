//! Superconducting magnet systems, central solenoid flux and cryoplant.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::config::{Config, MagnetCfg};

/// State of the toroidal field magnets.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum TfState {
    /// De-energised.
    DeEnergised,
    /// Ramping up.
    RampingUp,
    /// At field.
    AtField,
    /// Ramping down.
    RampingDown,
    /// Fast discharge.
    FastDischarge,
    /// Quench recovery.
    QuenchRecovery,
}

impl TfState {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            TfState::DeEnergised => "DE-ENERGISED",
            TfState::RampingUp => "RAMPING UP",
            TfState::AtField => "AT FIELD",
            TfState::RampingDown => "RAMPING DOWN",
            TfState::FastDischarge => "FAST DISCHARGE",
            TfState::QuenchRecovery => "QUENCH RECOVERY",
        }
    }
}

/// The superconducting magnets: TF, central solenoid and vertical stability.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MagnetSystem {
    m: MagnetCfg,
    /// B design.
    pub b_design: f64,
    /// TF coil fraction.
    pub tf_frac: f64,
    /// TF coil state.
    pub tf_state: TfState,
    /// TF coil temperature.
    pub tf_temp: f64,
    /// Recovery timer.
    pub recovery_timer: f64,
    /// Quench count.
    pub quench_count: u32,
    /// Central solenoid flux total.
    pub cs_flux_total: f64,
    /// Central solenoid used.
    pub cs_used: f64,
    /// Central solenoid voltage.
    pub cs_v: f64,
    /// Whether vertical stability is healthy.
    pub vs_ok: bool,
    /// Cryogenic available.
    pub cryo_avail: f64,
    /// refrigeration allocated by the site cryoplant \[kW\] (None: own plant)
    #[serde(default)]
    pub site_cap: Option<f64>,
    /// Cryogenic load.
    pub cryo_load: f64,
    /// Cryogenic removed.
    pub cryo_removed: f64,
    /// TF power converter available (electrical supply)
    pub ps_powered: bool,
    /// quench detection system operable (failure leads to a late dump and arcing)
    pub qds_ok: bool,
    /// insulation / arc damage to TF coils \[0..1\]
    pub arc_damage: f64,
    /// pending quench with late detection: seconds remaining before arc
    pub undetected_quench: f64,
    /// helium vented from the magnet cold mass in the last step \[kg/s\]
    pub he_vent_rate: f64,
    /// coil operable (not damaged)
    pub coil_ok: bool,
    /// Events.
    pub events: Vec<(Severity, String)>,
}

impl MagnetSystem {
    /// Create a new magnet system.
    pub fn new(cfg: &Config) -> Self {
        let m = cfg.magnets.clone();
        Self {
            b_design: cfg.machine.b0,
            tf_frac: 0.0,
            tf_state: TfState::DeEnergised,
            tf_temp: m.tf_op_temp,
            recovery_timer: 0.0,
            quench_count: 0,
            cs_flux_total: m.cs_flux,
            cs_used: 0.0,
            cs_v: 0.0,
            vs_ok: true,
            cryo_avail: 1.0,
            site_cap: None,
            cryo_load: m.cryo_static,
            cryo_removed: m.cryo_static,
            ps_powered: true,
            qds_ok: true,
            arc_damage: 0.0,
            undetected_quench: 0.0,
            he_vent_rate: 0.0,
            coil_ok: true,
            events: Vec::new(),
            m,
        }
    }
    /// Configuration.
    pub fn cfg(&self) -> &MagnetCfg {
        &self.m
    }
    /// Energise.
    pub fn energise(&mut self) -> bool {
        if !self.coil_ok || !self.ps_powered {
            return false;
        }
        if matches!(self.tf_state, TfState::DeEnergised | TfState::RampingDown) {
            self.tf_state = TfState::RampingUp;
            return true;
        }
        false
    }
    /// Deenergise.
    pub fn deenergise(&mut self) -> bool {
        if matches!(self.tf_state, TfState::AtField | TfState::RampingUp) {
            self.tf_state = TfState::RampingDown;
            return true;
        }
        false
    }
    /// Force quench.
    pub fn force_quench(&mut self, msg: &str) {
        if self.tf_frac > 0.01 && self.tf_state != TfState::FastDischarge {
            if self.qds_ok {
                self.quench(msg);
            } else if self.undetected_quench <= 0.0 {
                // quench not detected: normal zone grows until the coil arcs
                self.undetected_quench = 4.0;
                self.events.push((Severity::Alarm, "TF coil voltage anomaly - quench detection system did not respond".into()));
            }
        }
    }
    /// Controlled fast discharge requested by protection (not a quench).
    pub fn fast_discharge(&mut self, reason: &str) {
        if self.tf_frac > 0.01 && self.tf_state != TfState::FastDischarge {
            self.tf_state = TfState::FastDischarge;
            self.events.push((Severity::Alarm, format!("TF fast discharge initiated: {reason}")));
        }
    }
    fn quench(&mut self, msg: &str) {
        self.tf_state = TfState::FastDischarge;
        self.quench_count += 1;
        self.events.push((Severity::Alarm, format!("TF {msg} - fast discharge initiated")));
    }
    /// Toroidal field on axis \[T\].
    pub fn b0(&self) -> f64 {
        self.b_design * self.tf_frac
    }
    /// Central solenoid remaining.
    pub fn cs_remaining(&self) -> f64 {
        self.cs_flux_total - self.cs_used
    }
    /// Central solenoid fraction.
    pub fn cs_frac(&self) -> f64 {
        self.cs_remaining() / self.cs_flux_total
    }
    /// TF coil margin.
    pub fn tf_margin(&self) -> f64 {
        self.m.tf_tcs - self.tf_temp
    }
    /// Stored energy.
    pub fn stored_energy(&self) -> f64 {
        self.m.tf_stored_energy * self.tf_frac * self.tf_frac
    }

    /// Advance the model by one time step.
    pub fn step(&mut self, dt: f64, p_neutron: f64, v_cs: f64, recharge: bool) {
        let m = self.m.clone();
        let ramp = dt / m.tf_ramp_time;
        self.he_vent_rate = 0.0;
        if !self.ps_powered && matches!(self.tf_state, TfState::RampingUp | TfState::AtField | TfState::RampingDown) {
            self.fast_discharge("loss of TF converter supply");
        }
        if self.undetected_quench > 0.0 {
            self.undetected_quench -= dt;
            self.tf_temp += 30.0 * dt;
            if self.undetected_quench <= 0.0 {
                self.arc_damage = (self.arc_damage + 0.6).min(1.0);
                self.coil_ok = false;
                self.events.push((Severity::Alarm, "TF coil ARC: insulation breakdown in winding pack - coil damaged".into()));
                self.quench("late quench detection (backup voltage taps)");
                self.he_vent_rate = 40.0;
            }
        }
        match self.tf_state {
            TfState::RampingUp => {
                self.tf_frac = (self.tf_frac + ramp).min(1.0);
                if self.tf_frac >= 1.0 {
                    self.tf_state = TfState::AtField;
                    self.events.push((Severity::Info, format!("TF coils at field  B0={:.2} T", self.b0())));
                }
            }
            TfState::RampingDown => {
                self.tf_frac = (self.tf_frac - ramp).max(0.0);
                if self.tf_frac <= 0.0 {
                    self.tf_state = TfState::DeEnergised;
                    self.events.push((Severity::Info, "TF coils de-energised".into()));
                }
            }
            TfState::FastDischarge => {
                self.tf_frac *= (-dt / m.tf_dump_tau).exp();
                self.he_vent_rate += 2.0 * self.tf_frac;
                if self.tf_frac < 0.002 {
                    self.tf_frac = 0.0;
                    self.tf_state = TfState::QuenchRecovery;
                    self.recovery_timer = 120.0;
                    self.events.push((Severity::Warn, "TF fast discharge complete - quench recovery (120 s)".into()));
                }
            }
            TfState::QuenchRecovery => {
                self.recovery_timer -= dt;
                if self.recovery_timer <= 0.0 && self.tf_temp < m.tf_op_temp + 0.3 {
                    self.tf_state = TfState::DeEnergised;
                    self.events.push((Severity::Info, "TF quench recovery complete".into()));
                }
            }
            _ => {}
        }
        self.cs_v = v_cs;
        if v_cs > 0.0 {
            self.cs_used += v_cs * dt;
        } else if v_cs < 0.0 {
            self.cs_used = (self.cs_used + v_cs * dt * 0.5).max(0.0);
        }
        if recharge && self.cs_used > 0.0 && self.ps_powered {
            self.cs_used = (self.cs_used - m.cs_recharge_rate * dt).max(0.0);
        }
        let ramping = matches!(self.tf_state, TfState::RampingUp | TfState::RampingDown);
        let load = m.cryo_static * (0.5 + 0.5 * self.tf_frac)
            + m.nuclear_heating * p_neutron
            + 0.4 * v_cs.abs()
            + if ramping { 6.0 } else { 0.0 }
            + if self.tf_state == TfState::FastDischarge { 40.0 } else { 0.0 };
        let own = m.cryo_capacity * self.cryo_avail;
        let cap = match self.site_cap {
            Some(c) => own.min(c),
            None => own,
        };
        let removed = cap.min(load + 150.0 * (self.tf_temp - m.tf_op_temp).max(0.0));
        self.cryo_load = load;
        self.cryo_removed = removed;
        self.tf_temp += (load - removed) / m.tf_heat_capacity * dt;
        self.tf_temp = self.tf_temp.max(m.tf_op_temp);
        if self.tf_temp > m.tf_tcs
            && self.tf_frac > 0.05
            && !matches!(self.tf_state, TfState::FastDischarge | TfState::QuenchRecovery)
            && self.undetected_quench <= 0.0
        {
            let msg = format!("conductor temperature {:.2} K exceeded T_cs", self.tf_temp);
            if self.qds_ok {
                self.quench(&msg);
            } else {
                self.force_quench(&msg);
            }
        }
    }

    /// (cryoplant electrical, magnet power supplies electrical) \[MW\]
    pub fn electric_power(&self) -> (f64, f64) {
        let cold = if self.cryo_avail > 0.0 { self.cryo_removed } else { 0.0 };
        let p_cryo = cold * self.m.cryo_cop / 1000.0 + 2.0;
        let p_ps = 2.0 + 0.8 * self.tf_frac + if self.tf_state == TfState::RampingUp { 25.0 } else { 0.0 };
        (p_cryo, p_ps)
    }
}
