//! In-vessel component cooling loops (first wall / blanket and divertor) with
//! pumps, pressurisation, inventory, leaks, isolation and decay-heat removal.
use serde::{Deserialize, Serialize};

use crate::Severity;

/// State of a coolant pump.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum PumpState {
    /// Running.
    Running,
    /// Stopped.
    Stopped,
    /// Tripped.
    Tripped,
    /// Failed.
    Failed,
    /// Tagged out.
    TaggedOut,
}

impl PumpState {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            PumpState::Running => "RUNNING",
            PumpState::Stopped => "STOPPED",
            PumpState::Tripped => "TRIPPED",
            PumpState::Failed => "FAILED",
            PumpState::TaggedOut => "TAGGED OUT",
        }
    }
}

/// A coolant pump.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pump {
    /// Tag.
    pub tag: String,
    /// Current state.
    pub state: PumpState,
    /// supplied from the essential (diesel-backed) train
    pub essential: bool,
    /// Speed.
    pub speed: f64,
    /// Hours.
    pub hours: f64,
}

/// A primary cooling loop with its pumps and heat exchanger.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CoolingLoop {
    /// Name.
    pub name: String,
    /// Coolant.
    pub coolant: String,
    /// Pumps.
    pub pumps: Vec<Pump>,
    /// Flow.
    pub flow: f64,
    /// Design power.
    pub p_design: f64,
    /// Pressure.
    pub pressure: f64,
    /// Inventory.
    pub inventory: f64,
    /// Inventory design.
    pub inventory_design: f64,
    /// Time of in \[s\].
    pub t_in: f64,
    /// Time of output \[s\].
    pub t_out: f64,
    /// Time of design \[s\].
    pub t_design: f64,
    /// in-vessel break flow \[kg/s\]
    pub leak_in: f64,
    /// ex-vessel break (into the vault / tokamak building) \[kg/s\]
    pub leak_ex: f64,
    /// Whether it is isolated.
    pub isolated: bool,
    /// break flow at design pressure: in-vessel / ex-vessel \[kg/s\]
    pub break_in: f64,
    /// Break ex-vessel.
    pub break_ex: f64,
    /// Component temperature.
    pub component_temp: f64,
    /// Time of melt \[s\].
    pub t_melt: f64,
    /// Heat capacity.
    pub heat_capacity: f64,
    /// Load power.
    pub p_load: f64,
    /// rated heat removal \[MW\] at design flow and a 200 K component-to-coolant difference
    pub p_rated: f64,
    /// Whether pressuriser is healthy.
    pub pressuriser_ok: bool,
    low_flow_logged: bool,
}

impl CoolingLoop {
    /// Create a new cooling loop.
    #[allow(clippy::too_many_arguments)]
    pub fn new(name: &str, prefix: &str, coolant: &str, t_in: f64, t_out: f64, inventory_t: f64, heat_capacity: f64, p_rated: f64) -> Self {
        let p_design = match coolant {
            "He" => 8.0,
            "FLiBe" => 0.4,
            _ => 4.0,
        };
        Self {
            name: name.into(),
            coolant: coolant.into(),
            pumps: vec![
                Pump { tag: format!("{prefix}-P-A"), state: PumpState::Running, essential: true, speed: 1.0, hours: 0.0 },
                Pump { tag: format!("{prefix}-P-B"), state: PumpState::Running, essential: false, speed: 1.0, hours: 0.0 },
            ],
            flow: 1.0,
            p_design,
            pressure: p_design,
            inventory: inventory_t,
            inventory_design: inventory_t,
            t_in,
            t_out: t_in,
            t_design: t_out,
            leak_in: 0.0,
            leak_ex: 0.0,
            isolated: false,
            break_in: 0.0,
            break_ex: 0.0,
            component_temp: t_in,
            t_melt: 1300.0,
            heat_capacity,
            p_load: 0.0,
            p_rated: p_rated.max(1.0),
            pressuriser_ok: true,
            low_flow_logged: false,
        }
    }

    /// Running pumps.
    pub fn running_pumps(&self) -> usize {
        self.pumps.iter().filter(|p| p.state == PumpState::Running).count()
    }

    /// Whether water.
    pub fn is_water(&self) -> bool {
        self.coolant == "H2O"
    }

    /// `bus_normal`: class IV supply; `bus_ess`: essential train supply.
    /// `p_heat`: heat into the loop \[MW\] (plasma load + nuclear + decay).
    pub fn step(&mut self, dt: f64, p_heat: f64, bus_normal: bool, bus_ess: bool) -> Vec<(Severity, String)> {
        let mut ev = Vec::new();
        for p in &mut self.pumps {
            let powered = if p.essential { bus_ess || bus_normal } else { bus_normal };
            if p.state == PumpState::Running && !powered {
                p.state = PumpState::Tripped;
                ev.push((Severity::Alarm, format!("{} tripped on loss of supply", p.tag)));
            }
            p.speed = if p.state == PumpState::Running { 1.0 } else { (p.speed - dt / 15.0).max(0.0) };
            if p.state == PumpState::Running {
                p.hours += dt / 3600.0;
            }
        }
        // break flows follow the loop pressure (choked-flow approximation)
        let drive = if self.inventory > 0.0 { (self.pressure / self.p_design).max(0.0).sqrt() } else { 0.0 };
        // isolation stops an ex-vessel break, but the isolated in-vessel section still
        // blows down into the vacuum vessel
        let iso = if self.isolated { 0.08 } else { 1.0 };
        self.leak_in = self.break_in * drive;
        self.leak_ex = self.break_ex * drive * iso;
        // leaks, inventory and pressure
        let leak = (self.leak_in + self.leak_ex) / 1000.0;
        self.inventory = (self.inventory - leak * dt).max(0.0);
        let inv_frac = self.inventory / self.inventory_design.max(1e-6);
        let p_target = if self.isolated {
            self.p_design * 0.2
        } else if inv_frac > 0.92 && self.pressuriser_ok {
            self.p_design
        } else {
            self.p_design * (inv_frac - 0.6).max(0.0) / 0.32
        };
        self.pressure += (p_target - self.pressure) * (dt / 5.0).min(1.0);
        // flow: pumps (coast-down) scaled by inventory; natural circulation floor
        let pump_flow: f64 = self.pumps.iter().map(|p| p.speed * 0.6).sum::<f64>().min(1.0);
        let nat = if self.is_water() || self.coolant == "FLiBe" { 0.04 } else { 0.01 };
        let mut flow = pump_flow.max(nat * inv_frac);
        if inv_frac < 0.6 || self.isolated {
            flow *= (inv_frac / 0.6).min(1.0) * if self.isolated { 0.0 } else { 1.0 };
            flow = flow.max(if self.isolated { 0.0 } else { 0.005 });
        }
        self.flow = flow;
        if self.flow < 0.5 && !self.low_flow_logged {
            self.low_flow_logged = true;
            ev.push((Severity::Alarm, format!("{} coolant flow low ({:.0} %)", self.name, self.flow * 100.0)));
        }
        if self.flow > 0.7 {
            self.low_flow_logged = false;
        }
        // thermal: coolant outlet and component (first wall / target) temperature
        self.p_load = p_heat;
        let dt_design = self.t_design - self.t_in;
        let t_out_ss = self.t_in + dt_design * (p_heat / self.p_rated) / self.flow.max(0.02);
        self.t_out += (t_out_ss.min(self.t_in + 20.0 * dt_design) - self.t_out) * (dt / 10.0).min(1.0);
        let k = self.p_rated / 200.0 * self.flow.max(0.0).powf(0.8);
        let removal = k * (self.component_temp - self.t_in).max(0.0);
        let rad_loss = 0.02 * self.p_rated * ((self.component_temp - 150.0).max(0.0) / 800.0).powi(4);
        self.component_temp += (p_heat - removal - rad_loss) / self.heat_capacity * dt;
        self.component_temp = self.component_temp.max(self.t_in);
        ev
    }
}
