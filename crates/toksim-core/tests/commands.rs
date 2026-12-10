//! Every operator command of the tokamak, the collider and SBR-1, and every
//! instructor fault, given to a running plant: each is either carried out or
//! refused with a reason, and the plant stays finite afterwards.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use toksim_core::collider::{ColCommand, ColMalfunction, Collider};
use toksim_core::config::{FuelMode, resolve};
use toksim_core::engine::commands::{Hcd, ProgParam};
use toksim_core::engine::safety::{ProtFn, SurvTest};
use toksim_core::engine::{Command, Engine, Malfunction, Role};
use toksim_core::physics::radiation::Species;
use toksim_core::smr::{Smr, SmrCommand, SmrMalfunction};

fn tokamak_commands() -> Vec<Command> {
    use toksim_core::control::pcs::LoopTag;
    use toksim_core::control::pid::LoopMode;
    let mut v = vec![
        Command::Login(Role::Instructor),
        Command::TfEnergise,
        Command::SetAutoCycle(true),
        Command::DmsArm(true),
        Command::SetFuelMode(FuelMode::Mixed),
        Command::SetSeedSpecies(Species::Ne),
        Command::SetSeeding(true),
        Command::SetPfusControl(true),
        Command::SetRmp(true),
        Command::SetNtmControl(true),
        Command::SetSawControl(true),
        Command::SetDmsAuto(true),
        Command::SetDmsThreshold(0.8),
        Command::EcrhRho(0.4),
        Command::StartPulse,
        Command::AckAll,
        Command::AckAlarm("FW-FLOW-LO".into()),
        Command::Shelve { tag: "FW-FLOW-LO".into(), minutes: 5.0, reason: "sweep".into() },
        Command::Shelve { tag: "FW-FLOW-LO".into(), minutes: 5.0, reason: String::new() },
        Command::Unshelve("FW-FLOW-LO".into()),
        Command::ShiftNote("sweep".into()),
        Command::ProcedureStep("NOP-01".into(), 0, true),
        Command::ResetVentilation,
        Command::ResetTurbine,
        Command::SetReliability(2.0),
        Command::WorkRelease(1),
        Command::WorkHold(1),
        Command::WorkCancel(1),
        Command::SoftStop,
        Command::FastShutdown,
        Command::DmsFire,
        Command::ResetProtection,
        Command::VentVessel,
        Command::PumpDownVessel,
        Command::CompleteAllWork,
        Command::ClearMalfunctions,
        Command::TfDeenergise,
    ];
    for t in [LoopTag::Ip, LoopTag::Ne, LoopTag::Ft, LoopTag::Pfus, LoopTag::Qdiv] {
        v.extend([Command::LoopMode(t, LoopMode::Man), Command::LoopManOut(t, 0.5), Command::LoopGains(t, 0.1, 0.01), Command::LoopMode(t, LoopMode::Auto)]);
    }
    for h in [Hcd::Nbi, Hcd::Ecrh, Hcd::Icrh] {
        v.extend([
            Command::HcdEnable(h, true),
            Command::HcdManual(h, true),
            Command::HcdManualPower(h, 5.0),
            Command::HcdResetTrip(h),
            Command::HcdManual(h, false),
        ]);
    }
    for p in ProgParam::ALL {
        v.push(Command::SetProgram(p, 1.0));
        v.push(Command::SetProgram(p, f64::NAN));
    }
    for lp in 0..3 {
        v.extend([Command::PumpStop(lp, 0), Command::PumpStart(lp, 0), Command::LoopIsolate(lp, true), Command::LoopIsolate(lp, false)]);
    }
    for i in 0..2 {
        v.extend([Command::DieselStart(i), Command::DieselStop(i), Command::DsTrainStart(i), Command::DsTrainStop(i)]);
    }
    for s in SurvTest::ALL {
        v.push(Command::Surveillance(s));
    }
    for f in ProtFn::ALL {
        v.extend([Command::Bypass(f, true), Command::Bypass(f, false)]);
    }
    v
}

#[test]
fn every_tokamak_command_and_fault() {
    let mut e = Engine::new(resolve("compact-hts").unwrap(), 21, false);
    e.info.role = Role::Instructor;
    let (mut ok, mut refused) = (0, 0);
    for c in tokamak_commands() {
        match e.command(c) {
            Ok(_) => ok += 1,
            Err(r) => {
                assert!(!r.reason().is_empty());
                refused += 1;
            }
        }
        e.advance(3.0);
        assert!(e.v.ip.is_finite() && e.v.p_fus.is_finite());
    }
    assert!(ok > 40 && refused > 0, "ok {ok} refused {refused}");
    for m in Malfunction::ALL {
        let mut e = Engine::new(resolve("compact-hts").unwrap(), 5, false);
        e.info.role = Role::Instructor;
        let _ = e.command(Command::TfEnergise);
        e.advance(30.0);
        e.command(Command::InjectMalfunction(m)).unwrap();
        e.advance(20.0);
        assert!(e.v.ip.is_finite() && e.v.w_th.is_finite(), "{m:?}");
        e.command(Command::ClearMalfunctions).unwrap();
    }
    // an operator may not do instructor things
    let mut e = Engine::new(resolve("compact-hts").unwrap(), 1, false);
    e.info.role = Role::Operator;
    assert!(e.command(Command::InjectMalfunction(Malfunction::ALL[0])).is_err());
}

#[test]
fn every_collider_command_and_fault() {
    let mut c = Collider::new(4);
    let mut cmds = vec![
        ColCommand::Precycle,
        ColCommand::PowerAll(true),
        ColCommand::Rf(true),
        ColCommand::ArmLbds(true),
        ColCommand::AutoFill(true),
        ColCommand::SetFill(12, 1.1),
        ColCommand::Inject,
        ColCommand::StartRamp,
        ColCommand::StartSqueeze,
        ColCommand::SetBetaStar(0.6),
        ColCommand::Collide,
        ColCommand::DeclareStableBeams,
        ColCommand::OrbitFb(true),
        ColCommand::TuneFb(true),
        ColCommand::BlmFactor(1.2),
        ColCommand::Mask("VAC".into(), true),
        ColCommand::Mask("VAC".into(), false),
        ColCommand::AckAll,
        ColCommand::AckAlarm("HCR-POWER".into()),
        ColCommand::Shelve("HCR-POWER".into(), 5.0, "sweep".into()),
        ColCommand::ShiftNote("sweep".into()),
        ColCommand::Dump,
        ColCommand::AccessMode(true),
        ColCommand::Patrol,
        ColCommand::AccessMode(false),
        ColCommand::PowerSector(2, false),
        ColCommand::CryoRestart(2),
        ColCommand::RepairSector(2),
        ColCommand::ClearMalfunctions,
    ];
    for i in 0..4 {
        cmds.extend([
            ColCommand::ExpReady(i, true),
            ColCommand::ExpHv(i, true),
            ColCommand::ExpRun(i, true),
            ColCommand::ExpResync(i),
            ColCommand::ExpSolenoid(i, true),
            ColCommand::ExpAuto(i, true),
            ColCommand::ExpLevel(i, 1.0),
        ]);
    }
    for k in cmds {
        let _ = c.command(k, "sweep", Role::Instructor);
        for _ in 0..300 {
            c.step(true);
        }
        assert!(c.v.energy.is_finite() && c.v.stored_mj.is_finite());
    }
    for m in ColMalfunction::ALL {
        let mut c = Collider::new(8);
        c.command(ColCommand::Inject_(m), "sweep", Role::Instructor).unwrap();
        for _ in 0..1000 {
            c.step(true);
        }
        assert!(c.v.stored_mj.is_finite(), "{m:?}");
    }
}

#[test]
fn every_sbr1_command_and_fault() {
    use toksim_core::smr::{ModeSwitch, ValveMode};
    let mut s = Smr::new(6);
    let mut cmds = vec![
        SmrCommand::AnnTest,
        SmrCommand::AnnSilence,
        SmrCommand::AnnAck,
        SmrCommand::AnnReset,
        SmrCommand::RodSelect(3),
        SmrCommand::RodWithdraw,
        SmrCommand::RodInsert,
        SmrCommand::RodDriveIn(3),
        SmrCommand::RwmBypass(true),
        SmrCommand::RwmBypass(false),
        SmrCommand::SrmInsert(true),
        SmrCommand::IrmRange(0, 5),
        SmrCommand::OprmBypass(false),
        SmrCommand::FlowAuto(true),
        SmrCommand::FlowDemand(0.9),
        SmrCommand::FwAuto(true),
        SmrCommand::FwThreeElement(true),
        SmrCommand::LevelSetpoint(4.5),
        SmrCommand::CrdPump(true),
        SmrCommand::CrdMax(false),
        SmrCommand::Rwcu(true),
        SmrCommand::RwcuReject(0.0),
        SmrCommand::HeadVent(false),
        SmrCommand::PressureSetpoint(7.0),
        SmrCommand::TurbineLoad(50.0),
        SmrCommand::RcicAuto(true),
        SmrCommand::HpcfAuto(true),
        SmrCommand::AdsInhibit(true),
        SmrCommand::AdsInhibit(false),
        SmrCommand::DwCoolers(true),
        SmrCommand::RbVent(true),
        SmrCommand::FpCrosstie(false),
        SmrCommand::EccsReset,
        SmrCommand::ShiftNote("sweep".into()),
        SmrCommand::Bypass("APRM-HI".into(), false),
        SmrCommand::TurbineTrip,
        SmrCommand::ManualScram,
        SmrCommand::Mode(ModeSwitch::Shutdown),
        SmrCommand::ScramReset,
        SmrCommand::Cooldown(Some(50.0)),
        SmrCommand::Cooldown(None),
        SmrCommand::Rcic(true),
        SmrCommand::RcicReset,
        SmrCommand::Hpcf(true),
        SmrCommand::CoreSpray(true),
        SmrCommand::Fcvs(true),
        SmrCommand::FcvsLine(true),
        SmrCommand::FcvsManual,
        SmrCommand::LoadShed(true),
        SmrCommand::Ari,
        SmrCommand::OutageStart,
        SmrCommand::OutageAdvance,
        SmrCommand::OutageSkip,
        SmrCommand::AdvanceFuel(10.0),
        SmrCommand::ClearMalfunctions,
    ];
    for i in 0..2 {
        cmds.extend([
            SmrCommand::RecircPump(i, true),
            SmrCommand::RecircReset(i),
            SmrCommand::RecircSpeed(i, 0.8),
            SmrCommand::FwPump(i, true),
            SmrCommand::FwReset(i),
            SmrCommand::Msiv(i, true),
            SmrCommand::RhrPump(i, true),
            SmrCommand::Slc(i, true),
            SmrCommand::EdgStart(i),
            SmrCommand::EdgStop(i),
        ]);
    }
    cmds.extend([
        SmrCommand::Srv(1, ValveMode::Open),
        SmrCommand::Srv(1, ValveMode::Auto),
        SmrCommand::FwManual(0.5),
        SmrCommand::TurbineLatch,
        SmrCommand::GeneratorSync,
    ]);
    let (mut ok, mut refused) = (0, 0);
    for k in cmds {
        match s.command(k, "sweep", Role::Instructor) {
            Ok(_) => ok += 1,
            Err(_) => refused += 1,
        }
        for _ in 0..300 {
            s.step(true);
        }
        assert!(s.v.p.is_finite() && s.v.level.is_finite() && s.v.n.is_finite());
    }
    assert!(ok > 40, "ok {ok} refused {refused}");
    for m in SmrMalfunction::ALL {
        let mut s = Smr::new(9);
        s.command(SmrCommand::Inject(m), "sweep", Role::Instructor).unwrap();
        for _ in 0..2000 {
            s.step(true);
        }
        assert!(s.v.p.is_finite() && s.v.n.is_finite(), "{m:?}");
    }
}
