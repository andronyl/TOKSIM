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
        self.n_bunches as f64 * self.n_pb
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
        run_no: 1000 + ip as u32 * 100,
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
        let secs = crate::engine::PLANT_EPOCH + (self.plant_time - self.t + t) as i64;
        chrono::DateTime::from_timestamp(secs, 0).map(|d| d.naive_utc().format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default()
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
        self.beams.iter().any(|b| b.present())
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
        let nb = b1.n_bunches.min(b2.n_bunches) as f64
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
            && (self.t * 100.0).round() as u64 % 10 == 0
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
        for s in self.sectors.iter_mut() {
            // helium released into the tunnel displaces oxygen; ventilation clears it
            let target = 20.9 - (s.he_released * 0.004).min(14.0);
            s.o2 += (target - s.o2) * (dt / 120.0);
            s.he_released = (s.he_released - dt * 0.5).max(0.0);
        }
    }

    // ----------------------------------------------------------- magnets / cryo
    fn magnets(&mut self, dt: f64) {
        let target_i = self.energy / E_TOP;
        let grid = self.grid;
        let mut events: Vec<(usize, &'static str)> = Vec::new();
        for (i, s) in self.sectors.iter_mut().enumerate() {
            // cryogenics: 1.9 K superfluid helium
            if !grid || s.cryo_tripped || !s.cryo_on {
                s.temp += dt * 0.6 / 60.0 * if s.temp < 4.5 { 1.0 } else { 3.0 };
            } else if s.state != SectorState::Damaged {
                let floor = 1.9;
                let supply = self.cryo_supply.clamp(0.0, 1.5);
                let rate = if s.temp > 4.5 { 4.0 / 3600.0 } else { 1.2 / 3600.0 } * supply.min(1.0);
                s.temp = (s.temp - rate * dt * (s.temp - floor + 0.05) * 3.0).max(floor);
                // refrigeration deficit from the shared cryoplant: the sector drifts warm
                if supply < 1.0 {
                    s.temp += dt * (1.0 - supply) * 0.15 / 60.0;
                }
            }
            s.temp = s.temp.min(300.0);
            match s.state {
                SectorState::On | SectorState::Ramping => {
                    let rate = 1.0 / 900.0; // full range in ~15 min
                    let d = target_i - s.current;
                    s.current += d.clamp(-rate * dt, rate * dt);
                    s.state = if d.abs() > 1e-4 { SectorState::Ramping } else { SectorState::On };
                    if !grid {
                        s.state = SectorState::Discharge;
                        events.push((i, "powering failure: fast power abort"));
                    } else if s.temp > 2.15 {
                        s.state = SectorState::Discharge;
                        events.push((i, "cryo conditions lost: slow power abort"));
                    }
                }
                SectorState::Discharge => {
                    s.current = (s.current - s.current * dt / 120.0 - dt * 1e-4).max(0.0);
                    if s.current <= 0.0 {
                        s.state = SectorState::Off;
                    }
                }
                SectorState::Quench => {
                    // energy extraction into the dump resistors (tau 100 s); the
                    // quench heats the magnets, cryo recovers in hours
                    s.current = (s.current - s.current * dt / 100.0 - dt * 1e-4).max(0.0);
                    s.temp = s.temp.max(20.0 + 20.0 * s.current);
                    if s.current <= 0.0 {
                        s.state = SectorState::Off;
                    }
                }
                SectorState::Off => s.current = (s.current - dt / 60.0).max(0.0),
                SectorState::Damaged => {
                    s.current = 0.0;
                    if s.repair_h > 0.0 {
                        s.repair_h -= dt / 3600.0;
                        if s.repair_h <= 0.0 {
                            s.state = SectorState::Off;
                            s.splice = 0.4;
                            s.qps_ok = true;
                            s.vacuum_ok = true;
                            s.temp = 4.5;
                            events.push((i, "repair complete: sector available (cool-down)"));
                        }
                    }
                }
            }
        }
        for (i, why) in events {
            let tag = self.sectors[i].tag.clone();
            self.log.add(self.t, Severity::Alarm, "POWERING", format!("{tag}: {why}"));
            self.precycled = false;
        }
        // splice failure: a high-resistance interconnect at high current burns through
        for i in 0..8 {
            let s = &self.sectors[i];
            if s.splice > 50.0 && s.current > 0.55 && matches!(s.state, SectorState::On | SectorState::Ramping) {
                self.splice_burn(i);
            }
        }
        // training quench during ramps at high field (rare)
        if self.mode == BeamMode::Ramp && self.energy > 3500.0 {
            let p = if self.faults.contains(&ColMalfunction::TrainingQuench) { 0.02 } else { 2e-6 };
            if self.rng.random() < p * dt * 100.0 {
                let i = self.rng.below(8) as usize;
                self.faults.remove(&ColMalfunction::TrainingQuench);
                self.quench(i, "training quench during the ramp");
            }
        }
    }

    pub fn quench(&mut self, i: usize, why: &str) {
        let s = &mut self.sectors[i];
        if !matches!(s.state, SectorState::On | SectorState::Ramping) {
            return;
        }
        s.quenches += 1;
        let tag = s.tag.clone();
        let current = s.current;
        if s.qps_ok && !self.faults.contains(&ColMalfunction::QpsFail) {
            s.state = SectorState::Quench;
            self.log.add(self.t, Severity::Alarm, "QPS", format!("{tag}: QUENCH ({why}) - heaters fired, energy extraction open"));
            self.info.soe(self.t, "QPS", &format!("{tag} quench: {why}"), true);
            self.info.queue_report(self.t, &format!("Magnet quench in {tag}"), why);
            self.sound("quench");
        } else {
            // undetected quench: the hot spot burns through at full current
            s.state = SectorState::Damaged;
            s.repair_h = 2400.0;
            s.he_released += 6000.0 * current;
            s.vacuum_ok = false;
            self.log.add(self.t, Severity::Alarm, "QPS", format!("{tag}: QUENCH NOT DETECTED - magnet burn-through, helium release"));
            self.info.queue_report(self.t, &format!("Magnet destruction in {tag}"), &format!("{why}; quench protection failed"));
            self.info.pa(Priority::Emergency, "Attention all personnel. Helium release in the collider tunnel. Evacuate the tunnel.");
            self.sound("splice");
        }
        self.precycled = false;
    }

    fn splice_burn(&mut self, i: usize) {
        let s = &mut self.sectors[i];
        let tag = s.tag.clone();
        let current = s.current;
        s.state = SectorState::Damaged;
        s.repair_h = 4000.0;
        s.he_released += 6000.0 * current + 2000.0;
        s.vacuum_ok = false;
        s.temp = 80.0;
        self.precycled = false;
        self.count("splice");
        self.sound("splice");
        self.log.add(self.t, Severity::Alarm, "QPS", format!("{tag}: INTERCONNECT SPLICE FAILURE - electrical arc, helium release, magnets displaced"));
        self.info.soe(self.t, "QPS", &format!("{tag}: splice arc"), true);
        self.info.queue_report(self.t, &format!("Interconnect splice failure in {tag}"), "high-resistance busbar splice burnt through during the ramp");
        self.info.note_cause(self.t, "busbar interconnect splice resistance far above specification (not measured since installation)");
        self.info.pa(Priority::Emergency, "Attention all personnel. Major helium release in the collider tunnel. Evacuate the tunnel immediately.");
    }

    fn count(&mut self, k: &str) {
        *self.counters.entry(k.to_string()).or_insert(0) += 1;
    }

    // ----------------------------------------------------------- beams
    fn beam_dynamics(&mut self, dt: f64) {
        // RF
        let rf_fault = self.faults.contains(&ColMalfunction::RfTrip);
        if (rf_fault || !self.grid) && self.rf_ok {
            self.rf_ok = false;
            self.log.add(self.t, Severity::Alarm, "RF", "RF cavities tripped");
        }
        // orbit and tune
        let fb = self.orbit_fb && !self.faults.contains(&ColMalfunction::OrbitDrift);
        if fb {
            self.orbit_rms += (12.0 - self.orbit_rms) * dt / 5.0;
        } else {
            let drift = if self.faults.contains(&ColMalfunction::OrbitDrift) { 40.0 } else { 6.0 };
            self.orbit_rms += dt * drift / 60.0 * (1.0 + 0.3 * self.rng.gauss(0.0, 1.0));
        }
        self.orbit_rms = self.orbit_rms.clamp(5.0, 3000.0);
        let ramping = matches!(self.mode, BeamMode::Ramp | BeamMode::Squeeze);
        if self.tune_fb {
            self.tune_dev *= 1.0 - dt / 3.0;
        } else if ramping {
            self.tune_dev += dt * 0.0004;
        }
        if !self.beam_present() {
            self.loss = 0.0;
            self.ufo = 0.0;
            self.stored_mj = 0.0;
            return;
        }
        let e = self.energy;
        let intensity = self.beams.iter().map(|b| b.protons()).sum::<f64>() / 4.6e14;
        // UFO loss spikes: falling dust grains, more frequent at high intensity
        let ufo_rate = (4.0 + if self.faults.contains(&ColMalfunction::UfoStorm) { 400.0 } else { 0.0 }) / 3600.0 * intensity.max(0.05);
        if self.rng.random() < ufo_rate * dt {
            let mu = if self.faults.contains(&ColMalfunction::UfoStorm) { -0.5 } else { -2.0 };
            let a = (self.rng.gauss(mu, 0.95)).exp();
            self.ufo = self.ufo.max(a);
            self.count("ufo");
        }
        self.ufo *= 1.0 - (dt / 0.004).min(1.0) * 0.4;
        // collimation inefficiency and orbit/tune excursions
        let coll = if self.coll_ok && !self.faults.contains(&ColMalfunction::CollimatorFault) { 1.0 } else { 6.0 };
        let base = 0.04 * coll * intensity.max(0.02) * (e / E_TOP).powf(0.6) + (self.orbit_rms / 400.0).powi(2) + (self.tune_dev / 0.01).powi(2);
        let rf = if self.rf_ok && self.rf_on { 0.0 } else { (0.3 + 0.05 * self.mode_t_rf()).min(8.0) * (e / E_TOP) };
        self.loss = base + rf + self.ufo;
        self.loss_peak = self.loss_peak.max(self.loss) * (1.0 - dt / 60.0) + self.loss * dt / 60.0;
        // beam lifetime: burn-off, residual gas, losses
        let l_tot: f64 = self.exps.iter().map(|x| x.lumi).sum::<f64>() * 1e34;
        let gas = if self.sectors.iter().all(|s| s.vacuum_ok) { 1.0 / (150.0 * 3600.0) } else { 1.0 / 60.0 };
        let loss_life = base * 1.0 / (30.0 * 3600.0) + rf / 600.0;
        for b in 0..2 {
            let n = self.beams[b].protons();
            if n <= 0.0 {
                continue;
            }
            let burn = l_tot * SIGMA_INEL / n;
            let rate = burn + gas + loss_life;
            self.beams[b].n_pb *= 1.0 - rate * dt;
            // intra-beam scattering growth (faster at injection energy)
            let ibs = if e < 1000.0 { 0.12 } else { 0.025 } / 3600.0;
            self.beams[b].emit *= 1.0 + ibs * dt;
            if self.beams[b].n_pb < 1e8 {
                self.beams[b] = Beam::empty();
            }
        }
        // quench from losses (beam-induced): quench level falls with energy
        let q_level = 3.0 * (E_TOP / e).powf(0.7);
        if self.loss > q_level * 1.0 && e > 2000.0 {
            let i = self.rng.below(8) as usize;
            self.quench(i, "beam-induced quench (losses above the quench level)");
        }
        // collision debris on detectors that are not in a safe state
        let dangerous = matches!(self.mode, BeamMode::Injection | BeamMode::BeamDump) || self.ufo > 0.8;
        if dangerous {
            for x in self.exps.iter_mut() {
                if x.hv == Hv::On && self.loss > 0.5 {
                    x.damage = (x.damage + dt * 0.002 * self.loss).min(1.0);
                }
            }
        }
        self.stored_mj = self.beam_energy(0) + self.beam_energy(1);
    }

    fn mode_t_rf(&self) -> f64 {
        if self.rf_ok && self.rf_on { 0.0 } else { self.mode_t.min(60.0) }
    }

    // ----------------------------------------------------------- protection
    fn bis_inputs(&self) -> [(bool, &'static str); 9] {
        let powering_ok = self.sectors.iter().all(|s| matches!(s.state, SectorState::On | SectorState::Ramping));
        let qps_ok = self.sectors.iter().all(|s| s.state != SectorState::Quench && s.state != SectorState::Damaged);
        let blm_ok = self.loss < 1.0 * self.blm_factor;
        let vac_ok = self.sectors.iter().all(|s| s.vacuum_ok) && !self.faults.contains(&ColMalfunction::VacuumLeak);
        let rf_ok = self.rf_ok && self.rf_on;
        let lbds_ok = self.lbds_armed;
        let access_ok = !self.access_mode && self.patrol_ok && !self.breach;
        let injecting = matches!(self.mode, BeamMode::Injection | BeamMode::Setup);
        let exp_ok = !injecting || self.exps.iter().all(|x| x.inj_ready);
        let sis_ok = self.orbit_rms < 300.0 || self.energy < 1000.0;
        [
            (powering_ok, "powering interlock: circuit not powered"),
            (qps_ok, "quench protection"),
            (blm_ok, "beam loss above BLM threshold"),
            (vac_ok, "vacuum valve closing"),
            (rf_ok, "RF trip"),
            (lbds_ok, "beam dump system not ready"),
            (access_ok, "access system: beam zone not secure"),
            (exp_ok, "experiment not ready for injection"),
            (sis_ok, "software interlock: orbit out of tolerance"),
        ]
    }

    fn machine_protection(&mut self, dt: f64) {
        if self.faults.contains(&ColMalfunction::VacuumLeak) && self.sectors[5].vacuum_ok {
            self.sectors[5].vacuum_ok = false;
            self.log.add(self.t, Severity::Alarm, "VACUUM", "S67: beam vacuum pressure rise - sector valves closing");
        }
        let inputs = self.bis_inputs();
        let mut ok = true;
        let mut reason = String::new();
        for (i, (good, why)) in inputs.iter().enumerate() {
            if !good && !self.masked.contains(BIS_INPUTS[i]) {
                ok = false;
                if reason.is_empty() {
                    reason = why.to_string();
                }
            }
        }
        // spontaneous kicker firing (erratic) gives an asynchronous dump
        if self.faults.contains(&ColMalfunction::KickerErratic) && self.beam_present() {
            self.faults.remove(&ColMalfunction::KickerErratic);
            self.dump(true, "dump kicker erratic (spontaneous firing)");
        }
        if self.permit && !ok {
            self.log.add(self.t, Severity::Alarm, "BIS", format!("BEAM PERMIT REMOVED: {reason}"));
            self.info.soe(self.t, "BIS", &reason, self.beam_present());
        }
        self.permit = ok;
        self.bis_reason = reason.clone();
        if !ok && self.beam_present() && self.dump_pending.is_none() {
            self.dump(false, &reason);
        }
        // a failed dump: the beam stays in the machine until the orbit or a
        // quench drives it into the aperture
        if let Some((t0, why)) = self.dump_pending.clone() {
            let since = self.t - t0;
            let lost =
                since > 2.0 && (self.sectors.iter().any(|s| !matches!(s.state, SectorState::On | SectorState::Ramping)) || self.loss > 1.0 || since > 20.0);
            if lost && self.beam_present() {
                self.uncontrolled_loss(&why);
            }
        }
        // dump block cools down
        self.tde_temp += (25.0 - self.tde_temp) * dt / 7200.0;
    }

    pub fn dump(&mut self, forced_async: bool, why: &str) {
        if !self.beam_present() {
            return;
        }
        if self.faults.contains(&ColMalfunction::DumpFail) {
            if self.dump_pending.is_none() {
                self.dump_pending = Some((self.t, why.to_string()));
                self.log.add(self.t, Severity::Alarm, "LBDS", format!("DUMP REQUEST ({why}) - KICKERS DID NOT FIRE (both trigger channels)"));
                self.info.queue_report(self.t, "Beam dump failure", "LBDS trigger failed on both redundant channels");
                self.info.pa(Priority::Emergency, "Attention collider control room. Beam dump failure. Beam dump failure.");
            }
            return;
        }
        let energy = self.stored_mj;
        let asynch = forced_async || self.rng.random() < 0.003;
        self.dumps += 1;
        self.tde_temp += energy * 0.9;
        self.log.add(self.t, Severity::Warn, "LBDS", format!("beams dumped ({why}); {:.0} MJ into the dump blocks", energy));
        self.info.soe(self.t, "LBDS", &format!("beam dump: {why}"), false);
        self.sound("dump");
        if asynch {
            self.async_dumps += 1;
            self.log.add(self.t, Severity::Alarm, "LBDS", "ASYNCHRONOUS DUMP: beam swept across the extraction aperture");
            if self.tcdq_ok && !self.faults.contains(&ColMalfunction::TcdqMispositioned) {
                // the protection absorber takes the swept bunches; nearby magnets quench
                let i = 5;
                if self.energy > 2000.0 {
                    self.quench(i, "asynchronous dump: losses on the extraction protection");
                }
            } else {
                let i = 5;
                self.sectors[i].state = SectorState::Damaged;
                self.sectors[i].repair_h = 1500.0;
                self.sectors[i].vacuum_ok = false;
                self.log.add(self.t, Severity::Alarm, "LBDS", "extraction protection out of position: swept beam hit the superconducting magnets (S67)");
                self.info.queue_report(self.t, "Asynchronous dump with absorber out of position", "swept beam damaged magnets downstream of the extraction");
            }
            self.info.queue_report(self.t, "Asynchronous beam dump", why);
        }
        self.beams = [Beam::empty(), Beam::empty()];
        self.separation = 1.0;
        self.set_mode(BeamMode::BeamDump);
    }

    fn uncontrolled_loss(&mut self, why: &str) {
        let energy = self.stored_mj;
        let i = self.rng.below(8) as usize;
        let s = &mut self.sectors[i];
        s.state = SectorState::Damaged;
        s.repair_h = 6000.0;
        s.vacuum_ok = false;
        s.he_released += 4000.0;
        s.temp = 60.0;
        let tag = s.tag.clone();
        self.beams = [Beam::empty(), Beam::empty()];
        self.dump_pending = None;
        self.uncontrolled_losses += 1;
        self.count("uncontrolled");
        self.sound("splice");
        self.log.add(
            self.t,
            Severity::Alarm,
            "MACHINE PROTECTION",
            format!("UNCONTROLLED BEAM LOSS: {energy:.0} MJ deposited in {tag} - vacuum chamber perforated, magnets destroyed"),
        );
        self.info.queue_report(self.t, &format!("Uncontrolled beam loss in {tag}"), &format!("beam not extracted after dump request ({why})"));
        self.info.note_cause(self.t, "beam dump kickers failed on both trigger channels");
        self.info.pa(Priority::Emergency, "Attention all personnel. Uncontrolled beam loss in the collider. Helium release. Evacuate the tunnel.");
        self.set_mode(BeamMode::Recovery);
    }

    // ----------------------------------------------------------- sequencer
    fn sequencer(&mut self, dt: f64) {
        if self.precycle_t > 0.0 {
            self.precycle_t -= dt;
            if self.precycle_t <= 0.0 {
                self.precycled = true;
                self.log.add(self.t, Severity::Info, "POWERING", "precycle complete: magnets at injection current");
            }
        }
        match self.mode {
            BeamMode::Injection => {
                // trains of 144 bunches every 20 s until the filling scheme is complete
                if self.auto_fill && self.permit && self.injector_ok && !self.faults.contains(&ColMalfunction::InjectorFault) && self.mode_t > 20.0 {
                    let k = ((self.mode_t / 20.0) as u64).saturating_sub(1);
                    let b = (k % 2) as usize;
                    let want = self.fill_bunches;
                    let next = (self.beams[b].n_bunches + 144).min(want);
                    if self.beams[b].n_bunches < want && self.mode_t % 20.0 < dt * 1.5 {
                        if self.beams[b].n_bunches == 0 {
                            self.beams[b].n_pb = self.fill_npb;
                            self.beams[b].emit = 2.1 + 0.2 * self.rng.random();
                        }
                        self.beams[b].n_bunches = next;
                        self.log.add(self.t, Severity::Info, "INJECTION", format!("B{} injected train: {} bunches", b + 1, next));
                    }
                    if self.beams.iter().all(|x| x.n_bunches >= want) {
                        self.set_mode(BeamMode::PrepareRamp);
                    }
                }
            }
            BeamMode::Ramp => {
                // 0.45 -> 4.7 TeV in about 12 minutes
                if self.sectors.iter().all(|s| matches!(s.state, SectorState::On | SectorState::Ramping)) {
                    self.energy = (self.energy + 6.0 * dt).min(E_TOP);
                }
                if self.energy >= E_TOP {
                    self.set_mode(BeamMode::FlatTop);
                }
            }
            BeamMode::Squeeze => {
                let t = self.beta_target;
                self.beta_star = (self.beta_star * (1.0 - dt / 120.0)).max(t);
                if (self.beta_star - t).abs() < 1e-6 {
                    self.set_mode(BeamMode::Adjust);
                }
            }
            BeamMode::Adjust => {
                self.separation = (self.separation - dt / 60.0).max(0.0);
            }
            BeamMode::BeamDump => {
                if self.mode_t > 30.0 {
                    if self.energy > E_INJ + 1.0 {
                        self.set_mode(BeamMode::RampDown);
                    } else {
                        self.set_mode(BeamMode::NoBeam);
                    }
                }
            }
            BeamMode::RampDown => {
                self.beta_star = (self.beta_star * (1.0 + dt / 200.0)).min(11.0);
                self.energy = (self.energy - 10.0 * dt).max(E_INJ);
                if self.energy <= E_INJ && self.beta_star >= 11.0 {
                    self.set_mode(BeamMode::NoBeam);
                }
            }
            BeamMode::Recovery | BeamMode::NoBeam | BeamMode::Setup => {
                if !self.sectors.iter().all(|s| matches!(s.state, SectorState::On | SectorState::Ramping)) {
                    self.energy = (self.energy - 10.0 * dt).max(E_INJ);
                }
            }
            _ => {}
        }
        if self.mode == BeamMode::Injection && !self.beam_present() && self.mode_t > 600.0 && !self.auto_fill {
            self.set_mode(BeamMode::NoBeam);
        }
    }

    // ----------------------------------------------------------- experiments
    fn experiments(&mut self, dt: f64) {
        let stable = self.mode == BeamMode::StableBeams;
        let injecting = matches!(self.mode, BeamMode::Injection | BeamMode::Setup);
        let lumis: Vec<f64> = self.exps.iter().map(|x| self.luminosity(x)).collect();
        let sqrt_s = 2.0 * self.energy / 1000.0;
        let daq_fault = self.faults.contains(&ColMalfunction::DaqFault);
        let hv_trip = self.faults.contains(&ColMalfunction::DetectorHvTrip);
        let sol_q = self.faults.contains(&ColMalfunction::SolenoidQuench);
        let mut logs: Vec<(Severity, String)> = Vec::new();
        let feed = self.exp_feed;
        for (k, x) in self.exps.iter_mut().enumerate() {
            x.lumi = lumis[k];
            if !feed {
                if x.solenoid_on || x.hv != Hv::Off {
                    logs.push((Severity::Alarm, format!("{}: experiment hall power lost - HV and solenoid off", x.tag)));
                }
                x.solenoid_on = false;
                x.solenoid = (x.solenoid - dt / 300.0).max(0.0);
                x.hv = Hv::Off;
                x.daq = Daq::Stopped;
            }
            // solenoid
            if sol_q && k == 0 && x.solenoid_on && x.solenoid > 0.5 {
                x.solenoid_on = false;
                x.solenoid = 0.0;
                logs.push((Severity::Alarm, format!("{}: solenoid QUENCH - fast discharge", x.tag)));
            }
            let st = if x.solenoid_on && self.grid { 1.0 } else { 0.0 };
            x.solenoid += (st - x.solenoid).clamp(-dt / 1800.0, dt / 1800.0);
            // automatic shifter: handshakes and HV follow the beam mode
            if x.auto {
                x.inj_ready = x.hv != Hv::On && x.hv != Hv::Ramping;
                if stable && x.hv == Hv::Standby && self.mode_t > 30.0 {
                    x.hv = Hv::Ramping;
                    x.hv_timer = 60.0;
                }
                if !stable && matches!(x.hv, Hv::On | Hv::Ramping) {
                    x.hv = Hv::Standby;
                }
                if stable && x.daq == Daq::Stopped {
                    x.daq = Daq::Running;
                    x.run_no += 1;
                }
                if x.daq == Daq::Busy && self.mode_t % 120.0 < dt * 1.5 {
                    x.daq = Daq::Running;
                }
            }
            if x.hv == Hv::Ramping {
                x.hv_timer -= dt;
                if x.hv_timer <= 0.0 {
                    x.hv = Hv::On;
                }
            }
            if (hv_trip && k == 2 || !self.grid) && x.hv != Hv::Off {
                x.hv = Hv::Off;
                logs.push((Severity::Warn, format!("{}: detector high voltage tripped", x.tag)));
            }
            if (daq_fault && k == 0 || self.rng.random() < dt / 7200.0) && x.daq == Daq::Running {
                x.daq = Daq::Busy;
                logs.push((Severity::Warn, format!("{}: DAQ busy (backpressure) - dead time", x.tag)));
            }
            // luminosity accounting [pb^-1]
            let lpb = x.lumi * 1e34 * dt * 1e-36;
            if stable {
                x.delivered += lpb;
                let live = x.hv == Hv::On && x.daq == Daq::Running && (x.solenoid > 0.95 || x.ip == 8);
                if live {
                    let eff = 0.93 * (1.0 - x.damage * 0.8);
                    x.recorded += lpb * eff;
                    // cross sections at sqrt(s) [pb]: Z->ll, W->lnu, ttbar, H
                    let sig = [
                        1500.0 * (sqrt_s / 13.0).powf(0.8),
                        19000.0 * (sqrt_s / 13.0).powf(0.8),
                        830.0 * (sqrt_s / 13.0).powf(2.6),
                        55.0 * (sqrt_s / 13.0).powf(1.4),
                    ];
                    for (i, s) in sig.iter().enumerate() {
                        x.events[i] += s * lpb * eff;
                    }
                    if x.tag.starts_with("GPD") {
                        // online monitoring: diphoton (100-160 GeV) and dimuon (70-110 GeV)
                        let l_fb = lpb * eff / 1000.0;
                        let sig_h = sig[3] * 1000.0 * 0.00227 * 0.30;
                        for b in 0..N_GG {
                            let m = 100.0 + b as f64 + 0.5;
                            let bg = 45.0 * (-(m - 125.0) / 32.0).exp();
                            let s = sig_h * (-(m - 125.0).powi(2) / (2.0 * 1.7 * 1.7)).exp() / (1.7 * (2.0 * std::f64::consts::PI).sqrt());
                            x.h_gg[b] += poisson(&mut self.rng, (bg + s) * l_fb);
                        }
                        for b in 0..N_MM {
                            let m = 70.0 + b as f64 + 0.5;
                            let g = 2.5 / 2.0;
                            let bw = 1.0 / std::f64::consts::PI * g / ((m - 91.19).powi(2) + g * g);
                            x.h_mumu[b] += poisson(&mut self.rng, (sig[0] * 0.5 * 1000.0 * bw * 0.97 + 2000.0 * (-(m - 70.0) / 15.0).exp()) * l_fb);
                        }
                        // signal significance in 122-128 GeV
                        let (mut s, mut bsum) = (0.0, 0.0);
                        for b in 22..28 {
                            let m = 100.0 + b as f64 + 0.5;
                            let bg = 45.0 * (-(m - 125.0) / 32.0).exp() * x.recorded / 1000.0;
                            bsum += bg;
                            s += x.h_gg[b] - bg;
                        }
                        x.significance = if bsum > 0.0 { s.max(0.0) / bsum.sqrt() } else { 0.0 };
                    }
                }
            }
            let _ = injecting;
        }
        for (sev, m) in logs {
            self.log.add(self.t, sev, "EXPERIMENTS", m);
        }
        // discovery milestones
        for k in 0..4 {
            let (tag, z, ms) = (self.exps[k].tag.clone(), self.exps[k].significance, self.exps[k].milestones);
            if z > 3.0 && ms < 1 {
                self.exps[k].milestones = 1;
                self.log.add(self.t, Severity::Info, "PHYSICS", format!("{tag}: evidence (3 sigma) for a diphoton resonance near 125 GeV"));
            }
            if z > 5.0 && ms < 2 {
                self.exps[k].milestones = 2;
                self.log.add(self.t, Severity::Info, "PHYSICS", format!("{tag}: OBSERVATION (5 sigma) of a new boson near 125 GeV"));
                self.info.pa(
                    Priority::Low,
                    "Attention all personnel. The general purpose experiment reports a five sigma observation. Congratulations to all teams.",
                );
            }
        }
    }

    // ----------------------------------------------------------- reports
    fn pending_reports(&mut self) {
        let t = self.t;
        let (due, keep): (Vec<PendingReport>, Vec<_>) = self.info.pending.drain(..).partition(|p| p.due <= t);
        self.info.pending = keep;
        for p in due {
            self.info.report_seq += 1;
            let year = self.clock(p.t0).get(..4).unwrap_or("2031").to_string();
            let mut r = EventReport {
                id: format!("HCR-{year}-{:03}", self.info.report_seq),
                t: p.t0,
                clock: self.clock(p.t0),
                title: p.title.clone(),
                initiating: p.initiating.clone(),
                plant_state: format!("fill {} | {} | {:.2} TeV | beta* {:.2} m", self.fill_no, self.mode.label(), self.energy / 1000.0, self.beta_star),
                ..Default::default()
            };
            for e in self.log.entries.iter().filter(|e| e.t >= p.t0 - 20.0 && e.severity >= Severity::Warn) {
                if r.sequence.len() < 80 {
                    r.sequence.push((e.t, e.source.clone(), e.text.clone()));
                }
            }
            r.causes.push(p.initiating.clone());
            r.causes.extend(p.causes.iter().cloned());
            for (t, c) in self.info.cause_notes.iter() {
                if *t >= p.t0 - 120.0 && !r.causes.contains(c) {
                    r.causes.push(c.clone());
                }
            }
            for f in &self.faults {
                r.equipment.push(f.description().into());
            }
            for s in &self.sectors {
                if s.state == SectorState::Damaged {
                    r.equipment.push(format!("{}: damaged, repair {:.0} h", s.tag, s.repair_h));
                    r.actions.push(format!("{} repair: warm-up, magnet exchange, cool-down ({:.0} h)", s.tag, s.repair_h));
                } else if s.temp > 2.2 {
                    r.consequences.push(format!("{} at {:.1} K: cryogenic recovery required", s.tag, s.temp));
                }
                if s.o2 < 19.5 {
                    r.consequences.push(format!("{} tunnel oxygen {:.1} % (ODH)", s.tag, s.o2));
                }
            }
            if self.person_dose > 0.0 {
                r.consequences.push(format!("estimated dose to the person in the beam zone: {:.1} mSv", self.person_dose));
                r.actions.push("Radiation protection dose assessment; access system investigation".into());
            }
            for x in &self.exps {
                if x.damage > 0.0 {
                    r.consequences.push(format!("{}: {:.1} % of tracker channels damaged", x.tag, x.damage * 100.0));
                }
            }
            r.consequences.push(format!("beam dumps {} (asynchronous {}), uncontrolled losses {}", self.dumps, self.async_dumps, self.uncontrolled_losses));
            r.actions.push("Post-mortem analysis of beam loss and interlock data before the next fill".into());
            self.info.reports.push(r);
            self.log.add(self.t, Severity::Info, "EVENT REPORT", format!("HCR event report drafted: {}", p.title));
        }
    }
}

fn one() -> f64 {
    1.0
}

fn yes() -> bool {
    true
}
