//! SBR-1 operator commands and instructor malfunctions.
use serde::{Deserialize, Serialize};

use super::{
    DW_HI_P, EdgState, L1, L1_5, L2, L8, ModeSwitch, N_GROUPS, NOTCH_MAX, PE_RATED, PortTarget, PortableKind, RhrMode, Severity, Smr, TurbineState, V_DOME,
    ValveMode, fuel, props,
};
use crate::engine::info::Role;

/// An operator action at the SBR-1 control desk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SmrCommand {
    /// manual scram push-buttons
    ManualScram,
    /// reset the scram
    ScramReset,
    /// reactor mode switch
    Mode(ModeSwitch),
    /// select a rod group
    RodSelect(usize),
    /// withdraw the selected group one notch (2)
    RodWithdraw,
    /// insert the selected group one notch
    RodInsert,
    /// drive a group fully in (emergency in)
    RodDriveIn(usize),
    /// rod worth minimiser bypass
    RwmBypass(bool),
    /// alternate rod insertion (manual)
    Ari,
    /// SRM detectors inserted / retracted
    SrmInsert(bool),
    /// IRM range switch (channel, range 1..10)
    IrmRange(usize, u8),
    /// OPRM trip bypass
    OprmBypass(bool),
    /// recirculation pump start / stop
    RecircPump(usize, bool),
    /// reset a recirculation pump trip
    RecircReset(usize),
    /// recirculation pump speed demand (manual)
    RecircSpeed(usize, f64),
    /// master flow control automatic (load following)
    FlowAuto(bool),
    /// master flow demand 0.3..1
    FlowDemand(f64),
    /// feed pump start / stop
    FwPump(usize, bool),
    /// reset a feed pump trip
    FwReset(usize),
    /// feedwater level control automatic
    FwAuto(bool),
    /// three-element control (else level only)
    FwThreeElement(bool),
    /// manual feed demand [kg/s]
    FwManual(f64),
    /// level set point [m above TAF]
    LevelSetpoint(f64),
    /// CRD hydraulic pump
    CrdPump(bool),
    /// CRD flow maximised for vessel makeup
    CrdMax(bool),
    /// reactor water cleanup in service
    Rwcu(bool),
    /// RWCU reject to radwaste [kg/s]
    RwcuReject(f64),
    /// RPV head vent
    HeadVent(bool),
    /// MSIV line open / close
    Msiv(usize, bool),
    /// EHC pressure set point [MPa]
    PressureSetpoint(f64),
    /// cooldown through the bypass at a rate [C/h]; None stops
    Cooldown(Option<f64>),
    /// SRV control switch
    Srv(usize, ValveMode),
    /// ADS inhibit
    AdsInhibit(bool),
    /// latch the turbine and roll it to speed
    TurbineLatch,
    /// close the generator breaker
    GeneratorSync,
    /// trip the turbine
    TurbineTrip,
    /// load set point [MWe]
    TurbineLoad(f64),
    /// RCIC start / stop
    Rcic(bool),
    /// reset the RCIC trip at the trip throttle valve
    RcicReset,
    /// RCIC automatic initiation armed
    RcicAuto(bool),
    /// HPCF start / stop
    Hpcf(bool),
    /// HPCF automatic initiation armed
    HpcfAuto(bool),
    /// core spray start / stop
    CoreSpray(bool),
    /// RHR pump start / stop
    RhrPump(usize, bool),
    /// RHR line-up
    RhrLineup(usize, RhrMode),
    /// SLC pump start / stop
    Slc(usize, bool),
    /// fire protection cross-tie to the RHR line
    FpCrosstie(bool),
    /// reset the ECCS initiation signal
    EccsReset,
    /// drywell coolers
    DwCoolers(bool),
    /// filtered vent valves (motor operated)
    Fcvs(bool),
    /// vent from the drywell (true) or the wetwell (false)
    FcvsLine(bool),
    /// open the vent valves by hand from the shielded room (30 min)
    FcvsManual,
    /// reactor building top vent / blowout panel
    RbVent(bool),
    /// start an emergency diesel
    EdgStart(usize),
    /// stop an emergency diesel
    EdgStop(usize),
    /// DC load shedding
    LoadShed(bool),
    /// bring portable equipment from the on-site emergency equipment yard
    Deploy(PortableKind, PortTarget),
    /// bypass an isolation or trip (engineer)
    Bypass(String, bool),
    /// annunciator silence
    AnnSilence,
    /// annunciator acknowledge
    AnnAck,
    /// annunciator reset
    AnnReset,
    /// annunciator lamp test
    AnnTest,
    /// shift log note
    ShiftNote(String),
    /// sign a procedure step
    ProcedureStep(String, usize, bool),
    /// instructor: insert a malfunction
    Inject(SmrMalfunction),
    /// instructor: clear malfunctions
    ClearMalfunctions,
    /// begin the refuelling outage
    OutageStart,
    /// sign off the outage step
    OutageAdvance,
    /// instructor: advance the fuel cycle [EFPD]
    AdvanceFuel(f64),
    /// instructor: finish the outage step now
    OutageSkip,
}

/// Instructor malfunctions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SmrMalfunction {
    /// RPS fails to scram (ARI still works)
    AtwsElectrical,
    /// SDV full: hydraulic lock, scram and ARI fail until drained
    AtwsHydraulic,
    /// both recirculation pumps trip
    RecircTrip,
    /// spurious MSIV closure
    MsivClosure,
    /// main steam line break in the turbine building
    MslBreak,
    /// turbine trip
    TurbineTrip,
    /// loss of feedwater
    FeedwaterLoss,
    /// feedwater controller fails to maximum demand
    FwControlFail,
    /// loss of feedwater heating
    FwHeaterLoss,
    /// loss of condenser vacuum
    CondenserLoss,
    /// turbine bypass valves fail closed
    BypassFail,
    /// an SRV sticks open
    SrvStuck,
    /// small LOCA on a recirculation line
    SmallLoca,
    /// medium LOCA
    MediumLoca,
    /// large LOCA (recirculation suction line)
    LargeLoca,
    /// loss of off-site power at the unit
    Loop,
    /// station blackout
    Sbo,
    /// EDG-A fails to start
    EdgAFail,
    /// EDG-B fails to start
    EdgBFail,
    /// station battery degraded
    BatteryDegraded,
    /// RCIC trips on overspeed when it starts
    RcicTrip,
    /// HPCF pump fails
    HpcfFail,
    /// SLC squib valves fail
    SlcFail,
    /// RHR-A pump fails
    RhrAFail,
    /// an LPRM detector fails low
    LprmFail,
    /// containment de-inerted (air in the drywell)
    DeInerted,
    /// reactor building recombiners out of service
    ParFail,
}

impl SmrMalfunction {
    /// Every malfunction.
    pub const ALL: [SmrMalfunction; 27] = [
        SmrMalfunction::AtwsElectrical,
        SmrMalfunction::AtwsHydraulic,
        SmrMalfunction::RecircTrip,
        SmrMalfunction::MsivClosure,
        SmrMalfunction::MslBreak,
        SmrMalfunction::TurbineTrip,
        SmrMalfunction::FeedwaterLoss,
        SmrMalfunction::FwControlFail,
        SmrMalfunction::FwHeaterLoss,
        SmrMalfunction::CondenserLoss,
        SmrMalfunction::BypassFail,
        SmrMalfunction::SrvStuck,
        SmrMalfunction::SmallLoca,
        SmrMalfunction::MediumLoca,
        SmrMalfunction::LargeLoca,
        SmrMalfunction::Loop,
        SmrMalfunction::Sbo,
        SmrMalfunction::EdgAFail,
        SmrMalfunction::EdgBFail,
        SmrMalfunction::BatteryDegraded,
        SmrMalfunction::RcicTrip,
        SmrMalfunction::HpcfFail,
        SmrMalfunction::SlcFail,
        SmrMalfunction::RhrAFail,
        SmrMalfunction::LprmFail,
        SmrMalfunction::DeInerted,
        SmrMalfunction::ParFail,
    ];
    /// Stable key.
    pub fn key(self) -> &'static str {
        self.meta().0
    }
    /// Instructor menu category.
    pub fn category(self) -> &'static str {
        self.meta().1
    }
    /// Description.
    pub fn description(self) -> &'static str {
        self.meta().2
    }
    fn meta(self) -> (&'static str, &'static str, &'static str) {
        use SmrMalfunction::{
            AtwsElectrical, AtwsHydraulic, BatteryDegraded, BypassFail, CondenserLoss, DeInerted, EdgAFail, EdgBFail, FeedwaterLoss, FwControlFail,
            FwHeaterLoss, HpcfFail, LargeLoca, Loop, LprmFail, MediumLoca, MsivClosure, MslBreak, ParFail, RcicTrip, RecircTrip, RhrAFail, Sbo, SlcFail,
            SmallLoca, SrvStuck, TurbineTrip,
        };
        match self {
            AtwsElectrical => ("sbr_atws_e", "RPS", "RPS scram solenoids fail to de-energise (ATWS; ARI still works)"),
            AtwsHydraulic => ("sbr_atws_h", "RPS", "scram discharge volume fills: hydraulic lock, scram and ARI fail (ATWS)"),
            RecircTrip => ("sbr_rpt", "RECIRC", "both recirculation pumps trip (drive power supply fault)"),
            MsivClosure => ("sbr_msiv", "STEAM", "spurious closure of all MSIVs"),
            MslBreak => ("sbr_mslb", "STEAM", "main steam line break in the turbine building"),
            TurbineTrip => ("sbr_turbine", "TURBINE", "turbine trip"),
            FeedwaterLoss => ("sbr_lofw", "FEED", "loss of feedwater (both feed pumps trip)"),
            FwControlFail => ("sbr_fwc", "FEED", "feedwater controller fails to maximum demand"),
            FwHeaterLoss => ("sbr_fwh", "FEED", "loss of feedwater heating (extraction steam isolated)"),
            CondenserLoss => ("sbr_condenser", "TURBINE", "loss of condenser vacuum"),
            BypassFail => ("sbr_bypass", "TURBINE", "turbine bypass valves fail closed"),
            SrvStuck => ("sbr_srv", "RPV", "SRV-4 sticks open"),
            SmallLoca => ("sbr_sbloca", "RPV", "small-break LOCA on a recirculation line (drywell)"),
            MediumLoca => ("sbr_mbloca", "RPV", "medium-break LOCA on a recirculation line"),
            LargeLoca => ("sbr_lbloca", "RPV", "large-break LOCA: recirculation suction line guillotine"),
            Loop => ("sbr_loop", "ELECTRICAL", "loss of off-site power at the unit switchyard"),
            Sbo => ("sbr_sbo", "ELECTRICAL", "station blackout: loss of off-site power and both diesels"),
            EdgAFail => ("sbr_edg_a", "ELECTRICAL", "EDG-A latent fail-to-start"),
            EdgBFail => ("sbr_edg_b", "ELECTRICAL", "EDG-B latent fail-to-start"),
            BatteryDegraded => ("sbr_battery", "ELECTRICAL", "station battery degraded (quarter capacity)"),
            RcicTrip => ("sbr_rcic", "ECCS", "RCIC trips on mechanical overspeed when it starts"),
            HpcfFail => ("sbr_hpcf", "ECCS", "HPCF pump fails to deliver"),
            SlcFail => ("sbr_slc", "ECCS", "SLC squib valves fail to fire"),
            RhrAFail => ("sbr_rhr_a", "ECCS", "RHR-A pump motor failure"),
            LprmFail => ("sbr_lprm", "NMS", "LPRM 3B fails low"),
            DeInerted => ("sbr_deinert", "CONTAINMENT", "drywell de-inerted (air ingress during maintenance)"),
            ParFail => ("sbr_par", "CONTAINMENT", "reactor building recombiners out of service"),
        }
    }
    /// Look up by key.
    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.key() == k)
    }
}

impl SmrCommand {
    /// Lowest role allowed to issue the command.
    pub fn required_role(&self) -> Role {
        use SmrCommand::{
            AdsInhibit, AdvanceFuel, Bypass, ClearMalfunctions, EccsReset, Fcvs, FcvsManual, GeneratorSync, HeadVent, Inject, Mode, OprmBypass, OutageSkip,
            OutageStart, RbVent, RwmBypass, TurbineLatch,
        };
        match self {
            Bypass(..) | RwmBypass(true) | OprmBypass(true) | Fcvs(true) | FcvsManual | RbVent(true) => Role::Engineer,
            Inject(_) | ClearMalfunctions | AdvanceFuel(_) | OutageSkip => Role::Instructor,
            OutageStart | Mode(_) | TurbineLatch | GeneratorSync | EccsReset | AdsInhibit(_) | HeadVent(_) => Role::Supervisor,
            _ => Role::Operator,
        }
    }

    /// Text for the audit log.
    pub fn describe(&self) -> String {
        use SmrCommand::{
            AdsInhibit, Ari, Bypass, CoreSpray, Deploy, Fcvs, FcvsManual, FwPump, GeneratorSync, Hpcf, ManualScram, Mode, Msiv, RbVent, Rcic, RecircPump,
            RhrLineup, RhrPump, RodDriveIn, RodInsert, RodSelect, RodWithdraw, ScramReset, Slc, Srv, TurbineLatch, TurbineTrip,
        };
        let ab = |i: &usize| ["A", "B", "C"].get(*i).copied().unwrap_or("?");
        match self {
            ManualScram => "MANUAL SCRAM".into(),
            ScramReset => "SCRAM RESET".into(),
            Mode(m) => format!("MODE SWITCH TO {}", m.label()),
            RodSelect(g) => format!("select rod group {}", g + 1),
            RodWithdraw => "withdraw selected rods one notch".into(),
            RodInsert => "insert selected rods one notch".into(),
            RodDriveIn(g) => format!("drive rod group {} fully in", g + 1),
            Ari => "MANUAL ALTERNATE ROD INSERTION".into(),
            RecircPump(i, on) => format!("{} RECIRCULATION PUMP {}", if *on { "START" } else { "STOP" }, ab(i)),
            FwPump(i, on) => format!("{} FEED PUMP {}", if *on { "START" } else { "STOP" }, ab(i)),
            Msiv(i, on) => format!("{} MSIV LINE {}", if *on { "OPEN" } else { "CLOSE" }, ab(i)),
            Srv(i, m) => format!("SRV-{} {}", i + 1, m.label()),
            AdsInhibit(on) => format!("ADS INHIBIT {}", if *on { "ON" } else { "OFF" }),
            TurbineLatch => "LATCH AND ROLL TURBINE".into(),
            GeneratorSync => "CLOSE GENERATOR BREAKER".into(),
            TurbineTrip => "TRIP TURBINE".into(),
            Rcic(on) => format!("{} RCIC", if *on { "START" } else { "STOP" }),
            Hpcf(on) => format!("{} HPCF", if *on { "START" } else { "STOP" }),
            CoreSpray(on) => format!("{} CORE SPRAY", if *on { "START" } else { "STOP" }),
            RhrPump(i, on) => format!("{} RHR PUMP {}", if *on { "START" } else { "STOP" }, ab(i)),
            RhrLineup(i, m) => format!("RHR-{} LINE-UP {}", ab(i), m.label()),
            Slc(i, on) => format!("{} SLC PUMP {}", if *on { "START" } else { "STOP" }, ab(i)),
            Fcvs(true) => "OPEN FILTERED CONTAINMENT VENT".into(),
            FcvsManual => "OPEN FILTERED VENT BY HAND (SHIELDED ROOM)".into(),
            RbVent(true) => "OPEN REACTOR BUILDING TOP VENT".into(),
            Deploy(k, t) => format!("DEPLOY {} TO {}", k.label().to_uppercase(), t.label().to_uppercase()),
            Bypass(k, true) => format!("BYPASS {k}"),
            other => format!("{other:?}"),
        }
    }

    /// Point-and-call (指差呼称) phrase for critical operations, if any.
    pub fn point_and_call(&self) -> Option<String> {
        use SmrCommand::{AdsInhibit, Bypass, Fcvs, FcvsManual, GeneratorSync, ManualScram, Mode, Msiv, RhrLineup, RodWithdraw, ScramReset, Slc, Srv};
        Some(match self {
            ManualScram => "原子炉手動スクラム、よし！ (manual scram - check!)".into(),
            ScramReset => "スクラムリセット、よし！ (scram reset - check!)".into(),
            Mode(m) => format!("モードスイッチ {}、よし！ (mode switch {} - check!)", m.label(), m.label()),
            RodWithdraw => "制御棒引抜、よし！ (rod withdrawal - check!)".into(),
            Msiv(_, _) => "主蒸気隔離弁操作、よし！ (MSIV - check!)".into(),
            Srv(_, ValveMode::Open) => "逃がし安全弁開、よし！ (SRV open - check!)".into(),
            AdsInhibit(_) => "ADS阻止スイッチ、よし！ (ADS inhibit - check!)".into(),
            GeneratorSync => "発電機並列、よし！ (generator synchronise - check!)".into(),
            Slc(_, true) => "ほう酸水注入、よし！ (SLC injection - check!)".into(),
            Fcvs(true) | FcvsManual => "フィルタベント開、よし！ (filtered vent open - check!)".into(),
            RhrLineup(_, _) => "残留熱除去系ラインアップ、よし！ (RHR line-up - check!)".into(),
            Bypass(..) => "インターロックバイパス、よし！ (interlock bypass - check!)".into(),
            _ => return None,
        })
    }

    /// Ask for confirmation in the workstation.
    pub fn needs_confirm(&self) -> bool {
        self.point_and_call().is_some() || matches!(self, SmrCommand::TurbineTrip | SmrCommand::EdgStop(_) | SmrCommand::RecircPump(_, false))
    }
}

impl Smr {
    /// Execute a command as `user` with `role`.
    pub fn command(&mut self, cmd: SmrCommand, user: &str, role: Role) -> Result<String, crate::error::Refused> {
        let need = cmd.required_role();
        if role.rank() < need.rank() {
            return Err(format!("{} refused: requires {}", cmd.describe(), need.label()).into());
        }
        self.info.user = user.to_string();
        self.info.role = role;
        let desc = cmd.describe();
        let engineer = role.rank() >= Role::Engineer.rank();
        let r = self.exec(cmd, engineer);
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

    fn exec(&mut self, cmd: SmrCommand, engineer: bool) -> Result<String, crate::error::Refused> {
        use SmrCommand::{
            AdsInhibit, AdvanceFuel, AnnAck, AnnReset, AnnSilence, AnnTest, Ari, Bypass, ClearMalfunctions, Cooldown, CoreSpray, CrdMax, CrdPump, Deploy,
            DwCoolers, EccsReset, EdgStart, EdgStop, Fcvs, FcvsLine, FcvsManual, FlowAuto, FlowDemand, FpCrosstie, FwAuto, FwManual, FwPump, FwReset,
            FwThreeElement, GeneratorSync, HeadVent, Hpcf, HpcfAuto, Inject, IrmRange, LevelSetpoint, LoadShed, ManualScram, Mode, Msiv, OprmBypass,
            OutageAdvance, OutageSkip, OutageStart, PressureSetpoint, ProcedureStep, RbVent, Rcic, RcicAuto, RcicReset, RecircPump, RecircReset, RecircSpeed,
            RhrLineup, RhrPump, RodDriveIn, RodInsert, RodSelect, RodWithdraw, Rwcu, RwcuReject, RwmBypass, ScramReset, ShiftNote, Slc, SrmInsert, Srv,
            TurbineLatch, TurbineLoad, TurbineTrip,
        };
        let t = self.t;
        match cmd {
            ManualScram => {
                self.reactor_trip("manual scram", false);
                Ok(String::new())
            }
            ScramReset => self.scram_reset(engineer),
            Mode(m) => self.mode_switch(m),
            RodSelect(g) => {
                if g >= N_GROUPS {
                    return Err("no such group".into());
                }
                self.rods.selected = g;
                Ok(format!("group {} selected", g + 1))
            }
            RodWithdraw => {
                let blocks = self.rod_blocks();
                if !blocks.is_empty() {
                    return Err(format!("ROD BLOCK: {}", blocks.join(", ")).into());
                }
                let g = self.rods.selected;
                let new = (self.rods.pos[g] + 2.0).min(NOTCH_MAX);
                if self.mode == ModeSwitch::Refuel && self.rods.pos.iter().enumerate().any(|(h, p)| h != g && *p > 0.0) {
                    return Err("refuel interlock: one rod out".into());
                }
                self.rwm_check(g, new)?;
                self.rods.pos[g] = new;
                Ok(format!("group {} at {:02.0}", g + 1, new))
            }
            RodInsert => {
                let g = self.rods.selected;
                if !self.rods.crd_pump {
                    return Err("CRD drive water pump off".into());
                }
                self.rods.pos[g] = ((self.rods.pos[g] / 2.0).ceil() * 2.0 - 2.0).max(0.0);
                Ok(format!("group {} at {:02.0}", g + 1, self.rods.pos[g]))
            }
            RodDriveIn(g) => {
                if g >= N_GROUPS {
                    return Err("no such group".into());
                }
                if !self.rods.driving_in.contains(&g) {
                    self.rods.driving_in.push(g);
                }
                Ok(format!("group {} driving in", g + 1))
            }
            RwmBypass(on) => {
                self.rods.rwm_bypass = on;
                Ok(String::new())
            }
            Ari => {
                self.rods.ari = true;
                self.log.add(t, Severity::Alarm, "ARI", "alternate rod insertion: manual initiation");
                Ok(String::new())
            }
            SrmInsert(on) => {
                self.nms.srm_inserted = on;
                Ok(String::new())
            }
            IrmRange(ch, r) => {
                if ch > 1 || !(1..=10).contains(&r) {
                    return Err("IRM channel 0-1, range 1-10".into());
                }
                self.nms.irm_range[ch] = r;
                Ok(String::new())
            }
            OprmBypass(on) => {
                self.oprm.bypassed = on;
                Ok(String::new())
            }
            RecircPump(i, on) => {
                let p = self.recirc.get_mut(i).ok_or("no such pump")?;
                if on {
                    if p.tripped {
                        return Err("pump tripped: reset first".into());
                    }
                    if !self.elec.bus_n {
                        return Err("no power to the drive".into());
                    }
                    p.running = true;
                    p.demand = p.demand.max(0.25);
                } else {
                    p.running = false;
                }
                Ok(String::new())
            }
            RecircReset(i) => {
                if self.p > 7.58 || self.level < L2 {
                    return Err("ATWS trip signal still present".into());
                }
                self.recirc.get_mut(i).ok_or("no such pump")?.tripped = false;
                Ok(String::new())
            }
            RecircSpeed(i, s) => {
                self.flow_auto = false;
                self.recirc.get_mut(i).ok_or("no such pump")?.demand = s.clamp(0.25, 1.0);
                Ok(String::new())
            }
            FlowAuto(on) => {
                if on && self.turbine != TurbineState::Online {
                    return Err("automatic flow control needs the generator on line".into());
                }
                self.flow_auto = on;
                self.flow_demand = self.recirc.iter().map(|r| r.demand).sum::<f64>() / 2.0;
                Ok(String::new())
            }
            FlowDemand(d) => {
                self.flow_demand = d.clamp(0.3, 1.0);
                Ok(String::new())
            }
            FwPump(i, on) => {
                let f = self.fw.get_mut(i).ok_or("no such pump")?;
                if on && f.tripped {
                    return Err("pump tripped: reset first".into());
                }
                if on && !self.elec.bus_n {
                    return Err("no power".into());
                }
                f.running = on;
                Ok(String::new())
            }
            FwReset(i) => {
                if self.level > L8 {
                    return Err("level still above L8".into());
                }
                self.fw.get_mut(i).ok_or("no such pump")?.tripped = false;
                self.faults.remove(&SmrMalfunction::FeedwaterLoss);
                Ok(String::new())
            }
            FwAuto(on) => {
                self.fwc.auto = on;
                self.fwc.manual = self.w_fw;
                self.fwc.integral = 0.0;
                Ok(String::new())
            }
            FwThreeElement(on) => {
                self.fwc.three_element = on;
                Ok(String::new())
            }
            FwManual(w) => {
                self.fwc.auto = false;
                self.fwc.manual = w.clamp(0.0, 150.0);
                Ok(String::new())
            }
            LevelSetpoint(l) => {
                self.fwc.level_sp = l.clamp(3.8, 5.0);
                Ok(String::new())
            }
            CrdPump(on) => {
                if on && !self.elec.bus_n {
                    return Err("no power".into());
                }
                self.rods.crd_pump = on;
                Ok(String::new())
            }
            CrdMax(on) => {
                if on {
                    self.counters.insert("crd_max".into(), 1);
                } else {
                    self.counters.remove("crd_max");
                }
                Ok(String::new())
            }
            Rwcu(on) => {
                if on && (self.level < L2 || self.eccs.slc.iter().any(|s| *s)) {
                    return Err("RWCU isolation signal present".into());
                }
                self.eccs.rwcu = on;
                Ok(String::new())
            }
            RwcuReject(w) => {
                self.eccs.rwcu_reject = w.clamp(0.0, 8.0);
                Ok(String::new())
            }
            HeadVent(on) => {
                if on && self.p > 0.15 {
                    return Err("head vent only below 0.15 MPa".into());
                }
                self.head_vent = on;
                Ok(String::new())
            }
            Msiv(i, on) => {
                if i > 1 {
                    return Err("lines A and B".into());
                }
                if on && (self.level < L1_5 || (self.mode == ModeSwitch::Run && self.p < 5.9)) {
                    return Err("isolation signal present".into());
                }
                if on && !self.elec.dc {
                    return Err("no DC to the solenoids".into());
                }
                self.msiv_cmd[i] = on;
                Ok(String::new())
            }
            PressureSetpoint(p) => {
                self.p_sp = p.clamp(0.2, 7.2);
                self.cooldown_target = None;
                Ok(format!("pressure set point {:.2} MPa", self.p_sp))
            }
            Cooldown(rate) => {
                if rate.is_some() && !self.tripped && self.aprm() > 1.0 {
                    return Err("cooldown only with the reactor shut down".into());
                }
                self.cooldown_target = rate.map(|r| r.clamp(5.0, 80.0));
                if rate.is_some() {
                    self.p_sp = self.p_sp.min(self.p);
                }
                Ok(String::new())
            }
            Srv(i, m) => {
                let s = self.srv.get_mut(i).ok_or("no such valve")?;
                if m == ValveMode::Open && !self.elec.dc && self.elec.truck_kva <= 0.0 {
                    return Err("no DC to the SRV solenoid (bring a power supply truck or portable batteries)".into());
                }
                s.mode = m;
                Ok(String::new())
            }
            AdsInhibit(on) => {
                self.ads.inhibit = on;
                if on {
                    self.ads.timer = None;
                }
                Ok(String::new())
            }
            TurbineLatch => {
                if self.turbine != TurbineState::Tripped {
                    return Err("turbine already latched".into());
                }
                if self.p < 5.0 || self.msiv[0].min(self.msiv[1]) < 0.9 || !self.cond_avail {
                    return Err("needs main steam above 5 MPa, MSIVs open and condenser vacuum".into());
                }
                if self.level > L8 {
                    return Err("level high (L8) trip present".into());
                }
                self.turbine = TurbineState::Latched;
                Ok("turbine rolling to 1500 rpm".into())
            }
            GeneratorSync => {
                if self.turbine != TurbineState::Latched || (self.turb_speed - 1500.0).abs() > 10.0 {
                    return Err("turbine not at synchronous speed".into());
                }
                if !self.elec.grid {
                    return Err("no grid voltage at the generator breaker".into());
                }
                self.turbine = TurbineState::Online;
                self.was_online = true;
                self.load_sp = self.load_sp.max(3.0);
                self.log.add(t, Severity::Info, "TURBINE", "generator synchronised");
                Ok(String::new())
            }
            TurbineTrip => {
                self.turbine_trip("manual");
                Ok(String::new())
            }
            TurbineLoad(mw) => {
                self.load_sp = mw.clamp(0.0, PE_RATED * 1.05);
                Ok(format!("load set point {:.1} MWe", self.load_sp))
            }
            Rcic(on) => {
                let r = &mut self.eccs.rcic;
                if on {
                    if r.tripped {
                        return Err("RCIC tripped: reset the trip throttle valve".into());
                    }
                    if !self.elec.dc || self.p < 0.45 {
                        return Err("RCIC needs DC and steam above 0.45 MPa".into());
                    }
                }
                r.running = on;
                Ok(String::new())
            }
            RcicReset => {
                self.eccs.rcic.tripped = false;
                self.faults.remove(&SmrMalfunction::RcicTrip);
                Ok("trip throttle valve reset".into())
            }
            RcicAuto(on) => {
                self.eccs.rcic.auto = on;
                Ok(String::new())
            }
            Hpcf(on) => {
                if on && !self.div_powered(1) {
                    return Err("no power on division II".into());
                }
                self.eccs.hpcf.running = on;
                self.eccs.hpcf.inject = on;
                Ok(String::new())
            }
            HpcfAuto(on) => {
                self.eccs.hpcf.auto = on;
                Ok(String::new())
            }
            CoreSpray(on) => {
                if on && !self.div_powered(0) {
                    return Err("no power on division I".into());
                }
                self.eccs.cs.running = on;
                self.eccs.cs.auto = on;
                Ok(String::new())
            }
            RhrPump(i, on) => {
                let div = self.eccs.rhr.get(i).ok_or("no such train")?.div;
                if on && !self.div_powered(div) {
                    return Err("no power to the pump".into());
                }
                self.eccs.rhr[i].running = on;
                Ok(String::new())
            }
            RhrLineup(i, m) => {
                if i > 2 {
                    return Err("no such train".into());
                }
                if m == RhrMode::Sdc && (self.p > 0.9 || self.t_w > 180.0) {
                    return Err(format!("shutdown cooling permissive: {:.2} MPa, {:.0} C (need < 0.9 MPa, < 180 C)", self.p, self.t_w).into());
                }
                if m == RhrMode::DwSpray && self.cont.p_dw < 0.11 && !self.sa.samg {
                    return Err("drywell spray permissive: drywell pressure above 0.11 MPa".into());
                }
                self.eccs.rhr[i].mode = m;
                Ok(String::new())
            }
            Slc(i, on) => {
                if i > 1 {
                    return Err("pumps A and B".into());
                }
                if on && !self.div_powered(i) {
                    return Err("no power to the pump".into());
                }
                self.eccs.slc[i] = on;
                if on {
                    self.log.add(t, Severity::Alarm, "SLC", "STANDBY LIQUID CONTROL INJECTING");
                }
                Ok(String::new())
            }
            FpCrosstie(on) => {
                self.eccs.fp_crosstie = on;
                Ok(String::new())
            }
            EccsReset => {
                if self.level < L1 || self.cont.p_dw > DW_HI_P {
                    return Err("initiation signal still present".into());
                }
                self.eccs.init = false;
                Ok(String::new())
            }
            DwCoolers(on) => {
                self.cont.dw_coolers = on;
                Ok(String::new())
            }
            Fcvs(on) => {
                if on && !self.elec.dc {
                    return Err("no DC to the motor-operated valves: open by hand".into());
                }
                self.cont.fcvs_open = on;
                if !on {
                    self.cont.fcvs_manual_at = None;
                }
                if on {
                    self.log.add(t, Severity::Alarm, "CONTAINMENT", "FILTERED CONTAINMENT VENT OPEN");
                }
                Ok(String::new())
            }
            FcvsLine(dw) => {
                self.cont.fcvs_dw = dw;
                Ok(String::new())
            }
            FcvsManual => {
                self.cont.fcvs_open = true;
                self.cont.fcvs_manual_at = Some(t + 1800.0);
                Ok("field team to the shielded vent valve room: about 30 min".into())
            }
            RbVent(on) => {
                self.cont.rb_vent = on;
                Ok(String::new())
            }
            EdgStart(i) => {
                if i > 1 {
                    return Err("EDG A or B".into());
                }
                if self.elec.edg[i] == EdgState::Standby || self.elec.edg[i] == EdgState::Failed {
                    if !self.elec.dc {
                        return Err("no DC for field flashing".into());
                    }
                    self.elec.edg[i] = EdgState::Starting;
                    self.elec.edg_timer[i] = 0.0;
                }
                Ok(String::new())
            }
            EdgStop(i) => {
                if i > 1 {
                    return Err("EDG A or B".into());
                }
                self.elec.edg[i] = EdgState::Standby;
                Ok(String::new())
            }
            LoadShed(on) => {
                self.elec.load_shed = on;
                Ok(String::new())
            }
            Deploy(k, target) => self.deploy(k, target, "on-site emergency equipment yard (high ground)", 900.0),
            Bypass(k, on) => {
                if on {
                    self.bypass.insert(k.clone());
                } else {
                    self.bypass.remove(&k);
                }
                self.log.add(t, Severity::Warn, "RPS", format!("{k} {}", if on { "BYPASSED" } else { "returned to service" }));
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
            ClearMalfunctions => {
                self.faults.clear();
                self.elec.edg_fts = [false, false];
                for s in &mut self.srv {
                    s.stuck = false;
                }
                Ok("malfunctions cleared (breaks and damage remain)".into())
            }
            OutageStart => {
                if self.fuel.outage.is_some() {
                    return Err("outage already in progress".into());
                }
                if self.aprm() > 5.0 && !self.tripped {
                    return Err("shut the reactor down first".into());
                }
                self.fuel.outage = Some(fuel::Outage { step: fuel::OutageStep::Shutdown, started: t, step_started: t, moves: 0 });
                self.log.add(t, Severity::Info, "OUTAGE", format!("REFUELLING OUTAGE {} started at {:.0} EFPD", self.fuel.cycle, self.fuel.burnup));
                Ok("refuelling outage started".into())
            }
            OutageAdvance => {
                let (ok, why) = self.outage_condition();
                let step = self.fuel.outage.as_ref().map(|o| o.step).ok_or("no outage in progress")?;
                if !ok {
                    return Err(format!("{}: condition not met ({why})", step.label()).into());
                }
                match step.next() {
                    Some(n) => {
                        if let Some(o) = self.fuel.outage.as_mut() {
                            o.step = n;
                            o.step_started = t;
                        }
                        if n == fuel::OutageStep::Vent {
                            self.head_vent = true;
                        }
                        self.log.add(t, Severity::Info, "OUTAGE", format!("step complete: {} -> {}", step.label(), n.label()));
                        Ok(n.label().into())
                    }
                    None => Ok("outage steps complete".into()),
                }
            }
            OutageSkip => {
                let step = self.fuel.outage.as_ref().map(|o| o.step).ok_or("no outage in progress")?;
                use fuel::OutageStep::{Cooldown, Reassemble, Refuel, Rhr, Shutdown, Vent};
                match step {
                    Shutdown => {
                        self.reactor_trip("manual (outage)", false);
                        self.mode = ModeSwitch::Shutdown;
                        self.turbine_trip("outage");
                    }
                    Cooldown => {
                        self.t_w = 140.0;
                        self.m_s = props::rho_g(0.36) * V_DOME;
                        self.p = 0.36;
                    }
                    Rhr => {
                        self.eccs.rhr[0].running = true;
                        self.eccs.rhr[0].mode = RhrMode::Sdc;
                        self.t_w = 55.0;
                        self.p = 0.101;
                        self.m_s = props::rho_g(0.101) * V_DOME;
                    }
                    Vent | Reassemble | Refuel => {
                        if let Some(o) = self.fuel.outage.as_mut() {
                            o.step_started -= 24.0 * 3600.0;
                        }
                    }
                }
                Ok("outage step fast-forwarded".into())
            }
            AdvanceFuel(efpd) => {
                let efpd = efpd.clamp(0.0, self.fuel.left().max(0.0));
                let before = self.fuel.rho();
                self.fuel.burnup += efpd;
                // the rod pattern adjustments that would have been made to stay critical
                self.bias_pcm -= self.fuel.rho() - before;
                Ok(format!("fuel cycle advanced {efpd:.0} EFPD: {:.0} EFPD", self.fuel.burnup))
            }
        }
    }

    fn mode_switch(&mut self, m: ModeSwitch) -> Result<String, crate::error::Refused> {
        if m == self.mode {
            return Ok(String::new());
        }
        match m {
            ModeSwitch::Run => {
                if self.aprm() < 5.0 {
                    return Err("APRM downscale: power below 5 %".into());
                }
                if self.p < 5.9 {
                    return Err("main steam pressure below 5.9 MPa: MSIV isolation would follow".into());
                }
            }
            ModeSwitch::Refuel => {
                if self.aprm() > 1.0 {
                    return Err("reactor not shut down".into());
                }
            }
            ModeSwitch::Shutdown => {
                self.rps.mode_sd = true;
                self.reactor_trip("mode switch to SHUTDOWN", false);
            }
            ModeSwitch::Startup => {}
        }
        self.mode = m;
        self.log.add(self.t, Severity::Warn, "RPS", format!("reactor mode switch to {}", m.label()));
        Ok(m.label().into())
    }

    /// Insert a malfunction.
    pub fn inject(&mut self, m: SmrMalfunction) {
        use SmrMalfunction::{AtwsHydraulic, DeInerted, EdgAFail, EdgBFail, LargeLoca, Loop, MediumLoca, MslBreak, ParFail, Sbo, SmallLoca, SrvStuck};
        let t = self.t;
        self.faults.insert(m);
        self.info.note_cause(t, m.description());
        self.log.add(t, Severity::Info, "INSTRUCTOR", format!("malfunction: {}", m.description()));
        match m {
            AtwsHydraulic => {
                self.rods.sdv = 0.9;
                self.rods.sdv_drain = false;
            }
            SrvStuck => {
                self.srv[3].stuck = true;
                self.info.queue_report(t, "SBR-1 stuck-open SRV", "SRV-4 failed to reseat");
            }
            SmallLoca | MediumLoca | LargeLoca => {
                if m == LargeLoca {
                    self.sound("break");
                }
                self.info.queue_report(t, "SBR-1 loss of coolant accident", m.description());
            }
            MslBreak => {
                self.sound("break");
                self.info.queue_report(t, "SBR-1 main steam line break", "break in the turbine building");
            }
            Sbo => {
                self.elec.edg_fts = [true, true];
                self.info.queue_report(t, "SBR-1 station blackout", "loss of off-site power with both diesels failed");
            }
            EdgAFail => self.elec.edg_fts[0] = true,
            EdgBFail => self.elec.edg_fts[1] = true,
            Loop => self.info.queue_report(t, "SBR-1 loss of off-site power", "unit switchyard"),
            DeInerted => {
                let c = &mut self.cont;
                let n = c.dw_n2 + c.dw_o2;
                c.dw_o2 = n * 0.21;
                c.dw_n2 = n * 0.79;
            }
            ParFail => self.cont.par_ok = false,
            _ => {}
        }
    }
}
