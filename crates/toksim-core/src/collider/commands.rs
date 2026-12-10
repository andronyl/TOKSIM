//! Collider control-room and experiment commands, and instructor malfunctions.
use serde::{Deserialize, Serialize};

use super::{BIS_INPUTS, BeamMode, Collider, Daq, E_INJ, Hv, SectorState, Severity};
use crate::engine::info::Role;

/// An operator command to the collider.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ColCommand {
    /// Precycle.
    Precycle,
    /// Power sector.
    PowerSector(usize, bool),
    /// Switch off all main circuits.
    PowerAll(bool),
    /// Cryo restart.
    CryoRestart(usize),
    /// RF.
    Rf(bool),
    /// Arm beam dump.
    ArmLbds(bool),
    /// start injection (sequencer injects trains until the filling scheme is complete)
    Inject,
    /// Auto fill.
    AutoFill(bool),
    /// Set fill.
    SetFill(u32, f64),
    /// Start ramp.
    StartRamp,
    /// Start squeeze.
    StartSqueeze,
    /// Set beta star.
    SetBetaStar(f64),
    /// Collide.
    Collide,
    /// Declare stable beams.
    DeclareStableBeams,
    /// Dump beams.
    Dump,
    /// Orbit fb.
    OrbitFb(bool),
    /// Tune fb.
    TuneFb(bool),
    /// BLM factor.
    BlmFactor(f64),
    /// Mask.
    Mask(String, bool),
    /// Tunnel to access mode.
    AccessMode(bool),
    /// Patrol.
    Patrol,
    /// Repair sector.
    RepairSector(usize),
    /// Experiment HV.
    ExpHv(usize, bool),
    /// Experiment run.
    ExpRun(usize, bool),
    /// Experiment resync.
    ExpResync(usize),
    /// Experiment solenoid.
    ExpSolenoid(usize, bool),
    /// Experiment ready.
    ExpReady(usize, bool),
    /// Experiment auto.
    ExpAuto(usize, bool),
    /// Experiment level.
    ExpLevel(usize, f64),
    /// Acknowledge one alarm.
    AckAlarm(crate::control::alarms::AlarmTag),
    /// Acknowledge every alarm.
    AckAll,
    /// Shelve.
    Shelve(String, f64, String),
    /// Shift note.
    ShiftNote(String),
    /// Insert a fault (instructor).
    Inject_(ColMalfunction),
    /// Clear malfunctions.
    ClearMalfunctions,
}

/// A collider fault the instructor can insert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ColMalfunction {
    /// UFO storm.
    UfoStorm,
    /// Training quench.
    TrainingQuench,
    /// QPS fail.
    QpsFail,
    /// Bad splice.
    BadSplice,
    /// RF trip.
    RfTrip,
    /// Cryo trip.
    CryoTrip,
    /// Vacuum leak.
    VacuumLeak,
    /// Kicker erratic.
    KickerErratic,
    /// TCDQ absorber mispositioned.
    TcdqMispositioned,
    /// Dump fail.
    DumpFail,
    /// Orbit drift.
    OrbitDrift,
    /// Collimator fault.
    CollimatorFault,
    /// Access breach.
    AccessBreach,
    /// Detector HV trip.
    DetectorHvTrip,
    /// Solenoid quench.
    SolenoidQuench,
    /// DAQ fault.
    DaqFault,
    /// Injector fault.
    InjectorFault,
    /// Power cut.
    PowerCut,
}

impl ColMalfunction {
    /// Every variant, in display order.
    pub const ALL: [ColMalfunction; 18] = [
        ColMalfunction::UfoStorm,
        ColMalfunction::TrainingQuench,
        ColMalfunction::QpsFail,
        ColMalfunction::BadSplice,
        ColMalfunction::RfTrip,
        ColMalfunction::CryoTrip,
        ColMalfunction::VacuumLeak,
        ColMalfunction::KickerErratic,
        ColMalfunction::TcdqMispositioned,
        ColMalfunction::DumpFail,
        ColMalfunction::OrbitDrift,
        ColMalfunction::CollimatorFault,
        ColMalfunction::AccessBreach,
        ColMalfunction::DetectorHvTrip,
        ColMalfunction::SolenoidQuench,
        ColMalfunction::DaqFault,
        ColMalfunction::InjectorFault,
        ColMalfunction::PowerCut,
    ];
    fn meta(self) -> (&'static str, &'static str, &'static str) {
        use ColMalfunction::{
            AccessBreach, BadSplice, CollimatorFault, CryoTrip, DaqFault, DetectorHvTrip, DumpFail, InjectorFault, KickerErratic, OrbitDrift, PowerCut,
            QpsFail, RfTrip, SolenoidQuench, TcdqMispositioned, TrainingQuench, UfoStorm, VacuumLeak,
        };
        match self {
            UfoStorm => ("hcr_ufo", "BEAM", "UFO storm: frequent dust-grain loss spikes"),
            TrainingQuench => ("hcr_quench", "MAGNETS", "training quench during the next ramp"),
            QpsFail => ("hcr_qps", "MAGNETS", "quench protection fails to detect the next quench"),
            BadSplice => ("hcr_splice", "MAGNETS", "high-resistance busbar splice in S34 (burns through above 60 % current)"),
            RfTrip => ("hcr_rf", "RF", "RF cavity trip"),
            CryoTrip => ("hcr_cryo", "CRYO", "cryoplant trip in S78"),
            VacuumLeak => ("hcr_vacuum", "VACUUM", "beam vacuum leak in S67"),
            KickerErratic => ("hcr_erratic", "LBDS", "dump kicker erratic: asynchronous dump"),
            TcdqMispositioned => ("hcr_tcdq", "LBDS", "extraction protection absorber out of position"),
            DumpFail => ("hcr_dumpfail", "LBDS", "beam dump fails on both trigger channels"),
            OrbitDrift => ("hcr_orbit", "BEAM", "orbit feedback fault: orbit drifts"),
            CollimatorFault => ("hcr_coll", "BEAM", "collimator jaws at wrong settings"),
            AccessBreach => ("hcr_access", "SAFETY", "access door forced: person in the beam zone"),
            DetectorHvTrip => ("hcr_hv", "EXPERIMENTS", "GPD-B high voltage trip"),
            SolenoidQuench => ("hcr_solenoid", "EXPERIMENTS", "GPD-A solenoid quench"),
            DaqFault => ("hcr_daq", "EXPERIMENTS", "GPD-A DAQ backpressure"),
            InjectorFault => ("hcr_injector", "INJECTORS", "injector chain fault: no beam from the injectors"),
            PowerCut => ("hcr_power", "ELECTRICAL", "collider 66 kV supply lost"),
        }
    }
    /// Short key used in saves, the protocol and the command line.
    pub fn key(self) -> &'static str {
        self.meta().0
    }
    /// Category, for grouping in the instructor station.
    pub fn category(self) -> &'static str {
        self.meta().1
    }
    /// Description shown to the instructor.
    pub fn description(self) -> &'static str {
        self.meta().2
    }
    /// Parse a short key.
    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.key() == k)
    }
}

impl ColCommand {
    /// Lowest role allowed to give this command.
    pub fn required_role(&self) -> Role {
        use ColCommand::{AccessMode, ArmLbds, BlmFactor, ClearMalfunctions, DeclareStableBeams, Inject_, Mask, RepairSector, Shelve};
        match self {
            BlmFactor(_) | Mask(..) | ArmLbds(false) => Role::Engineer,
            Inject_(_) | ClearMalfunctions => Role::Instructor,
            DeclareStableBeams | AccessMode(_) | RepairSector(_) | Shelve(..) => Role::Supervisor,
            _ => Role::Operator,
        }
    }

    /// Human-readable description.
    pub fn describe(&self) -> String {
        use ColCommand::{AccessMode, BlmFactor, DeclareStableBeams, Dump, ExpHv, Inject, Mask, PowerAll, StartRamp};
        match self {
            Dump => "DUMP BEAMS".into(),
            Inject => "START INJECTION".into(),
            StartRamp => "START RAMP".into(),
            DeclareStableBeams => "DECLARE STABLE BEAMS".into(),
            Mask(k, true) => format!("MASK BIS INPUT {k}"),
            BlmFactor(f) => format!("SET BLM THRESHOLDS x{f:.2}"),
            PowerAll(false) => "SWITCH OFF ALL MAIN CIRCUITS".into(),
            AccessMode(true) => "TUNNEL TO ACCESS MODE".into(),
            ExpHv(k, true) => format!("RAMP HV ON (experiment {})", k + 1),
            other => format!("{other:?}"),
        }
    }

    /// Whether the workstation asks for confirmation first.
    pub fn needs_confirm(&self) -> bool {
        use ColCommand::{AccessMode, ArmLbds, BlmFactor, DeclareStableBeams, Dump, Inject, Mask, PowerAll, StartRamp};
        matches!(self, Dump | Inject | StartRamp | DeclareStableBeams | Mask(_, true) | BlmFactor(_) | PowerAll(false) | AccessMode(true) | ArmLbds(false))
    }

    /// Experiment commands may also be issued from the experiment desk.
    pub fn is_experiment(&self) -> bool {
        use ColCommand::{ExpAuto, ExpHv, ExpReady, ExpResync, ExpRun, ExpSolenoid, ShiftNote};
        matches!(self, ExpHv(..) | ExpRun(..) | ExpResync(_) | ExpSolenoid(..) | ExpReady(..) | ExpAuto(..) | ShiftNote(_))
    }
}

impl Collider {
    /// Execute an operator command. Ok(message) on success, Err(reason) when refused.
    pub fn command(&mut self, cmd: ColCommand, user: &str, role: Role) -> Result<String, crate::error::Refused> {
        let need = cmd.required_role();
        if role.rank() < need.rank() {
            return Err(format!("{} refused: requires {}", cmd.describe(), need.label()).into());
        }
        self.info.user = user.to_string();
        self.info.role = role;
        let desc = cmd.describe();
        let quiet = matches!(cmd, ColCommand::AckAlarm(_) | ColCommand::AckAll);
        let r = self.exec(cmd);
        if !quiet {
            match &r {
                Ok(m) => self.info.audit(self.t, if m.is_empty() { desc } else { format!("{desc}: {m}") }),
                Err(e) => self.info.audit(self.t, format!("{desc} REFUSED: {e}")),
            }
        }
        r
    }

    fn all_powered(&self) -> bool {
        self.sectors.iter().all(|s| matches!(s.state, SectorState::On | SectorState::Ramping))
    }

    fn exec(&mut self, cmd: ColCommand) -> Result<String, crate::error::Refused> {
        use ColCommand::{
            AccessMode, AckAlarm, AckAll, ArmLbds, AutoFill, BlmFactor, ClearMalfunctions, Collide, CryoRestart, DeclareStableBeams, Dump, ExpAuto, ExpHv,
            ExpLevel, ExpReady, ExpResync, ExpRun, ExpSolenoid, Inject, Inject_, Mask, OrbitFb, Patrol, PowerAll, PowerSector, Precycle, RepairSector, Rf,
            SetBetaStar, SetFill, Shelve, ShiftNote, StartRamp, StartSqueeze, TuneFb,
        };
        let t = self.t;
        match cmd {
            Precycle => {
                if self.beam_present() {
                    return Err("beam in the machine".into());
                }
                if !self.all_powered() {
                    return Err("all main circuits must be on".into());
                }
                self.precycle_t = 1200.0;
                self.precycled = false;
                self.energy = E_INJ;
                Ok("precycle running (20 min)".into())
            }
            PowerSector(i, on) => {
                let s = &mut self.sectors[i.min(7)];
                if on {
                    if s.state == SectorState::Damaged {
                        return Err(format!("{} damaged", s.tag).into());
                    }
                    if s.temp > 2.1 {
                        return Err(format!("{}: cryo conditions not met ({:.1} K)", s.tag, s.temp).into());
                    }
                    if !self.grid {
                        return Err("no supply".into());
                    }
                    s.state = SectorState::Ramping;
                } else if matches!(s.state, SectorState::On | SectorState::Ramping) {
                    s.state = SectorState::Discharge;
                }
                Ok(String::new())
            }
            PowerAll(on) => {
                let mut refused = Vec::new();
                for i in 0..8 {
                    if let Err(e) = self.exec(PowerSector(i, on)) {
                        refused.push(e.0);
                    }
                }
                if refused.is_empty() { Ok(String::new()) } else { Err(refused.join("; ").into()) }
            }
            CryoRestart(i) => {
                if self.faults.contains(&ColMalfunction::CryoTrip) && i == 6 {
                    return Err("S78 cryoplant: compressor fault persists".into());
                }
                if !self.grid {
                    return Err("no supply".into());
                }
                let s = &mut self.sectors[i.min(7)];
                s.cryo_tripped = false;
                s.cryo_on = true;
                Ok(format!("{} cryoplant restarted", s.tag))
            }
            Rf(on) => {
                if on && (!self.grid || self.faults.contains(&ColMalfunction::RfTrip)) {
                    return Err("RF cannot be switched on".into());
                }
                self.rf_on = on;
                if on {
                    self.rf_ok = true;
                }
                Ok(String::new())
            }
            ArmLbds(a) => {
                self.lbds_armed = a;
                Ok(String::new())
            }
            Inject => {
                if !matches!(self.mode, BeamMode::NoBeam | BeamMode::Setup | BeamMode::Recovery) {
                    return Err(format!("injection not possible in {}", self.mode.label()).into());
                }
                if self.energy > E_INJ + 1.0 {
                    return Err("magnets not at injection current".into());
                }
                if !self.precycled {
                    return Err("precycle required".into());
                }
                if !self.permit {
                    return Err(format!("beam permit FALSE: {}", self.bis_reason).into());
                }
                if !self.masked.contains("EXPERIMENTS")
                    && let Some(x) = self.exps.iter().find(|x| !x.inj_ready)
                {
                    return Err(format!("injection handshake: {} not ready for injection", x.tag).into());
                }
                if self.faults.contains(&ColMalfunction::InjectorFault) {
                    return Err("injectors: no beam".into());
                }
                self.fill_no += 1;
                self.fill_start = t;
                self.beta_star = 11.0;
                self.separation = 1.0;
                for x in &mut self.exps {
                    x.delivered = x.delivered.max(0.0);
                }
                self.set_mode(BeamMode::Injection);
                Ok(format!("fill {} injection started", self.fill_no))
            }
            AutoFill(a) => {
                self.auto_fill = a;
                Ok(String::new())
            }
            SetFill(nb, npb) => {
                self.fill_bunches = nb.clamp(1, 2448);
                self.fill_npb = npb.clamp(1e9, 1.6e11);
                Ok(format!("filling scheme {} bunches x {:.2e}", self.fill_bunches, self.fill_npb))
            }
            StartRamp => {
                if self.mode != BeamMode::PrepareRamp && !(self.mode == BeamMode::Injection && self.beam_present()) {
                    return Err("ramp requires both beams injected (PREPARE RAMP)".into());
                }
                if !self.permit {
                    return Err(format!("beam permit FALSE: {}", self.bis_reason).into());
                }
                self.set_mode(BeamMode::Ramp);
                Ok(String::new())
            }
            StartSqueeze => {
                if self.mode != BeamMode::FlatTop {
                    return Err("squeeze requires FLAT TOP".into());
                }
                self.set_mode(BeamMode::Squeeze);
                Ok(String::new())
            }
            SetBetaStar(b) => {
                self.beta_target = b.clamp(0.25, 11.0);
                Ok(format!("beta* target {:.2} m", self.beta_target))
            }
            Collide => {
                if !matches!(self.mode, BeamMode::FlatTop | BeamMode::Squeeze | BeamMode::Adjust) {
                    return Err("beams must be at top energy".into());
                }
                self.set_mode(BeamMode::Adjust);
                Ok("collapsing separation bumps".into())
            }
            DeclareStableBeams => {
                if self.mode != BeamMode::Adjust || self.separation > 0.0 {
                    return Err("beams not in collision (ADJUST)".into());
                }
                if self.loss > 0.3 {
                    return Err("losses too high for STABLE BEAMS".into());
                }
                self.set_mode(BeamMode::StableBeams);
                self.info.pa(crate::control::alarms::Priority::Low, "Attention all experiments. Stable beams declared.");
                Ok("STABLE BEAMS".into())
            }
            Dump => {
                if !self.beam_present() {
                    self.set_mode(BeamMode::NoBeam);
                    return Ok("no beam".into());
                }
                self.dump(false, "operator dump");
                Ok(String::new())
            }
            OrbitFb(on) => {
                self.orbit_fb = on;
                Ok(String::new())
            }
            TuneFb(on) => {
                self.tune_fb = on;
                Ok(String::new())
            }
            BlmFactor(f) => {
                self.blm_factor = f.clamp(0.2, 10.0);
                self.log.add(t, Severity::Warn, "MACHINE PROTECTION", format!("BLM thresholds set to {:.2} x nominal", self.blm_factor));
                Ok(String::new())
            }
            Mask(k, on) => {
                if !BIS_INPUTS.contains(&k.as_str()) {
                    return Err(format!("unknown BIS input {k}").into());
                }
                if on {
                    self.masked.insert(k.clone());
                } else {
                    self.masked.remove(&k);
                }
                self.log.add(t, Severity::Warn, "BIS", format!("input {k} {}", if on { "MASKED" } else { "unmasked" }));
                Ok(String::new())
            }
            AccessMode(on) => {
                if on && self.beam_present() {
                    return Err("beam in the machine".into());
                }
                self.access_mode = on;
                if on {
                    self.patrol_ok = false;
                } else if !self.patrol_ok {
                    return Ok("beam mode: patrol required before beam".into());
                }
                Ok(String::new())
            }
            Patrol => {
                if self.access_mode {
                    return Err("tunnel in access mode".into());
                }
                if self.sectors.iter().any(|s| s.o2 < 19.5) {
                    return Err("oxygen deficiency: patrol not allowed".into());
                }
                if self.faults.contains(&ColMalfunction::AccessBreach) {
                    return Err("access point S45 door contact open".into());
                }
                self.breach = false;
                self.patrol_t = 600.0;
                Ok("patrol started (10 min)".into())
            }
            RepairSector(i) => {
                let s = &mut self.sectors[i.min(7)];
                if s.state != SectorState::Damaged {
                    return Err(format!("{} is not damaged", s.tag).into());
                }
                if !self.access_mode {
                    return Err("tunnel must be in access mode".into());
                }
                Ok(format!("{} repair in progress: {:.0} h remaining", s.tag, s.repair_h))
            }
            ExpHv(k, on) => {
                let x = &mut self.exps[k.min(3)];
                if on {
                    if x.hv == Hv::Off && !self.grid {
                        return Err("no supply".into());
                    }
                    x.hv = Hv::Ramping;
                    x.hv_timer = 60.0;
                    x.inj_ready = false;
                } else {
                    x.hv = Hv::Standby;
                }
                Ok(String::new())
            }
            ExpRun(k, on) => {
                let x = &mut self.exps[k.min(3)];
                if on {
                    if x.daq != Daq::Running {
                        x.run_no += 1;
                    }
                    x.daq = Daq::Running;
                } else {
                    x.daq = Daq::Stopped;
                }
                Ok(String::new())
            }
            ExpResync(k) => {
                let x = &mut self.exps[k.min(3)];
                if k == 0 && self.faults.contains(&ColMalfunction::DaqFault) {
                    return Err("resync failed: readout crate 14 not responding".into());
                }
                if x.daq == Daq::Busy {
                    x.daq = Daq::Running;
                }
                Ok("DAQ resynchronised".into())
            }
            ExpSolenoid(k, on) => {
                self.exps[k.min(3)].solenoid_on = on;
                Ok(String::new())
            }
            ExpReady(k, r) => {
                let x = &mut self.exps[k.min(3)];
                if r && x.hv == Hv::On {
                    return Err("detector HV must be in STANDBY before declaring injection-ready".into());
                }
                x.inj_ready = r;
                Ok(String::new())
            }
            ExpAuto(k, a) => {
                self.exps[k.min(3)].auto = a;
                Ok(format!("{} {}", self.exps[k.min(3)].tag, if a { "automatic shifter" } else { "manual shifter (desk)" }))
            }
            ExpLevel(k, l) => {
                self.exps[k.min(3)].level = l.clamp(0.0, 3.0);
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
            Shelve(tag, minutes, reason) => {
                self.alarms.shelve(&tag, true, t + minutes * 60.0, &reason, t, &mut self.log);
                Ok(String::new())
            }
            ShiftNote(s) => {
                self.info.shift_note(t, s);
                Ok(String::new())
            }
            Inject_(m) => {
                self.inject_malfunction(m);
                Ok(format!("malfunction inserted: {}", m.description()))
            }
            ClearMalfunctions => {
                self.faults.clear();
                self.coll_ok = true;
                self.tcdq_ok = true;
                self.injector_ok = true;
                for s in &mut self.sectors {
                    if s.state != SectorState::Damaged {
                        s.qps_ok = true;
                    }
                    if s.splice > 1.0 && s.state != SectorState::Damaged {
                        s.splice = 0.4;
                    }
                }
                Ok("malfunctions cleared (damage remains)".into())
            }
        }
    }

    /// Inject malfunction.
    pub fn inject_malfunction(&mut self, m: ColMalfunction) {
        use ColMalfunction::{BadSplice, CollimatorFault, CryoTrip, InjectorFault, QpsFail, RfTrip, TcdqMispositioned};
        let t = self.t;
        self.faults.insert(m);
        self.info.note_cause(t, m.description());
        self.log.add(t, Severity::Info, "INSTRUCTOR", format!("malfunction: {}", m.description()));
        match m {
            BadSplice => self.sectors[2].splice = 80.0,
            QpsFail => {
                for s in &mut self.sectors {
                    s.qps_ok = false;
                }
            }
            CryoTrip => {
                self.sectors[6].cryo_tripped = true;
                self.log.add(t, Severity::Alarm, "CRYO", "S78 cryoplant trip");
            }
            RfTrip => self.rf_ok = false,
            TcdqMispositioned => self.tcdq_ok = false,
            CollimatorFault => self.coll_ok = false,
            InjectorFault => self.injector_ok = false,
            _ => {}
        }
    }
}
