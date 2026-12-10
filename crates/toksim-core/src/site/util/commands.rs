//! The utilities desk's command set: roles, desks, confirmation and descriptions.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum UtilCommand {
    // ---- electrical
    Feeder(FeederId, bool),
    ShedOnIsland(FeederId, bool),
    UflsStage(FeederId, u8),
    CloseGrid,
    OpenGrid,
    IslandArm(bool),
    Dispatch(Dispatch),
    ImportSetpoint(f64),
    Governor(GovMode),
    RocofSetting(f64),
    FlywheelService(bool),
    // ---- cryoplant
    CompStart(usize),
    CompStop(usize),
    CompReset(usize),
    CryoPriority(CryoPriority),
    DewarSupport(bool),
    SwitchPurifier,
    RegenerateColdBox,
    OrderHelium,
    // ---- tritium and waste
    TritSupply(bool),
    Iss(bool),
    Ads(usize, bool),
    IsolateBed(usize),
    ShipWaste,
    TritBalance,
    // ---- isotopes
    IsoAuto(bool),
    IsoLoad(usize, Product),
    IsoUnload(usize),
    // ---- services
    TowerFans(usize, bool),
    Makeup(bool),
    Biocide(bool),
    CallBrigade,
    SumpPumps(Area, bool),
    FloodBarrier(Area, bool),
    // ---- HSN-1 spallation source
    SnsBeam(bool),
    SnsPower(f64),
    SnsHall(bool),
    SnsShutter(usize, bool),
    SnsTargetExchange,
    // ---- environment
    TakeSample(SampleKind, usize),
    // ---- emergency control centre
    Declare(u8),
    Check(crate::site::ecc::EccTask),
    Muster(usize),
    // ---- operations
    PlanJob(usize),
    ReleaseJob(u32),
    HoldJob(u32),
    CancelJob(u32),
    Handover(String),
    /// KY (danger prediction) check for a job: hazards named, countermeasure
    Ky(u32, Vec<super::super::practice::Hazard>, String),
    /// open the shift handover meeting
    HandoverStart,
    /// confirm one handover item
    HandoverAck(usize),
    /// close the meeting: the incoming shift takes the watch
    HandoverComplete,
    // ---- alarms and log
    AckAlarm(crate::control::alarms::AlarmTag),
    AckAll,
    Note(String),
    // ---- engineer
    ScadaRestore(Desk),
    // ---- instructor
    Event(SiteEvent),
    CryoFault(CryoFault),
    TritFault(TritFault),
    IsoFault(IsoFault),
    FlywheelFail,
    TowerFail(usize),
    PumpFail(Area),
    MonitorFail(usize),
    SiteFire(SiteFireLoc),
    SnsFault(SnsFault),
    ClearSiteFaults,
}

impl UtilCommand {
    pub fn required_role(&self) -> Role {
        use UtilCommand::{
            CancelJob, ClearSiteFaults, CloseGrid, CryoFault, CryoPriority, Declare, Dispatch, Event, FlywheelFail, FlywheelService, Governor, IslandArm,
            IsoFault, MonitorFail, Muster, OpenGrid, OrderHelium, PlanJob, PumpFail, RegenerateColdBox, ReleaseJob, RocofSetting, ScadaRestore, ShedOnIsland,
            ShipWaste, SiteFire, SnsFault, SnsHall, SnsTargetExchange, TowerFail, TritFault, UflsStage,
        };
        match self {
            Event(_) | CryoFault(_) | TritFault(_) | IsoFault(_) | SnsFault(_) | FlywheelFail | TowerFail(_) | PumpFail(_) | MonitorFail(_) | SiteFire(_)
            | ClearSiteFaults => Role::Instructor,
            RocofSetting(_) | Governor(_) | ScadaRestore(_) | UflsStage(..) => Role::Engineer,
            Declare(_) | IslandArm(_) | CloseGrid | OpenGrid | Dispatch(_) | ShedOnIsland(..) | CryoPriority(_) | FlywheelService(_) | ShipWaste
            | PlanJob(_) | ReleaseJob(_) | CancelJob(_) | Muster(_) | OrderHelium | RegenerateColdBox | SnsHall(true) | SnsTargetExchange => Role::Supervisor,
            _ => Role::Operator,
        }
    }

    /// Which desks may issue it (Supervisor and Instructor may issue anything).
    pub fn desk_ok(&self, desk: Desk) -> bool {
        use UtilCommand::{
            AckAlarm, AckAll, Check, Declare, Handover, HandoverAck, HandoverComplete, HandoverStart, IsoAuto, IsoLoad, IsoUnload, Ky, Muster, Note,
            ScadaRestore, SnsBeam, SnsHall, SnsPower, SnsShutter, SnsTargetExchange,
        };
        if matches!(desk, Desk::Supervisor | Desk::Instructor) {
            return true;
        }
        match self {
            Declare(_) | Check(_) | Muster(_) => false,
            IsoAuto(_) | IsoLoad(..) | IsoUnload(_) => matches!(desk, Desk::Smr | Desk::Utilities),
            Handover(_) | Note(_) | HandoverStart | HandoverAck(_) | HandoverComplete => true,
            Ky(..) => matches!(desk, Desk::Utilities | Desk::Smr | Desk::Tokamak | Desk::Collider | Desk::ResearchReactor),
            SnsBeam(_) | SnsPower(_) | SnsHall(_) | SnsTargetExchange => matches!(desk, Desk::Collider | Desk::Utilities),
            SnsShutter(..) => matches!(desk, Desk::Collider | Desk::Experiments | Desk::Utilities),
            AckAlarm(_) | AckAll => matches!(desk, Desk::Utilities),
            ScadaRestore(d) => desk == *d || desk == Desk::Utilities,
            _ => desk == Desk::Utilities,
        }
    }

    pub fn needs_confirm(&self) -> bool {
        use UtilCommand::{Ads, CompStop, Declare, Feeder, FlywheelService, IslandArm, OpenGrid, TritSupply};
        matches!(self, Feeder(_, false) | OpenGrid | IslandArm(false) | CompStop(_) | Declare(_) | FlywheelService(false) | TritSupply(false) | Ads(_, false))
    }

    pub fn describe(&self) -> String {
        use UtilCommand::{
            CloseGrid, CompReset, CompStart, CompStop, CryoPriority, Declare, DewarSupport, Dispatch, Event, Feeder, FlywheelService, Governor, ImportSetpoint,
            IslandArm, OpenGrid, RocofSetting, ShedOnIsland, UflsStage,
        };
        match self {
            Feeder(f, c) => format!("{} {} {}", if *c { "CLOSE" } else { "OPEN" }, f.tag(), f.label()),
            ShedOnIsland(f, s) => format!("{} {} {} island scheme", f.tag(), if *s { "INTO" } else { "OUT OF" }, ""),
            UflsStage(f, s) => format!("{} UFLS stage {s}", f.tag()),
            CloseGrid => "CLOSE 154 kV INCOMER".into(),
            OpenGrid => "OPEN 154 kV INCOMER".into(),
            IslandArm(a) => format!("ISLAND SCHEME {}", if *a { "ARMED" } else { "DISARMED" }),
            Dispatch(d) => format!("SBR-1 dispatch {d:?}"),
            ImportSetpoint(x) => format!("contracted import {x:.0} MW"),
            Governor(g) => format!("SBR-1 governor {g:?}"),
            RocofSetting(x) => format!("RoCoF relay {x:.2} Hz/s"),
            FlywheelService(s) => format!("FLYWHEEL MG {}", if *s { "TO SERVICE" } else { "OUT OF SERVICE" }),
            CompStart(i) => format!("START CC-{}", i + 1),
            CompStop(i) => format!("STOP CC-{}", i + 1),
            CompReset(i) => format!("RESET CC-{}", i + 1),
            CryoPriority(p) => format!("cryo allocation {}", p.label()),
            DewarSupport(d) => format!("dewar support {}", if *d { "ON" } else { "OFF" }),
            Declare(c) => format!("DECLARE {}", super::super::ecc::CLASSES[(*c).min(3) as usize]),
            Event(e) => format!("SITE EVENT: {}", e.label()),
            other => format!("{other:?}"),
        }
    }
}
