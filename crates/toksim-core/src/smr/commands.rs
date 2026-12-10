//! SBR-1 operator commands and instructor malfunctions.
use serde::{Deserialize, Serialize};

use super::{
    DW_HI_P, EdgState, L1, L1_5, L2, L8, ModeSwitch, N_GROUPS, NOTCH_MAX, PE_RATED, PortTarget, PortableKind, RhrMode, Severity, Smr, TurbineState, V_DOME,
    ValveMode, fuel, props,
};
use crate::engine::info::Role;
mod exec;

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
    /// manual feed demand \[kg/s\]
    FwManual(f64),
    /// level set point \[m above TAF\]
    LevelSetpoint(f64),
    /// CRD hydraulic pump
    CrdPump(bool),
    /// CRD flow maximised for vessel makeup
    CrdMax(bool),
    /// reactor water cleanup in service
    Rwcu(bool),
    /// RWCU reject to radwaste \[kg/s\]
    RwcuReject(f64),
    /// RPV head vent
    HeadVent(bool),
    /// MSIV line open / close
    Msiv(usize, bool),
    /// EHC pressure set point \[MPa\]
    PressureSetpoint(f64),
    /// cooldown through the bypass at a rate \[C/h\]; None stops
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
    /// load set point \[MWe\]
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
    /// instructor: advance the fuel cycle \[EFPD\]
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
