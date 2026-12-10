//! SRR-1 process values, alarms and historian channels.
use serde::{Deserialize, Serialize};

use super::{P_RATED, POOL_LEVEL, ResearchReactor, RrMalfunction, RrMode};
use crate::control::alarms::{AlarmDef, Priority, alarm};

/// Process values.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RrView {
    /// time \[s\]
    pub t: f64,
    /// mode
    pub mode: Option<RrMode>,
    /// thermal power \[kW\] (indicated)
    pub power_kw: f64,
    /// log power (decades of rated)
    pub log_power: f64,
    /// period \[s\] (positive rising, 0 = steady)
    pub period: f64,
    /// filtered inverse period \[1/s\]
    #[serde(default)]
    pub inv_period: f64,
    /// reactivity \[$\]
    pub rho: f64,
    /// rods 0..1
    pub rods: [f64; 4],
    /// fuel temperature \[C\]
    pub t_fuel: f64,
    /// pool temperature \[C\]
    pub t_pool: f64,
    /// pool level \[m\]
    pub level: f64,
    /// pump running
    pub pump: bool,
    /// diffuser running
    pub diffuser: bool,
    /// heat exchanger duty \[kW\]
    pub q_hx: f64,
    /// pool surface dose rate \[uSv/h\]
    pub pool_dose: f64,
    /// pool water activity \[Bq/L\]
    pub pool_activity: f64,
    /// Ar-41 to the stack \[Bq/s\]
    pub ar41: f64,
    /// scram latched
    pub scrammed: bool,
    /// supply available
    pub powered: bool,
    /// beam shutters open
    pub shutters_open: usize,
    /// a shutter is open with people in the beam area
    pub beam_area_unsafe: bool,
    /// last pulse peak \[MW\]
    pub pulse_peak: f64,
}

impl ResearchReactor {
    /// Refresh the process values.
    pub fn update_view(&mut self) {
        let old_n = self.v.log_power;
        let old_t = self.v.t;
        let v = &mut self.v;
        v.t = self.t;
        v.mode = Some(self.mode);
        v.power_kw = self.kin.n * P_RATED / 1e3 * if self.faults.contains(&RrMalfunction::ChannelDrift) { 0.8 } else { 1.0 };
        v.log_power = self.kin.n.max(1e-12).log10();
        if self.t > old_t && old_t > 0.0 {
            let rate = (v.log_power - old_n) / (self.t - old_t);
            // filter the inverse period so that it passes smoothly through zero
            let inv = (rate / std::f64::consts::LOG10_E).clamp(-100.0, 100.0);
            let k = ((self.t - old_t) / 0.5).min(1.0);
            v.inv_period += (inv - v.inv_period) * k;
            v.period = if v.inv_period.abs() < 1e-4 { 0.0 } else { 1.0 / v.inv_period };
        }
        v.rho = self.rho;
        v.rods = self.rods;
        v.t_fuel = self.t_fuel;
        v.t_pool = self.t_pool;
        v.level = self.level;
        v.pump = self.pump;
        v.diffuser = self.diffuser;
        v.q_hx = self.q_hx / 1e3;
        v.pool_dose = 0.2
            + self.kin.n.clamp(0.0, 2.0) * if self.diffuser { 15.0 } else { 900.0 }
            + self.pool_activity * 0.01
            + (POOL_LEVEL - self.level).max(0.0) * 400.0 * self.kin.n.clamp(0.0, 1.0);
        v.pool_activity = self.pool_activity;
        v.ar41 = self.ar41_bq_s;
        v.scrammed = self.scrammed;
        v.powered = self.powered;
        v.shutters_open = self.ports.iter().filter(|p| p.open).count();
        v.beam_area_unsafe = self.ports.iter().any(|p| p.open && !p.area_clear);
        v.pulse_peak = self.last_pulse.peak_mw;
    }
}

/// SRR-1 alarms.
pub fn rr_alarms() -> Vec<AlarmDef<RrView>> {
    vec![
        alarm!("RR-SCRAM", High, "SRR-1", "reactor scram", 0.0, |v: &RrView| v.scrammed && v.power_kw > 0.001,
            cause: "Protection system or manual scram.",
            cons: "Rods inserted, power falling on the delayed neutrons.",
            resp: "Verify all rods in; find the cause before reset.", proc: "SRR-AOP-1"),
        alarm!("RR-POWER-HI", High, "SRR-1", "power above 105 %", 0.5, |v: &RrView| v.mode == Some(RrMode::Steady) && v.power_kw > 2100.0,
            cause: "Rod withdrawal or controller fault.",
            cons: "Scram at 110 %.",
            resp: "Reduce the demand; insert the regulating rod.", proc: "SRR-NOP-2"),
        alarm!("RR-PERIOD", Medium, "SRR-1", "reactor period short", 0.5, |v: &RrView| v.mode == Some(RrMode::Steady) && v.period > 0.0 && v.period < 10.0 && v.power_kw > 0.1,
            cause: "Rod withdrawal too fast.",
            cons: "Scram at 3 s.",
            resp: "Stop withdrawing; insert the regulating rod.", proc: "SRR-NOP-1"),
        alarm!("RR-FUEL-T", High, "SRR-1", "fuel temperature high", 0.5, |v: &RrView| v.t_fuel > 500.0 && v.mode != Some(RrMode::Pulse),
            cause: "Power too high or pool cooling degraded.",
            cons: "Scram at 600 C (steady state).",
            resp: "Reduce power; check the pool temperature and the pump.", proc: "SRR-AOP-2"),
        alarm!("RR-POOL-T", Medium, "SRR-1", "pool temperature high", 5.0, |v: &RrView| v.t_pool > 40.0,
            cause: "Heat exchanger fouled or site cooling water warm.",
            cons: "Scram at 50 C; demineraliser resin damaged above 60 C.",
            resp: "Reduce power; check the heat exchanger.", proc: "SRR-AOP-2"),
        alarm!("RR-POOL-LO", High, "SRR-1", "pool level low", 2.0, |v: &RrView| v.level < 6.6,
            cause: "Leak from the pool liner or the primary loop.",
            cons: "Shielding reduced; scram at 6.0 m; core uncovered below 0 m.",
            resp: "Open makeup; isolate the primary loop; find the leak.", proc: "SRR-AOP-3", pa: "Attention all personnel. Research reactor pool level low."),
        alarm!("RR-PUMP", Medium, "SRR-1", "primary pump stopped", 2.0, |v: &RrView| !v.pump && v.power_kw > 100.0,
            cause: "Pump trip or operator action.",
            cons: "Natural convection only: scram above 300 kW.",
            resp: "Restart the pump or reduce power below 300 kW.", proc: "SRR-AOP-2"),
        alarm!("RR-N16", Medium, "SRR-1", "N-16 diffuser off at power", 3.0, |v: &RrView| !v.diffuser && v.power_kw > 200.0,
            cause: "Diffuser pump trip.",
            cons: "Dose rate at the pool surface rises.",
            resp: "Restart the diffuser; clear the bridge.", proc: "SRR-NOP-2"),
        alarm!("RR-POOL-RAD", High, "SRR-1", "pool surface radiation high", 2.0, |v: &RrView| v.pool_dose > 250.0,
            cause: "Diffuser off, low pool level or fuel failure.",
            cons: "Personnel exposure on the reactor bridge.",
            resp: "Evacuate the bridge; reduce power.", proc: "SRR-AOP-3"),
        alarm!("RR-POOL-ACT", High, "SRR-1", "pool water activity high: fuel failure", 5.0, |v: &RrView| v.pool_activity > 500.0,
            cause: "Cladding failure of a fuel element.",
            cons: "Fission products in the pool and the stack.",
            resp: "Shut down; sample the pool; identify the element (sipping).", proc: "SRR-AOP-4", pa: "Attention control room. Fuel failure indicated at S R R one."),
        alarm!("RR-BEAM", Emergency, "SRR-1", "beam shutter open with the area not clear", 0.0, |v: &RrView| v.beam_area_unsafe,
            cause: "Interlock bypass or shutter stuck.",
            cons: "Direct neutron and gamma beam in an occupied area.",
            resp: "Close the shutter; scram if it will not close; survey the area.", proc: "SRR-AOP-5", pa: "Attention all personnel. Leave the research reactor beam hall."),
        alarm!("RR-POWER", High, "SRR-1", "research reactor supply lost", 0.0, |v: &RrView| !v.powered,
            cause: "Site feeder F-08 open or site bus dead.",
            cons: "Rods dropped, pumps stopped.",
            resp: "Verify scram; restore the feeder.", proc: "SRR-AOP-1"),
    ]
}

type RrChannelFn = fn(&RrView) -> f64;

macro_rules! ch {
    ($n:expr, $u:expr, $f:expr) => {
        ($n, $u, $f as RrChannelFn)
    };
}

/// Historian channels.
pub const RR_CHANNELS: &[(&str, &str, RrChannelFn)] = &[
    ch!("power", "kW", |v| v.power_kw),
    ch!("log_power", "dec", |v| v.log_power),
    ch!("period", "s", |v| v.period.clamp(-1000.0, 1000.0)),
    ch!("rho", "$", |v| v.rho),
    ch!("t_fuel", "C", |v| v.t_fuel),
    ch!("t_pool", "C", |v| v.t_pool),
    ch!("level", "m", |v| v.level),
    ch!("pool_dose", "uSv/h", |v| v.pool_dose),
    ch!("ar41", "Bq/s", |v| v.ar41),
];

/// Index of a historian channel.
pub fn channel(name: &str) -> Option<usize> {
    RR_CHANNELS.iter().position(|c| c.0 == name)
}
