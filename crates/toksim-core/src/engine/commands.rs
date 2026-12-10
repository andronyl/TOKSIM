//! Operator and instructor commands with role-based permissions and an audit trail.
use serde::{Deserialize, Serialize};

use super::info::Role;
use super::safety::{Malfunction, ProtFn};
use super::{Engine, Phase};
use crate::Severity;
use crate::config::FuelMode;
use crate::control::pcs::LoopTag;
use crate::control::pid::LoopMode;
use crate::physics::radiation::Species;
use crate::plant::confinement::TrainState;
use crate::plant::cooling::PumpState;
use crate::plant::electrical::DieselState;
use crate::plant::magnets::TfState;
use crate::plant::maintenance::{WoState, WorkCondition, WorkTarget};

/// A heating and current drive system.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Hcd {
    /// Neutral beam injection.
    Nbi,
    /// Electron cyclotron heating.
    Ecrh,
    /// Ion cyclotron heating.
    Icrh,
}

/// A parameter of the pulse programme.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ProgParam {
    /// Ip flattop.
    IpFlattop,
    /// Ip ramp rate.
    IpRampRate,
    /// Ip rampdown rate.
    IpRampdownRate,
    /// Flattop.
    Flattop,
    /// Density Greenwald fraction.
    DensityFg,
    /// Tritium frac.
    TritiumFrac,
    /// NBI power \[MW\].
    Nbi,
    /// ECRH power \[MW\].
    Ecrh,
    /// ICRH power \[MW\].
    Icrh,
    /// ECRH deposition radius.
    EcrhRho,
    /// Heating at.
    HeatingAt,
    /// Q div target.
    QDivTarget,
    /// Fusion power target.
    PfusTarget,
}

impl ProgParam {
    /// Every variant, in display order.
    pub const ALL: [ProgParam; 13] = [
        ProgParam::IpFlattop,
        ProgParam::IpRampRate,
        ProgParam::IpRampdownRate,
        ProgParam::Flattop,
        ProgParam::DensityFg,
        ProgParam::TritiumFrac,
        ProgParam::Nbi,
        ProgParam::Ecrh,
        ProgParam::Icrh,
        ProgParam::EcrhRho,
        ProgParam::HeatingAt,
        ProgParam::QDivTarget,
        ProgParam::PfusTarget,
    ];
    /// (label, unit, min, max, step)
    pub fn meta(self) -> (&'static str, &'static str, f64, f64, f64) {
        match self {
            ProgParam::IpFlattop => ("Flat-top plasma current", "MA", 0.5, 30.0, 0.1),
            ProgParam::IpRampRate => ("Current ramp-up rate", "MA/s", 0.05, 5.0, 0.05),
            ProgParam::IpRampdownRate => ("Current ramp-down rate", "MA/s", 0.05, 5.0, 0.05),
            ProgParam::Flattop => ("Flat-top duration", "s", 1.0, 36000.0, 10.0),
            ProgParam::DensityFg => ("Density (Greenwald fraction)", "-", 0.2, 1.2, 0.01),
            ProgParam::TritiumFrac => ("Tritium fraction", "-", 0.0, 1.0, 0.05),
            ProgParam::Nbi => ("NBI power request", "MW", 0.0, 200.0, 1.0),
            ProgParam::Ecrh => ("ECRH power request", "MW", 0.0, 200.0, 1.0),
            ProgParam::Icrh => ("ICRH power request", "MW", 0.0, 200.0, 1.0),
            ProgParam::EcrhRho => ("ECRH deposition rho", "-", 0.0, 0.9, 0.01),
            ProgParam::HeatingAt => ("Heating start (fraction of Ip)", "-", 0.1, 1.0, 0.05),
            ProgParam::QDivTarget => ("Divertor heat flux setpoint", "MW/m2", 1.0, 30.0, 0.5),
            ProgParam::PfusTarget => ("Fusion power setpoint", "MW", 1.0, 5000.0, 10.0),
        }
    }
}

/// An operator command to the tokamak.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Command {
    // sessions
    /// Login.
    Login(Role),
    // plant operation
    /// TF energise.
    TfEnergise,
    /// TF deenergise.
    TfDeenergise,
    /// Start pulse.
    StartPulse,
    /// Soft stop.
    SoftStop,
    /// Fast shutdown.
    FastShutdown,
    /// DMS fire.
    DmsFire,
    /// DMS arm.
    DmsArm(bool),
    /// Set auto cycle.
    SetAutoCycle(bool),
    /// Reset protection.
    ResetProtection,
    // alarms
    /// Acknowledge one alarm.
    AckAlarm(crate::control::alarms::AlarmTag),
    /// Acknowledge every alarm.
    AckAll,
    /// Shelve an alarm (supervisor).
    Shelve {
        /// The alarm.
        tag: crate::control::alarms::AlarmTag,
        /// For how long \[min\]; 0 shelves until unshelved.
        minutes: f64,
        /// Why (required).
        reason: String,
    },
    /// Return a shelved alarm to service.
    Unshelve(crate::control::alarms::AlarmTag),
    /// pulse programme and PCS
    SetProgram(ProgParam, f64),
    /// Set fuel mode.
    SetFuelMode(FuelMode),
    /// Set seed species.
    SetSeedSpecies(Species),
    /// Set seeding.
    SetSeeding(bool),
    /// Set fusion power control.
    SetPfusControl(bool),
    /// Set rmp.
    SetRmp(bool),
    /// Loop mode.
    LoopMode(LoopTag, LoopMode),
    /// Loop gains.
    LoopGains(LoopTag, f64, f64),
    /// Loop manual out.
    LoopManOut(LoopTag, f64),
    /// Set NTM control.
    SetNtmControl(bool),
    /// Set saw control.
    SetSawControl(bool),
    /// Set DMS auto.
    SetDmsAuto(bool),
    /// Set DMS threshold.
    SetDmsThreshold(f64),
    // heating
    /// H&CD enable.
    HcdEnable(Hcd, bool),
    /// H&CD manual.
    HcdManual(Hcd, bool),
    /// H&CD manual power.
    HcdManualPower(Hcd, f64),
    /// H&CD reset trip.
    HcdResetTrip(Hcd),
    /// ECRH deposition radius.
    EcrhRho(f64),
    /// cooling, electrical, confinement
    PumpStart(usize, usize),
    /// Pump stop.
    PumpStop(usize, usize),
    /// Loop isolate.
    LoopIsolate(usize, bool),
    /// Diesel start.
    DieselStart(usize),
    /// Diesel stop.
    DieselStop(usize),
    /// Detritiation train start.
    DsTrainStart(usize),
    /// Detritiation train stop.
    DsTrainStop(usize),
    /// Reset ventilation.
    ResetVentilation,
    /// Reset turbine.
    ResetTurbine,
    // vacuum
    /// Vent vessel.
    VentVessel,
    /// Pump down vessel.
    PumpDownVessel,
    // work management
    /// Work release.
    WorkRelease(u32),
    /// Work hold.
    WorkHold(u32),
    /// Work cancel.
    WorkCancel(u32),
    /// Surveillance.
    Surveillance(crate::engine::safety::SurvTest),
    // engineering
    /// Bypass.
    Bypass(ProtFn, bool),
    // information
    /// Shift note.
    ShiftNote(String),
    /// Procedure step.
    ProcedureStep(String, usize, bool),
    // instructor
    /// Inject malfunction.
    InjectMalfunction(Malfunction),
    /// Clear malfunctions.
    ClearMalfunctions,
    /// Set reliability.
    SetReliability(f64),
    /// Complete all work.
    CompleteAllWork,
}

impl Command {
    /// Minimum role required.
    pub fn required_role(&self) -> Role {
        use Command::{
            Bypass, ClearMalfunctions, CompleteAllWork, DmsArm, InjectMalfunction, Login, LoopGains, PumpDownVessel, SetDmsThreshold, SetFuelMode,
            SetPfusControl, SetProgram, SetReliability, SetRmp, SetSeedSpecies, SetSeeding, Shelve, Unshelve, VentVessel, WorkCancel, WorkHold, WorkRelease,
        };
        match self {
            Login(_) => Role::Operator,
            Shelve { .. } | Unshelve(_) | WorkRelease(_) | WorkHold(_) | WorkCancel(_) | VentVessel | PumpDownVessel => Role::Supervisor,
            SetProgram(..) | SetFuelMode(_) | SetSeedSpecies(_) | SetSeeding(_) | SetPfusControl(_) | SetRmp(_) => Role::Supervisor,
            LoopGains(..) | Bypass(..) | SetDmsThreshold(_) | DmsArm(_) => Role::Engineer,
            InjectMalfunction(_) | ClearMalfunctions | SetReliability(_) | CompleteAllWork => Role::Instructor,
            _ => Role::Operator,
        }
    }
}

impl Engine {
    /// Execute a command.  Ok(message) on success, Err(reason) when refused.
    pub fn command(&mut self, cmd: Command) -> Result<String, crate::error::Refused> {
        let need = cmd.required_role();
        if self.info.role.rank() < need.rank() {
            let msg = format!("{:?} refused: requires {} (logged in as {})", cmd, need.label(), self.info.role.label());
            self.log.add(self.t, Severity::Warn, "ACCESS", msg.clone());
            return Err(msg.into());
        }
        let desc = format!("{cmd:?}");
        let r = self.exec(cmd);
        match &r {
            Ok(m) => {
                if !matches!(desc.as_str(), "AckAll") && !desc.starts_with("AckAlarm") {
                    self.info.audit(self.t, if m.is_empty() { desc.clone() } else { format!("{desc}: {m}") });
                }
            }
            Err(e) => {
                self.log.add(self.t, Severity::Warn, "SEQUENCER", e.clone());
                self.info.audit(self.t, format!("{desc} REFUSED: {e}"));
            }
        }
        r
    }

    fn exec(&mut self, cmd: Command) -> Result<String, crate::error::Refused> {
        use Command::{
            AckAlarm, AckAll, Bypass, ClearMalfunctions, CompleteAllWork, DieselStart, DieselStop, DmsArm, DmsFire, DsTrainStart, DsTrainStop, EcrhRho,
            FastShutdown, HcdEnable, HcdManual, HcdManualPower, HcdResetTrip, InjectMalfunction, Login, LoopGains, LoopIsolate, LoopManOut, LoopMode,
            ProcedureStep, PumpDownVessel, PumpStart, PumpStop, ResetProtection, ResetTurbine, ResetVentilation, SetAutoCycle, SetDmsAuto, SetDmsThreshold,
            SetFuelMode, SetNtmControl, SetPfusControl, SetProgram, SetReliability, SetRmp, SetSawControl, SetSeedSpecies, SetSeeding, Shelve, ShiftNote,
            SoftStop, StartPulse, Surveillance, TfDeenergise, TfEnergise, Unshelve, VentVessel, WorkCancel, WorkHold, WorkRelease,
        };
        let t = self.t;
        match cmd {
            Login(role) => {
                self.info.role = role;
                self.info.user = role.default_user().into();
                self.log.add(t, Severity::Info, "ACCESS", format!("{} logged in as {}", self.info.user, role.label()));
                Ok(String::new())
            }
            TfEnergise => {
                if !self.elec.class4 {
                    return Err("TF energise refused: class IV power not available".into());
                }
                if !self.mag.coil_ok {
                    return Err("TF energise refused: TF coil damaged".into());
                }
                if !self.cryostat.vacuum_ok() {
                    return Err("TF energise refused: cryostat vacuum not established".into());
                }
                if self.mag.energise() {
                    self.log.add(t, Severity::Info, "MAGNETS", "TF energisation started");
                    self.info.pa(crate::control::alarms::Priority::Low, "Toroidal field coils energising.");
                    Ok(String::new())
                } else {
                    Err(format!("TF energise refused in state {}", self.mag.tf_state.label()).into())
                }
            }
            TfDeenergise => {
                if self.phase.in_pulse() {
                    return Err("TF ramp-down refused: pulse in progress".into());
                }
                if self.mag.deenergise() {
                    self.log.add(t, Severity::Info, "MAGNETS", "TF de-energisation started");
                    Ok(String::new())
                } else {
                    Err("TF already de-energised".into())
                }
            }
            StartPulse => self.start_pulse().map(|()| String::new()),
            SoftStop => self.soft_stop("operator request").map(|()| String::new()),
            FastShutdown => self.fast_shutdown("operator request").map(|()| String::new()),
            DmsFire => {
                if self.plasma.as_ref().is_some_and(|p| p.alive && p.disrupt.is_none()) {
                    self.pcs.dms_fired = true;
                    self.log.add(t, Severity::Alarm, "DMS", "disruption mitigation system fired (manual)");
                    self.info.soe(t, "DMS-FIRE", "manual DMS fire", true);
                    Ok(String::new())
                } else {
                    Err("DMS fire refused: no plasma".into())
                }
            }
            DmsArm(on) => {
                self.pcs.dms_armed = on;
                self.log.add(t, Severity::Info, "DMS", if on { "DMS armed" } else { "DMS disarmed" });
                Ok(String::new())
            }
            SetAutoCycle(on) => {
                self.auto_cycle = on;
                self.log.add(t, Severity::Info, "SEQUENCER", format!("automatic pulse cycling {}", if on { "ON" } else { "OFF" }));
                Ok(String::new())
            }
            ResetProtection => {
                if self.plasma_alive() {
                    return Err("protection reset refused: plasma present".into());
                }
                self.protection.trip_latched = false;
                self.protection.first_out = None;
                self.info.reset_first_out();
                self.log.add(t, Severity::Info, "PROTECTION", "protection trip reset, first-out cleared");
                Ok(String::new())
            }
            AckAlarm(tag) => {
                self.alarms.ack(&tag);
                Ok(String::new())
            }
            AckAll => {
                self.alarms.ack_all();
                Ok(String::new())
            }
            Shelve { tag, minutes, reason } => {
                if reason.trim().is_empty() {
                    return Err("shelving requires a reason".into());
                }
                let until = if minutes > 0.0 { t + minutes * 60.0 } else { 0.0 };
                self.alarms.shelve(&tag, true, until, &reason, t, &mut self.log);
                Ok(String::new())
            }
            Unshelve(tag) => {
                self.alarms.shelve(&tag, false, 0.0, "", t, &mut self.log);
                Ok(String::new())
            }
            SetProgram(p, v) => {
                let (label, unit, lo, hi, _) = p.meta();
                if !v.is_finite() || v < lo || v > hi {
                    return Err(format!("{label}: {v} outside {lo}..{hi} {unit}").into());
                }
                let pu = &mut self.cfg.pulse;
                match p {
                    ProgParam::IpFlattop => {
                        if v > self.cfg.machine.ip_max {
                            return Err(format!("flat-top current above machine limit {:.1} MA", self.cfg.machine.ip_max).into());
                        }
                        if v <= pu.ip_breakdown {
                            return Err("flat-top current must exceed the breakdown current".into());
                        }
                        pu.ip_flattop = v;
                    }
                    ProgParam::IpRampRate => pu.ip_ramp_rate = v,
                    ProgParam::IpRampdownRate => pu.ip_rampdown_rate = v,
                    ProgParam::Flattop => pu.flattop = v,
                    ProgParam::DensityFg => pu.density_fg = v,
                    ProgParam::TritiumFrac => {
                        pu.tritium_frac = v;
                        self.refs.ft = v;
                    }
                    ProgParam::Nbi => pu.nbi = v,
                    ProgParam::Ecrh => pu.ecrh = v,
                    ProgParam::Icrh => pu.icrh = v,
                    ProgParam::EcrhRho => {
                        pu.ecrh_rho = v;
                        self.ecrh.rho_target = v;
                    }
                    ProgParam::HeatingAt => pu.heating_at = v,
                    ProgParam::QDivTarget => {
                        pu.q_div_target = v;
                        self.refs.q_div = v;
                    }
                    ProgParam::PfusTarget => {
                        pu.pfus_target = v;
                        self.refs.pfus = v;
                    }
                }
                self.log.add(t, Severity::Info, "PCS", format!("programme: {label} = {v} {unit}"));
                Ok(String::new())
            }
            SetFuelMode(m) => {
                self.cfg.pulse.fuel_mode = m;
                Ok(String::new())
            }
            SetSeedSpecies(s) => {
                if !crate::physics::radiation::SEED_SPECIES.contains(&s) {
                    return Err(format!("{} is not a seeding species", s.name()).into());
                }
                self.cfg.pulse.seed_species = s;
                self.fuel.seed_species = s;
                self.log.add(t, Severity::Info, "PCS", format!("seed impurity species set to {}", s.name()));
                Ok(String::new())
            }
            SetSeeding(on) => {
                self.cfg.pulse.seeding = on;
                if !on {
                    self.pcs.get_mut(LoopTag::Qdiv).active = false;
                } else if self.phase == Phase::FlatTop {
                    self.pcs.get_mut(LoopTag::Qdiv).active = true;
                }
                Ok(String::new())
            }
            SetPfusControl(on) => {
                self.cfg.pulse.pfus_control = on;
                let ft = self.phase == Phase::FlatTop;
                self.pcs.get_mut(LoopTag::Pfus).active = on && ft;
                Ok(String::new())
            }
            SetRmp(on) => {
                self.cfg.pulse.rmp = on;
                Ok(String::new())
            }
            LoopMode(tag, m) => {
                self.pcs.get_mut(tag).set_mode(m);
                self.log.add(t, Severity::Info, "PCS", format!("loop {:?} -> {}", tag, m.label()));
                Ok(String::new())
            }
            LoopGains(tag, kp, ki) => {
                if !(kp.is_finite() && ki.is_finite() && kp >= 0.0 && ki >= 0.0) {
                    return Err("gains must be finite and non-negative".into());
                }
                let l = self.pcs.get_mut(tag);
                let old = (l.kp, l.ki);
                l.kp = kp;
                l.ki = ki;
                Ok(format!("{tag:?} kp {:.4} -> {kp:.4}, ki {:.4} -> {ki:.4}", old.0, old.1))
            }
            LoopManOut(tag, v) => {
                let l = self.pcs.get_mut(tag);
                l.man_out = v.clamp(l.out_min, l.out_max);
                Ok(String::new())
            }
            SetNtmControl(on) => {
                self.pcs.ntm_control = on;
                Ok(String::new())
            }
            SetSawControl(on) => {
                self.pcs.saw_control = on;
                Ok(String::new())
            }
            SetDmsAuto(on) => {
                self.pcs.dms_auto = on;
                Ok(String::new())
            }
            SetDmsThreshold(v) => {
                self.pcs.dms_threshold = v.clamp(0.3, 1.0);
                Ok(String::new())
            }
            HcdEnable(h, on) => {
                self.hcd_mut(h).enabled = on;
                Ok(String::new())
            }
            HcdManual(h, on) => {
                self.hcd_mut(h).manual = on;
                Ok(String::new())
            }
            HcdManualPower(h, p) => {
                let s = self.hcd_mut(h);
                s.p_manual = p.clamp(0.0, s.p_max);
                Ok(String::new())
            }
            HcdResetTrip(h) => {
                let s = self.hcd_mut(h);
                if s.state == crate::plant::heating::HcdState::Tripped {
                    s.trip_timer = 0.0;
                    let n = s.name.clone();
                    self.log.add(t, Severity::Info, "H&CD", format!("{n} trip reset by operator"));
                    Ok(String::new())
                } else {
                    Err("system not tripped".into())
                }
            }
            EcrhRho(v) => {
                self.ecrh.rho_target = v.clamp(0.0, 0.9);
                Ok(String::new())
            }
            PumpStart(lp, i) => {
                let bus4 = self.elec.class4;
                let ess = self.elec.class3[0] || self.elec.class3[1];
                let l = self.loop_mut(lp);
                let Some(p) = l.pumps.get_mut(i) else { return Err("no such pump".into()) };
                match p.state {
                    PumpState::Failed => Err(format!("{} is failed - work order required", p.tag).into()),
                    PumpState::TaggedOut => Err(format!("{} is tagged out", p.tag).into()),
                    PumpState::Running => Err(format!("{} already running", p.tag).into()),
                    _ => {
                        let powered = if p.essential { bus4 || ess } else { bus4 };
                        if !powered {
                            return Err(format!("{} start refused: no supply", p.tag).into());
                        }
                        p.state = PumpState::Running;
                        let tag = p.tag.clone();
                        self.log.add(t, Severity::Info, "COOLING", format!("{tag} started"));
                        Ok(String::new())
                    }
                }
            }
            PumpStop(lp, i) => {
                if self.plasma_alive() {
                    return Err("pump stop refused: plasma present (protection interlock)".into());
                }
                let l = self.loop_mut(lp);
                let Some(p) = l.pumps.get_mut(i) else { return Err("no such pump".into()) };
                if p.state == PumpState::Running {
                    p.state = PumpState::Stopped;
                    let tag = p.tag.clone();
                    self.log.add(t, Severity::Info, "COOLING", format!("{tag} stopped"));
                    Ok(String::new())
                } else {
                    Err("pump not running".into())
                }
            }
            LoopIsolate(lp, on) => {
                if on && self.plasma_alive() {
                    return Err("loop isolation refused with plasma present".into());
                }
                let l = self.loop_mut(lp);
                l.isolated = on;
                let n = l.name.clone();
                self.log.add(t, Severity::Warn, "COOLING", format!("{n} {}", if on { "ISOLATED" } else { "isolation valves opened" }));
                Ok(String::new())
            }
            DieselStart(i) => {
                let d = self.elec.diesels.get_mut(i).ok_or("no such diesel")?;
                match d.state {
                    DieselState::Standby => {
                        d.state = DieselState::Starting;
                        d.timer = 12.0;
                        Ok(String::new())
                    }
                    DieselState::Failed => Err(format!("{} failed - work order required", d.tag).into()),
                    _ => Err(format!("{} is {}", d.tag, d.state.label()).into()),
                }
            }
            DieselStop(i) => {
                if !self.elec.class4 {
                    return Err("diesel stop refused: class IV not available".into());
                }
                let d = self.elec.diesels.get_mut(i).ok_or("no such diesel")?;
                if d.state == DieselState::Running {
                    d.state = DieselState::Standby;
                    Ok(String::new())
                } else {
                    Err("diesel not running".into())
                }
            }
            DsTrainStart(i) => {
                if i > 1 {
                    return Err("no such train".into());
                }
                if !self.elec.class3[i] {
                    return Err("detritiation train start refused: no supply".into());
                }
                match self.conf.ds_trains[i] {
                    TrainState::Standby => {
                        if self.conf.ds_fail_to_start[i] {
                            self.conf.ds_trains[i] = TrainState::Failed;
                            let c = if i == 0 { crate::plant::reliability::Comp::DetritiationA } else { crate::plant::reliability::Comp::DetritiationB };
                            self.apply_failure(c, Some("failed to start on manual demand"));
                            Err("detritiation train failed to start".into())
                        } else {
                            self.conf.ds_trains[i] = TrainState::Running;
                            Ok(String::new())
                        }
                    }
                    s => Err(format!("train is {}", s.label()).into()),
                }
            }
            DsTrainStop(i) => {
                if i > 1 {
                    return Err("no such train".into());
                }
                if self.conf.zones.iter().any(|z| z.dac() > 0.5) {
                    return Err("stop refused: airborne tritium above 0.5 DAC".into());
                }
                if self.conf.ds_trains[i] == TrainState::Running {
                    self.conf.ds_trains[i] = TrainState::Standby;
                    Ok(String::new())
                } else {
                    Err("train not running".into())
                }
            }
            ResetVentilation => {
                if self.conf.zones.iter().any(|z| z.dac() >= 0.2) {
                    return Err("normal ventilation restart refused: airborne tritium above 0.2 DAC".into());
                }
                self.conf.reset_ventilation();
                self.log.add(t, Severity::Info, "CONFINEMENT", "normal ventilation restored");
                Ok(String::new())
            }
            ResetTurbine => {
                self.pht.reset_turbine();
                self.elec.reset_diesels();
                Ok(String::new())
            }
            VentVessel => {
                if self.plasma_alive() || self.phase.in_pulse() {
                    return Err("venting refused: pulse in progress".into());
                }
                if self.mag.tf_state != TfState::DeEnergised {
                    return Err("venting refused: TF coils must be de-energised".into());
                }
                if self.vessel.vented {
                    return Err("vessel already vented".into());
                }
                self.vessel.vented = true;
                self.log.add(t, Severity::Warn, "VACUUM", "vacuum vessel venting to atmosphere (dry nitrogen) for maintenance");
                self.info.shift_auto(t, "Vacuum vessel vented for maintenance");
                Ok(String::new())
            }
            PumpDownVessel => {
                if !self.vessel.vented {
                    return Err("vessel is not vented".into());
                }
                if self.work.open().any(|w| w.condition == WorkCondition::VesselVented && w.state != WoState::Cancelled) {
                    return Err("pump-down refused: in-vessel work orders still open".into());
                }
                let id = self.work.create(t, "Vacuum vessel pump-down, leak test and bake-out".into(), WorkTarget::PumpDown, WorkCondition::TfOff, 72.0, 1);
                if let Some(o) = self.work.get_mut(id) {
                    o.state = WoState::Released;
                }
                self.vessel.vented = false;
                self.vessel.p_gas = 1.0e3;
                self.vessel.water_mass = 0.0;
                self.vessel.h2_mass = 0.0;
                self.vessel.air_in = 0.0;
                self.vessel.rupture_disk_open = false;
                self.vessel.tank_mass = 0.0;
                self.x.t_vessel_atm = 0.0;
                Ok(format!("pump-down started (WO-{id:06})"))
            }
            WorkRelease(id) => {
                let o = self.work.get_mut(id).ok_or("no such work order")?;
                if o.state == WoState::Open {
                    o.state = WoState::Released;
                    o.isolation = true;
                    let s = format!("{} released for work ({}), isolation applied", o.tag(), o.title);
                    self.log.add(t, Severity::Info, "MAINTENANCE", s);
                    Ok(String::new())
                } else {
                    Err(format!("work order is {}", o.state.label()).into())
                }
            }
            WorkHold(id) => {
                let o = self.work.get_mut(id).ok_or("no such work order")?;
                if matches!(o.state, WoState::Released | WoState::InProgress) {
                    o.state = WoState::Open;
                    o.isolation = false;
                    Ok(String::new())
                } else {
                    Err(format!("work order is {}", o.state.label()).into())
                }
            }
            WorkCancel(id) => {
                let o = self.work.get_mut(id).ok_or("no such work order")?;
                if matches!(o.state, WoState::Completed | WoState::Cancelled) {
                    Err("work order already closed".into())
                } else {
                    o.state = WoState::Cancelled;
                    o.isolation = false;
                    Ok(String::new())
                }
            }
            Surveillance(which) => self.surveillance(which).map(|(n, ok)| format!("{n}: {}", if ok { "SAT" } else { "UNSAT" })),
            Bypass(f, on) => {
                let (tag, what, _, bypassable) = f.data();
                if on && !bypassable {
                    return Err(format!("{tag} cannot be bypassed").into());
                }
                self.protection.bypass.insert(f, on);
                self.log.add(t, Severity::Warn, "PROTECTION", format!("{tag} ({what}) {}", if on { "BYPASSED" } else { "bypass removed" }));
                Ok(String::new())
            }
            ShiftNote(text) => {
                if text.trim().is_empty() {
                    return Err("empty log entry".into());
                }
                self.info.shift_note(t, text);
                Ok(String::new())
            }
            ProcedureStep(id, step, done) => {
                let p = self.info.procedures.entry(id.clone()).or_insert_with(|| super::info::ProcedureProgress { started: t, ..Default::default() });
                if done {
                    p.done.insert(step);
                } else {
                    p.done.remove(&step);
                }
                self.info.shift_auto(t, format!("{id} step {} {}", step + 1, if done { "signed off" } else { "sign-off withdrawn" }));
                Ok(String::new())
            }
            InjectMalfunction(m) => {
                self.inject_malfunction(m);
                Ok(m.description().into())
            }
            ClearMalfunctions => {
                self.clear_malfunctions();
                Ok(String::new())
            }
            SetReliability(x) => {
                self.rel.multiplier = x.clamp(0.0, 100.0);
                self.rel.enabled = x > 0.0;
                Ok(String::new())
            }
            CompleteAllWork => {
                self.complete_all_work();
                Ok(String::new())
            }
        }
    }

    fn hcd_mut(&mut self, h: Hcd) -> &mut crate::plant::heating::HeatingSystem {
        match h {
            Hcd::Nbi => &mut self.nbi.sys,
            Hcd::Ecrh => &mut self.ecrh.sys,
            Hcd::Icrh => &mut self.icrh.sys,
        }
    }
}
