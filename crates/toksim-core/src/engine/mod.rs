//! Plant engine: integrates the plasma, plant systems, control, protection,
//! accident progression, technical specifications and plant information
//! functions on a fixed 10 ms time step.

pub mod archive;
pub mod commands;
pub mod info;
pub mod procedures;
pub mod safety;
pub mod sequencer;
pub mod snapshot;
pub mod techspec;
pub mod trend;

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::control::alarms::AlarmManager;
use crate::control::eventlog::EventLog;
use crate::control::pcs::Pcs;
use crate::physics::geometry as geo;
use crate::physics::plasma::{Actuators, DisruptionInfo, Mode, Plasma, PlasmaEventKind};
use crate::plant::confinement::{Confinement, ZoneId};
use crate::plant::cooling::{CoolingLoop, PumpState};
use crate::plant::cryostat::Cryostat;
use crate::plant::divertor::Divertor;
use crate::plant::electrical::Electrical;
use crate::plant::fire::{FireProtection, FireState};
use crate::plant::fuelling::Fuelling;
use crate::plant::health::ComponentHealth;
use crate::plant::heating::{Ecrh, HcdState, Icrh, Nbi};
use crate::plant::magnets::{MagnetSystem, TfState};
use crate::plant::maintenance::WorkManagement;
use crate::plant::pht::{PrimaryHeatTransport, TurbineState};
use crate::plant::reliability::Reliability;
use crate::plant::tritium::TritiumPlant;
use crate::plant::vessel::VacuumVessel;
use crate::rng::{self, Rng};
use crate::{Severity, VERSION};

pub use commands::Command;
pub use info::{PaCall, PlantInfo, Role};
pub use safety::{Malfunction, Protection};
pub use snapshot::{CHANNELS, NCH, Snapshot};
pub use techspec::TechSpecs;
pub use trend::Trend;
mod derived;

/// Tokamak integration time step \[s\].
pub const DT: f64 = 0.01;
/// Historian sample rate \[Hz\].
pub const TREND_HZ: f64 = 10.0;
/// Plant calendar origin: 2031-03-03 06:00:00 (plant local time)
/// JST wall-clock time of plant time zero: 2031-01-14 06:00 JST (see `clock`).
pub const PLANT_EPOCH: i64 = 1_926_136_800;

/// The pulse sequencer's phase.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Phase {
    /// Idle.
    #[default]
    Idle,
    /// Pre-pulse checks.
    PrePulseCheck,
    /// Gas prefill.
    GasPrefill,
    /// Breakdown.
    Breakdown,
    /// Current ramp-up.
    RampUp,
    /// Flat-top.
    FlatTop,
    /// Current ramp-down.
    RampDown,
    /// Termination.
    Termination,
    /// Recovering after a disruption.
    PostDisruption,
    /// Dwell / cs recharge.
    Dwell,
}

impl Phase {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Phase::Idle => "IDLE",
            Phase::PrePulseCheck => "PRE-PULSE CHECK",
            Phase::GasPrefill => "GAS PREFILL",
            Phase::Breakdown => "BREAKDOWN",
            Phase::RampUp => "CURRENT RAMP-UP",
            Phase::FlatTop => "FLAT-TOP",
            Phase::RampDown => "CURRENT RAMP-DOWN",
            Phase::Termination => "TERMINATION",
            Phase::PostDisruption => "POST-DISRUPTION",
            Phase::Dwell => "DWELL / CS RECHARGE",
        }
    }
    /// In pulse.
    pub fn in_pulse(self) -> bool {
        matches!(self, Phase::PrePulseCheck | Phase::GasPrefill | Phase::Breakdown | Phase::RampUp | Phase::FlatTop | Phase::RampDown | Phase::Termination)
    }
}

/// Waveform references the sequencer is following.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Refs {
    /// Plasma current \[MA\].
    pub ip: f64,
    /// Ip rate.
    pub ip_rate: f64,
    /// Electron density profile \[1e20 m^-3\].
    pub ne: f64,
    /// Fusion power.
    pub pfus: f64,
    /// Divertor heat flux.
    pub q_div: f64,
    /// Tritium fraction.
    pub ft: f64,
}

/// The pulse programme: what the next pulse should do.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Prog {
    /// NBI.
    pub nbi: f64,
    /// ECRH.
    pub ecrh: f64,
    /// ICRH.
    pub icrh: f64,
}

/// Measured values, as the control system sees them (with sensor noise and faults).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Meas {
    /// Plasma current \[MA\].
    pub ip: f64,
    /// Line-averaged density \[1e20 m^-3\].
    pub nbar: f64,
    /// Central electron temperature \[keV\].
    pub te0: f64,
    /// Central ion temperature \[keV\].
    pub ti0: f64,
    /// Radiated power \[MW\].
    pub p_rad: f64,
    /// Fusion power \[MW\].
    pub p_fus: f64,
    /// Stored thermal energy \[MJ\].
    pub w_th: f64,
    /// Loop voltage.
    pub v_loop: f64,
    /// Time fraction.
    pub f_t: f64,
    /// Effective charge.
    pub zeff: f64,
    /// Edge safety factor q95.
    pub q95: f64,
    /// Normalised beta.
    pub beta_n: f64,
    /// Risk.
    pub risk: f64,
    /// Divertor heat flux.
    pub q_div: f64,
    /// Time of surface \[s\].
    pub t_surf: f64,
    /// Whether fringe jump.
    pub fringe_jump: bool,
}

/// The record of one pulse, archived when it ends.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PulseRecord {
    /// Pulse number.
    pub pulse: u32,
    /// Time of start \[s\].
    pub t_start: f64,
    /// Scenario.
    pub scenario: String,
    /// Maximum ip.
    pub max_ip: f64,
    /// Maximum fusion power.
    pub max_pfus: f64,
    /// Maximum heat flux.
    pub max_q: f64,
    /// Maximum energy.
    pub max_w: f64,
    /// Fusion energy.
    pub e_fus: f64,
    /// Auxiliary energy.
    pub e_aux: f64,
    /// Time of flattop \[s\].
    pub t_flattop: f64,
    /// Elms.
    pub elms: u64,
    /// Disruption.
    pub disruption: String,
    /// Reason.
    pub reason: String,
    /// Mode time height.
    pub h_mode_time: f64,
    /// Burn time.
    pub burn_t: f64,
    /// Time of end \[s\].
    #[serde(default)]
    pub t_end: f64,
    /// Duration.
    #[serde(default)]
    pub duration: f64,
    /// Gross energy \[MWh\].
    #[serde(default)]
    pub e_gross_mwh: f64,
    /// Archive.
    #[serde(default)]
    pub archive: String,
}

/// Counters and memories the engine keeps between steps (sounds, last disruption, ...).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Internals {
    /// Trend accumulator.
    pub trend_acc: f64,
    /// H-alpha peak.
    pub halpha_peak: f64,
    /// Fusion power scale.
    pub pfus_scale: f64,
    /// Last disr, if any.
    pub last_disr: Option<DisruptionInfo>,
    /// Seed command.
    pub seed_cmd: f64,
    /// Whether fast.
    pub fast: bool,
    /// Greenwald fraction command.
    pub fg_cmd: f64,
    /// ELM high-intensity last.
    pub elm_hif_last: f64,
    /// Average heat flux.
    pub q_avg: f64,
    /// Time of vessel atm \[s\].
    pub t_vessel_atm: f64,
    /// Relative accumulator.
    pub rel_acc: f64,
    /// Ts accumulator.
    pub ts_acc: f64,
    /// Grid restore.
    pub grid_restore: f64,
    /// ELM sound.
    pub elm_sound: u32,
    /// Sawtooth sound.
    pub saw_sound: u32,
    /// Disruption sound.
    pub disruption_sound: u32,
    /// Pellet count.
    pub pellet_count: u64,
    /// Autosave accumulator.
    pub autosave_acc: f64,
}

/// The LSC-1 tokamak plant: plasma, plant systems, control, protection and plant information.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Engine {
    /// Configuration.
    pub cfg: Config,
    /// Random seed.
    pub seed: u64,
    /// Time \[s\].
    pub t: f64,
    /// accumulated plant time \[s\] since commissioning (persistent calendar)
    pub plant_time: f64,
    /// Phase.
    pub phase: Phase,
    /// Phase time.
    pub phase_t: f64,
    /// Pulse no.
    pub pulse_no: u32,
    /// Plasma, if any.
    pub plasma: Option<Plasma>,
    /// NBI.
    pub nbi: Nbi,
    /// ECRH.
    pub ecrh: Ecrh,
    /// ICRH.
    pub icrh: Icrh,
    /// Fuel.
    pub fuel: Fuelling,
    /// Mag.
    pub mag: MagnetSystem,
    /// Divertor.
    pub div: Divertor,
    /// Primary heat transport.
    pub pht: PrimaryHeatTransport,
    /// Tritium.
    pub trit: TritiumPlant,
    /// Health.
    pub health: ComponentHealth,
    /// Vessel.
    pub vessel: VacuumVessel,
    /// First wall.
    pub fw: CoolingLoop,
    /// Divc.
    pub divc: CoolingLoop,
    /// Electrical.
    pub elec: Electrical,
    /// Cryostat.
    pub cryostat: Cryostat,
    /// Conf.
    pub conf: Confinement,
    /// Fire.
    pub fire: FireProtection,
    /// Relative.
    pub rel: Reliability,
    /// Work.
    pub work: WorkManagement,
    /// Plasma control system.
    pub pcs: Pcs,
    /// Protection.
    pub protection: Protection,
    /// Techspec.
    pub techspec: TechSpecs,
    /// Info.
    pub info: PlantInfo,
    /// Event log.
    pub log: EventLog,
    /// Alarm manager.
    pub alarms: AlarmManager,
    /// Historian.
    #[serde(skip)]
    pub trend: Trend,
    /// Active instructor faults.
    pub faults: BTreeSet<Malfunction>,
    /// Whether auto cycle.
    pub auto_cycle: bool,
    /// Stop reason.
    pub stop_reason: String,
    /// Refs.
    pub refs: Refs,
    /// Prog.
    pub prog: Prog,
    /// Central solenoid voltage.
    pub v_cs: f64,
    /// Meas.
    pub meas: Meas,
    /// Current view (what displays and alarms read).
    #[serde(skip)]
    pub v: Snapshot,
    /// Pulses.
    pub pulses: Vec<PulseRecord>,
    /// Cur pulse, if any.
    pub cur_pulse: Option<PulseRecord>,
    /// Fringe offset.
    pub fringe_offset: f64,
    /// A first wall.
    pub a_fw: f64,
    /// X coordinate \[m\].
    pub x: Internals,
    /// Step count.
    pub step_count: u64,
    /// Wall time per step.
    #[serde(skip)]
    pub wall_time_per_step: f64,
    /// Random generator sequence.
    pub rng_seq: Rng,
    /// Random generator diag.
    pub rng_diag: Rng,
    /// Random generator ICRH.
    pub rng_icrh: Rng,
    /// Random generator relative.
    pub rng_rel: Rng,
    /// Random generator accumulator.
    pub rng_acc: Rng,
    /// Whether archive enabled.
    pub archive_enabled: bool,
    /// Version.
    pub version: String,
}

/// Operating modes used by the technical specifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpMode {
    /// Mode 1 plasma operation.
    PlasmaOperation,
    /// Mode 2 magnets energised.
    MagnetsEnergised,
    /// Mode 3 cold standby.
    ColdStandby,
    /// Mode 4 maintenance.
    Maintenance,
}

impl OpMode {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            OpMode::PlasmaOperation => "MODE 1 PLASMA OPERATION",
            OpMode::MagnetsEnergised => "MODE 2 MAGNETS ENERGISED",
            OpMode::ColdStandby => "MODE 3 COLD STANDBY",
            OpMode::Maintenance => "MODE 4 MAINTENANCE",
        }
    }
    /// Number.
    pub fn number(self) -> u8 {
        match self {
            OpMode::PlasmaOperation => 1,
            OpMode::MagnetsEnergised => 2,
            OpMode::ColdStandby => 3,
            OpMode::Maintenance => 4,
        }
    }
}

impl Engine {
    /// Create a new engine.
    pub fn new(cfg: Config, seed: u64, archive: bool) -> Self {
        let m = &cfg.machine;
        let b = &cfg.blanket;
        let vol = geo::plasma_volume(m.r0, m.a, m.kappa, m.delta);
        let lp = geo::plasma_inductance(m.r0, m.a, m.kappa, 0.85);
        let a_fw = if m.first_wall_area > 0.0 { m.first_wall_area } else { 1.1 * geo::plasma_surface(m.r0, m.a, m.kappa) };
        let scale = vol / 830.0;
        let fw_rated = (b.p_th_design * 0.8).max(20.0);
        let div_rated = (b.p_th_design * 0.2).max(10.0);
        let fw =
            CoolingLoop::new("FW/BLANKET COOLING", "FW", &b.coolant, b.t_in, b.t_out_design, (60.0 * scale).max(4.0), (0.05 * fw_rated).max(2.0), fw_rated);
        let mut divc = CoolingLoop::new(
            "DIVERTOR COOLING",
            "DIV",
            if b.coolant == "FLiBe" { "H2O" } else { &b.coolant },
            b.divertor_t_cool.min(b.t_in),
            b.divertor_t_cool + 30.0,
            (20.0 * scale).max(2.0),
            (0.03 * div_rated).max(1.0),
            div_rated,
        );
        divc.t_melt = 3420.0;
        let mut e = Self {
            seed,
            t: 0.0,
            plant_time: 0.0,
            phase: Phase::Idle,
            phase_t: 0.0,
            pulse_no: 0,
            plasma: None,
            nbi: Nbi::new(&cfg),
            ecrh: Ecrh::new(&cfg),
            icrh: Icrh::new(&cfg),
            fuel: Fuelling::new(&cfg),
            mag: MagnetSystem::new(&cfg),
            div: Divertor::new(&cfg),
            pht: PrimaryHeatTransport::new(&cfg),
            trit: TritiumPlant::new(&cfg),
            health: ComponentHealth::default(),
            vessel: VacuumVessel::new(vol),
            fw,
            divc,
            elec: Electrical::default(),
            cryostat: Cryostat::new(vol),
            conf: Confinement::new(vol),
            fire: FireProtection::default(),
            rel: Reliability::default(),
            work: WorkManagement::default(),
            pcs: Pcs::new(&cfg, lp),
            protection: Protection::default(),
            techspec: TechSpecs::new(),
            info: PlantInfo::default(),
            log: EventLog::default(),
            alarms: AlarmManager::new(&cfg),
            trend: Trend::default(),
            faults: BTreeSet::new(),
            auto_cycle: false,
            stop_reason: String::new(),
            refs: Refs { pfus: cfg.pulse.pfus_target, q_div: cfg.pulse.q_div_target, ft: cfg.pulse.tritium_frac, ..Default::default() },
            prog: Prog::default(),
            v_cs: 0.0,
            meas: Meas::default(),
            v: Snapshot::default(),
            pulses: Vec::new(),
            cur_pulse: None,
            fringe_offset: 0.0,
            a_fw,
            x: Internals { pfus_scale: 1.0, fg_cmd: 0.5, ..Default::default() },
            step_count: 0,
            wall_time_per_step: 0.0,
            rng_seq: Rng::new(seed, rng::SEQUENCER),
            rng_diag: Rng::new(seed, rng::DIAGNOSTICS),
            rng_icrh: Rng::new(seed, rng::ICRH),
            rng_rel: Rng::new(seed, rng::RELIABILITY),
            rng_acc: Rng::new(seed, rng::ACCIDENT),
            archive_enabled: archive,
            version: VERSION.to_string(),
            cfg,
        };
        e.log.add(0.0, Severity::Info, "SYSTEM", format!("TOKSIM {VERSION} initialised: {} ({})", e.cfg.machine.name, e.cfg.source));
        e.update_snapshot();
        e
    }

    /// Re-create derived, non-serialised state after deserialisation.
    pub fn post_load(&mut self) {
        self.alarms.rebuild_defs(&self.cfg);
        self.trend = Trend::default();
        self.update_snapshot();
    }

    /// Save the json.
    pub fn save_json(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("tmp");
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let f = std::fs::File::create(&tmp)?;
        let w = std::io::BufWriter::new(f);
        serde_json::to_writer(w, self).map_err(std::io::Error::other)?;
        std::fs::rename(&tmp, path)
    }

    /// Load the json.
    pub fn load_json(path: &Path) -> Result<Engine, crate::error::LoadError> {
        let f = std::fs::File::open(path).map_err(|source| crate::error::LoadError::Io { path: path.to_path_buf(), source })?;
        let r = std::io::BufReader::new(f);
        let mut e: Engine = serde_json::from_reader(r)
            .map_err(|e| crate::error::LoadError::Format { path: path.to_path_buf(), reason: format!("not a valid plant state file ({e})") })?;
        e.post_load();
        Ok(e)
    }

    /// Op mode.
    pub fn op_mode(&self) -> OpMode {
        if self.vessel.vented || self.vessel.breached {
            OpMode::Maintenance
        } else if self.phase.in_pulse() || self.plasma.as_ref().is_some_and(|p| p.alive) {
            OpMode::PlasmaOperation
        } else if self.mag.tf_state != TfState::DeEnergised && self.mag.tf_frac > 0.0 {
            OpMode::MagnetsEnergised
        } else {
            OpMode::ColdStandby
        }
    }

    /// Plasma alive.
    pub fn plasma_alive(&self) -> bool {
        self.plasma.as_ref().is_some_and(|p| p.alive)
    }

    /// Plasma on.
    pub fn plasma_on(&self) -> bool {
        self.plasma.as_ref().is_some_and(|p| p.alive && p.disrupt.is_none())
    }

    /// Grid lost.
    pub fn grid_lost(&self) -> bool {
        !self.elec.class4
    }

    /// Advance.
    pub fn advance(&mut self, seconds: f64) {
        let n = (seconds / DT).round() as u64;
        for _ in 0..n {
            self.step();
        }
    }

    // ================================================================== step
    /// Advance the model by one time step.
    pub fn step(&mut self) {
        let t0 = std::time::Instant::now();
        let dt = DT;
        self.t += dt;
        self.plant_time += dt;

        // electrical supply first: it decides what can run
        for (sev, msg) in self.elec.step(dt) {
            self.log.add(self.t, sev, "ELECTRICAL", msg);
        }
        self.apply_power_state();

        self.sequencer(dt);
        self.pcs_step(dt);

        let plasma_on = self.plasma_on();
        let heat_ok = plasma_on && self.elec.class4;
        // heating systems
        if self.ecrh.rho_auto.is_none() {
            self.ecrh.sys.p_request = self.prog.ecrh;
        }
        self.nbi.sys.p_request = self.prog.nbi;
        self.icrh.sys.p_request = self.prog.icrh;
        for msg in self.nbi.sys.step(dt, heat_ok) {
            self.log.add(self.t, Severity::Info, "H&CD", msg);
        }
        for msg in self.ecrh.sys.step(dt, heat_ok) {
            self.log.add(self.t, Severity::Info, "H&CD", msg);
        }
        for msg in self.icrh.sys.step(dt, heat_ok) {
            self.log.add(self.t, Severity::Info, "H&CD", msg);
        }
        self.ecrh.steer(dt);
        if self.phase == Phase::Breakdown && self.ecrh.sys.available() > 1.5 && self.ecrh.sys.enabled && self.ecrh.sys.state != HcdState::Tripped {
            self.ecrh.sys.p = self.ecrh.sys.available().min(2.0);
        }

        let fo = self.fuel.step(dt);
        self.x.pellet_count += fo.pellets.len() as u64;
        let mut p_neut = 0.0;
        if self.plasma.as_ref().is_some_and(|p| p.alive) {
            let ingress = self.vessel.water_leak * 2000.0 + self.vessel.air_leak * 20.0 + (self.vessel.pressure() - 1e-3).max(0.0) * 50.0;
            let act = Actuators {
                v_loop: self.v_cs,
                p_nbi: self.nbi.sys.p,
                e_nbi: self.nbi.energy_kev,
                p_ec: self.ecrh.sys.p,
                rho_ec: self.ecrh.rho,
                f_ec: self.ecrh.freq,
                p_ic: self.icrh.sys.p,
                gas: fo.gas_atoms,
                gas_tfrac: fo.tfrac,
                pellets: fo.pellets.clone(),
                seed: fo.seed_atoms,
                seed_species: self.fuel.seed_species,
                pump: self.fuel.pump(),
                rmp: self.cfg.pulse.rmp,
                b0: self.mag.b0(),
                vs_ok: self.mag.vs_ok,
                dms_fire: self.pcs.dms_fired,
                ingress,
            };
            let ws = self.div.w_source;
            let marfe = self.div.marfe;
            let dump = self.mag.tf_state == TfState::FastDischarge;
            // investment protection: the DMS (battery backed) fires on a TF fast discharge
            let dump_mitigated = self.pcs.dms_armed && self.elec.class2;
            // the guard above saw a live plasma; the default only keeps this panic-free
            let (events, out, alive) = match self.plasma.as_mut() {
                Some(pl) => {
                    pl.set_w_source(ws);
                    pl.set_marfe(marfe);
                    let mut events = Vec::new();
                    if dump && pl.disrupt.is_none() {
                        if dump_mitigated {
                            pl.dms_fired = true;
                        }
                        pl.trigger_disruption("TF fast discharge", &mut events, false, dump_mitigated);
                    }
                    events.extend(pl.step(dt, &act));
                    (events, (pl.out.p_neut, pl.out.shine, pl.out.ec_absorb, pl.out.ic_coupling), pl.alive)
                }
                None => (Vec::new(), (0.0, 0.0, 0.0, 0.0), false),
            };
            let (pn, shine, absorb, coup) = out;
            p_neut = pn;
            for e in events {
                match e.kind {
                    PlasmaEventKind::Elm => {
                        self.x.elm_sound += 1;
                        continue;
                    }
                    PlasmaEventKind::Sawtooth => {
                        self.x.saw_sound += 1;
                        continue;
                    }
                    _ => {}
                }
                self.log.add(self.t, e.severity, "PLASMA", e.message.clone());
                if e.kind == PlasmaEventKind::Disruption {
                    let d = e.disruption.clone().unwrap_or_default();
                    self.x.disruption_sound += 1;
                    self.info.soe(self.t, "PL-DISR", &d.cause, true);
                    self.x.last_disr = Some(d.clone());
                    if let Some(cp) = self.cur_pulse.as_mut() {
                        cp.disruption.clone_from(&d.cause);
                    }
                    self.set_phase(Phase::Termination);
                    self.nbi.sys.p = 0.0;
                    self.ecrh.sys.p = 0.0;
                    self.icrh.sys.p = 0.0;
                    let pa = if d.mitigated { "Plasma disruption. Mitigated." } else { "Plasma disruption." };
                    self.info.pa(crate::control::alarms::Priority::High, pa);
                }
                if e.kind == PlasmaEventKind::RunawayBeam {
                    self.info.soe(self.t, "PL-RE", "runaway electron beam", false);
                    self.info.pa(crate::control::alarms::Priority::High, "Runaway electron beam.");
                }
            }
            if plasma_on {
                if let Some(msg) = self.nbi.check(dt, shine) {
                    self.log.add(self.t, Severity::Alarm, "INTERLOCK", msg);
                }
                if let Some(msg) = self.ecrh.check(dt, absorb) {
                    self.log.add(self.t, Severity::Alarm, "INTERLOCK", msg);
                }
                if let Some(msg) = self.icrh.check(dt, coup, &mut self.rng_icrh) {
                    self.log.add(self.t, Severity::Alarm, "INTERLOCK", msg);
                }
            }
            if !alive {
                self.plasma_ended();
            }
        }

        // magnets & cryo
        let recharge = matches!(self.phase, Phase::Dwell | Phase::Idle | Phase::PostDisruption);
        self.mag.step(dt, p_neut, self.v_cs, recharge);
        for (sev, msg) in std::mem::take(&mut self.mag.events) {
            self.log.add(self.t, sev, "MAGNETS", msg);
        }
        let arc = self.mag.arc_damage > 0.0 && !self.mag.coil_ok;
        for (sev, msg) in self.cryostat.step(dt, self.mag.he_vent_rate, arc) {
            self.log.add(self.t, sev, "CRYOSTAT", msg);
        }

        // divertor
        let (po_ok, p_sep, ip, n_sep) = match self.plasma.as_ref() {
            Some(p) if p.alive => (true, p.out.p_sep, p.out.ip, p.out.n_sep),
            _ => (false, 0.0, 0.0, 0.0),
        };
        let (elm_e, elm_hif) = match self.plasma.as_mut() {
            Some(p) => {
                let e = p.elm_dump_energy;
                p.elm_dump_energy = 0.0;
                (e, if e > 0.0 { p.last_elm_hif } else { 0.0 })
            }
            None => (0.0, 0.0),
        };
        let melts_before = self.div.melt_events;
        self.div.cooling = self.divc.flow;
        for (sev, msg) in self.div.step(dt, p_sep, ip, n_sep, if po_ok { self.x.seed_cmd } else { 0.0 }, self.fuel.seed_species, elm_e, elm_hif) {
            self.log.add(self.t, sev, "DIVERTOR", msg);
        }
        self.x.halpha_peak = self.x.halpha_peak.max(elm_e);
        self.x.elm_hif_last = if elm_e > 0.0 { elm_hif } else { self.x.elm_hif_last * (-dt / 0.5).exp() };
        self.health.divertor -= 0.5 * f64::from(self.div.melt_events - melts_before);
        if self.div.t_surf > 1300.0 {
            self.health.divertor -= 0.02 * dt;
        }
        if self.div.t_surf > 3420.0 {
            self.health.divertor -= dt;
        }
        self.health.clamp();

        // in-vessel cooling loops and primary heat transport
        let (p_th, fw_heat, div_heat) = self.heat_loads();
        let bus4 = self.elec.class4;
        let ess_a = self.elec.class3[0];
        let ess_b = self.elec.class3[1];
        for (sev, msg) in self.fw.step(dt, fw_heat, bus4, ess_a || ess_b) {
            self.log.add(self.t, sev, "COOLING", msg);
        }
        for (sev, msg) in self.divc.step(dt, div_heat, bus4, ess_a || ess_b) {
            self.log.add(self.t, sev, "COOLING", msg);
        }
        self.pht.flow_frac = self.fw.flow;
        for (sev, msg) in self.pht.step(dt, p_th) {
            self.log.add(self.t, sev, "BOP", msg);
        }
        if !self.elec.class4 && self.pht.turbine_state == TurbineState::Online {
            self.pht.turbine_state = TurbineState::Tripped;
            self.log.add(self.t, Severity::Alarm, "BOP", "turbine trip on grid loss");
        }

        // vacuum vessel
        self.vessel.wall_temp = self.fw.component_temp.max(self.cfg.blanket.t_in.min(150.0));
        self.vessel.water_leak = self.fw.leak_in + self.divc.leak_in;
        let roughing = ess_a || ess_b;
        for (sev, msg) in self.vessel.step(dt, self.fuel.cryopumps * if bus4 { 1.0 } else { 0.2 }, roughing, plasma_on) {
            self.log.add(self.t, sev, "VACUUM", msg);
        }

        // tritium
        let mut t_feed = 0.0;
        if self.phase.in_pulse() || self.plasma_alive() {
            t_feed = fo.gas_atoms * fo.tfrac + fo.pellets.iter().map(|p| p.atoms * p.tfrac).sum::<f64>() / dt;
        }
        let s_fus = self.plasma.as_ref().filter(|p| p.alive).map_or(0.0, |p| p.out.s_fus);
        self.trit.step(dt, t_feed, s_fus, self.cfg.blanket.tbr, 2.0);

        // confinement and releases
        let t_rel = self.release_rates(dt);
        let steam_in = self.fw.leak_ex + self.divc.leak_ex;
        let he_in = self.cryostat.he_to_building_rate;
        for (sev, msg) in self.conf.step(dt, p_neut, t_rel, steam_in, he_in, [ess_a, ess_b], bus4, plasma_on) {
            self.log.add(self.t, sev, "CONFINEMENT", msg);
        }

        // fire
        let (fev, damaged) = self.fire.step(dt, &mut self.rng_acc);
        for (sev, msg) in fev {
            self.log.add(self.t, sev, "FIRE", msg);
        }
        for z in damaged {
            self.fire_damage(z);
        }

        // neutron fluence on the first wall
        self.health.fluence += p_neut * 0.8 / self.a_fw * dt;

        // safety: reliability, accident progression, protection, tech specs, work
        self.safety_step(dt);

        self.diagnostics();
        self.update_snapshot();
        let snap = std::mem::take(&mut self.v);
        self.alarms.evaluate(self.t, &snap, dt, &mut self.log);
        self.v = snap;
        self.announce_alarms();
        self.pulse_stats(dt);
        self.info.step(self.t, &self.log);

        self.x.trend_acc += dt;
        if self.x.trend_acc >= 1.0 / TREND_HZ - 1e-9 {
            self.x.trend_acc = 0.0;
            self.v.halpha = self.v.halpha_base + self.x.halpha_peak;
            self.x.halpha_peak = 0.0;
            self.trend.append(self.t, &self.v);
        }
        self.step_count += 1;
        let el = t0.elapsed().as_secs_f64();
        self.wall_time_per_step += (el - self.wall_time_per_step) * 0.02;
    }

    /// Distribute heat: (P_th to primary \[MW\], first wall loop load, divertor loop load)
    fn heat_loads(&self) -> (f64, f64, f64) {
        let mult = self.cfg.blanket.multiplication;
        let decay = self.conf.decay_heat;
        match self.plasma.as_ref() {
            Some(p) if p.alive => {
                let o = &p.out;
                let p_th = mult * o.p_neut + o.p_alpha + o.p_aux_abs + o.p_ohm + self.nbi.sys.p * o.shine;
                let fw = 0.82 * mult * o.p_neut + o.p_rad + 0.1 * o.p_sep + self.nbi.sys.p * o.shine + 0.8 * decay;
                let dv = 0.9 * o.p_sep + 0.18 * mult * o.p_neut + 0.2 * decay;
                (p_th + decay, fw, dv)
            }
            _ => (decay, 0.8 * decay, 0.2 * decay),
        }
    }

    fn apply_power_state(&mut self) {
        let c4 = self.elec.class4;
        let hcd_fire = self.fire.zones.iter().any(|f| f.zone == crate::plant::fire::FireZone::HcdPowerSupplies && f.state == FireState::Developing);
        let hv = !self.rel.is_failed(crate::plant::reliability::Comp::HcdPowerSupply);
        let pf = self.elec.pulse_feed;
        for s in [&mut self.nbi.sys, &mut self.ecrh.sys, &mut self.icrh.sys] {
            s.powered = c4 && pf && !hcd_fire && hv;
        }
        self.mag.ps_powered = c4 && pf;
        let comp_ok = !self.rel.is_failed(crate::plant::reliability::Comp::CryoCompressor) && !self.faults.contains(&Malfunction::CryoCompressor);
        let fire_cryo = self.fire.zones.iter().any(|f| f.zone == crate::plant::fire::FireZone::CryoCompressors && f.damage_done);
        self.mag.cryo_avail = if !c4 || fire_cryo {
            0.0
        } else if comp_ok {
            1.0
        } else {
            0.3
        };
        if !self.cryostat.vacuum_ok() {
            self.mag.cryo_avail *= 0.4;
        }
        let cp_fail = self.rel.is_failed(crate::plant::reliability::Comp::TorusCryopump);
        self.fuel.cryopumps = if cp_fail { 0.75 } else { 1.0 };
    }

    /// Tritium release rates into the three zones \[g/s\].
    fn release_rates(&mut self, dt: f64) -> [f64; 3] {
        let mut r = [0.0; 3];
        // mobilisation of in-vessel inventory into the vessel atmosphere
        let p = self.vessel.pressure();
        if p > 100.0 && self.trit.in_vessel > 0.0 {
            let k = 2.0e-5 * (p / 1.0e5).min(2.0) * (1.0 + (self.vessel.wall_temp - 200.0).max(0.0) / 200.0);
            let m = self.trit.in_vessel * k * dt;
            self.trit.in_vessel -= m;
            self.x.t_vessel_atm += m;
        }
        if self.vessel.outleak > 0.0 {
            let out = self.x.t_vessel_atm * (self.vessel.outleak * dt).min(1.0);
            self.x.t_vessel_atm -= out;
            r[ZoneId::Vault.index()] += out / dt;
        }
        if self.vessel.rupture_disk_open {
            // VVPSS suppression tank retains most; a small fraction bypasses
            let out = self.x.t_vessel_atm * (0.001 * dt).min(1.0);
            self.x.t_vessel_atm -= out;
            r[ZoneId::Vault.index()] += 0.05 * out / dt;
        }
        // ex-vessel coolant leaks carry HTO
        for lp in [&self.fw, &self.divc] {
            if lp.leak_ex > 0.0 && lp.inventory > 0.0 {
                let frac = (lp.leak_ex / 1000.0 / lp.inventory_design.max(1e-6)).min(1.0);
                let m = self.trit.coolant * frac * dt * 0.5;
                r[ZoneId::Vault.index()] += m / dt;
            }
        }
        let tot: f64 = r[0];
        self.trit.coolant = (self.trit.coolant - tot * dt * 0.5).max(0.0);
        // vault to tokamak building leakage when the vault is pressurised
        let vault = self.conf.zone(ZoneId::Vault);
        if vault.dp > 0.0 {
            r[ZoneId::TokamakHall.index()] += vault.tritium * 1.0e-4 * (vault.dp / 1000.0).min(5.0);
            self.conf.zone_mut(ZoneId::Vault).tritium *= 1.0 - (1.0e-4 * (vault.dp / 1000.0).min(5.0) * dt);
        }
        // tritium plant leak
        r[ZoneId::TritiumBuilding.index()] += self.trit.process_leak;
        r
    }

    /// Export the csv.
    pub fn export_csv(&self, path: &Path, t_from: Option<f64>) -> std::io::Result<()> {
        archive::export_csv(&self.trend, path, t_from)
    }

    /// Operating mode.
    pub fn mode(&self) -> Mode {
        self.plasma.as_ref().map(|p| p.mode).unwrap_or_default()
    }

    /// Pumps of a cooling loop by index (0 = FW, 1 = divertor).
    pub fn loop_mut(&mut self, idx: usize) -> &mut CoolingLoop {
        if idx == 0 { &mut self.fw } else { &mut self.divc }
    }

    /// Pump state.
    pub fn pump_state(&self, lp: usize, i: usize) -> PumpState {
        let l = if lp == 0 { &self.fw } else { &self.divc };
        l.pumps[i].state
    }
}
