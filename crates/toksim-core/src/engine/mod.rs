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

pub const DT: f64 = 0.01;
pub const TREND_HZ: f64 = 10.0;
/// Plant calendar origin: 2031-03-03 06:00:00 (plant local time)
/// JST wall-clock time of plant time zero: 2031-01-14 06:00 JST (see `clock`).
pub const PLANT_EPOCH: i64 = 1_926_136_800;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    PrePulseCheck,
    GasPrefill,
    Breakdown,
    RampUp,
    FlatTop,
    RampDown,
    Termination,
    PostDisruption,
    Dwell,
}

impl Phase {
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
    pub fn in_pulse(self) -> bool {
        matches!(self, Phase::PrePulseCheck | Phase::GasPrefill | Phase::Breakdown | Phase::RampUp | Phase::FlatTop | Phase::RampDown | Phase::Termination)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Refs {
    pub ip: f64,
    pub ip_rate: f64,
    pub ne: f64,
    pub pfus: f64,
    pub q_div: f64,
    pub ft: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Prog {
    pub nbi: f64,
    pub ecrh: f64,
    pub icrh: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Meas {
    pub ip: f64,
    pub nbar: f64,
    pub te0: f64,
    pub ti0: f64,
    pub p_rad: f64,
    pub p_fus: f64,
    pub w_th: f64,
    pub v_loop: f64,
    pub f_t: f64,
    pub zeff: f64,
    pub q95: f64,
    pub beta_n: f64,
    pub risk: f64,
    pub q_div: f64,
    pub t_surf: f64,
    pub fringe_jump: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PulseRecord {
    pub pulse: u32,
    pub t_start: f64,
    pub scenario: String,
    pub max_ip: f64,
    pub max_pfus: f64,
    pub max_q: f64,
    pub max_w: f64,
    pub e_fus: f64,
    pub e_aux: f64,
    pub t_flattop: f64,
    pub elms: u64,
    pub disruption: String,
    pub reason: String,
    pub h_mode_time: f64,
    pub burn_t: f64,
    #[serde(default)]
    pub t_end: f64,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub e_gross_mwh: f64,
    #[serde(default)]
    pub archive: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Internals {
    pub trend_acc: f64,
    pub halpha_peak: f64,
    pub pfus_scale: f64,
    pub last_disr: Option<DisruptionInfo>,
    pub seed_cmd: f64,
    pub fast: bool,
    pub fg_cmd: f64,
    pub elm_hif_last: f64,
    pub q_avg: f64,
    pub t_vessel_atm: f64,
    pub rel_acc: f64,
    pub ts_acc: f64,
    pub grid_restore: f64,
    pub elm_sound: u32,
    pub saw_sound: u32,
    pub disruption_sound: u32,
    pub pellet_count: u64,
    pub autosave_acc: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Engine {
    pub cfg: Config,
    pub seed: u64,
    pub t: f64,
    /// accumulated plant time [s] since commissioning (persistent calendar)
    pub plant_time: f64,
    pub phase: Phase,
    pub phase_t: f64,
    pub pulse_no: u32,
    pub plasma: Option<Plasma>,
    pub nbi: Nbi,
    pub ecrh: Ecrh,
    pub icrh: Icrh,
    pub fuel: Fuelling,
    pub mag: MagnetSystem,
    pub div: Divertor,
    pub pht: PrimaryHeatTransport,
    pub trit: TritiumPlant,
    pub health: ComponentHealth,
    pub vessel: VacuumVessel,
    pub fw: CoolingLoop,
    pub divc: CoolingLoop,
    pub elec: Electrical,
    pub cryostat: Cryostat,
    pub conf: Confinement,
    pub fire: FireProtection,
    pub rel: Reliability,
    pub work: WorkManagement,
    pub pcs: Pcs,
    pub protection: Protection,
    pub techspec: TechSpecs,
    pub info: PlantInfo,
    pub log: EventLog,
    pub alarms: AlarmManager,
    #[serde(skip)]
    pub trend: Trend,
    pub faults: BTreeSet<Malfunction>,
    pub auto_cycle: bool,
    pub stop_reason: String,
    pub refs: Refs,
    pub prog: Prog,
    pub v_cs: f64,
    pub meas: Meas,
    #[serde(skip)]
    pub v: Snapshot,
    pub pulses: Vec<PulseRecord>,
    pub cur_pulse: Option<PulseRecord>,
    pub fringe_offset: f64,
    pub a_fw: f64,
    pub x: Internals,
    pub step_count: u64,
    #[serde(skip)]
    pub wall_time_per_step: f64,
    pub rng_seq: Rng,
    pub rng_diag: Rng,
    pub rng_icrh: Rng,
    pub rng_rel: Rng,
    pub rng_acc: Rng,
    pub archive_enabled: bool,
    pub version: String,
}

/// Operating modes used by the technical specifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpMode {
    PlasmaOperation,
    MagnetsEnergised,
    ColdStandby,
    Maintenance,
}

impl OpMode {
    pub fn label(self) -> &'static str {
        match self {
            OpMode::PlasmaOperation => "MODE 1 PLASMA OPERATION",
            OpMode::MagnetsEnergised => "MODE 2 MAGNETS ENERGISED",
            OpMode::ColdStandby => "MODE 3 COLD STANDBY",
            OpMode::Maintenance => "MODE 4 MAINTENANCE",
        }
    }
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

    pub fn load_json(path: &Path) -> Result<Engine, crate::error::LoadError> {
        let f = std::fs::File::open(path).map_err(|source| crate::error::LoadError::Io { path: path.to_path_buf(), source })?;
        let r = std::io::BufReader::new(f);
        let mut e: Engine = serde_json::from_reader(r)
            .map_err(|e| crate::error::LoadError::Format { path: path.to_path_buf(), reason: format!("not a valid plant state file ({e})") })?;
        e.post_load();
        Ok(e)
    }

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

    pub fn plasma_alive(&self) -> bool {
        self.plasma.as_ref().is_some_and(|p| p.alive)
    }

    pub fn plasma_on(&self) -> bool {
        self.plasma.as_ref().is_some_and(|p| p.alive && p.disrupt.is_none())
    }

    pub fn grid_lost(&self) -> bool {
        !self.elec.class4
    }

    pub fn advance(&mut self, seconds: f64) {
        let n = (seconds / DT).round() as u64;
        for _ in 0..n {
            self.step();
        }
    }

    // ================================================================== step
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

    /// Distribute heat: (P_th to primary [MW], first wall loop load, divertor loop load)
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

    /// Tritium release rates into the three zones [g/s].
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

    fn diagnostics(&mut self) {
        let g = &mut self.rng_diag;
        let mut m = Meas::default();
        if let Some(pl) = self.plasma.as_ref().filter(|p| p.alive && p.has_out) {
            let o = &pl.out;
            m.ip = o.ip * (1.0 + 0.002 * g.gauss(0.0, 1.0));
            m.nbar = (o.nbar * (1.0 + 0.01 * g.gauss(0.0, 1.0)) + self.fringe_offset).max(0.0);
            m.te0 = o.te0 * (1.0 + 0.03 * g.gauss(0.0, 1.0));
            m.ti0 = o.ti0 * (1.0 + 0.05 * g.gauss(0.0, 1.0));
            m.p_rad = o.p_rad * (1.0 + 0.05 * g.gauss(0.0, 1.0));
            m.p_fus = o.p_fus * (1.0 + 0.03 * g.gauss(0.0, 1.0));
            m.w_th = o.w_th * (1.0 + 0.02 * g.gauss(0.0, 1.0));
            m.v_loop = o.v_loop + 0.002 * g.gauss(0.0, 1.0);
            m.f_t = (o.f_t + 0.01 * g.gauss(0.0, 1.0)).clamp(0.0, 1.0);
            m.zeff = o.zeff * (1.0 + 0.08 * g.gauss(0.0, 1.0));
            m.q95 = o.q95 * (1.0 + 0.02 * g.gauss(0.0, 1.0));
            m.beta_n = o.beta_n * (1.0 + 0.03 * g.gauss(0.0, 1.0));
            let lim = self.cfg.machine.beta_n_limit;
            let ntm21 = o.ntm == Some((2, 1));
            let terms = [
                if o.ip > 0.2 * self.cfg.machine.ip_max { (o.fg - 0.9) / 0.2 } else { 0.0 },
                (o.beta_n / lim - 0.8) / 0.2,
                (2.6 - o.q95) / 0.6,
                if ntm21 { (o.ntm_w / pl.a) / 0.07 } else { 0.0 },
                if o.locked { 1.0 } else { 0.0 },
                if o.vs_margin < 0.03 { -o.vs_margin / 0.1 + 0.3 } else { 0.0 },
                if o.p_heat > 5.0 { (o.p_rad / o.p_heat.max(1e-3) - 0.95) / 0.25 } else { 0.0 },
                if self.mag.vs_ok { 0.0 } else { 0.95 },
                (o.c_o - 0.005) / 0.02,
                f64::midpoint(self.vessel.pressure().log10(), 3.0),
            ];
            m.risk = terms.iter().copied().fold(f64::NEG_INFINITY, f64::max).clamp(0.0, 1.0);
        } else if let Some(pl) = self.plasma.as_ref() {
            m.ip = pl.ip;
        }
        m.fringe_jump = self.fringe_offset != 0.0;
        m.q_div = self.div.q_peak * (1.0 + 0.05 * g.gauss(0.0, 1.0));
        m.t_surf = self.div.t_surf + 5.0 * g.gauss(0.0, 1.0);
        self.meas = m;
    }

    pub fn precheck(&self) -> Vec<(&'static str, bool)> {
        let c = &self.cfg;
        vec![
            ("TF coils at field", self.mag.tf_state == TfState::AtField),
            ("CS flux >= 95% charged", self.mag.cs_frac() >= 0.95),
            ("TF temperature margin >= 1.0 K", self.mag.tf_margin() >= 1.0),
            ("vertical stability supply available", self.mag.vs_ok),
            ("off-site power available", self.elec.class4),
            ("vacuum vessel pressure < 1e-3 Pa", self.vessel.vacuum_ok()),
            ("first wall cooling: both pumps running", self.fw.running_pumps() >= 2 && self.fw.flow > 0.95),
            ("divertor cooling: both pumps running", self.divc.running_pumps() >= 2 && self.divc.flow > 0.95),
            ("cryostat vacuum", self.cryostat.vacuum_ok()),
            ("tritium storage sufficient", c.pulse.tritium_frac <= 0.0 || self.trit.storage > 20.0),
            ("first wall / divertor condition >= 20%", self.health.first_wall.min(self.health.divertor) >= 20.0),
            ("no LCO completion time exceeded", !self.techspec.safe_state_required()),
            ("no fire alarm in progress", !self.fire.any_active()),
            ("no pulse in progress", matches!(self.phase, Phase::Idle | Phase::Dwell | Phase::PrePulseCheck)),
        ]
    }

    pub fn set_phase(&mut self, ph: Phase) {
        if ph != self.phase {
            self.phase = ph;
            self.phase_t = 0.0;
            if ph != Phase::Idle {
                self.log.add(self.t, Severity::Info, "SEQUENCER", format!("phase -> {}", ph.label()));
            }
        }
    }

    /// Calendar time string for a simulation time value.
    pub fn plant_clock(&self, t: f64) -> String {
        crate::clock::iso(self.plant_time - self.t + t)
    }

    pub fn update_snapshot(&mut self) {
        let mut v = Snapshot::default();
        let pl = self.plasma.as_ref();
        let alive = pl.is_some_and(|p| p.alive);
        v.t = self.t;
        v.plant_time = self.plant_time;
        if let Some(p) = pl.filter(|p| p.has_out) {
            let o = &p.out;
            v.q95 = o.q95;
            v.fg = o.fg;
            v.beta_n = o.beta_n;
            v.beta_t = o.beta_t;
            v.beta_p = o.beta_p;
            v.ntm = o.ntm;
            v.locked = o.locked;
            v.vs_margin = o.vs_margin;
            v.kappa_lim = o.kappa_lim;
            v.zpos = o.zpos;
            v.p_heat = o.p_heat;
            v.p_rad = o.p_rad;
            v.p_brem = o.p_brem;
            v.p_line = o.p_line;
            v.p_sync = o.p_sync;
            v.zeff = o.zeff;
            v.c_w = o.c_w;
            v.c_he = o.c_he;
            v.c_seed = o.c_seed;
            v.c_o = o.c_o;
            v.dil = o.dil;
            v.mode = o.mode.label();
            v.p_sep = o.p_sep;
            v.p_lh = o.p_lh;
            v.n_min_lh = o.n_min_lh;
            v.nbar = o.nbar;
            v.ne0 = o.ne0;
            v.te0 = o.te0;
            v.ti0 = o.ti0;
            v.te_ped = o.te_ped;
            v.ti_ped = o.ti_ped;
            v.ne_ped = o.ne_ped;
            v.n_sep = o.n_sep;
            v.w_th = o.w_th;
            v.p_fus = o.p_fus;
            v.p_alpha = o.p_alpha;
            v.p_ohm = o.p_ohm;
            v.q_plasma = o.q_plasma;
            v.li = o.li;
            v.q0 = o.q0;
            v.v_loop = o.v_loop;
            v.f_ni = o.f_ni;
            v.f_t = o.f_t;
            v.h98 = o.h98;
            v.tau_e = o.tau_e;
            v.tau98 = o.tau98;
            v.ntm_w = o.ntm_w;
            v.p_neut = o.p_neut;
            v.n_gw = o.n_gw;
            v.elm_freq = o.elm_freq;
            v.elm_dw = o.elm_dw;
            v.elm_count = o.elm_count;
            v.saw_period = o.saw_period;
            v.saw_count = o.saw_count;
            v.alpha_ped = o.alpha_ped;
            v.alpha_crit = o.alpha_crit;
            v.rho_q1 = o.rho_q1;
            v.rho_q32 = o.rho_q32;
            v.rho_q21 = o.rho_q21;
            v.i_bs = o.i_bs;
            v.i_nbcd = o.i_nbcd;
            v.i_eccd = o.i_eccd;
            v.lp = o.lp;
            v.shine = o.shine;
            v.ec_absorb = o.ec_absorb;
            v.ic_coupling = o.ic_coupling;
            v.rho_nb = o.rho_nb;
            v.gamma_out = o.gamma_out;
            v.fuel_in = o.fuel_in;
            v.s_fus = o.s_fus;
            v.p_aux_abs = o.p_aux_abs;
            v.ip = o.ip;
        } else {
            v.mode = "-";
        }
        if !alive {
            v.p_fus = 0.0;
            v.p_alpha = 0.0;
            v.p_neut = 0.0;
            v.w_th = 0.0;
            v.q_plasma = 0.0;
            v.p_heat = 0.0;
            v.p_rad = 0.0;
            v.p_sep = 0.0;
            v.beta_n = 0.0;
            v.nbar = 0.0;
            v.te0 = 0.0;
            v.ti0 = 0.0;
            v.p_ohm = 0.0;
            v.elm_freq = 0.0;
            v.locked = false;
            v.ntm = None;
            v.vs_margin = 1.0;
            v.fg = 0.0;
            v.c_o = 0.0;
            v.p_aux_abs = 0.0;
            v.mode = if pl.is_some_and(|p| p.disrupt.is_some() && p.ip > 0.0) { "DIS" } else { "-" };
            v.ip = pl.filter(|p| p.disrupt.is_some()).map_or(0.0, |p| p.ip);
        } else if pl.is_some_and(|p| p.disrupt.is_some()) {
            v.mode = "DIS";
        }
        v.plasma = alive;
        v.pulse_active = self.phase.in_pulse();
        v.phase = self.phase.label();
        v.pulse_no = self.pulse_no;
        v.op_mode = self.op_mode().label();
        v.ip_ref = if v.pulse_active { self.refs.ip } else { 0.0 };
        v.ne_ref = self.refs.ne;
        v.pfus_ref = if self.pcs.get(crate::control::pcs::LoopTag::Pfus).active { self.refs.pfus } else { 0.0 };
        v.q_div_ref = self.refs.q_div;
        v.risk = self.meas.risk;
        v.p_nbi = self.nbi.sys.p;
        v.p_ec = self.ecrh.sys.p;
        v.p_ic = self.icrh.sys.p;
        v.p_aux = v.p_nbi + v.p_ec + v.p_ic;
        v.nbi_state = self.nbi.sys.state.label();
        v.ecrh_state = self.ecrh.sys.state.label();
        v.icrh_state = self.icrh.sys.state.label();
        v.ecrh_units_ok = self.ecrh.sys.units_ok;
        v.ecrh_units = self.ecrh.sys.units;
        v.nbi_units_ok = self.nbi.sys.units_ok;
        v.nbi_units = self.nbi.sys.units;
        v.rho_ec = self.ecrh.rho;
        v.v_cs = self.v_cs;
        v.gas = self.fuel.d2.q + self.fuel.t2.q;
        v.gas_d2 = self.fuel.d2.q;
        v.gas_t2 = self.fuel.t2.q;
        v.pellet_hz = self.fuel.pellets.freq;
        v.seed = self.x.seed_cmd;
        v.pump = self.fuel.pump();
        v.halpha_base = 0.02 * v.gas / self.cfg.fuelling.gas_max.max(1.0) + if alive { 0.05 } else { 0.0 };
        v.cs_frac = self.mag.cs_frac();
        v.cs_remaining = self.mag.cs_remaining();
        v.tf_temp = self.mag.tf_temp;
        v.tf_margin = self.mag.tf_margin();
        v.tf_state = self.mag.tf_state.label();
        v.tf_on = self.mag.tf_frac > 0.05;
        v.tf_fast_discharge = self.mag.tf_state == TfState::FastDischarge;
        v.b0 = self.mag.b0();
        v.vs_ok = self.mag.vs_ok;
        v.cryo_load = self.mag.cryo_load;
        v.cryo_cap = self.mag.site_cap.unwrap_or(f64::INFINITY).min(self.cfg.magnets.cryo_capacity * self.mag.cryo_avail);
        v.cryo_avail = self.mag.cryo_avail;
        v.tf_arc = !self.mag.coil_ok;
        v.tf_stored = self.mag.stored_energy();
        v.q_div = self.div.q_peak;
        v.t_surf = self.div.t_surf;
        v.f_rad_div = self.div.f_rad;
        v.te_target = self.div.te_target;
        v.detach = self.div.detached.label();
        v.lambda_q = self.div.lambda_q;
        v.a_wet = self.div.a_wet;
        v.elm_hif = self.x.elm_hif_last;
        v.marfe = self.div.marfe;
        v.t_out = self.pht.t_out;
        v.t_in = self.pht.t_in;
        v.p_th = self.pht.p_th;
        v.p_gross = self.pht.p_gross;
        v.turbine = self.pht.turbine_state.label();
        v.flow_frac = self.pht.flow_frac;
        v.t_out_hi = self.pht.t_out > self.pht.t_max();
        // electrical balance
        let p_hcd = self.nbi.sys.wallplug() + self.ecrh.sys.wallplug() + self.icrh.sys.wallplug();
        let (p_cryo, p_mps) = self.mag.electric_power();
        let p_pump = self.pht.pump_power();
        let p_cs = (self.v_cs * v.ip).abs() * 1.5;
        let safety = 2.0 + 1.5 * self.conf.ds_running() as f64;
        let mut rc = snapshot::Recirc {
            hcd: p_hcd,
            cryo: p_cryo,
            magnets: p_mps + p_cs,
            pumps: p_pump,
            tritium: self.cfg.site.tritium_plant,
            base: self.cfg.site.base_load,
            safety,
        };
        if !self.elec.class4 {
            rc = snapshot::Recirc { base: 0.2 * self.cfg.site.base_load, safety, ..Default::default() };
        }
        v.p_recirc = rc.hcd + rc.cryo + rc.magnets + rc.pumps + rc.tritium + rc.base + rc.safety;
        v.recirc = rc;
        v.p_net = v.p_gross - v.p_recirc;
        v.q_eng = v.p_gross / v.p_recirc.max(1e-3);
        v.grid_lost = !self.elec.class4;
        v.class4 = self.elec.class4;
        v.class3a = self.elec.class3[0];
        v.class3b = self.elec.class3[1];
        v.sbo = self.elec.sbo;
        v.battery = self.elec.battery;
        v.edg_a = self.elec.diesels[0].state.label();
        v.edg_b = self.elec.diesels[1].state.label();
        v.valve_stuck = self.fuel.d2.stuck_open;
        v.pellet_jam = self.fuel.pellets.jammed;
        v.fringe_jump = self.fringe_offset != 0.0;
        v.t_storage = self.trit.storage;
        v.t_invessel = self.trit.in_vessel;
        v.t_coolant = self.trit.coolant;
        v.t_proc_ok = self.trit.processing_ok;
        v.h_fw = self.health.first_wall;
        v.h_div = self.health.divertor;
        v.h_vessel = self.health.vessel;
        v.h_tf = self.health.tf_coils;
        v.hmode = if v.mode == "H" { 1.0 } else { 0.0 };
        v.nwl = v.p_neut * 0.8 / self.a_fw;
        v.vv_pressure = self.vessel.pressure();
        v.vv_h2_frac = self.vessel.h2_fraction();
        v.vv_o2_frac = self.vessel.o2_fraction();
        v.vv_breached = self.vessel.breached;
        v.vv_rupture_disk = self.vessel.rupture_disk_open;
        v.vacuum_ok = self.vessel.vacuum_ok();
        v.vv_water = self.vessel.water_mass;
        v.vv_vented = self.vessel.vented;
        v.vv_integrity = self.vessel.integrity;
        v.fw_flow = self.fw.flow;
        v.fw_pressure = self.fw.pressure;
        v.fw_pressure_design = self.fw.p_design;
        v.fw_inventory = self.fw.inventory / self.fw.inventory_design.max(1e-9);
        v.fw_temp = self.fw.component_temp;
        v.fw_t_out = self.fw.t_out;
        v.div_flow = self.divc.flow;
        v.div_pressure = self.divc.pressure;
        v.div_temp = self.divc.component_temp;
        v.fw_pumps = self.fw.running_pumps();
        v.div_pumps = self.divc.running_pumps();
        v.loca_in = self.fw.leak_in + self.divc.leak_in > 0.0;
        v.loca_ex = self.fw.leak_ex + self.divc.leak_ex > 0.0;
        v.fw_isolated = self.fw.isolated;
        v.cryostat_pressure = self.cryostat.pressure;
        v.cryostat_burst = self.cryostat.burst_open;
        v.vault_dac = self.conf.zone(ZoneId::Vault).dac();
        v.hall_dac = self.conf.zone(ZoneId::TokamakHall).dac();
        v.tbuild_dac = self.conf.zone(ZoneId::TritiumBuilding).dac();
        v.hall_o2 = self.conf.zone(ZoneId::TokamakHall).oxygen;
        v.vault_dp = self.conf.zone(ZoneId::Vault).dp;
        v.vault_dose = self.conf.zone(ZoneId::Vault).dose_rate;
        v.hall_dose = self.conf.zone(ZoneId::TokamakHall).dose_rate;
        v.ds_running = self.conf.ds_running();
        v.ds_operable = self.conf.ds_operable();
        v.stack_release = self.conf.stack_release;
        v.offsite_dose = self.conf.offsite_dose;
        v.decay_heat = self.conf.decay_heat;
        for (i, f) in self.fire.zones.iter().enumerate() {
            v.fires[i] = matches!(f.state, FireState::Incipient | FireState::Developing) && f.detected;
        }
        v.fire_active = v.fires.iter().any(|&b| b);
        v.protection_trip = self.protection.trip_latched;
        v.bypasses = self.protection.bypass_count();
        v.open_work_orders = self.work.open().count();
        v.lco_entered = self.techspec.entered_count();
        v.lco_overdue = self.techspec.overdue_count();
        v.safe_state_required = self.techspec.safe_state_required();
        self.v = v;
    }

    fn announce_alarms(&mut self) {
        let tags = std::mem::take(&mut self.alarms.new_raised);
        for tag in tags {
            if let Some(d) = self.alarms.def(tag)
                && let Some(pa) = d.pa
            {
                let pr = d.priority;
                self.info.pa(pr, pa);
            }
        }
    }

    pub fn export_csv(&self, path: &Path, t_from: Option<f64>) -> std::io::Result<()> {
        archive::export_csv(&self.trend, path, t_from)
    }

    pub fn mode(&self) -> Mode {
        self.plasma.as_ref().map(|p| p.mode).unwrap_or_default()
    }

    /// Pumps of a cooling loop by index (0 = FW, 1 = divertor).
    pub fn loop_mut(&mut self, idx: usize) -> &mut CoolingLoop {
        if idx == 0 { &mut self.fw } else { &mut self.divc }
    }

    pub fn pump_state(&self, lp: usize, i: usize) -> PumpState {
        let l = if lp == 0 { &self.fw } else { &self.divc };
        l.pumps[i].state
    }
}
