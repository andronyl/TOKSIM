//! Building confinement: room atmospheres (tritium, steam, oxygen), detritiation
//! system, ventilation and stack, activation / decay heat and radiation dose.
use serde::{Deserialize, Serialize};

use crate::Severity;

/// A confinement zone of the tokamak buildings.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ZoneId {
    /// Tokamak vault.
    Vault,
    /// Tokamak vault.
    TokamakHall,
    /// Tokamak vault.
    TritiumBuilding,
}

impl ZoneId {
    /// Every variant, in display order.
    pub const ALL: [ZoneId; 3] = [ZoneId::Vault, ZoneId::TokamakHall, ZoneId::TritiumBuilding];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            ZoneId::Vault => "TOKAMAK VAULT",
            ZoneId::TokamakHall => "TOKAMAK BUILDING",
            ZoneId::TritiumBuilding => "TRITIUM BUILDING",
        }
    }
    /// PA name.
    pub fn pa_name(self) -> &'static str {
        match self {
            ZoneId::Vault => "the tokamak vault",
            ZoneId::TokamakHall => "the tokamak building",
            ZoneId::TritiumBuilding => "the tritium building",
        }
    }
    /// Index.
    pub fn index(self) -> usize {
        self as usize
    }
}

/// A confinement zone: its pressure, tritium and ventilation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Zone {
    /// Identifier.
    pub id: ZoneId,
    /// Volume \[m^3\].
    pub volume: f64,
    /// airborne tritium \[g\]
    pub tritium: f64,
    /// relative pressure to atmosphere \[Pa\] (negative = confined)
    pub dp: f64,
    /// Steam.
    pub steam: f64,
    /// Oxygen.
    pub oxygen: f64,
    /// Whether smoke.
    pub smoke: bool,
    /// Dose rate.
    pub dose_rate: f64,
    /// Whether it is evacuated.
    pub evacuated: bool,
}

impl Zone {
    /// Airborne tritium concentration in derived air concentration units (DAC):
    /// 1 DAC (HTO) ~ 0.8 MBq/m^3; 1 g T = 3.57e14 Bq.
    pub fn dac(&self) -> f64 {
        self.tritium * 3.57e14 / self.volume.max(1.0) / 0.8e6
    }
}

/// State of a detritiation train.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum TrainState {
    /// Standby.
    Standby,
    /// Running.
    Running,
    /// Failed.
    Failed,
    /// Tagged out.
    TaggedOut,
}

impl TrainState {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            TrainState::Standby => "STANDBY",
            TrainState::Running => "RUNNING",
            TrainState::Failed => "FAILED",
            TrainState::TaggedOut => "TAGGED OUT",
        }
    }
}

/// Building confinement and detritiation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Confinement {
    /// Zones.
    pub zones: Vec<Zone>,
    /// Detritiation trains.
    pub ds_trains: [TrainState; 2],
    /// Detritiation fail to start.
    pub ds_fail_to_start: [bool; 2],
    /// Whether normal vent.
    pub normal_vent: bool,
    /// Stack release.
    pub stack_release: f64,
    /// Stack rate.
    pub stack_rate: f64,
    /// Offsite dose.
    pub offsite_dose: f64,
    /// activation inventories (fast, slow) \[MW s\]
    pub act_fast: f64,
    /// Act slow.
    pub act_slow: f64,
    /// Decay heat.
    pub decay_heat: f64,
    /// Helium released.
    pub he_released: f64,
    alarms: [bool; 3],
}

const TAU_FAST: f64 = 600.0;
const TAU_SLOW: f64 = 2.0e6;
const DOSE_MSV_PER_G: f64 = 0.05;

impl Confinement {
    /// Create a new confinement.
    pub fn new(plasma_volume: f64) -> Self {
        let s = (plasma_volume / 830.0).max(0.02);
        let z = |id, v: f64| Zone { id, volume: v, tritium: 0.0, dp: -100.0, steam: 0.0, oxygen: 20.9, smoke: false, dose_rate: 0.1, evacuated: false };
        Self {
            zones: vec![z(ZoneId::Vault, 3.0e4 * s), z(ZoneId::TokamakHall, 1.5e5 * s.sqrt()), z(ZoneId::TritiumBuilding, 6.0e4 * s.sqrt())],
            ds_trains: [TrainState::Standby, TrainState::Standby],
            ds_fail_to_start: [false, false],
            normal_vent: true,
            stack_release: 0.0,
            stack_rate: 0.0,
            offsite_dose: 0.0,
            act_fast: 0.0,
            act_slow: 0.0,
            decay_heat: 0.0,
            he_released: 0.0,
            alarms: [false; 3],
        }
    }

    /// Zone.
    pub fn zone(&self, id: ZoneId) -> &Zone {
        &self.zones[id.index()]
    }
    /// Mutable access to the zone.
    pub fn zone_mut(&mut self, id: ZoneId) -> &mut Zone {
        &mut self.zones[id.index()]
    }
    /// Detritiation running.
    pub fn ds_running(&self) -> usize {
        self.ds_trains.iter().filter(|t| **t == TrainState::Running).count()
    }
    /// Detritiation operable.
    pub fn ds_operable(&self) -> usize {
        self.ds_trains.iter().filter(|t| matches!(t, TrainState::Running | TrainState::Standby)).count()
    }

    /// `p_neut`: neutron power \[MW\]; `t_in\[z\]`: tritium release into each zone \[g/s\];
    /// `steam_in`: steam into the vault \[kg/s\]; `he_in`: helium into the tokamak building \[kg/s\];
    /// `ess\[t\]`: essential bus train available; `plasma_on`.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        dt: f64,
        p_neut: f64,
        t_in: [f64; 3],
        steam_in: f64,
        he_in: f64,
        ess: [bool; 2],
        normal_power: bool,
        plasma_on: bool,
    ) -> Vec<(Severity, String)> {
        let mut ev = Vec::new();
        // activation and decay heat
        self.act_fast += (p_neut - self.act_fast / TAU_FAST) * dt;
        self.act_slow += (p_neut - self.act_slow / TAU_SLOW) * dt;
        self.decay_heat = 0.012 * self.act_fast / TAU_FAST + 0.004 * self.act_slow / TAU_SLOW;
        // detritiation trains: auto-start on high tritium in any zone
        let demand = self.zones.iter().any(|z| z.dac() > 0.5) || self.zones[0].steam > 0.0;
        for i in 0..2 {
            match self.ds_trains[i] {
                TrainState::Standby if demand && ess[i] => {
                    if self.ds_fail_to_start[i] {
                        self.ds_trains[i] = TrainState::Failed;
                        ev.push((Severity::Alarm, format!("detritiation system train {} FAILED TO START", if i == 0 { "A" } else { "B" })));
                    } else {
                        self.ds_trains[i] = TrainState::Running;
                        ev.push((Severity::Warn, format!("detritiation system train {} started - confinement isolated", if i == 0 { "A" } else { "B" })));
                    }
                }
                TrainState::Running if !ess[i] => {
                    self.ds_trains[i] = TrainState::Failed;
                    ev.push((Severity::Alarm, format!("detritiation system train {} stopped - loss of supply", if i == 0 { "A" } else { "B" })));
                }
                _ => {}
            }
        }
        if demand && self.normal_vent {
            self.normal_vent = false;
            ev.push((Severity::Warn, "normal ventilation isolated on high airborne tritium".into()));
        }
        let ds = self.ds_running() as f64;
        self.stack_rate = 0.0;
        for (k, z) in self.zones.iter_mut().enumerate() {
            z.tritium += t_in[k] * dt;
            // detritiation removes airborne tritium (99 % efficiency); residual to stack
            let ds_rate = ds * 0.0015;
            let removed = z.tritium * (ds_rate * dt).min(1.0);
            z.tritium -= removed;
            self.stack_rate += removed * 0.01 / dt.max(1e-9);
            // normal ventilation exhausts unfiltered to the stack; with none running the
            // building leaks slowly to the environment
            let vent = if self.normal_vent && normal_power {
                2.0e-4
            } else if ds > 0.0 {
                0.0
            } else {
                2.0e-5
            };
            let out = z.tritium * (vent * dt).min(1.0);
            z.tritium -= out;
            self.stack_rate += out / dt.max(1e-9);
            z.dp += ((if ds > 0.0 || (self.normal_vent && normal_power) { -100.0 } else { 5.0 }) - z.dp) * (dt / 30.0).min(1.0);
        }
        // vault steam pressurisation (ex-vessel coolant break)
        {
            let vault = &mut self.zones[0];
            vault.steam += steam_in * dt;
            vault.steam -= vault.steam * (if ds > 0.0 { 0.002 } else { 0.0005 }) * dt;
            vault.dp += steam_in * 461.5 * 373.0 / vault.volume * dt;
            vault.dp -= vault.dp.max(0.0) * 0.01 * dt;
        }
        // helium into the tokamak building displaces oxygen
        {
            let hall = &mut self.zones[1];
            let he_m3 = he_in * dt / 0.17;
            hall.oxygen -= 20.9 * he_m3 / hall.volume;
            hall.oxygen += (20.9 - hall.oxygen) * (if normal_power { 0.0005 } else { 0.00005 }) * dt;
            hall.oxygen = hall.oxygen.clamp(0.0, 20.9);
        }
        self.he_released += he_in * dt;
        self.stack_release += self.stack_rate * dt;
        self.offsite_dose = self.stack_release * DOSE_MSV_PER_G;
        // area dose rates [uSv/h]
        let act = self.act_slow / TAU_SLOW + 0.3 * self.act_fast / TAU_FAST;
        for z in &mut self.zones {
            let gamma = match z.id {
                ZoneId::Vault => {
                    if plasma_on {
                        1.0e8 * (p_neut / 500.0).max(0.01)
                    } else {
                        5.0e5 * act / 500.0
                    }
                }
                ZoneId::TokamakHall => {
                    if plasma_on {
                        50.0 * (p_neut / 500.0)
                    } else {
                        0.5 * act / 500.0
                    }
                }
                ZoneId::TritiumBuilding => 0.2,
            };
            let beta_t = z.dac() * 2.5; // 1 DAC ~ 2.5 uSv/h committed
            z.dose_rate = 0.1 + gamma + beta_t;
        }
        // zone alarms
        for (k, z) in self.zones.iter().enumerate() {
            let hi = z.dac() > 10.0 || z.oxygen < 19.5;
            if hi && !self.alarms[k] {
                let what = if z.oxygen < 19.5 { format!("oxygen {:.1} %", z.oxygen) } else { format!("airborne tritium {:.0} DAC", z.dac()) };
                ev.push((Severity::Alarm, format!("{}: {what}", z.id.label())));
            }
            self.alarms[k] = hi;
        }
        ev
    }

    /// Reset the ventilation.
    pub fn reset_ventilation(&mut self) {
        if self.zones.iter().all(|z| z.dac() < 0.2) {
            self.normal_vent = true;
            for t in &mut self.ds_trains {
                if *t == TrainState::Running {
                    *t = TrainState::Standby;
                }
            }
        }
    }
}
