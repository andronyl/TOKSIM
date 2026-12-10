//! HCR-18: an 18 km superconducting hadron collider on the research site, with
//! four experiments.  Proton beams are injected at 0.45 TeV, ramped to 4.7 TeV,
//! squeezed and brought into collision; the experiments record luminosity and
//! physics events while the machine protection systems (beam interlock, beam
//! loss monitors, quench protection, beam dump) keep 170 MJ beams and 7 GJ of
//! magnet energy where they belong.
//!
//! Modelled: beam modes and the fill cycle, luminosity with burn-off and
//! emittance growth, levelling, UFO loss spikes, orbit and tune feedback,
//! collimation, BLM thresholds, BIS with maskable inputs, LBDS with asynchronous
//! dumps and (instructor) total dump failure, eight sectors with powering,
//! cryogenics, quench protection, energy extraction and interconnect splices,
//! helium release and tunnel oxygen deficiency, the access system, and the
//! experiments' high voltage, DAQ, solenoids, handshakes and physics yields.
pub mod commands;
pub mod view;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::alarms::{AlarmManager, Priority};
use crate::control::eventlog::EventLog;
use crate::engine::info::{EventReport, PendingReport, PlantInfo};
use crate::engine::trend::Trend;
use crate::rng::Rng;
pub use commands::{ColCommand, ColMalfunction};
pub use view::{COL_CHANNELS, ColView};
mod machine;
mod ops;

/// Collider integration time step \[s\].
pub const DT: f64 = 0.01;
/// Ring circumference \[m\].
pub const CIRCUMFERENCE: f64 = 18_000.0;
/// Revolution frequency of a relativistic proton \[Hz\].
pub const F_REV: f64 = 299_792_458.0 / CIRCUMFERENCE;
/// Injection energy \[GeV\].
pub const E_INJ: f64 = 450.0;
/// Flat-top (collision) energy \[GeV\].
pub const E_TOP: f64 = 4700.0;
/// Cm2 (75 mb).
pub const SIGMA_INEL: f64 = 75e-27;
/// Tags of the eight arc sectors.
pub const SECTOR_TAGS: [&str; 8] = ["S12", "S23", "S34", "S45", "S56", "S67", "S78", "S81"];
/// Inputs to the beam interlock system, in display order.
pub const BIS_INPUTS: [&str; 9] = ["PIC", "QPS", "BLM", "VAC", "RF", "LBDS", "ACCESS", "EXPERIMENTS", "SIS ORBIT"];

/// The accelerator's beam mode, as broadcast to the experiments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BeamMode {
    /// Setup.
    Setup,
    /// Injection physics beam.
    Injection,
    /// Prepare ramp.
    PrepareRamp,
    /// Ramp.
    Ramp,
    /// Flat top.
    FlatTop,
    /// Squeeze.
    Squeeze,
    /// Adjust.
    Adjust,
    /// Stable beams.
    StableBeams,
    /// Beam dump.
    BeamDump,
    /// Ramp down.
    RampDown,
    /// Recovery.
    Recovery,
    /// No beam.
    NoBeam,
}

impl BeamMode {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            BeamMode::Setup => "SETUP",
            BeamMode::Injection => "INJECTION PHYSICS BEAM",
            BeamMode::PrepareRamp => "PREPARE RAMP",
            BeamMode::Ramp => "RAMP",
            BeamMode::FlatTop => "FLAT TOP",
            BeamMode::Squeeze => "SQUEEZE",
            BeamMode::Adjust => "ADJUST",
            BeamMode::StableBeams => "STABLE BEAMS",
            BeamMode::BeamDump => "BEAM DUMP",
            BeamMode::RampDown => "RAMP DOWN",
            BeamMode::Recovery => "RECOVERY",
            BeamMode::NoBeam => "NO BEAM",
        }
    }
}

/// One circulating beam.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Beam {
    /// Number of bunches.
    pub n_bunches: u32,
    /// protons per bunch
    pub n_pb: f64,
    /// normalised emittance \[um\]
    pub emit: f64,
}

impl Beam {
    /// Empty.
    pub fn empty() -> Self {
        Self { n_bunches: 0, n_pb: 0.0, emit: 2.2 }
    }
    /// Protons.
    pub fn protons(&self) -> f64 {
        f64::from(self.n_bunches) * self.n_pb
    }
    /// Present.
    pub fn present(&self) -> bool {
        self.protons() > 1e9
    }
}

/// State of an arc sector's magnet circuits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectorState {
    /// OFF.
    Off,
    /// Ramping.
    Ramping,
    /// Ready.
    On,
    /// Quench.
    Quench,
    /// Discharge.
    Discharge,
    /// Damaged.
    Damaged,
}

/// One arc sector: its main dipole circuit, cryogenics and quench protection.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sector {
    /// Tag.
    pub tag: String,
    /// Current state.
    pub state: SectorState,
    /// main dipole current as a fraction of the 4.7 TeV current
    pub current: f64,
    /// Temperature.
    pub temp: f64,
    /// Whether cryogenic on.
    pub cryo_on: bool,
    /// Whether cryogenic tripped.
    pub cryo_tripped: bool,
    /// Whether qps is healthy.
    pub qps_ok: bool,
    /// interconnect splice resistance \[nOhm\] (design < 1)
    pub splice: f64,
    /// Helium released.
    pub he_released: f64,
    /// Oxygen.
    pub o2: f64,
    /// Repair \[h\].
    pub repair_h: f64,
    /// Quenches.
    pub quenches: u32,
    /// Whether vacuum is healthy.
    pub vacuum_ok: bool,
}

/// High-voltage state of an experiment's detectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hv {
    /// OFF.
    Off,
    /// Standby.
    Standby,
    /// Ramping.
    Ramping,
    /// Ready.
    On,
}

impl Hv {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Hv::Off => "OFF",
            Hv::Standby => "STANDBY",
            Hv::Ramping => "RAMPING",
            Hv::On => "READY",
        }
    }
}

/// Data acquisition state of an experiment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Daq {
    /// Stopped.
    Stopped,
    /// Running.
    Running,
    /// Busy.
    Busy,
}

/// A collider experiment at an interaction point.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Experiment {
    /// Tag.
    pub tag: String,
    /// Name.
    pub name: String,
    /// Plasma current \[MA\].
    pub ip: u8,
    /// automatic shifter (handshakes, HV, run control) when no one is at the desk
    pub auto: bool,
    /// High voltage.
    pub hv: Hv,
    /// High voltage timer.
    pub hv_timer: f64,
    /// Daq.
    pub daq: Daq,
    /// Run no.
    pub run_no: u32,
    /// Solenoid.
    pub solenoid: f64,
    /// Whether solenoid on.
    pub solenoid_on: bool,
    /// Whether inj ready.
    pub inj_ready: bool,
    /// Beta star minimum.
    pub beta_star_min: f64,
    /// levelling target \[1e34 cm-2 s-1\], 0 = no levelling
    pub level: f64,
    /// Luminosity.
    pub lumi: f64,
    /// Delivered.
    pub delivered: f64,
    /// Recorded.
    pub recorded: f64,
    /// Damage.
    pub damage: f64,
    /// Events.
    pub events: [f64; 4],
    /// Gg height.
    pub h_gg: Vec<f64>,
    /// Mumu height.
    pub h_mumu: Vec<f64>,
    /// Significance.
    pub significance: f64,
    /// Milestones.
    pub milestones: u8,
}

/// Number of bins in the two-photon invariant-mass histogram.
pub const N_GG: usize = 60;
/// Number of bins in the dimuon invariant-mass histogram.
pub const N_MM: usize = 40;

/// Poisson-distributed event count with mean `lam`.
fn poisson(rng: &mut Rng, lam: f64) -> f64 {
    if lam <= 0.0 {
        0.0
    } else if lam < 0.05 {
        if rng.random() < lam { 1.0 } else { 0.0 }
    } else if lam < 30.0 {
        let l = (-lam).exp();
        let (mut k, mut p) = (0.0, 1.0);
        loop {
            p *= rng.random();
            if p <= l {
                return k;
            }
            k += 1.0;
        }
    } else {
        rng.gauss(lam, lam.sqrt()).round().max(0.0)
    }
}

fn experiment(tag: &str, name: &str, ip: u8, bmin: f64, level: f64) -> Experiment {
    Experiment {
        tag: tag.into(),
        name: name.into(),
        ip,
        auto: true,
        hv: Hv::Standby,
        hv_timer: 0.0,
        daq: Daq::Stopped,
        run_no: 1000 + u32::from(ip) * 100,
        solenoid: 1.0,
        solenoid_on: true,
        inj_ready: true,
        beta_star_min: bmin,
        level,
        lumi: 0.0,
        delivered: 0.0,
        recorded: 0.0,
        damage: 0.0,
        events: [0.0; 4],
        h_gg: vec![0.0; N_GG],
        h_mumu: vec![0.0; N_MM],
        significance: 0.0,
        milestones: 0,
    }
}

/// The HCR-18 hadron collider: magnets, beams, machine protection and experiments.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Collider {
    /// Time \[s\].
    pub t: f64,
    /// Plant time.
    pub plant_time: f64,
    /// Name.
    pub name: String,
    /// Operating mode.
    pub mode: BeamMode,
    /// Mode time.
    pub mode_t: f64,
    /// Energy.
    pub energy: f64,
    /// Beta star.
    pub beta_star: f64,
    /// Beta target.
    pub beta_target: f64,
    /// Separation.
    pub separation: f64,
    /// Beams.
    pub beams: [Beam; 2],
    /// Fill bunches.
    pub fill_bunches: u32,
    /// Fill npb.
    pub fill_npb: f64,
    /// Whether auto fill.
    pub auto_fill: bool,
    /// Fill no.
    pub fill_no: u32,
    /// Fill start.
    pub fill_start: f64,
    /// Whether it is precycled.
    pub precycled: bool,
    /// Precycle time.
    pub precycle_t: f64,
    /// Sectors.
    pub sectors: [Sector; 8],
    /// Whether RF on.
    pub rf_on: bool,
    /// Whether RF is healthy.
    pub rf_ok: bool,
    /// Whether injector is healthy.
    pub injector_ok: bool,
    /// Whether orbit feedback.
    pub orbit_fb: bool,
    /// Whether tune feedback.
    pub tune_fb: bool,
    /// Orbit rms.
    pub orbit_rms: f64,
    /// Tune dev.
    pub tune_dev: f64,
    /// Whether collimator is healthy.
    pub coll_ok: bool,
    /// Whether tcdq is healthy.
    pub tcdq_ok: bool,
    /// Beam loss monitor factor.
    pub blm_factor: f64,
    /// Loss.
    pub loss: f64,
    /// Loss peak.
    pub loss_peak: f64,
    /// Ufo.
    pub ufo: f64,
    /// Whether permit.
    pub permit: bool,
    /// Masked.
    pub masked: BTreeSet<String>,
    /// Bis reason.
    pub bis_reason: String,
    /// Whether beam dump armed.
    pub lbds_armed: bool,
    /// Dumps.
    pub dumps: u32,
    /// Async dumps.
    pub async_dumps: u32,
    /// Dump block temperature.
    pub tde_temp: f64,
    /// Dump pending, if any.
    pub dump_pending: Option<(f64, String)>,
    /// Whether access mode.
    pub access_mode: bool,
    /// Whether patrol is healthy.
    pub patrol_ok: bool,
    /// Patrol time.
    pub patrol_t: f64,
    /// Whether breach.
    pub breach: bool,
    /// Person dose.
    pub person_dose: f64,
    /// Exps.
    pub exps: [Experiment; 4],
    /// Power \[MW\].
    pub power_mw: f64,
    /// Whether grid.
    pub grid: bool,
    /// fraction of the sectors' refrigeration delivered by the site cryoplant
    #[serde(default = "one")]
    pub cryo_supply: f64,
    /// experiment halls' electrical feeder
    #[serde(default = "yes")]
    pub exp_feed: bool,
    /// Uncontrolled losses.
    pub uncontrolled_losses: u32,
    /// Stored \[MJ\].
    pub stored_mj: f64,
    /// Active instructor faults.
    pub faults: BTreeSet<ColMalfunction>,
    /// Info.
    pub info: PlantInfo,
    /// Event log.
    pub log: EventLog,
    /// Alarm manager.
    pub alarms: AlarmManager<ColView>,
    /// Random number generator.
    pub rng: Rng,
    /// Counters.
    pub counters: BTreeMap<String, u64>,
    /// Sound serial.
    pub sound_serial: u64,
    /// Sound last.
    pub sound_last: String,
    /// Historian, if any.
    #[serde(skip)]
    pub trend: Option<Trend>,
    /// Current view (what displays and alarms read).
    #[serde(skip)]
    pub v: ColView,
}

impl Collider {
    /// Create a new collider.
    pub fn new(seed: u64) -> Self {
        let sectors = std::array::from_fn(|i| Sector {
            tag: SECTOR_TAGS[i].into(),
            state: SectorState::On,
            current: E_INJ / E_TOP,
            temp: 1.9,
            cryo_on: true,
            cryo_tripped: false,
            qps_ok: true,
            splice: 0.3 + 0.1 * i as f64 % 0.4,
            he_released: 0.0,
            o2: 20.9,
            repair_h: 0.0,
            quenches: 0,
            vacuum_ok: true,
        });
        let mut c = Self {
            t: 0.0,
            plant_time: 0.0,
            name: "HCR-18  Hadron Collider Ring".into(),
            mode: BeamMode::NoBeam,
            mode_t: 0.0,
            energy: E_INJ,
            beta_star: 11.0,
            beta_target: 0.40,
            separation: 1.0,
            beams: [Beam::empty(), Beam::empty()],
            fill_bunches: 2016,
            fill_npb: 1.15e11,
            auto_fill: true,
            fill_no: 7100,
            fill_start: 0.0,
            precycled: true,
            precycle_t: 0.0,
            sectors,
            rf_on: true,
            rf_ok: true,
            injector_ok: true,
            orbit_fb: true,
            tune_fb: true,
            orbit_rms: 12.0,
            tune_dev: 0.0,
            coll_ok: true,
            tcdq_ok: true,
            blm_factor: 1.0,
            loss: 0.0,
            loss_peak: 0.0,
            ufo: 0.0,
            permit: true,
            masked: BTreeSet::new(),
            bis_reason: String::new(),
            lbds_armed: true,
            dumps: 0,
            async_dumps: 0,
            tde_temp: 25.0,
            dump_pending: None,
            access_mode: false,
            patrol_ok: true,
            patrol_t: 0.0,
            breach: false,
            person_dose: 0.0,
            exps: [
                experiment("GPD-A", "General-purpose detector A", 1, 0.40, 0.0),
                experiment("HIX", "Heavy-ion experiment", 2, 10.0, 0.05),
                experiment("GPD-B", "General-purpose detector B", 5, 0.40, 0.0),
                experiment("FWD", "Forward / flavour experiment", 8, 3.0, 0.4),
            ],
            power_mw: 0.0,
            cryo_supply: 1.0,
            exp_feed: true,
            grid: true,
            uncontrolled_losses: 0,
            stored_mj: 0.0,
            faults: BTreeSet::new(),
            info: PlantInfo::default(),
            log: EventLog::default(),
            alarms: AlarmManager::with_defs(view::col_alarms()),
            rng: Rng::new(seed, 51),
            counters: BTreeMap::new(),
            sound_serial: 0,
            sound_last: String::new(),
            trend: None,
            v: ColView::default(),
        };
        c.log.add(0.0, Severity::Info, "HCR", "HCR-18: magnets at injection current, no beam");
        c.post_load();
        c
    }

    /// Restore derived state after loading a save.
    pub fn post_load(&mut self) {
        self.alarms.defs = view::col_alarms();
        if self.trend.is_none() {
            self.trend = Some(Trend::with_channels(48_000, COL_CHANNELS.len()));
        }
        self.update_view();
    }

    /// Plant clock text for time `t`.
    pub fn clock(&self, t: f64) -> String {
        crate::clock::iso(self.plant_time - self.t + t)
    }

    fn sound(&mut self, what: &str) {
        self.sound_serial += 1;
        self.sound_last = what.to_string();
    }

    fn set_mode(&mut self, m: BeamMode) {
        if self.mode != m {
            self.log.add(self.t, Severity::Info, "BEAM MODE", format!("{} -> {}", self.mode.label(), m.label()));
            self.mode = m;
            self.mode_t = 0.0;
        }
    }

    /// Beam present.
    pub fn beam_present(&self) -> bool {
        self.beams.iter().any(Beam::present)
    }

    /// Gamma.
    pub fn gamma(&self) -> f64 {
        self.energy / 0.938272
    }

    /// Stored energy per beam \[MJ\].
    pub fn beam_energy(&self, b: usize) -> f64 {
        self.beams[b].protons() * self.energy * 1.602e-10 / 1e6
    }

    /// Luminosity at an experiment \[1e34 cm-2 s-1\].
    fn luminosity(&self, e: &Experiment) -> f64 {
        let b1 = &self.beams[0];
        let b2 = &self.beams[1];
        if !b1.present() || !b2.present() {
            return 0.0;
        }
        let nb = f64::from(b1.n_bunches.min(b2.n_bunches))
            * if e.ip == 2 {
                0.4
            } else if e.ip == 8 {
                0.85
            } else {
                1.0
            };
        let beta = self.beta_star.max(e.beta_star_min);
        let emit = 0.5 * (b1.emit + b2.emit) * 1e-6;
        // crossing-angle reduction for the squeezed IPs
        let f = if beta < 1.0 { 0.62 + 0.38 * beta } else { 0.95 };
        let l_m2 = nb * b1.n_pb * b2.n_pb * F_REV * self.gamma() / (4.0 * std::f64::consts::PI * emit * beta) * f;
        let l = l_m2 * 1e-4 / 1e34 * (1.0 - self.separation).max(0.0);
        if e.level > 0.0 && self.mode == BeamMode::StableBeams { l.min(e.level) } else { l }
    }

    // ================================================================= main step
    /// Advance the model by one time step.
    pub fn step(&mut self, grid: bool) {
        let dt = DT;
        self.t += dt;
        self.plant_time += dt;
        self.mode_t += dt;
        self.info.set_clock(self.t);
        self.grid = grid && !self.faults.contains(&ColMalfunction::PowerCut);
        self.access_and_safety(dt);
        self.magnets(dt);
        self.beam_dynamics(dt);
        self.machine_protection(dt);
        self.sequencer(dt);
        self.experiments(dt);
        self.power_mw = if self.grid {
            12.0 + self.sectors.iter().filter(|s| s.cryo_on && !s.cryo_tripped).count() as f64 * 3.2
                + if self.rf_on { 9.0 } else { 0.0 }
                + self.sectors.iter().map(|s| 2.5 * s.current * s.current).sum::<f64>()
                + if self.mode == BeamMode::Ramp { 18.0 } else { 0.0 }
                + if self.exp_feed { self.exps.iter().map(|e| if e.solenoid_on { 2.0 } else { 0.5 }).sum::<f64>() } else { 0.0 }
        } else {
            0.0
        };
        self.pending_reports();
        self.update_view();
        let v = self.v.clone();
        self.alarms.evaluate(self.t, &v, dt, &mut self.log);
        let raised = std::mem::take(&mut self.alarms.new_raised);
        for tag in raised {
            if let Some(d) = self.alarms.def(tag)
                && let Some(pa) = d.pa
            {
                let pr = d.priority;
                self.info.pa(pr, pa);
            }
        }
        if let Some(tr) = self.trend.as_mut()
            && ((self.t * 100.0).round() as u64).is_multiple_of(10)
        {
            let row: Vec<f64> = COL_CHANNELS.iter().map(|c| (c.2)(&self.v)).collect();
            tr.append_row(self.t, &row);
        }
    }

    // ----------------------------------------------------------- access / ODH
    fn access_and_safety(&mut self, dt: f64) {
        if self.patrol_t > 0.0 {
            self.patrol_t -= dt;
            if self.patrol_t <= 0.0 {
                self.patrol_ok = true;
                self.log.add(self.t, Severity::Info, "ACCESS", "tunnel patrol complete: beam zone closed and searched");
            }
        }
        if self.faults.contains(&ColMalfunction::AccessBreach) && !self.breach {
            self.breach = true;
            self.patrol_ok = false;
            self.log.add(self.t, Severity::Alarm, "ACCESS", "ACCESS DOOR FORCED: person in the beam zone (sector S45 access point)");
            self.info.queue_report(self.t, "Access safety event", "access door forced open in the beam zone");
            if self.beam_present() {
                self.info.pa(Priority::Emergency, "Attention all personnel. Access violation in the collider tunnel with beam.");
            }
        }
        if self.breach && self.beam_present() {
            // stray radiation from losses at the collimators reaches the access point
            let rate_msv_h = 0.5 + 200.0 * self.loss.min(5.0) * (self.energy / E_TOP);
            self.person_dose += rate_msv_h * dt / 3600.0;
        }
        for s in &mut self.sectors {
            // helium released into the tunnel displaces oxygen; ventilation clears it
            let target = 20.9 - (s.he_released * 0.004).min(14.0);
            s.o2 += (target - s.o2) * (dt / 120.0);
            s.he_released = (s.he_released - dt * 0.5).max(0.0);
        }
    }
}

fn one() -> f64 {
    1.0
}

fn yes() -> bool {
    true
}
