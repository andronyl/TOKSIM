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

pub const DT: f64 = 0.01;
pub const CIRCUMFERENCE: f64 = 18_000.0;
pub const F_REV: f64 = 299_792_458.0 / CIRCUMFERENCE;
pub const E_INJ: f64 = 450.0;
pub const E_TOP: f64 = 4700.0;
pub const SIGMA_INEL: f64 = 75e-27; // cm2 (75 mb)
pub const SECTOR_TAGS: [&str; 8] = ["S12", "S23", "S34", "S45", "S56", "S67", "S78", "S81"];
pub const BIS_INPUTS: [&str; 9] = ["PIC", "QPS", "BLM", "VAC", "RF", "LBDS", "ACCESS", "EXPERIMENTS", "SIS ORBIT"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BeamMode {
    Setup,
    Injection,
    PrepareRamp,
    Ramp,
    FlatTop,
    Squeeze,
    Adjust,
    StableBeams,
    BeamDump,
    RampDown,
    Recovery,
    NoBeam,
}

impl BeamMode {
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Beam {
    pub n_bunches: u32,
    /// protons per bunch
    pub n_pb: f64,
    /// normalised emittance [um]
    pub emit: f64,
}

impl Beam {
    pub fn empty() -> Self {
        Self { n_bunches: 0, n_pb: 0.0, emit: 2.2 }
    }
    pub fn protons(&self) -> f64 {
        f64::from(self.n_bunches) * self.n_pb
    }
    pub fn present(&self) -> bool {
        self.protons() > 1e9
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectorState {
    Off,
    Ramping,
    On,
    Quench,
    Discharge,
    Damaged,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sector {
    pub tag: String,
    pub state: SectorState,
    /// main dipole current as a fraction of the 4.7 TeV current
    pub current: f64,
    pub temp: f64,
    pub cryo_on: bool,
    pub cryo_tripped: bool,
    pub qps_ok: bool,
    /// interconnect splice resistance [nOhm] (design < 1)
    pub splice: f64,
    pub he_released: f64,
    pub o2: f64,
    pub repair_h: f64,
    pub quenches: u32,
    pub vacuum_ok: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hv {
    Off,
    Standby,
    Ramping,
    On,
}

impl Hv {
    pub fn label(self) -> &'static str {
        match self {
            Hv::Off => "OFF",
            Hv::Standby => "STANDBY",
            Hv::Ramping => "RAMPING",
            Hv::On => "READY",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Daq {
    Stopped,
    Running,
    Busy,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Experiment {
    pub tag: String,
    pub name: String,
    pub ip: u8,
    /// automatic shifter (handshakes, HV, run control) when no one is at the desk
    pub auto: bool,
    pub hv: Hv,
    pub hv_timer: f64,
    pub daq: Daq,
    pub run_no: u32,
    pub solenoid: f64,
    pub solenoid_on: bool,
    pub inj_ready: bool,
    pub beta_star_min: f64,
    /// levelling target [1e34 cm-2 s-1], 0 = no levelling
    pub level: f64,
    pub lumi: f64,
    pub delivered: f64,
    pub recorded: f64,
    pub damage: f64,
    pub events: [f64; 4],
    pub h_gg: Vec<f64>,
    pub h_mumu: Vec<f64>,
    pub significance: f64,
    pub milestones: u8,
}

pub const N_GG: usize = 60;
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Collider {
    pub t: f64,
    pub plant_time: f64,
    pub name: String,
    pub mode: BeamMode,
    pub mode_t: f64,
    pub energy: f64,
    pub beta_star: f64,
    pub beta_target: f64,
    pub separation: f64,
    pub beams: [Beam; 2],
    pub fill_bunches: u32,
    pub fill_npb: f64,
    pub auto_fill: bool,
    pub fill_no: u32,
    pub fill_start: f64,
    pub precycled: bool,
    pub precycle_t: f64,
    pub sectors: [Sector; 8],
    pub rf_on: bool,
    pub rf_ok: bool,
    pub injector_ok: bool,
    pub orbit_fb: bool,
    pub tune_fb: bool,
    pub orbit_rms: f64,
    pub tune_dev: f64,
    pub coll_ok: bool,
    pub tcdq_ok: bool,
    pub blm_factor: f64,
    pub loss: f64,
    pub loss_peak: f64,
    pub ufo: f64,
    pub permit: bool,
    pub masked: BTreeSet<String>,
    pub bis_reason: String,
    pub lbds_armed: bool,
    pub dumps: u32,
    pub async_dumps: u32,
    pub tde_temp: f64,
    pub dump_pending: Option<(f64, String)>,
    pub access_mode: bool,
    pub patrol_ok: bool,
    pub patrol_t: f64,
    pub breach: bool,
    pub person_dose: f64,
    pub exps: [Experiment; 4],
    pub power_mw: f64,
    pub grid: bool,
    /// fraction of the sectors' refrigeration delivered by the site cryoplant
    #[serde(default = "one")]
    pub cryo_supply: f64,
    /// experiment halls' electrical feeder
    #[serde(default = "yes")]
    pub exp_feed: bool,
    pub uncontrolled_losses: u32,
    pub stored_mj: f64,
    pub faults: BTreeSet<ColMalfunction>,
    pub info: PlantInfo,
    pub log: EventLog,
    pub alarms: AlarmManager<ColView>,
    pub rng: Rng,
    pub counters: BTreeMap<String, u64>,
    pub sound_serial: u64,
    pub sound_last: String,
    #[serde(skip)]
    pub trend: Option<Trend>,
    #[serde(skip)]
    pub v: ColView,
}

impl Collider {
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

    pub fn post_load(&mut self) {
        self.alarms.defs = view::col_alarms();
        if self.trend.is_none() {
            self.trend = Some(Trend::with_channels(48_000, COL_CHANNELS.len()));
        }
        self.update_view();
    }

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

    pub fn beam_present(&self) -> bool {
        self.beams.iter().any(Beam::present)
    }

    pub fn gamma(&self) -> f64 {
        self.energy / 0.938272
    }

    /// Stored energy per beam [MJ].
    pub fn beam_energy(&self, b: usize) -> f64 {
        self.beams[b].protons() * self.energy * 1.602e-10 / 1e6
    }

    /// Luminosity at an experiment [1e34 cm-2 s-1].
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
