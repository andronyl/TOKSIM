//! The utilities desk's command set: roles, desks, confirmation and descriptions.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

/// A command to the site utilities.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum UtilCommand {
    // ---- electrical
    /// Feeder.
    Feeder(FeederId, bool),
    /// Shed on island.
    ShedOnIsland(FeederId, bool),
    /// UFLS stage.
    UflsStage(FeederId, u8),
    /// CLOSE 154 kV INCOMER.
    CloseGrid,
    /// OPEN 154 kV INCOMER.
    OpenGrid,
    /// Island arm.
    IslandArm(bool),
    /// Dispatch.
    Dispatch(Dispatch),
    /// Import setpoint.
    ImportSetpoint(f64),
    /// Governor.
    Governor(GovMode),
    /// ROCOF setting.
    RocofSetting(f64),
    /// Flywheel service.
    FlywheelService(bool),
    // ---- cryoplant
    /// Comp start.
    CompStart(usize),
    /// Comp stop.
    CompStop(usize),
    /// Comp reset.
    CompReset(usize),
    /// Cryo priority.
    CryoPriority(CryoPriority),
    /// Dewar support.
    DewarSupport(bool),
    /// Switch purifier.
    SwitchPurifier,
    /// Regenerate cold box.
    RegenerateColdBox,
    /// Order helium.
    OrderHelium,
    // ---- tritium and waste
    /// Tritium supply.
    TritSupply(bool),
    /// ISS.
    Iss(bool),
    /// ADS.
    Ads(usize, bool),
    /// Isolate bed.
    IsolateBed(usize),
    /// Ship waste.
    ShipWaste,
    /// Tritium balance.
    TritBalance,
    // ---- isotopes
    /// Isotope auto.
    IsoAuto(bool),
    /// Isotope load.
    IsoLoad(usize, Product),
    /// Isotope unload.
    IsoUnload(usize),
    // ---- services
    /// Tower fans.
    TowerFans(usize, bool),
    /// Makeup.
    Makeup(bool),
    /// Biocide.
    Biocide(bool),
    /// Call brigade.
    CallBrigade,
    /// Sump pumps.
    SumpPumps(Area, bool),
    /// Flood barrier.
    FloodBarrier(Area, bool),
    // ---- HSN-1 spallation source
    /// Spallation source beam.
    SnsBeam(bool),
    /// Spallation source power.
    SnsPower(f64),
    /// Spallation source hall.
    SnsHall(bool),
    /// Spallation source shutter.
    SnsShutter(usize, bool),
    /// Spallation source target exchange.
    SnsTargetExchange,
    // ---- environment
    /// Take sample.
    TakeSample(SampleKind, usize),
    // ---- emergency control centre
    /// Declare.
    Declare(u8),
    /// Check.
    Check(crate::site::ecc::EccTask),
    /// Muster.
    Muster(usize),
    // ---- operations
    /// Plan job.
    PlanJob(usize),
    /// Release job.
    ReleaseJob(u32),
    /// Hold job.
    HoldJob(u32),
    /// Cancel job.
    CancelJob(u32),
    /// Handover.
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
    /// Acknowledge one alarm.
    AckAlarm(crate::control::alarms::AlarmTag),
    /// Acknowledge every alarm.
    AckAll,
    /// Note.
    Note(String),
    // ---- engineer
    /// SCADA restore.
    ScadaRestore(Desk),
    // ---- instructor
    /// Event.
    Event(SiteEvent),
    /// Cryo fault.
    CryoFault(CryoFault),
    /// Tritium fault.
    TritFault(TritFault),
    /// Isotope fault.
    IsoFault(IsoFault),
    /// Flywheel fail.
    FlywheelFail,
    /// Tower fail.
    TowerFail(usize),
    /// Pump fail.
    PumpFail(Area),
    /// Monitor fail.
    MonitorFail(usize),
    /// Site fire.
    SiteFire(SiteFireLoc),
    /// Spallation source fault.
    SnsFault(SnsFault),
    /// Clear site faults.
    ClearSiteFaults,
}

impl UtilCommand {
    /// Lowest role allowed to give this command.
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

    /// Whether the workstation asks for confirmation first.
    pub fn needs_confirm(&self) -> bool {
        use UtilCommand::{Ads, CompStop, Declare, Feeder, FlywheelService, IslandArm, OpenGrid, TritSupply};
        matches!(self, Feeder(_, false) | OpenGrid | IslandArm(false) | CompStop(_) | Declare(_) | FlywheelService(false) | TritSupply(false) | Ads(_, false))
    }

    /// Human-readable description.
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
