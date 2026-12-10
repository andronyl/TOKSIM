//! SRR-1 commands and malfunctions.
use serde::{Deserialize, Serialize};

use super::{Product, ResearchReactor, Rod, RrMode, Severity};
use crate::engine::info::Role;

/// An operator action at the research reactor console.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RrCommand {
    /// mode switch (key)
    Mode(RrMode),
    /// move a rod by a step (positive = out)
    RodStep(Rod, f64),
    /// automatic power control on the regulating rod
    Auto(bool),
    /// power demand \[kW\]
    Demand(f64),
    /// pulse reactivity preset \[$\]
    PulsePreset(f64),
    /// fire the transient rod
    Fire,
    /// manual scram
    Scram,
    /// reset the scram
    ScramReset,
    /// primary pump
    Pump(bool),
    /// N-16 diffuser
    Diffuser(bool),
    /// pool makeup
    Makeup(bool),
    /// beam port shutter
    Shutter(usize, bool),
    /// beam area search complete (clear) or entered
    AreaClear(usize, bool),
    /// load a product into an irradiation position
    Load(usize, Product),
    /// unload an irradiation position
    Unload(usize),
    /// acknowledge one alarm
    AckAlarm(crate::control::alarms::AlarmTag),
    /// acknowledge all alarms
    AckAll,
    /// instructor: insert a malfunction
    Inject(RrMalfunction),
    /// instructor: clear malfunctions
    Clear,
}

/// Instructor malfunctions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RrMalfunction {
    /// transient rod fails to fall after a pulse
    TransientRodStuck,
    /// shim rod drops
    ShimRodDrop,
    /// primary pump trip
    PumpTrip,
    /// heat exchanger fouling
    HxFouling,
    /// pool liner leak
    PoolLeak,
    /// fuel element cladding failure
    FuelFailure,
    /// N-16 diffuser trip
    DiffuserTrip,
    /// rabbit capsule stuck
    RabbitStuck,
    /// beam shutter stuck open
    ShutterStuck,
    /// power channel reads 20 % low
    ChannelDrift,
    /// loss of the reactor supply
    LossOfPower,
}

impl RrMalfunction {
    /// Every malfunction.
    pub const ALL: [RrMalfunction; 11] = [
        RrMalfunction::TransientRodStuck,
        RrMalfunction::ShimRodDrop,
        RrMalfunction::PumpTrip,
        RrMalfunction::HxFouling,
        RrMalfunction::PoolLeak,
        RrMalfunction::FuelFailure,
        RrMalfunction::DiffuserTrip,
        RrMalfunction::RabbitStuck,
        RrMalfunction::ShutterStuck,
        RrMalfunction::ChannelDrift,
        RrMalfunction::LossOfPower,
    ];
    /// Description.
    pub fn description(self) -> &'static str {
        match self {
            RrMalfunction::TransientRodStuck => "transient rod fails to fall after a pulse",
            RrMalfunction::ShimRodDrop => "shim rod drops (magnet failure)",
            RrMalfunction::PumpTrip => "primary pump trip",
            RrMalfunction::HxFouling => "pool heat exchanger fouled",
            RrMalfunction::PoolLeak => "pool liner leak",
            RrMalfunction::FuelFailure => "fuel element cladding failure",
            RrMalfunction::DiffuserTrip => "N-16 diffuser pump trip",
            RrMalfunction::RabbitStuck => "rabbit capsule stuck in the transfer tube",
            RrMalfunction::ShutterStuck => "BP-1 shutter stuck open",
            RrMalfunction::ChannelDrift => "linear power channel reads 20 % low",
            RrMalfunction::LossOfPower => "loss of the reactor building supply",
        }
    }
}

impl RrCommand {
    /// Lowest role.
    pub fn required_role(&self) -> Role {
        match self {
            RrCommand::Inject(_) | RrCommand::Clear => Role::Instructor,
            RrCommand::Mode(RrMode::Pulse) | RrCommand::Fire | RrCommand::PulsePreset(_) => Role::Supervisor,
            _ => Role::Operator,
        }
    }
    /// Audit text.
    pub fn describe(&self) -> String {
        match self {
            RrCommand::Fire => "FIRE TRANSIENT ROD (PULSE)".into(),
            RrCommand::Scram => "SRR-1 MANUAL SCRAM".into(),
            RrCommand::Mode(m) => format!("SRR-1 MODE {}", m.label()),
            other => format!("SRR-1 {other:?}"),
        }
    }
    /// Point-and-call (指差呼称) phrase for critical operations.
    pub fn point_and_call(&self) -> Option<String> {
        match self {
            RrCommand::Fire => Some("パルス運転、トランジェント棒発射、よし！ (pulse - fire - check!)".into()),
            RrCommand::Mode(m) => Some(format!("運転モード {}、よし！ (mode {} - check!)", m.label(), m.label())),
            RrCommand::Shutter(_, true) => Some("ビームシャッター開、よし！ (beam shutter open - check!)".into()),
            RrCommand::ScramReset => Some("スクラムリセット、よし！ (scram reset - check!)".into()),
            _ => None,
        }
    }
}

impl ResearchReactor {
    /// Execute a command.
    pub fn command(&mut self, cmd: RrCommand, user: &str, role: Role) -> Result<String, crate::error::Refused> {
        if role.rank() < cmd.required_role().rank() {
            return Err(format!("{} refused: requires {}", cmd.describe(), cmd.required_role().label()).into());
        }
        self.info.user = user.into();
        self.info.role = role;
        let desc = cmd.describe();
        let r = self.exec(cmd);
        match &r {
            Ok(m) => self.info.audit(self.t, if m.is_empty() { desc } else { format!("{desc}: {m}") }),
            Err(e) => self.info.audit(self.t, format!("{desc} REFUSED: {e}")),
        }
        r
    }

    fn exec(&mut self, cmd: RrCommand) -> Result<String, crate::error::Refused> {
        use RrCommand::{
            AckAlarm, AckAll, AreaClear, Auto, Clear, Demand, Diffuser, Fire, Inject, Load, Makeup, Mode, PulsePreset, Pump, RodStep, Scram, ScramReset,
            Shutter, Unload,
        };
        let t = self.t;
        match cmd {
            Mode(m) => {
                if m == RrMode::Pulse && self.indicated_kw() > 1.0 {
                    return Err("pulse mode only below 1 kW".into());
                }
                if m == RrMode::Shutdown {
                    self.scram("mode switch to SHUTDOWN");
                }
                self.mode = m;
                self.auto = false;
                self.fired_at = None;
                self.log.add(t, Severity::Info, "SRR", format!("mode {}", m.label()));
                Ok(m.label().into())
            }
            RodStep(rod, d) => {
                if self.scrammed && d > 0.0 {
                    return Err("scram not reset".into());
                }
                if self.mode == RrMode::Shutdown && d > 0.0 {
                    return Err("key in SHUTDOWN".into());
                }
                if rod == Rod::Transient {
                    return Err("the transient rod moves only by firing (pulse)".into());
                }
                if d > 0.0 && self.v.period > 0.0 && self.v.period < 10.0 {
                    return Err("withdrawal interlock: period below 10 s".into());
                }
                let i = rod as usize;
                self.rods[i] = (self.rods[i] + d.clamp(-0.05, 0.05)).clamp(0.0, 1.0);
                Ok(format!("{} at {:.0} %", rod.label(), self.rods[i] * 100.0))
            }
            Auto(on) => {
                if on && self.mode != RrMode::Steady {
                    return Err("automatic control only in STEADY STATE".into());
                }
                self.auto = on;
                Ok(String::new())
            }
            Demand(kw) => {
                self.demand_kw = kw.clamp(0.0, 2000.0);
                Ok(format!("demand {:.0} kW", self.demand_kw))
            }
            PulsePreset(d) => {
                self.pulse_preset = d.clamp(0.5, 3.2);
                Ok(format!("pulse preset ${:.2}", self.pulse_preset))
            }
            Fire => self.fire(),
            Scram => {
                self.scram("manual scram");
                Ok(String::new())
            }
            ScramReset => {
                if !self.scrammed {
                    return Err("not scrammed".into());
                }
                if self.rods.iter().take(3).any(|r| *r > 0.01) {
                    return Err("rods not all in".into());
                }
                if !self.magnets {
                    return Err("no magnet power".into());
                }
                self.scrammed = false;
                self.scram_why.clear();
                if self.mode == RrMode::Pulse {
                    self.fired_at = None;
                }
                Ok("scram reset".into())
            }
            Pump(on) => {
                if on && !self.powered {
                    return Err("no power".into());
                }
                self.pump = on;
                if on {
                    self.faults.remove(&RrMalfunction::PumpTrip);
                }
                Ok(String::new())
            }
            Diffuser(on) => {
                self.diffuser = on && self.powered;
                if on {
                    self.faults.remove(&RrMalfunction::DiffuserTrip);
                }
                Ok(String::new())
            }
            Makeup(on) => {
                self.makeup = on;
                Ok(String::new())
            }
            Shutter(i, open) => {
                let stuck = self.has(RrMalfunction::ShutterStuck) && i == 0;
                let p = self.ports.get_mut(i).ok_or("no such port")?;
                if open && !p.area_clear {
                    return Err("beam area interlock: search the area first".into());
                }
                if !open && stuck {
                    return Err("shutter does not move".into());
                }
                p.open = open;
                Ok(String::new())
            }
            AreaClear(i, clear) => {
                let stuck = self.has(RrMalfunction::ShutterStuck);
                let p = self.ports.get_mut(i).ok_or("no such port")?;
                if !clear && p.open && !stuck {
                    p.open = false;
                }
                p.area_clear = clear;
                Ok(String::new())
            }
            Load(i, prod) => {
                if !Product::RR.contains(&prod) && i < 3 {
                    return Err("this product is made at SBR-1".into());
                }
                let x = self.positions.get_mut(i).ok_or("no such position")?;
                if x.product.is_some() {
                    return Err("position occupied".into());
                }
                x.product = Some(prod);
                x.gbq = 0.0;
                x.since = t;
                Ok(format!("{} loaded in {}", prod.label(), x.tag))
            }
            Unload(i) => self.unload(i),
            AckAlarm(tag) => {
                self.alarms.ack(&tag);
                Ok(String::new())
            }
            AckAll => {
                self.alarms.ack_all();
                Ok(String::new())
            }
            Inject(m) => {
                self.faults.insert(m);
                self.log.add(t, Severity::Info, "INSTRUCTOR", format!("malfunction: {}", m.description()));
                if m == RrMalfunction::ShutterStuck {
                    self.ports[0].open = true;
                    self.ports[0].area_clear = false;
                }
                Ok(m.description().into())
            }
            Clear => {
                self.faults.clear();
                Ok("cleared".into())
            }
        }
    }
}
