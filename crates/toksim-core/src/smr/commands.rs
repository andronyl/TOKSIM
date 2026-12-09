//! SMR operator commands and instructor malfunctions.
use serde::{Deserialize, Serialize};

use super::*;
use crate::engine::info::Role;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SmrCommand {
    ReactorTrip,
    ResetTrip,
    RodMode(RodMode),
    /// manual control bank step (+ out / - in), in steps of 228
    RodStep(i32),
    ShutdownBanks(bool),
    Makeup(Makeup, f64),
    EmergencyBoration(bool),
    TurbineLoad(f64),
    TurbineTrip,
    TurbineLatch,
    SteamDumps(bool),
    SgPorv(usize, ValveMode),
    Msiv(usize, bool),
    MfwPump(usize, bool),
    FwAuto(usize, bool),
    FwValve(usize, f64),
    AfwMd(bool),
    AfwTd(bool),
    TdafwReset,
    AfwValve(usize, f64),
    AfwAuto(usize, bool),
    Rcp(usize, bool),
    Heaters(ValveMode),
    Spray(ValveMode),
    Porv(ValveMode),
    PorvBlock(bool),
    Charging(f64),
    Letdown(bool),
    SiActuate,
    SiReset,
    Hpi(usize, bool),
    Lpi(bool),
    AccIsolate(bool),
    SumpRecirc(bool),
    ContSpray(bool),
    ContIsolate,
    ContVent(bool),
    EdgStart,
    EdgStop,
    Bypass(String, bool),
    AnnSilence,
    AnnAck,
    AnnReset,
    AnnTest,
    ShiftNote(String),
    ProcedureStep(String, usize, bool),
    Inject(SmrMalfunction),
    ClearMalfunctions,
    /// begin the refuelling outage (reactor must be shut down)
    OutageStart,
    /// sign off the current outage step when its condition is met
    OutageAdvance,
    /// residual heat removal
    Rhr(bool),
    /// steam dumps in cooldown mode (50 C/h to RHR entry)
    DumpCooldown(bool),
    /// automatic boron letdown with rods in AUTO
    BoronAuto(bool),
    /// instructor: jump the fuel cycle forward (EFPD), diluting to stay critical
    AdvanceFuel(f64),
    /// instructor: finish the current outage step now
    OutageSkip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SmrMalfunction {
    PorvStuck,
    Sgtr,
    SmallLoca,
    MediumLoca,
    LargeLoca,
    SteamLineBreak,
    LossOfFeed,
    Atws,
    Dilution,
    RodEjection,
    RcpTripA,
    RcpTripB,
    SealLoca,
    Loop,
    Sbo,
    EdgFailStart,
    TdafwTrip,
    MdafwFail,
    BatteryDegraded,
    HeaterFail,
    SprayStuck,
    FwControlFail,
    TurbineTrip,
    CondenserLoss,
    PurgeOpen,
    HpiFail,
    ChargingFail,
    RodControl,
}

impl SmrMalfunction {
    pub const ALL: [SmrMalfunction; 28] = [
        SmrMalfunction::PorvStuck,
        SmrMalfunction::Sgtr,
        SmrMalfunction::SmallLoca,
        SmrMalfunction::MediumLoca,
        SmrMalfunction::LargeLoca,
        SmrMalfunction::SteamLineBreak,
        SmrMalfunction::LossOfFeed,
        SmrMalfunction::Atws,
        SmrMalfunction::Dilution,
        SmrMalfunction::RodEjection,
        SmrMalfunction::RcpTripA,
        SmrMalfunction::RcpTripB,
        SmrMalfunction::SealLoca,
        SmrMalfunction::Loop,
        SmrMalfunction::Sbo,
        SmrMalfunction::EdgFailStart,
        SmrMalfunction::TdafwTrip,
        SmrMalfunction::MdafwFail,
        SmrMalfunction::BatteryDegraded,
        SmrMalfunction::HeaterFail,
        SmrMalfunction::SprayStuck,
        SmrMalfunction::FwControlFail,
        SmrMalfunction::TurbineTrip,
        SmrMalfunction::CondenserLoss,
        SmrMalfunction::PurgeOpen,
        SmrMalfunction::HpiFail,
        SmrMalfunction::ChargingFail,
        SmrMalfunction::RodControl,
    ];

    pub fn key(self) -> &'static str {
        self.meta().0
    }
    pub fn category(self) -> &'static str {
        self.meta().1
    }
    pub fn description(self) -> &'static str {
        self.meta().2
    }
    fn meta(self) -> (&'static str, &'static str, &'static str) {
        use SmrMalfunction::*;
        match self {
            PorvStuck => ("smr_porv", "RCS", "pressuriser PORV sticks open on its next lift (position light shows demand only)"),
            Sgtr => ("smr_sgtr", "RCS", "steam generator A tube rupture"),
            SmallLoca => ("smr_sbloca", "RCS", "small-break LOCA, 1 inch, cold leg"),
            MediumLoca => ("smr_mbloca", "RCS", "medium-break LOCA, 3 inch, cold leg"),
            LargeLoca => ("smr_lbloca", "RCS", "large-break LOCA, 10 inch, cold leg"),
            SteamLineBreak => ("smr_mslb", "STEAM", "main steam line break inside containment, SG A"),
            LossOfFeed => ("smr_lofw", "FEED", "loss of main feedwater (both pumps trip)"),
            Atws => ("smr_atws", "RPS", "trip breakers fail to open on automatic demand (ATWS)"),
            Dilution => ("smr_dilution", "CVCS", "primary water makeup valve fails open (boron dilution)"),
            RodEjection => ("smr_rod_eject", "RCS", "control rod drive housing failure: rod ejection"),
            RcpTripA => ("smr_rcp_a", "RCS", "RCP A motor trip"),
            RcpTripB => ("smr_rcp_b", "RCS", "RCP B motor trip"),
            SealLoca => ("smr_seal", "RCS", "RCP seal failure (seal LOCA)"),
            Loop => ("smr_loop", "ELECTRICAL", "loss of off-site power at the SMR switchyard"),
            Sbo => ("smr_sbo", "ELECTRICAL", "station blackout: loss of off-site power and EDG failure"),
            EdgFailStart => ("smr_edg", "ELECTRICAL", "EDG latent fail-to-start"),
            TdafwTrip => ("smr_tdafw", "FEED", "turbine-driven AFW pump trips on start"),
            MdafwFail => ("smr_mdafw", "FEED", "motor-driven AFW pump fails to start"),
            BatteryDegraded => ("smr_battery", "ELECTRICAL", "station battery degraded (45 min capacity)"),
            HeaterFail => ("smr_heaters", "RCS", "pressuriser heaters fail"),
            SprayStuck => ("smr_spray", "RCS", "pressuriser spray valve sticks 60 % open"),
            FwControlFail => ("smr_fwcv", "FEED", "SG A feedwater control valve fails open (overfeed)"),
            TurbineTrip => ("smr_turbine", "TURBINE", "turbine trip"),
            CondenserLoss => ("smr_condenser", "TURBINE", "loss of condenser vacuum"),
            PurgeOpen => ("smr_purge", "CONTAINMENT", "containment purge valve fails to isolate"),
            HpiFail => ("smr_hpi", "ECCS", "both HPI pumps fail to start"),
            ChargingFail => ("smr_charging", "CVCS", "charging pumps trip"),
            RodControl => ("smr_rodctl", "RCS", "rod control urgent failure (rods frozen in auto)"),
        }
    }
    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.key() == k)
    }
}

impl SmrCommand {
    pub fn required_role(&self) -> Role {
        use SmrCommand::*;
        match self {
            Bypass(..) | ContVent(_) | AccIsolate(false) => Role::Engineer,
            Inject(_) | ClearMalfunctions | AdvanceFuel(_) | OutageSkip => Role::Instructor,
            OutageStart => Role::Supervisor,
            SiReset | TurbineLatch | ShutdownBanks(_) | EmergencyBoration(false) => Role::Supervisor,
            _ => Role::Operator,
        }
    }

    pub fn describe(&self) -> String {
        use SmrCommand::*;
        match self {
            ReactorTrip => "MANUAL REACTOR TRIP".into(),
            ResetTrip => "RESET REACTOR TRIP".into(),
            TurbineTrip => "TRIP TURBINE".into(),
            Rcp(i, false) => format!("STOP RCP-{}", if *i == 0 { 'A' } else { 'B' }),
            Hpi(i, false) => format!("STOP HPI PUMP {}", i + 1),
            Lpi(false) => "STOP LPI PUMP".into(),
            SiReset => "RESET SAFETY INJECTION".into(),
            Msiv(i, false) => format!("CLOSE MSIV {}", if *i == 0 { 'A' } else { 'B' }),
            Porv(ValveMode::Open) => "OPEN PRESSURISER PORV".into(),
            PorvBlock(false) => "CLOSE PORV BLOCK VALVE".into(),
            ContVent(true) => "OPEN CONTAINMENT VENT (UNFILTERED)".into(),
            Bypass(k, true) => format!("BYPASS TRIP {k}"),
            SumpRecirc(true) => "TRANSFER ECCS SUCTION TO SUMP".into(),
            EdgStop => "STOP EMERGENCY DIESEL".into(),
            Makeup(super::Makeup::Dilute, r) => format!("DILUTE {r:.1} kg/s"),
            other => format!("{other:?}"),
        }
    }

    pub fn needs_confirm(&self) -> bool {
        use SmrCommand::*;
        matches!(
            self,
            ReactorTrip
                | ResetTrip
                | TurbineTrip
                | Rcp(_, false)
                | Hpi(_, false)
                | Lpi(false)
                | SiReset
                | Msiv(_, false)
                | Porv(ValveMode::Open)
                | PorvBlock(false)
                | ContVent(true)
                | Bypass(_, true)
                | SumpRecirc(true)
                | EdgStop
                | Makeup(super::Makeup::Dilute, _)
        )
    }
}

impl Smr {
    /// Execute a command as `user` with `role`.
    pub fn command(&mut self, cmd: SmrCommand, user: &str, role: Role) -> Result<String, String> {
        let need = cmd.required_role();
        if role.rank() < need.rank() {
            return Err(format!("{} refused: requires {}", cmd.describe(), need.label()));
        }
        self.info.user = user.to_string();
        self.info.role = role;
        let desc = cmd.describe();
        let r = self.exec(cmd);
        match &r {
            Ok(m) => {
                if !desc.starts_with("Ann") {
                    self.info.audit(self.t, if m.is_empty() { desc.clone() } else { format!("{desc}: {m}") });
                }
            }
            Err(e) => self.info.audit(self.t, format!("{desc} REFUSED: {e}")),
        }
        r
    }

    fn exec(&mut self, cmd: SmrCommand) -> Result<String, String> {
        use SmrCommand::*;
        let t = self.t;
        let log = |s: &mut Self, txt: String| s.log.add(t, Severity::Info, "OPERATOR", txt);
        match cmd {
            ReactorTrip => {
                self.rps.manual = true;
                // manual trip uses the shunt coils: works even with the ATWS fault
                if !self.tripped {
                    self.tripped = false;
                    let was = self.faults.remove(&SmrMalfunction::Atws);
                    self.reactor_trip("manual trip", false);
                    if was {
                        self.faults.insert(SmrMalfunction::Atws);
                    }
                }
                Ok("reactor tripped".into())
            }
            ResetTrip => {
                let n = self.kin.n;
                if self.si {
                    return Err("trip reset blocked: safety injection not reset".into());
                }
                if self.p < 12.9 || self.sg.iter().any(|s| sg_level(s) < 0.15) {
                    return Err("trip reset blocked: trip condition still present".into());
                }
                let _ = n;
                self.tripped = false;
                self.trip_demand = false;
                self.rps = RpsFlags::default();
                self.first_out.clear();
                self.info.reset_first_out();
                self.ann.first_out = None;
                self.rod_drop_t = 0.0;
                self.rod_pos_at_trip = (self.rods_cb, self.rods_sb);
                self.rod_target = self.rods_cb;
                self.sb_target = self.rods_sb;
                self.was_online = false;
                log(self, "reactor trip breakers reset".into());
                Ok("trip breakers closed; rods can be withdrawn".into())
            }
            RodMode(m) => {
                self.rod_mode = m;
                self.rod_target = self.rods_cb;
                Ok(format!("rod control {m:?}"))
            }
            RodStep(steps) => {
                if self.tripped {
                    return Err("rods cannot move: reactor tripped".into());
                }
                if self.rod_mode == super::RodMode::Auto {
                    return Err("rod control in AUTO: select MANUAL".into());
                }
                if self.faults.contains(&SmrMalfunction::RodControl) {
                    return Err("rod control urgent failure: rods frozen".into());
                }
                self.rod_target = (self.rod_target + steps as f64 / 228.0).clamp(0.0, 1.0);
                Ok(format!("control banks to {:.0} steps", self.rod_target * 228.0))
            }
            ShutdownBanks(out) => {
                if out && self.tripped {
                    return Err("reset the reactor trip first".into());
                }
                self.sb_target = if out { 1.0 } else { 0.0 };
                Ok(format!("shutdown banks {}", if out { "withdrawing" } else { "inserting" }))
            }
            Makeup(m, r) => {
                self.makeup = m;
                self.makeup_rate = r.clamp(0.0, 5.0);
                log(self, format!("makeup {m:?} {:.1} kg/s", self.makeup_rate));
                Ok(String::new())
            }
            EmergencyBoration(on) => {
                self.emerg_boration = on;
                log(self, format!("emergency boration {}", if on { "STARTED" } else { "stopped" }));
                Ok(String::new())
            }
            TurbineLoad(mw) => {
                self.load_sp = mw.clamp(0.0, 52.0);
                Ok(format!("turbine load setpoint {:.1} MWe", self.load_sp))
            }
            TurbineTrip => {
                self.turbine_trip("manual");
                Ok(String::new())
            }
            TurbineLatch => {
                if self.turbine != TurbineState::Tripped {
                    return Err("turbine is not tripped".into());
                }
                if self.faults.contains(&SmrMalfunction::TurbineTrip) || !self.cond_avail {
                    return Err("turbine trip signal present".into());
                }
                self.turbine = TurbineState::Latched;
                self.load_sp = 5.0;
                Ok("turbine latched, rolling to synchronous speed".into())
            }
            SteamDumps(a) => {
                self.dumps_auto = a;
                Ok(String::new())
            }
            SgPorv(i, m) => {
                self.sg[i.min(1)].porv = m;
                Ok(String::new())
            }
            Msiv(i, open) => {
                if open && (p_sat(self.sg[i.min(1)].t) - p_sat(self.sg[1 - i.min(1)].t)).abs() > 1.0 {
                    return Err("MSIV open blocked: differential pressure too high".into());
                }
                self.sg[i.min(1)].msiv = open;
                log(self, format!("MSIV {} {}", if i == 0 { 'A' } else { 'B' }, if open { "opened" } else { "closed" }));
                Ok(String::new())
            }
            MfwPump(i, on) => {
                if on && !self.bus_n {
                    return Err("no power on bus N".into());
                }
                if on && self.si {
                    return Err("feedwater isolation signal (SI) present".into());
                }
                self.mfw[i.min(1)] = on;
                if on {
                    self.mfw_tripped[i.min(1)] = false;
                }
                Ok(String::new())
            }
            FwAuto(i, a) => {
                self.sg[i.min(1)].fw_auto = a;
                self.sg[i.min(1)].fw_integral = 0.0;
                Ok(format!("SG {} feedwater control {}", if i == 0 { 'A' } else { 'B' }, if a { "AUTO" } else { "MANUAL" }))
            }
            FwValve(i, d) => {
                let s = &mut self.sg[i.min(1)];
                if s.fw_auto {
                    return Err("feedwater control in AUTO".into());
                }
                s.fw_valve = d.clamp(0.0, 1.0);
                Ok(String::new())
            }
            AfwMd(on) => {
                if on && (!self.bus_1e || self.faults.contains(&SmrMalfunction::MdafwFail)) {
                    return Err("motor-driven AFW pump did not start".into());
                }
                self.afw_md = on;
                Ok(String::new())
            }
            AfwTd(on) => {
                if on {
                    self.start_tdafw();
                    if self.tdafw_trip {
                        return Err("turbine-driven AFW pump tripped on overspeed".into());
                    }
                } else {
                    self.afw_td = false;
                }
                Ok(String::new())
            }
            TdafwReset => {
                if self.faults.contains(&SmrMalfunction::TdafwTrip) {
                    return Err("trip throttle valve will not reset (mechanical binding)".into());
                }
                self.tdafw_trip = false;
                log(self, "TDAFW trip throttle valve reset locally".into());
                Ok("TDAFW reset; start it again".into())
            }
            AfwValve(i, d) => {
                self.sg[i.min(1)].afw_auto = false;
                self.sg[i.min(1)].afw_valve = d.clamp(0.0, 1.0);
                Ok(String::new())
            }
            AfwAuto(i, a) => {
                self.sg[i.min(1)].afw_auto = a;
                Ok(String::new())
            }
            Rcp(i, on) => {
                let r = &mut self.rcps[i.min(1)];
                if on {
                    if !self.bus_n {
                        return Err("no power on bus N".into());
                    }
                    if r.damaged {
                        return Err(format!("{} damaged (seal failure)", r.tag));
                    }
                    if self.p < 2.0 {
                        return Err("RCP start blocked: insufficient NPSH (RCS pressure low)".into());
                    }
                }
                r.running = on;
                let tag = r.tag.clone();
                log(self, format!("{tag} {}", if on { "started" } else { "stopped" }));
                Ok(String::new())
            }
            Heaters(m) => {
                self.heaters = m;
                Ok(String::new())
            }
            Spray(m) => {
                self.spray = m;
                Ok(String::new())
            }
            Porv(m) => {
                self.porv = m;
                if m == ValveMode::Closed && self.porv_stuck {
                    // demand removed; the light goes out, the valve stays open
                    return Ok("PORV close demand: light OFF".into());
                }
                Ok(String::new())
            }
            PorvBlock(open) => {
                if !self.bus_1e && !self.dc {
                    return Err("no power to the block valve motor".into());
                }
                self.porv_block = open;
                log(self, format!("PORV block valve {}", if open { "opened" } else { "CLOSED" }));
                Ok(String::new())
            }
            Charging(r) => {
                self.charging_sp = r.clamp(0.0, 8.0);
                Ok(String::new())
            }
            Letdown(on) => {
                self.letdown = on;
                Ok(String::new())
            }
            SiActuate => {
                self.actuate_si("manual actuation");
                Ok(String::new())
            }
            SiReset => {
                if !self.si {
                    return Err("SI not actuated".into());
                }
                if self.t - self.si_time < 60.0 {
                    return Err("SI reset blocked for 60 s after actuation".into());
                }
                self.si = false;
                self.rps.si = false;
                log(self, "safety injection RESET (pumps keep running until stopped)".into());
                Ok("SI reset: ECCS pumps can now be stopped".into())
            }
            Hpi(i, on) => {
                if !on && self.si {
                    return Err("SI signal present: reset SI first".into());
                }
                if on && (!self.bus_1e || self.faults.contains(&SmrMalfunction::HpiFail)) {
                    return Err("HPI pump did not start".into());
                }
                self.hpi[i.min(1)] = on;
                log(self, format!("HPI pump {} {}", i + 1, if on { "started" } else { "STOPPED" }));
                Ok(String::new())
            }
            Lpi(on) => {
                if !on && self.si {
                    return Err("SI signal present: reset SI first".into());
                }
                if on && !self.bus_1e {
                    return Err("no power on the 1E bus".into());
                }
                self.lpi = on;
                Ok(String::new())
            }
            AccIsolate(iso) => {
                self.acc_isolated = iso;
                Ok(String::new())
            }
            SumpRecirc(on) => {
                if on && self.cont.sump < 50_000.0 {
                    return Err("sump level insufficient for recirculation".into());
                }
                self.recirc = on;
                log(self, format!("ECCS suction {}", if on { "transferred to containment sump" } else { "returned to RWST" }));
                Ok(String::new())
            }
            ContSpray(on) => {
                if on && !self.bus_1e {
                    return Err("no power on the 1E bus".into());
                }
                self.cs = on;
                Ok(String::new())
            }
            ContIsolate => {
                self.cont.isolated = true;
                if self.faults.contains(&SmrMalfunction::PurgeOpen) {
                    return Err("purge valve indicates OPEN after isolation signal".into());
                }
                self.cont.purge_open = false;
                Ok(String::new())
            }
            ContVent(open) => {
                self.cont.vent_open = open;
                self.log.add(t, Severity::Alarm, "CONTAINMENT", format!("containment vent {}", if open { "OPENED (unfiltered)" } else { "closed" }));
                Ok(String::new())
            }
            EdgStart => {
                if self.edg == EdgState::Running {
                    return Ok("EDG already running".into());
                }
                if !self.dc {
                    return Err("no DC for field flashing".into());
                }
                if self.faults.contains(&SmrMalfunction::Sbo) {
                    self.edg = EdgState::Failed;
                    return Err("EDG failed to start".into());
                }
                self.edg_fts = self.faults.contains(&SmrMalfunction::EdgFailStart) && self.rng.random() < 0.7;
                self.edg = EdgState::Starting;
                self.edg_timer = 12.0;
                Ok("EDG starting".into())
            }
            EdgStop => {
                self.edg = EdgState::Standby;
                Ok(String::new())
            }
            Bypass(k, on) => {
                if on {
                    self.bypass.insert(k.clone());
                } else {
                    self.bypass.remove(&k);
                }
                self.log.add(t, Severity::Warn, "RPS", format!("trip {k} {}", if on { "BYPASSED" } else { "returned to service" }));
                Ok(String::new())
            }
            AnnSilence => {
                self.ann.silence();
                Ok(String::new())
            }
            AnnAck => {
                self.ann.acknowledge();
                Ok(String::new())
            }
            AnnReset => {
                let v = self.v.clone();
                self.ann.reset(&v);
                Ok(String::new())
            }
            AnnTest => {
                self.ann.test();
                Ok(String::new())
            }
            ShiftNote(s) => {
                self.info.shift_note(t, s);
                Ok(String::new())
            }
            ProcedureStep(id, step, done) => {
                let p = self.info.procedures.entry(id.clone()).or_insert_with(|| crate::engine::info::ProcedureProgress { started: t, ..Default::default() });
                if done {
                    p.done.insert(step);
                } else {
                    p.done.remove(&step);
                }
                self.info.shift_auto(t, format!("{id} step {} {}", step + 1, if done { "signed off" } else { "sign-off withdrawn" }));
                Ok(String::new())
            }
            Inject(m) => {
                self.inject(m);
                Ok(format!("malfunction inserted: {}", m.description()))
            }
            OutageStart => {
                if self.fuel.outage.is_some() {
                    return Err("outage already in progress".into());
                }
                if self.kin.n > 0.05 && !self.tripped {
                    return Err("shut the reactor down first (below 5 % power)".into());
                }
                self.fuel.outage = Some(super::fuel::Outage { step: super::fuel::OutageStep::Shutdown, started: t, step_started: t, moves: 0 });
                self.log.add(t, Severity::Info, "OUTAGE", format!("REFUELLING OUTAGE {} started at {:.0} EFPD", self.fuel.cycle, self.fuel.burnup));
                Ok("refuelling outage started".into())
            }
            OutageAdvance => {
                let (ok, why) = self.outage_condition();
                let step = self.fuel.outage.as_ref().map(|o| o.step).ok_or("no outage in progress")?;
                if !ok {
                    return Err(format!("{}: condition not met ({why})", step.label()));
                }
                match step.next() {
                    Some(n) => {
                        if let Some(o) = self.fuel.outage.as_mut() {
                            o.step = n;
                            o.step_started = t;
                        }
                        self.log.add(t, Severity::Info, "OUTAGE", format!("step complete: {} -> {}", step.label(), n.label()));
                        Ok(n.label().into())
                    }
                    None => {
                        self.complete_outage();
                        Ok("outage complete: plant in hot standby".into())
                    }
                }
            }
            OutageSkip => {
                let o = self.fuel.outage.as_mut().ok_or("no outage in progress")?;
                use super::fuel::OutageStep::*;
                match o.step {
                    Shutdown => {
                        if !self.tripped {
                            self.reactor_trip("manual (outage)", false);
                        }
                        self.turbine_trip("outage");
                    }
                    Borate => self.boron = self.boron.max(2050.0),
                    Cooldown => {
                        self.t_c = 170.0;
                        self.t_hot = 170.0;
                        self.t_cold = 170.0;
                        self.p = 2.8;
                        self.t_pzr = 230.0;
                    }
                    Rhr => {
                        self.rhr = true;
                        self.t_c = 55.0;
                    }
                    Vent | Reassemble | Refuel => o.step_started -= 24.0 * 3600.0,
                    HeatUp => self.t_c = T_NOLOAD,
                }
                Ok("outage step fast-forwarded".into())
            }
            Rhr(on) => {
                if on && (self.p > 3.0 || self.t_c > 180.0) {
                    return Err(format!("RHR entry conditions not met: {:.2} MPa, {:.0} C (need < 3.0 MPa, < 180 C)", self.p, self.t_c));
                }
                if on && !self.bus_1e {
                    return Err("no power to the RHR pumps".into());
                }
                self.rhr = on;
                Ok(format!("RHR {}", if on { "in service" } else { "stopped" }))
            }
            DumpCooldown(on) => {
                if on && !self.tripped {
                    return Err("cooldown mode only with the reactor shut down".into());
                }
                self.cooldown_target = if on { Some(self.t_c) } else { None };
                Ok(format!("steam dumps {}", if on { "in cooldown mode, 50 C/h" } else { "back to Tavg mode" }))
            }
            BoronAuto(on) => {
                self.fuel.boron_auto = on;
                Ok(String::new())
            }
            AdvanceFuel(efpd) => {
                let efpd = efpd.clamp(0.0, self.fuel.left().max(0.0));
                self.fuel.burnup += efpd;
                // the letdown that would have happened, to stay critical
                self.boron = (self.boron - efpd * super::fuel::BURN_PCM / self.fuel.cycle_len / 9.0).max(0.0);
                Ok(format!("fuel cycle advanced {efpd:.0} EFPD: {:.0} EFPD, {:.0} ppm", self.fuel.burnup, self.boron))
            }
            ClearMalfunctions => {
                self.faults.clear();
                self.porv_stuck = false;
                self.edg_fts = false;
                Ok("malfunctions cleared (breaks and damage remain)".into())
            }
        }
    }

    pub fn inject(&mut self, m: SmrMalfunction) {
        use SmrMalfunction::*;
        let t = self.t;
        self.faults.insert(m);
        self.info.note_cause(t, m.description());
        self.log.add(t, Severity::Info, "INSTRUCTOR", format!("malfunction: {}", m.description()));
        match m {
            Sgtr => {
                self.sgtr_area = 3.5e-4;
                self.info.queue_report(t, "Steam generator tube rupture", "SG A tube rupture");
            }
            SmallLoca => {
                self.break_area = self.break_area.max(5.1e-4);
                self.info.queue_report(t, "Small-break LOCA", "1-inch cold leg break");
            }
            MediumLoca => {
                self.break_area = self.break_area.max(4.6e-3);
                self.info.queue_report(t, "Medium-break LOCA", "3-inch cold leg break");
            }
            LargeLoca => {
                self.break_area = self.break_area.max(0.05);
                self.sound("break");
                self.info.queue_report(t, "Large-break LOCA", "10-inch cold leg break");
            }
            SteamLineBreak => {
                self.msl_break = 0.05;
                self.sound("break");
                self.info.queue_report(t, "Main steam line break", "steam line break inside containment, SG A");
            }
            Sbo => {
                self.edg_fts = true;
                self.info.queue_report(t, "Station blackout", "loss of off-site power with EDG failure");
            }
            EdgFailStart => self.edg_fts = true,
            Loop => self.info.queue_report(t, "Loss of off-site power", "SMR switchyard"),
            _ => {}
        }
    }
}
