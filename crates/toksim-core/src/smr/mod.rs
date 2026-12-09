//! SMR-1: a 1990s two-loop small pressurised water reactor (160 MWt / 48 MWe)
//! sharing the research site.  It is an old plant with the weaknesses of its
//! generation, modelled on purpose:
//!
//! * PORV position light shows the solenoid demand, not the valve (and the
//!   PORV is prone to sticking open; known seat leakage keeps its tailpipe warm)
//! * pre-1980 safety-injection logic: low pressure AND low pressuriser level
//! * positive moderator temperature coefficient at high boron (hot zero power)
//! * one emergency diesel (single 1E train), 2 h battery
//! * trip breakers with an undervoltage-coil common-mode failure (ATWS)
//! * feedwater control unstable in AUTO below 15 % power
//! * turbine-driven AFW with an overspeed trip on quick starts
//! * no hydrogen recombiners or igniters, unfiltered containment vent
//! * manual ECCS switchover from the RWST to sump recirculation
//! * hard-wired annunciator with no alarm prioritisation, and an alarm bell
//!
//! Physics: six-group point kinetics with Doppler, moderator (boron-dependent),
//! void, boron, rod and xenon feedback; ANS-style decay heat; lumped two-phase
//! RCS with pressuriser, flashing and voids; two steam generators; turbine,
//! feedwater and AFW; ECCS; lumped containment with steam, hydrogen, sprays and
//! burns; core uncovery heat-up, zirconium oxidation, melt progression, vessel
//! failure and a fission-product source term to the site boundary.
pub mod annunciator;
pub mod commands;
pub mod fuel;
pub mod procedures;

pub const CB_WORTH: f64 = 2000.0;
pub const SB_WORTH: f64 = 8000.0;
pub mod props;
pub mod view;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;
use crate::engine::info::{EventReport, PendingReport, PlantInfo};
use crate::engine::trend::Trend;
use crate::rng::Rng;
use annunciator::Annunciator;
pub use commands::{SmrCommand, SmrMalfunction};
use props::*;
pub use view::{SMR_CHANNELS, SmrView};

pub const DT: f64 = 0.01;
pub const P_RATED: f64 = 160e6;
pub const PE_RATED: f64 = 48.0;
pub const W_NOM: f64 = 970.0;
pub const V_RCS: f64 = 60.0;
pub const V_PZR: f64 = 8.0;
pub const C_METAL: f64 = 1.0e8;
pub const C_FUEL: f64 = 2.2e6;
pub const R_FC: f64 = 2.77e-6;
pub const C_CORE: f64 = 4.6e6;
pub const M_ZR: f64 = 3000.0;
pub const H_OX: f64 = 6.5e6;
pub const UA_SG: f64 = 2.55e6;
pub const SG_M_NOM: f64 = 13_800.0;
pub const SG_M_SCALE: f64 = 30_000.0;
pub const W_ST_NOM: f64 = 43.5;
pub const V_CONT: f64 = 30_000.0;
pub const T_NOLOAD: f64 = 291.0;
pub const T_FULLLOAD: f64 = 307.0;
/// pressure [MPa] above which the containment fails
pub const CONT_FAIL_P: f64 = 0.9;
const R_GAS: f64 = 8.314;
const N_AIR: f64 = 1.153e6; // mol, 0.1 MPa at 40 C in 30 000 m3

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RodMode {
    Auto,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValveMode {
    Auto,
    Open,
    Closed,
}

impl ValveMode {
    pub fn label(self) -> &'static str {
        match self {
            ValveMode::Auto => "AUTO",
            ValveMode::Open => "OPEN",
            ValveMode::Closed => "CLOSED",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Makeup {
    Blend,
    Borate,
    Dilute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurbineState {
    Tripped,
    Latched,
    Online,
}

impl TurbineState {
    pub fn label(self) -> &'static str {
        match self {
            TurbineState::Tripped => "TRIPPED",
            TurbineState::Latched => "LATCHED",
            TurbineState::Online => "ON LINE",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EdgState {
    Standby,
    Starting,
    Running,
    Failed,
}

impl EdgState {
    pub fn label(self) -> &'static str {
        match self {
            EdgState::Standby => "STANDBY",
            EdgState::Starting => "STARTING",
            EdgState::Running => "RUNNING",
            EdgState::Failed => "FAILED",
        }
    }
}

/// Reactor protection trip signals (latched until reset).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpsFlags {
    pub hi_flux: bool,
    pub flux_rate: bool,
    pub p_hi: bool,
    pub p_lo: bool,
    pub flow_lo: bool,
    pub sg_lo: bool,
    pub ot_dt: bool,
    pub turb: bool,
    pub si: bool,
    pub manual: bool,
}

impl RpsFlags {
    pub fn any(&self) -> bool {
        self.hi_flux || self.flux_rate || self.p_hi || self.p_lo || self.flow_lo || self.sg_lo || self.ot_dt || self.turb || self.si || self.manual
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rcp {
    pub tag: String,
    pub running: bool,
    pub speed: f64,
    /// seconds without seal cooling (seal injection and CCW both lost)
    pub seal_hot: f64,
    pub seal_leak: f64,
    /// seconds run with high void (vibration)
    pub vib: f64,
    pub damaged: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sg {
    pub tag: String,
    pub m: f64,
    pub t: f64,
    pub msiv: bool,
    pub porv: ValveMode,
    pub porv_open: bool,
    pub safety_open: bool,
    pub fw_auto: bool,
    pub fw_valve: f64,
    pub fw_integral: f64,
    pub afw_valve: f64,
    pub afw_auto: bool,
    pub w_steam: f64,
    pub w_fw: f64,
    pub w_afw: f64,
    /// secondary-side activity (Bq/kg, iodine equivalent)
    pub activity: f64,
    pub q: f64,
    pub to_atm: f64,
    pub to_cont: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Containment {
    pub m_steam: f64,
    pub m_h2: f64,
    pub t: f64,
    pub t_wall: f64,
    pub p: f64,
    pub isolated: bool,
    pub purge_open: bool,
    pub vent_open: bool,
    pub failed: bool,
    pub burns: u32,
    pub burn_spike: f64,
    pub sump: f64,
    pub n_air: f64,
}

/// Fission products, iodine-equivalent (I), noble gas (NG) and caesium (Cs), Bq.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SourceTerm {
    /// fraction of core inventory released from the fuel
    pub fuel_rel: [f64; 3],
    pub rcs: [f64; 3],
    pub cont: [f64; 3],
    pub env: [f64; 3],
    pub dose_msv: f64,
    pub dose_rate: f64,
}

pub const CORE_INV: [f64; 3] = [1.7e17, 4.0e17, 2.0e16];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Smr {
    pub t: f64,
    pub plant_time: f64,
    pub name: String,
    pub seed: u64,
    // reactivity control
    pub kin: Kinetics,
    pub rods_cb: f64,
    pub rods_sb: f64,
    pub rod_mode: RodMode,
    pub rod_target: f64,
    pub sb_target: f64,
    pub tripped: bool,
    pub trip_time: f64,
    pub rod_drop_t: f64,
    pub rod_pos_at_trip: (f64, f64),
    pub trip_demand: bool,
    pub first_out: String,
    pub boron: f64,
    pub makeup: Makeup,
    pub makeup_rate: f64,
    pub emerg_boration: bool,
    pub bias_pcm: f64,
    pub rho_pcm: f64,
    pub n_hist: Vec<(f64, f64)>,
    // fuel and core
    pub t_fuel: f64,
    pub t_clad: f64,
    pub ox: f64,
    pub clad_failed: f64,
    pub core_damage: f64,
    pub relocated: bool,
    pub lower_head: f64,
    pub vessel_failed: bool,
    pub dnb_time: f64,
    pub peaking: f64,
    pub uncovered: f64,
    pub rod_ejection_rho: f64,
    pub h2_rcs: f64,
    // RCS
    pub m_rcs: f64,
    pub t_c: f64,
    pub t_hot: f64,
    pub t_cold: f64,
    pub void_vol: f64,
    pub t_pzr: f64,
    pub p: f64,
    pub v_pl_prev: f64,
    pub flow: f64,
    pub rcps: [Rcp; 2],
    pub heaters: ValveMode,
    pub heater_kw: f64,
    pub spray: ValveMode,
    pub spray_pos: f64,
    pub porv: ValveMode,
    pub porv_open: bool,
    pub porv_demand: bool,
    pub porv_block: bool,
    pub porv_stuck: bool,
    pub sv_open: bool,
    pub w_relief: f64,
    pub prt_t: f64,
    pub prt_m: f64,
    pub prt_burst: bool,
    pub tailpipe: f64,
    pub charging_sp: f64,
    pub charging: f64,
    pub letdown: bool,
    pub w_break: f64,
    pub break_area: f64,
    pub sgtr_area: f64,
    pub msl_break: f64,
    pub w_sgtr: f64,
    pub rcs_activity: f64,
    #[serde(default)]
    pub fuel: fuel::FuelCycle,
    #[serde(default)]
    pub rhr: bool,
    /// steam dumps in cooldown mode: the falling temperature target [C]
    #[serde(default)]
    pub cooldown_target: Option<f64>,
    #[serde(default)]
    pub q_rhr: f64,
    /// burn-up reactivity at which the plant's excess reactivity was referenced
    #[serde(default = "fuel_ref_default")]
    pub fuel_ref: f64,
    /// coolant activity from outside the fuel (failed isotope targets), relative units
    #[serde(default)]
    pub ext_activity: f64,
    // secondary
    pub sg: [Sg; 2],
    pub turbine: TurbineState,
    pub load_sp: f64,
    pub p_e: f64,
    pub tv: f64,
    pub house_load: bool,
    /// the generator carries the site electrical island (off-site power lost)
    #[serde(default)]
    pub island: bool,
    /// governor frequency response requested by the site network [MWe]
    #[serde(default)]
    pub gov_bias: f64,
    /// condenser cooling-water performance from the site cooling towers (1 = design)
    #[serde(default = "one")]
    pub cw_factor: f64,
    pub was_online: bool,
    pub mfw: [bool; 2],
    pub mfw_tripped: [bool; 2],
    pub dumps_auto: bool,
    pub dump_pos: f64,
    pub cond_avail: bool,
    pub afw_md: bool,
    pub afw_td: bool,
    pub tdafw_trip: bool,
    pub cst: f64,
    pub t_fw: f64,
    // ECCS
    pub si: bool,
    pub si_time: f64,
    pub hpi: [bool; 2],
    pub lpi: bool,
    pub acc_m: [f64; 2],
    pub acc_isolated: bool,
    pub w_acc: f64,
    pub w_hpi: f64,
    pub w_lpi: f64,
    pub rwst: f64,
    pub recirc: bool,
    pub eccs_cavitating: bool,
    pub cs: bool,
    pub w_cs: f64,
    // containment
    pub cont: Containment,
    // electrical
    pub grid: bool,
    pub bus_n: bool,
    pub bus_1e: bool,
    pub edg: EdgState,
    pub edg_timer: f64,
    pub edg_fts: bool,
    pub battery: f64,
    pub dc: bool,
    // protection
    pub rps: RpsFlags,
    pub bypass: BTreeSet<String>,
    pub ann: Annunciator,
    pub source: SourceTerm,
    pub faults: BTreeSet<SmrMalfunction>,
    pub info: PlantInfo,
    pub log: EventLog,
    pub rng: Rng,
    pub counters: BTreeMap<String, u64>,
    #[serde(skip)]
    pub trend: Option<Trend>,
    #[serde(skip)]
    pub v: SmrView,
    /// one-shot sound events for the workstation audio (relief lift, trip, burn)
    pub sound_serial: u64,
    pub sound_last: String,
    /// flows to containment this step: steam, water, energy, hydrogen
    #[serde(skip)]
    pub cont_in: (f64, f64, f64, f64),
    pub cont_leak: f64,
}

impl Smr {
    pub fn new(seed: u64) -> Self {
        let t_c = T_FULLLOAD;
        let mut s = Self {
            t: 0.0,
            plant_time: 0.0,
            name: "SMR-1  Small PWR (1994)".into(),
            seed,
            kin: Kinetics::equilibrium(1.0, true),
            rods_cb: 0.92,
            rods_sb: 1.0,
            rod_mode: RodMode::Auto,
            rod_target: 0.92,
            sb_target: 1.0,
            tripped: false,
            trip_time: 0.0,
            rod_drop_t: 0.0,
            rod_pos_at_trip: (0.92, 1.0),
            trip_demand: false,
            first_out: String::new(),
            boron: 950.0,
            makeup: Makeup::Blend,
            makeup_rate: 0.0,
            emerg_boration: false,
            bias_pcm: 0.0,
            rho_pcm: 0.0,
            n_hist: Vec::new(),
            t_fuel: 737.0,
            t_clad: t_c + 25.0,
            ox: 0.0,
            clad_failed: 0.0,
            core_damage: 0.0,
            relocated: false,
            lower_head: 0.0,
            vessel_failed: false,
            dnb_time: 0.0,
            peaking: 1.0,
            uncovered: 0.0,
            rod_ejection_rho: 0.0,
            h2_rcs: 0.0,
            m_rcs: (V_RCS + 0.5 * V_PZR) * rho_l(t_c),
            t_c,
            t_hot: t_c + 15.0,
            t_cold: t_c - 15.0,
            void_vol: 0.0,
            t_pzr: t_sat(15.5),
            p: 15.5,
            v_pl_prev: 0.5 * V_PZR,
            flow: 1.0,
            rcps: [rcp("RCP-A"), rcp("RCP-B")],
            heaters: ValveMode::Auto,
            heater_kw: 150.0,
            spray: ValveMode::Auto,
            spray_pos: 0.0,
            porv: ValveMode::Auto,
            porv_open: false,
            porv_demand: false,
            porv_block: true,
            porv_stuck: false,
            sv_open: false,
            w_relief: 0.0,
            prt_t: 45.0,
            prt_m: 30_000.0,
            prt_burst: false,
            tailpipe: 84.0,
            charging_sp: 3.0,
            charging: 3.0,
            letdown: true,
            w_break: 0.0,
            break_area: 0.0,
            sgtr_area: 0.0,
            msl_break: 0.0,
            w_sgtr: 0.0,
            rcs_activity: 1.0,
            fuel: fuel::FuelCycle::default(),
            rhr: false,
            cooldown_target: None,
            q_rhr: 0.0,
            fuel_ref: fuel_ref_default(),
            ext_activity: 0.0,
            sg: [sg("SG-A"), sg("SG-B")],
            turbine: TurbineState::Online,
            load_sp: PE_RATED,
            p_e: PE_RATED,
            tv: 0.85,
            house_load: false,
            island: false,
            gov_bias: 0.0,
            cw_factor: 1.0,
            was_online: true,
            mfw: [true, true],
            mfw_tripped: [false, false],
            dumps_auto: true,
            dump_pos: 0.0,
            cond_avail: true,
            afw_md: false,
            afw_td: false,
            tdafw_trip: false,
            cst: 1.0,
            t_fw: 220.0,
            si: false,
            si_time: 0.0,
            hpi: [false, false],
            lpi: false,
            acc_m: [25_000.0, 25_000.0],
            acc_isolated: false,
            w_acc: 0.0,
            w_hpi: 0.0,
            w_lpi: 0.0,
            rwst: 1.0,
            recirc: false,
            eccs_cavitating: false,
            cs: false,
            w_cs: 0.0,
            cont: Containment {
                m_steam: 300.0,
                m_h2: 0.0,
                t: 40.0,
                t_wall: 40.0,
                p: 0.101,
                isolated: false,
                purge_open: false,
                vent_open: false,
                failed: false,
                burns: 0,
                burn_spike: 0.0,
                sump: 0.0,
                n_air: N_AIR,
            },
            grid: true,
            bus_n: true,
            bus_1e: true,
            edg: EdgState::Standby,
            edg_timer: 0.0,
            edg_fts: false,
            battery: 1.0,
            dc: true,
            rps: RpsFlags::default(),
            bypass: BTreeSet::new(),
            ann: Annunciator::new(),
            source: SourceTerm::default(),
            faults: BTreeSet::new(),
            info: PlantInfo::default(),
            log: EventLog::default(),
            rng: Rng::new(seed, 41),
            counters: BTreeMap::new(),
            trend: None,
            v: SmrView::default(),
            sound_serial: 0,
            sound_last: String::new(),
            cont_in: (0.0, 0.0, 0.0, 0.0),
            cont_leak: 0.0,
        };
        // core excess reactivity: critical at the initial (rated) state
        s.bias_pcm = -s.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
        s.rho_pcm = 0.0;
        s.rcs_activity = 1.0;
        s.ext_activity = 0.0;
        s.post_load();
        // standing alarms of an old plant are lit and acknowledged at turnover
        let v = s.v.clone();
        s.ann.step(&v, 60.0);
        s.ann.acknowledge();
        s.ann.reset(&v);
        s.ann.silence();
        s.log.add(0.0, Severity::Info, "SMR", "SMR-1 at rated power, equilibrium xenon, 950 ppm boron");
        s
    }

    /// Hot standby after a long outage: no xenon, negligible decay heat, all
    /// rods inserted with the boron set so that the reactor goes critical with
    /// the control banks about 60 % withdrawn; RCS at no-load temperature and
    /// pressure, heat removed by the steam dumps, SG levels held by the
    /// motor-driven AFW pump; turbine tripped.
    pub fn hot_standby(seed: u64) -> Self {
        let mut s = Self::new(seed);
        s.kin = Kinetics::equilibrium(1e-8, false);
        for d in s.kin.d.iter_mut() {
            *d *= 0.0;
        }
        // a small residual decay heat from the last cycle (0.2 %)
        s.kin.d[6] = 0.002;
        s.t_c = T_NOLOAD;
        s.t_fuel = T_NOLOAD;
        s.t_clad = T_NOLOAD;
        s.t_hot = T_NOLOAD;
        s.t_cold = T_NOLOAD;
        s.p = 15.5;
        s.t_pzr = t_sat(15.5);
        s.m_rcs = (V_RCS + 0.25 * V_PZR) * rho_l(T_NOLOAD);
        s.v_pl_prev = 0.25 * V_PZR;
        for g in s.sg.iter_mut() {
            g.t = T_NOLOAD - 1.0;
            g.m = 0.545 * SG_M_SCALE;
            g.w_steam = 0.0;
            g.w_fw = 0.0;
            g.fw_auto = false;
            g.fw_valve = 0.0;
            g.afw_auto = true;
            g.afw_valve = 0.5;
            g.q = 0.0;
        }
        s.mfw = [false, false];
        s.afw_md = true;
        s.turbine = TurbineState::Tripped;
        s.was_online = false;
        s.load_sp = 0.0;
        s.p_e = 0.0;
        s.tv = 0.0;
        s.t_fw = 40.0;
        s.rod_mode = RodMode::Manual;
        // boron for criticality at 60 % control bank withdrawal (shutdown banks out, HZP, no xenon)
        s.rods_sb = 1.0;
        s.rods_cb = 0.6;
        s.boron = 0.0;
        let other: f64 = s.reactivity_terms().iter().map(|x| x.1).sum();
        s.boron = ((s.bias_pcm + other) / 9.0).max(0.0);
        s.rods_cb = 0.0;
        s.rods_sb = 0.0;
        s.rod_target = 0.0;
        s.sb_target = 0.0;
        s.rod_pos_at_trip = (0.0, 0.0);
        s.rho_pcm = s.bias_pcm + s.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
        s.log = EventLog::default();
        s.log.add(0.0, Severity::Info, "SMR", format!("SMR-1 in hot standby: {:.0} ppm boron, all rods in, {:.0} C, 15.5 MPa", s.boron, T_NOLOAD));
        s.ann = Annunciator::new();
        s.v = SmrView::default();
        s.update_view();
        s.v.xe_rate = 0.0;
        let v = s.v.clone();
        s.ann.step(&v, 60.0);
        s.ann.acknowledge();
        s.ann.reset(&v);
        s.ann.silence();
        s
    }

    /// Head off: vent, refuel and reassemble phases of the outage.
    /// (Heat-up is driven the same simplified way: RCP heat at about 28 C/h.)
    pub fn open_vessel(&self) -> bool {
        matches!(self.fuel.outage.as_ref().map(|o| o.step), Some(fuel::OutageStep::Vent | fuel::OutageStep::Refuel | fuel::OutageStep::Reassemble | fuel::OutageStep::HeatUp))
    }

    fn outage_hold(&mut self, dt: f64) {
        self.kin.step(-0.2, dt);
        let heatup = self.fuel.outage.as_ref().is_some_and(|o| o.step == fuel::OutageStep::HeatUp);
        if heatup {
            self.t_c = (self.t_c + 28.0 / 3600.0 * dt).min(T_NOLOAD);
            self.p += (t_sat(self.t_c + 40.0).min(15.5) - self.p) * (dt / 600.0).min(1.0);
            self.p = self.p.max(2.5);
        } else {
            self.p = 0.1;
            self.t_c += (40.0 - self.t_c) * (dt / 3600.0).min(1.0);
        }
        self.t_hot = self.t_c;
        self.t_cold = self.t_c;
        self.t_fuel = self.t_c;
        self.t_clad = self.t_c;
        self.t_pzr = self.t_c;
        self.void_vol = 0.0;
        self.rhr = !heatup;
        self.q_rhr = if heatup { 0.0 } else { self.kin.decay() * P_RATED };
        for r in self.rcps.iter_mut() {
            r.running = heatup;
            r.speed = if heatup { 1.0 } else { 0.0 };
        }
        self.flow = if heatup { 1.0 } else { 0.0 };
    }

    /// Outage sequence: time-driven steps advance on their own; the others
    /// wait for their plant condition and the shift's OutageAdvance.
    fn outage_step(&mut self, _dt: f64) {
        let Some(o) = self.fuel.outage.as_mut() else { return };
        let el = self.t - o.step_started;
        use fuel::OutageStep::*;
        match o.step {
            Vent if el > 4.0 * 3600.0 => {
                o.step = Refuel;
                o.step_started = self.t;
                self.log.add(self.t, Severity::Info, "OUTAGE", "vessel head removed, cavity flooded: refuelling");
            }
            Refuel => {
                let moves = ((el / 1800.0) as u32).min(fuel::RELOAD_MOVES);
                if moves > o.moves {
                    o.moves = moves;
                    self.log.add(self.t, Severity::Info, "OUTAGE", format!("fuel move {moves}/{} complete", fuel::RELOAD_MOVES));
                }
                if o.moves >= fuel::RELOAD_MOVES {
                    o.step = Reassemble;
                    o.step_started = self.t;
                    self.log.add(self.t, Severity::Info, "OUTAGE", "reload complete: core verification passed, reassembly");
                }
            }
            Reassemble if el > 6.0 * 3600.0 => {
                o.step = HeatUp;
                o.step_started = self.t;
                self.p = 2.5;
                self.log.add(self.t, Severity::Info, "OUTAGE", "head tensioned, RCS filled and vented: heat-up");
            }
            _ => {}
        }
    }

    /// The outage step's plant condition (for the display and OutageAdvance).
    pub fn outage_condition(&self) -> (bool, String) {
        use fuel::OutageStep::*;
        let Some(o) = self.fuel.outage.as_ref() else { return (false, "no outage".into()) };
        match o.step {
            Shutdown => (self.tripped && self.turbine == TurbineState::Tripped, format!("reactor {}, turbine {:?}", if self.tripped { "tripped" } else { "at power" }, self.turbine)),
            Borate => (self.boron >= 2000.0, format!("boron {:.0} / 2000 ppm", self.boron)),
            Cooldown => (self.t_c < 177.0 && self.p < 3.0, format!("Tavg {:.0} C (< 177), P {:.2} MPa (< 3.0)", self.t_c, self.p)),
            Rhr => (self.rhr && self.t_c < 60.0, format!("RHR {}, Tavg {:.0} C (< 60)", if self.rhr { "in service" } else { "OFF" }, self.t_c)),
            Vent => (false, format!("head removal {:.0} %", ((self.t - o.step_started) / (4.0 * 3600.0) * 100.0).min(100.0))),
            Refuel => (false, format!("{} / {} fuel moves", o.moves, fuel::RELOAD_MOVES)),
            Reassemble => (false, format!("reassembly {:.0} %", ((self.t - o.step_started) / (6.0 * 3600.0) * 100.0).min(100.0))),
            HeatUp => (self.t_c >= T_NOLOAD - 0.5, format!("heat-up on pump heat: {:.0} C, {:.1} MPa", self.t_c, self.p)),
        }
    }

    /// End of the outage: a fresh reload in hot standby.
    fn complete_outage(&mut self) {
        let mut hs = Smr::hot_standby(self.seed ^ self.fuel.cycle as u64);
        hs.t = self.t;
        hs.plant_time = self.plant_time;
        hs.name = self.name.clone();
        hs.log = std::mem::take(&mut self.log);
        hs.info = std::mem::take(&mut self.info);
        hs.counters = std::mem::take(&mut self.counters);
        hs.trend = self.trend.take();
        hs.fuel = fuel::FuelCycle { cycle: self.fuel.cycle + 1, burnup: 0.0, outages: self.fuel.outages + 1, boron_auto: self.fuel.boron_auto, ..Default::default() };
        hs.fuel_ref = hs.fuel.rho();
        let other: f64 = {
            hs.rods_sb = 1.0;
            hs.rods_cb = 0.6;
            hs.boron = 0.0;
            hs.reactivity_terms().iter().map(|x| x.1).sum()
        };
        hs.boron = ((hs.bias_pcm + other) / 9.0).max(0.0);
        hs.rods_sb = 0.0;
        hs.rods_cb = 0.0;
        hs.rho_pcm = hs.bias_pcm + hs.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
        hs.log.add(self.t, Severity::Info, "OUTAGE", format!("REFUELLING OUTAGE COMPLETE: cycle {} in hot standby, {:.0} ppm boron", hs.fuel.cycle, hs.boron));
        *self = hs;
        self.update_view();
    }

    pub fn post_load(&mut self) {
        self.kin.source = self.kin.source.max(STARTUP_SOURCE);
        if self.trend.is_none() {
            self.trend = Some(Trend::with_channels(48_000, SMR_CHANNELS.len()));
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

    fn count(&mut self, k: &str) {
        *self.counters.entry(k.to_string()).or_insert(0) += 1;
    }

    // ---------------------------------------------------------------- reactivity
    pub fn mtc(&self) -> f64 {
        // pcm/K: positive at high boron and low temperature (the old core design)
        -28.0 + 0.022 * self.boron + 0.04 * (T_FULLLOAD - self.t_c)
    }

    /// Integral bank worths [pcm]. The control bank's differential worth peaks
    /// at about 18 pcm/step mid-stroke; the shutdown banks carry the margin.
    fn rod_worth(z: f64, w: f64) -> f64 {
        let z = z.clamp(0.0, 1.0);
        let f = z - (2.0 * std::f64::consts::PI * z).sin() / (2.0 * std::f64::consts::PI);
        -w * (1.0 - f)
    }

    /// Reactivity components in pcm (without the core excess).
    pub fn reactivity_terms(&self) -> [(&'static str, f64); 8] {
        let core_void = (self.void_vol / V_RCS).clamp(0.0, 1.0) * if self.flow > 0.3 { 0.6 } else { 1.0 } + self.uncovered * 0.5;
        [
            ("control banks", Self::rod_worth(self.rods_cb, CB_WORTH)),
            ("shutdown banks", Self::rod_worth(self.rods_sb, SB_WORTH)),
            ("boron", -9.0 * self.boron),
            ("Doppler", -2.4 * (self.t_fuel - T_FULLLOAD)),
            ("moderator", self.mtc() * (self.t_c - T_NOLOAD)),
            ("void", -(120.0 - 0.04 * self.boron).max(30.0) * 100.0 * core_void.min(1.0)),
            ("xenon", -2800.0 * self.kin.xenon_rel()),
            ("burn-up", self.fuel.rho() - self.fuel_ref),
        ]
    }

    // ---------------------------------------------------------------- main step
    pub fn step(&mut self, grid: bool) {
        let dt = DT;
        self.t += dt;
        self.plant_time += dt;
        self.info.set_clock(self.t);
        self.grid = grid;
        if self.faults.contains(&SmrMalfunction::Loop) || self.faults.contains(&SmrMalfunction::Sbo) {
            self.grid = false;
        }
        self.electrical(dt);
        if self.open_vessel() {
            // vessel head off, refuelling cavity flooded: the RCS is an open pool
            // on RHR; only the neutronics, decay heat and electrics are live
            self.outage_hold(dt);
        } else {
            self.protection(dt);
            self.rods(dt);
            self.neutronics(dt);
            self.primary(dt);
            self.secondary(dt);
            self.eccs(dt);
            self.containment(dt);
            self.radiology(dt);
        }
        self.outage_step(dt);
        self.pending_reports();
        self.update_view();
        let new = self.ann.step(&self.v, dt);
        for i in new {
            let w = &annunciator::windows()[i];
            self.log.add(self.t, Severity::Warn, "ANNUNCIATOR", format!("{}  {}", w.id, w.text.replace('|', " ")));
        }
        if let Some(tr) = self.trend.as_mut()
            && (self.t * 100.0).round() as u64 % 10 == 0
        {
            let row: Vec<f64> = SMR_CHANNELS.iter().map(|c| (c.2)(&self.v)).collect();
            tr.append_row(self.t, &row);
        }
    }

    // ---------------------------------------------------------------- electrical
    fn electrical(&mut self, dt: f64) {
        let was_n = self.bus_n;
        let was_1e = self.bus_1e;
        // loss of the grid with the unit on line: house-load transfer (old
        // governor: succeeds about one time in three)
        if self.island && self.turbine != TurbineState::Online {
            self.island = false;
        }
        if !self.grid && self.turbine == TurbineState::Online && !self.house_load && !self.island {
            if self.p_e > 0.3 * PE_RATED && self.rng.random() < 0.33 && !self.faults.contains(&SmrMalfunction::Sbo) {
                self.house_load = true;
                self.log.add(self.t, Severity::Alarm, "ELECTRICAL", "grid lost: generator in house-load operation");
            } else {
                self.turbine_trip("loss of grid - load rejection failed");
            }
        }
        if self.grid && self.house_load {
            self.house_load = false;
            self.log.add(self.t, Severity::Info, "ELECTRICAL", "grid restored: house load ended");
        }
        if self.house_load && self.turbine != TurbineState::Online {
            self.house_load = false;
        }
        self.bus_n = self.grid || self.house_load || self.island;
        // EDG
        let need = !self.bus_n || self.si;
        match self.edg {
            EdgState::Standby if need => {
                if self.dc {
                    self.edg = EdgState::Starting;
                    self.edg_timer = 12.0;
                    self.log.add(self.t, Severity::Warn, "ELECTRICAL", "EDG start demand");
                } else {
                    self.edg = EdgState::Failed;
                    self.log.add(self.t, Severity::Alarm, "ELECTRICAL", "EDG cannot start: no DC field flashing");
                }
            }
            EdgState::Starting => {
                self.edg_timer -= dt;
                if self.edg_timer <= 0.0 {
                    if self.edg_fts || self.faults.contains(&SmrMalfunction::Sbo) || self.rng.random() < 0.03 {
                        self.edg = EdgState::Failed;
                        self.edg_fts = true;
                        self.count("edg_fts");
                        self.log.add(self.t, Severity::Alarm, "ELECTRICAL", "EDG FAILED TO START");
                        self.info.queue_report(self.t, "Emergency diesel generator failure", "EDG failed to start on demand");
                    } else {
                        self.edg = EdgState::Running;
                        self.log.add(self.t, Severity::Info, "ELECTRICAL", "EDG running, 1E bus loaded");
                    }
                }
            }
            _ => {}
        }
        self.bus_1e = self.bus_n || self.edg == EdgState::Running;
        // battery: charged from 1E; about 2 h on design load
        if self.bus_1e {
            self.battery = (self.battery + dt / 7200.0).min(1.0);
        } else {
            let rate = if self.faults.contains(&SmrMalfunction::BatteryDegraded) { 1.0 / 2700.0 } else { 1.0 / 7200.0 };
            self.battery = (self.battery - dt * rate).max(0.0);
        }
        let was_dc = self.dc;
        self.dc = self.battery > 0.02;
        if was_dc && !self.dc {
            self.log.add(self.t, Severity::Alarm, "ELECTRICAL", "125 V DC battery exhausted: DC control power lost");
            self.info.pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. Station blackout at S M R one. D C power lost.");
            self.info.queue_report(self.t, "Loss of DC power", "station battery exhausted during station blackout");
        }
        if was_n && !self.bus_n {
            self.log.add(self.t, Severity::Alarm, "ELECTRICAL", "6.9 kV bus N undervoltage: RCPs, MFW pumps and condenser lost");
            for r in self.rcps.iter_mut() {
                r.running = false;
            }
            self.mfw = [false, false];
        }
        if was_1e && !self.bus_1e {
            self.log.add(self.t, Severity::Alarm, "ELECTRICAL", "4 kV 1E bus undervoltage");
            self.hpi = [false, false];
            self.lpi = false;
            self.cs = false;
            self.afw_md = false;
            if !self.bus_n {
                self.info.pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. Station blackout at S M R one.");
                self.info.queue_report(self.t, "Station blackout", "loss of all AC power at SMR-1");
            }
        }
        if !was_1e && self.bus_1e && self.si {
            // sequencer reloads ECCS pumps on the diesel
            self.hpi = [true, true];
            self.lpi = true;
        }
        // condenser vacuum is lost when the cooling water is too warm (back-pressure trip)
        self.cond_avail = self.bus_n && !self.faults.contains(&SmrMalfunction::CondenserLoss) && self.cw_factor > 0.15;
    }

    // ---------------------------------------------------------------- protection
    fn bypassed(&self, k: &str) -> bool {
        self.bypass.contains(k)
    }

    pub fn reactor_trip(&mut self, why: &str, auto: bool) {
        self.trip_demand = true;
        let atws = auto && self.faults.contains(&SmrMalfunction::Atws);
        if self.tripped {
            return;
        }
        if atws {
            if !self.counters.contains_key("atws_logged") {
                self.count("atws_logged");
                self.log.add(self.t, Severity::Alarm, "RPS", format!("REACTOR TRIP DEMAND ({why}) - TRIP BREAKERS DID NOT OPEN"));
                self.info.queue_report(self.t, "Anticipated transient without scram", "trip breakers failed to open on automatic demand");
                self.info.note_cause(self.t, "reactor trip breakers undervoltage coils failed (common mode)");
            }
            return;
        }
        self.tripped = true;
        self.trip_time = self.t;
        self.first_out = why.to_string();
        self.rod_drop_t = 0.0;
        self.rod_pos_at_trip = (self.rods_cb, self.rods_sb);
        self.count("trips");
        self.sound("trip");
        self.log.add(self.t, Severity::Alarm, "RPS", format!("REACTOR TRIP: {why}"));
        self.info.soe(self.t, "RPS", &format!("reactor trip: {why}"), true);
        self.info.pa(crate::control::alarms::Priority::High, "Attention control room. S M R one reactor trip.");
        self.info.queue_report(self.t, "SMR-1 reactor trip", why);
        if self.turbine != TurbineState::Tripped {
            self.turbine_trip("reactor trip");
        }
    }

    /// Generator protection (under/over-frequency, rate of change of frequency).
    pub fn generator_trip(&mut self, why: &str) {
        if self.turbine == TurbineState::Online {
            self.log.add(self.t, Severity::Alarm, "ELECTRICAL", format!("GENERATOR PROTECTION TRIP: {why}"));
            self.island = false;
            self.turbine_trip(&format!("generator protection: {why}"));
        }
    }

    pub fn turbine_trip(&mut self, why: &str) {
        if self.turbine == TurbineState::Tripped {
            return;
        }
        self.was_online = self.turbine == TurbineState::Online;
        self.turbine = TurbineState::Tripped;
        self.tv = 0.0;
        self.house_load = false;
        self.log.add(self.t, Severity::Alarm, "TURBINE", format!("turbine trip: {why}"));
        self.info.soe(self.t, "TURBINE", &format!("turbine trip: {why}"), false);
    }

    fn protection(&mut self, _dt: f64) {
        let n = self.kin.n;
        let p7 = n > 0.10;
        let mut f = self.rps;
        let rate = self.n_hist.first().map(|(t0, n0)| if self.t - t0 > 1.5 { (n - n0) / (self.t - t0) * 2.0 } else { 0.0 }).unwrap_or(0.0);
        self.n_hist.push((self.t, n));
        while self.n_hist.len() > 2 && self.t - self.n_hist[0].0 > 2.0 {
            self.n_hist.remove(0);
        }
        let sg_min = self.sg.iter().map(sg_level).fold(1.0, f64::min);
        let checks: [(&str, bool, &str); 9] = [
            ("HI FLUX", n > 1.09, "power range high flux"),
            ("FLUX RATE", rate > 0.05, "power range positive rate"),
            ("PZR P HI", self.p > 16.6, "pressuriser pressure high"),
            ("PZR P LO", p7 && self.p < 12.9, "pressuriser pressure low"),
            ("FLOW LO", p7 && self.flow < 0.87, "RCS flow low"),
            ("SG LVL LOLO", sg_min < 0.15, "steam generator level low-low"),
            ("OT DT", p7 && self.t_hot > t_sat(self.p) - 8.0, "overtemperature delta-T"),
            ("TURB TRIP", p7 && self.turbine == TurbineState::Tripped && self.was_online, "turbine trip"),
            ("SI", self.si, "safety injection"),
        ];
        for (k, cond, why) in checks {
            if cond && !self.bypassed(k) {
                let flag = match k {
                    "HI FLUX" => &mut f.hi_flux,
                    "FLUX RATE" => &mut f.flux_rate,
                    "PZR P HI" => &mut f.p_hi,
                    "PZR P LO" => &mut f.p_lo,
                    "FLOW LO" => &mut f.flow_lo,
                    "SG LVL LOLO" => &mut f.sg_lo,
                    "OT DT" => &mut f.ot_dt,
                    "TURB TRIP" => &mut f.turb,
                    _ => &mut f.si,
                };
                if !*flag {
                    *flag = true;
                    self.info.soe(self.t, "RPS", &format!("trip signal: {why}"), !self.tripped);
                }
                if !self.tripped {
                    self.rps = f;
                    self.reactor_trip(why, true);
                }
            }
        }
        // loss of DC: undervoltage coils de-energise and the breakers open (fail safe)
        if !self.dc && !self.tripped && !self.faults.contains(&SmrMalfunction::Atws) {
            self.reactor_trip("loss of DC control power", true);
        }
        self.rps = f;
        // ESFAS: safety injection.  Pre-1980 logic: low pressure AND low level.
        let si_pressure = self.p < 12.4 && self.v.pzr_level < 0.17;
        let si_cont = self.cont.p > 0.13;
        if !self.si && (si_pressure || si_cont) && !self.bypassed("SI") {
            self.actuate_si(if si_cont { "containment pressure high" } else { "pressuriser pressure and level low" });
        }
        // containment spray, main steam isolation
        if self.cont.p > 0.25 && !self.cs && self.bus_1e && !self.bypassed("CS") {
            self.cs = true;
            self.log.add(self.t, Severity::Alarm, "ESFAS", "containment spray actuated (containment pressure high-high)");
            self.info.soe(self.t, "ESFAS", "containment spray actuation", false);
        }
        let msi = self.cont.p > 0.25 || (self.sg.iter().any(|s| p_sat(s.t) < 4.0) && self.kin.n < 0.3 && self.sg.iter().any(|s| s.w_steam > 1.2 * W_ST_NOM));
        if msi && self.sg.iter().any(|s| s.msiv) && !self.bypassed("MSIS") {
            for s in self.sg.iter_mut() {
                s.msiv = false;
            }
            self.log.add(self.t, Severity::Alarm, "ESFAS", "main steam isolation: MSIVs closed");
            self.info.soe(self.t, "ESFAS", "main steam isolation", false);
        }
        // AFW auto start
        let afw = sg_min < 0.25 || self.mfw.iter().all(|m| !m) || self.si;
        if afw {
            if !self.afw_md && self.bus_1e && !self.faults.contains(&SmrMalfunction::MdafwFail) {
                self.afw_md = true;
                self.log.add(self.t, Severity::Warn, "AFW", "motor-driven AFW pump auto start");
            }
            if !self.afw_td && !self.tdafw_trip {
                self.start_tdafw();
            }
        }
    }

    pub fn start_tdafw(&mut self) {
        if self.tdafw_trip {
            return;
        }
        // known governor problem: overspeed trip on about one quick start in five
        if self.faults.contains(&SmrMalfunction::TdafwTrip) || self.rng.random() < 0.2 {
            self.tdafw_trip = true;
            self.afw_td = false;
            self.log.add(self.t, Severity::Alarm, "AFW", "turbine-driven AFW pump OVERSPEED TRIP on start");
            return;
        }
        self.afw_td = true;
        self.log.add(self.t, Severity::Warn, "AFW", "turbine-driven AFW pump started");
    }

    pub fn actuate_si(&mut self, why: &str) {
        if self.si {
            return;
        }
        self.si = true;
        self.si_time = self.t;
        self.count("si");
        self.log.add(self.t, Severity::Alarm, "ESFAS", format!("SAFETY INJECTION: {why}"));
        self.info.soe(self.t, "ESFAS", &format!("safety injection: {why}"), false);
        self.info.pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. Safety injection at S M R one.");
        self.info.queue_report(self.t, "SMR-1 safety injection", why);
        if self.bus_1e {
            if !self.faults.contains(&SmrMalfunction::HpiFail) {
                self.hpi = [true, true];
            }
            self.lpi = true;
        }
        self.cont.isolated = true;
        self.letdown = false;
        self.mfw = [false, false];
        self.reactor_trip("safety injection", true);
    }

    // ---------------------------------------------------------------- rods
    fn rods(&mut self, dt: f64) {
        if self.tripped {
            self.rod_drop_t += dt;
            // drop curve: 2.7 s to the bottom (older drive mechanisms)
            let x = (self.rod_drop_t / 2.7).min(1.0);
            let f = 1.0 - x * x;
            self.rods_cb = self.rod_pos_at_trip.0 * f;
            self.rods_sb = self.rod_pos_at_trip.1 * f;
            self.rod_target = self.rods_cb;
            self.sb_target = self.rods_sb;
            return;
        }
        let speed = 48.0 / 228.0 / 60.0;
        if self.faults.contains(&SmrMalfunction::RodEjection) && !self.counters.contains_key("ejected") {
            self.count("ejected");
            self.peaking = 4.5;
            self.rod_ejection_rho = 550.0;
            self.log.add(self.t, Severity::Alarm, "RCS", "CONTROL ROD EJECTED (drive mechanism housing failure)");
            self.break_area = self.break_area.max(0.0012);
        }
        // shutdown banks
        let d = self.sb_target - self.rods_sb;
        self.rods_sb += d.clamp(-speed * dt, speed * dt);
        match self.rod_mode {
            RodMode::Manual => {
                let d = self.rod_target - self.rods_cb;
                self.rods_cb += d.clamp(-speed * dt, speed * dt);
            }
            RodMode::Auto => {
                if self.faults.contains(&SmrMalfunction::RodControl) {
                    return;
                }
                let tref = T_NOLOAD + (T_FULLLOAD - T_NOLOAD) * (self.p_e / PE_RATED).clamp(0.0, 1.0);
                let err = self.t_c - tref;
                if err.abs() > 0.8 && self.kin.n > 0.15 {
                    let v = (err.abs() / 3.0).min(1.0) * 72.0 / 228.0 / 60.0;
                    self.rods_cb = (self.rods_cb - err.signum() * v * dt).clamp(0.0, 1.0);
                }
                self.rod_target = self.rods_cb;
            }
        }
        self.rods_cb = self.rods_cb.clamp(0.0, 1.0);
    }

    // ---------------------------------------------------------------- neutronics
    fn neutronics(&mut self, dt: f64) {
        // boron
        let m = self.m_rcs.max(5000.0);
        let mut db = 0.0;
        let w_ch = self.charging;
        match self.makeup {
            Makeup::Blend => {}
            Makeup::Borate => db += self.makeup_rate.min(w_ch) * (7000.0 - self.boron),
            Makeup::Dilute => db += self.makeup_rate.min(w_ch) * (0.0 - self.boron),
        }
        if self.faults.contains(&SmrMalfunction::Dilution) {
            db += 2.0 * (0.0 - self.boron);
        }
        if self.emerg_boration && self.bus_1e {
            db += 6.0 * (7000.0 - self.boron);
        }
        let w_eccs = self.w_hpi + self.w_lpi;
        db += w_eccs * ((if self.recirc { self.boron.max(1800.0) } else { 2400.0 }) - self.boron) + self.w_acc * (2400.0 - self.boron);
        self.boron = (self.boron + dt * db / m).clamp(0.0, 7000.0);
        // fuel burn-up and the routine boron letdown that compensates it
        self.fuel.burnup += self.kin.n.clamp(0.0, 1.2) * dt / 86400.0;
        if self.fuel.boron_auto && self.rod_mode == RodMode::Auto && !self.tripped && self.kin.n > 0.2 && self.rods_cb < 0.86 && self.boron > 1.0 {
            let d = (0.004 * dt).min(self.boron);
            self.boron -= d;
            self.fuel.diluted_ppm += d;
        }

        let mut rho: f64 = self.bias_pcm + self.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
        rho += self.rod_ejection_rho;
        self.rho_pcm = rho;
        self.kin.step(rho * 1e-5, dt);
        if self.kin.n > 1.5 {
            self.peaking = self.peaking.max(1.0 + 0.5 * (self.kin.n - 1.0).min(4.0));
        }
        self.peaking += (1.0 - self.peaking) * dt / 600.0 * if self.rod_ejection_rho > 0.0 { 0.0 } else { 1.0 };
    }

    pub fn p_core(&self) -> f64 {
        P_RATED * (0.94 * self.kin.n + self.kin.decay())
    }

    // ---------------------------------------------------------------- primary
    fn primary(&mut self, dt: f64) {
        let p = self.p;
        let rho = rho_l(self.t_c);
        let cp = cp_l(self.t_c);
        // RCPs
        let alpha = (self.void_vol / V_RCS).clamp(0.0, 1.0);
        let seal_cooling = self.bus_1e;
        for i in 0..2 {
            let fault = self.faults.contains(&if i == 0 { SmrMalfunction::RcpTripA } else { SmrMalfunction::RcpTripB });
            let r = &mut self.rcps[i];
            if fault && r.running {
                r.running = false;
                self.log.add(self.t, Severity::Alarm, "RCS", format!("{} tripped (motor fault)", r.tag));
            }
            let r = &mut self.rcps[i];
            if r.running && (!self.bus_n || r.damaged) {
                r.running = false;
            }
            let target = if r.running { 1.0 } else { 0.0 };
            r.speed += (target - r.speed) * dt / if r.running { 8.0 } else { 15.0 };
            if r.running && alpha > 0.35 {
                r.vib += dt;
                if r.vib > 120.0 && !r.damaged {
                    r.damaged = true;
                    r.running = false;
                    self.log.add(self.t, Severity::Alarm, "RCS", format!("{} tripped: high vibration with two-phase flow - seal damage", r.tag));
                }
            } else {
                r.vib = (r.vib - dt).max(0.0);
            }
            if seal_cooling && !self.faults.contains(&SmrMalfunction::SealLoca) {
                r.seal_hot = (r.seal_hot - dt).max(0.0);
                r.seal_leak = 0.06;
            } else {
                r.seal_hot += dt;
                r.seal_leak = if self.faults.contains(&SmrMalfunction::SealLoca) {
                    12.0
                } else if r.seal_hot > 5400.0 {
                    6.0
                } else if r.seal_hot > 1800.0 {
                    1.2
                } else {
                    0.3
                };
            }
        }
        let pump_flow: f64 = self.rcps.iter().map(|r| 0.5 * r.speed).sum::<f64>() * (1.0 - alpha).powf(1.5);
        let q_core = self.p_core();
        let sink = self.sg.iter().any(|s| sg_level(s) > 0.05 && s.t < self.t_hot);
        let nc = 0.06 * (q_core / P_RATED).max(0.0).powf(1.0 / 3.0) * if sink { 1.0 } else { 0.15 } * (1.0 - (alpha / 0.35).min(1.0)).max(0.05);
        self.flow = pump_flow.max(nc);
        let w = (self.flow * W_NOM).max(1.0);

        // inventory distribution
        let v_liq = self.m_rcs / rho;
        let v_pl = (v_liq + self.void_vol - V_RCS).clamp(0.0, V_PZR + 2.0);
        let empty = v_pl < 0.05;
        if empty {
            // the volume left by lost inventory fills with steam flashed from the
            // liquid: that costs the latent heat (no free steam for reflux)
            let dv = (V_RCS - v_liq - self.void_vol).max(0.0);
            if dv > 0.0 {
                self.void_vol += dv;
                self.t_c -= rho_g(self.p) * h_fg(self.p) * dv / (self.m_rcs * cp_l(self.t_c) + C_METAL);
            }
        }
        // core coverage
        let m_full = V_RCS * rho;
        let liquid_outside = (self.m_rcs - v_pl * rho).max(0.0);
        let vessel = ((liquid_outside - 0.10 * m_full) / (0.45 * m_full)).clamp(0.0, 1.0);
        let swell = 0.08 * (q_core / P_RATED / 0.02).min(1.5);
        let forced = pump_flow > 0.2 && alpha < 0.85;
        self.uncovered = if forced && self.m_rcs > 0.18 * m_full { 0.0 } else { ((0.55 - (vessel + swell)) / 0.40).clamp(0.0, 1.0) };
        if self.vessel_failed {
            self.uncovered = 1.0;
        }
        let u = self.uncovered;

        // fuel
        let dnbr = self.dnbr();
        let film = if dnbr < 1.0 && q_core > 0.2 * P_RATED { 0.15 } else { 1.0 };
        let q_fc = (1.0 - u) * (self.t_fuel - self.t_c) / R_FC * film;
        self.t_fuel += dt * ((1.0 - u) * q_core * 0.97 - q_fc) / C_FUEL;
        if dnbr < 1.0 && q_core > 0.2 * P_RATED {
            self.dnb_time += dt;
            self.clad_failed = (self.clad_failed + dt * 0.01 * (1.0 - dnbr).min(0.5) * 2.0).min(1.0);
        }
        let hot_fuel = self.t_c + (self.t_fuel - self.t_c) * self.peaking;
        if hot_fuel > 2800.0 {
            self.clad_failed = (self.clad_failed + dt * 0.02).min(1.0);
            self.core_damage = (self.core_damage + dt * 0.002 * ((hot_fuel - 2800.0) / 400.0).min(1.0)).min(1.0);
        }

        // uncovered region: steam cooling, oxidation, melt progression
        let tsat = t_sat(p.max(0.1));
        let mut dox = 0.0;
        if u > 0.001 {
            let tk = self.t_clad + 273.15;
            if self.t_clad > 900.0 && self.ox < 0.98 {
                let k = 135.0 * (-22_900.0 / tk).exp();
                dox = (u * k / (self.ox + 0.002) * dt).min(0.98 - self.ox);
            }
            let q_ox = H_OX * M_ZR * dox / dt;
            let h_eff = (q_core * (1.0 - u) / h_fg(p.max(0.1)).max(1e5)) * 2100.0 + 300.0;
            let dt_cl = (q_core * u + q_ox - h_eff * (self.t_clad - tsat)) / (C_CORE * u);
            self.t_clad = (self.t_clad + dt * dt_cl).min(2850.0);
            self.ox += dox;
            let h2 = 0.0441 * M_ZR * dox;
            self.h2_rcs += h2;
            if self.t_clad > 1200.0 && self.clad_failed < u {
                if self.clad_failed < 0.01 {
                    self.log.add(self.t, Severity::Alarm, "CORE", "fuel cladding failure: core exit temperatures above 1200 C");
                    self.info.queue_report(self.t, "SMR-1 fuel damage", "inadequate core cooling");
                }
                self.clad_failed = u.max(self.clad_failed);
            }
            if self.t_clad > 2000.0 {
                let was = self.core_damage;
                self.core_damage = (self.core_damage + dt * u * ((self.t_clad - 2000.0) / 800.0).min(1.0) / 600.0).min(1.0);
                if was < 0.05 && self.core_damage >= 0.05 {
                    self.log.add(self.t, Severity::Alarm, "CORE", "CORE MELT IN PROGRESS");
                    self.info.pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. Site area emergency. S M R one core damage.");
                    self.sound("melt");
                }
            }
        } else {
            let target = self.t_c + 25.0 * (q_core / P_RATED).min(3.0) + if dnbr < 1.0 && q_core > 0.2 * P_RATED { 500.0 } else { 0.0 };
            self.t_clad += (target - self.t_clad) * (dt / 3.0).min(1.0);
        }
        if self.core_damage > 0.4 && !self.relocated {
            self.relocated = true;
            self.log.add(self.t, Severity::Alarm, "CORE", "molten core material relocating to the lower head");
        }
        if self.relocated && !self.vessel_failed {
            if vessel < 0.12 {
                self.lower_head += dt;
            } else {
                self.lower_head = (self.lower_head - 0.5 * dt).max(0.0);
            }
            if self.lower_head > 2400.0 {
                self.vessel_failed = true;
                self.break_area = self.break_area.max(0.05);
                self.sound("vessel");
                self.log.add(self.t, Severity::Alarm, "CORE", "REACTOR VESSEL LOWER HEAD FAILURE - core debris in containment");
                self.info.pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. General emergency. Reactor vessel failure at S M R one.");
                self.info.queue_report(self.t, "SMR-1 reactor vessel failure", "lower head failure after core relocation");
            }
        }

        // heat to coolant and steam generators
        let mut q_sg = 0.0;
        let flow_f = (self.flow).max(0.02).powf(0.8).max(0.25);
        for s in self.sg.iter_mut() {
            let cover = (sg_level(s) / 0.30).clamp(0.05, 1.0);
            let ua = UA_SG * cover * flow_f * if alpha > 0.5 { 0.5 } else { 1.0 };
            // reverse heat transfer (secondary hotter than primary) is weak:
            // the hot secondary water stratifies above the tube bundle, which is
            // why an isolated steam generator holds its pressure in a cooldown
            let q = if s.t > self.t_c { 0.04 * ua * (self.t_c - s.t) } else { ua * (self.t_c - s.t) };
            s.q = q;
            q_sg += q;
        }
        let dtc = q_core.max(0.0) / (w * cp);
        // the uncapped hot-leg temperature drives core boiling; the measured
        // hot leg cannot exceed saturation by more than a few degrees
        let t_hot_raw = self.t_c + dtc.min(80.0) / 2.0;
        self.t_hot = t_hot_raw.min(tsat + 2.0);
        self.t_cold = self.t_c - dtc.min(80.0) / 2.0;

        // breaks and leaks
        let p_cont = self.cont.p;
        let g = break_flux(p, p_cont, rho, if empty { alpha.max(0.5) } else { alpha * 0.5 });
        self.w_break = self.break_area * g;
        // normal controlled bleed-off (0.06 kg/s per pump) returns to the VCT
        let seal: f64 = self.rcps.iter().map(|r| (r.seal_leak - 0.06).max(0.0)).sum::<f64>();
        let p_sga = p_sat(self.sg[0].t);
        self.w_sgtr =
            if self.sgtr_area > 0.0 { self.sgtr_area * 0.61 * (2.0 * rho * ((p - p_sga) * 1e6).max(0.0)).sqrt() * (1.0 - alpha).max(0.2) } else { 0.0 };
        // relief valves
        self.porv_logic();
        let pzr_water = v_pl >= 0.95 * V_PZR;
        let g_relief = if pzr_water { 3.0 } else { 1.0 };
        let mut w_relief = 0.0;
        if self.porv_open && self.porv_block {
            w_relief += 0.0005 * 1460.0 * p * g_relief;
        }
        let sv = self.p > 17.2 || (self.sv_open && self.p > 16.8);
        if sv != self.sv_open {
            self.sv_open = sv;
            if sv {
                self.sound("relief");
                self.log.add(self.t, Severity::Alarm, "RCS", "pressuriser safety valves lifting");
            }
        }
        if self.sv_open {
            w_relief += 80.0 * g_relief;
        }
        self.w_relief = w_relief;
        // charging / letdown (CVCS); pressuriser level control by charging
        let lvl = v_pl / V_PZR;
        let level_sp = 0.25 + 0.35 * (self.p_e / PE_RATED).clamp(0.0, 1.0);
        let charging_ok = self.bus_1e && !self.faults.contains(&SmrMalfunction::ChargingFail);
        let cmd = if self.si { 0.0 } else { (self.charging_sp + 6.0 * (level_sp - lvl)).clamp(0.0, 8.0) };
        self.charging = if charging_ok { cmd * ((19.0 - p) / 3.5).clamp(0.0, 1.0) } else { 0.0 };
        let w_letdown = if self.letdown && self.bus_n && p > 3.0 { 3.0 } else { 0.0 };
        // ECCS injection computed in eccs(); use last step's flows
        let w_in = self.charging + self.w_hpi + self.w_lpi + self.w_acc + if self.emerg_boration && self.bus_1e { 6.0 } else { 0.0 };
        let w_out = self.w_break + seal + self.w_sgtr + w_letdown + w_relief;
        self.m_rcs = (self.m_rcs + dt * (w_in - w_out)).max(500.0);

        // coolant energy
        let c_rcs = self.m_rcs * cp + C_METAL;
        let t_inj = if self.recirc { (self.cont.t + 20.0).min(120.0) } else { 30.0 };
        // charging returns through the regenerative heat exchanger while letdown is in service
        let t_charge = if w_letdown > 0.0 { (self.t_c - 30.0).max(130.0) } else { 130.0 };
        let q_inj = self.charging * cp * (t_charge - self.t_c)
            + (if self.emerg_boration && self.bus_1e { 6.0 } else { 0.0 }) * cp * (130.0 - self.t_c)
            + (self.w_hpi + self.w_lpi + self.w_acc) * cp * (t_inj - self.t_c);
        let q_rcp: f64 = self.rcps.iter().map(|r| 2.0e6 * r.speed).sum();
        let q_to_coolant = if u > 0.001 { q_fc + (q_core * u).min(q_core) * 0.15 } else { q_fc + 0.03 * q_core };
        // residual heat removal (only below its entry conditions; interlocked shut above 3.2 MPa)
        if self.rhr && (self.p > 3.2 || !self.bus_1e) {
            self.rhr = false;
            self.log.add(self.t, Severity::Alarm, "RHR", "RHR isolated: suction valve interlock (pressure or power)");
        }
        let q_rhr = if self.rhr { (4.0e5 * (self.t_c - 35.0)).clamp(0.0, 9.0e6) } else { 0.0 };
        self.q_rhr = q_rhr;
        self.t_c += dt * (q_to_coolant - q_sg + q_inj + q_rcp - 50e3 - q_rhr) / c_rcs;

        // flashing / condensation
        let sup = t_hot_raw - t_sat(self.p);
        if sup > 0.0 {
            // boiling is bounded by the heat actually delivered to the coolant
            // (plus flashing of a bulk that is itself above saturation)
            let ts = t_sat(self.p);
            let q_boil = q_to_coolant.max(0.0) + (self.t_c - ts).max(0.0) * c_rcs * 0.2;
            let dv = (0.3 * sup * dt).min(q_boil * dt / (rho_g(self.p) * h_fg(self.p)));
            self.void_vol = (self.void_vol + dv).min(V_RCS);
            self.t_c -= rho_g(self.p) * h_fg(self.p) * dv / c_rcs;
        } else if self.void_vol > 0.0 && !empty {
            let dv = (0.05 * (-sup) * self.void_vol * dt).min(self.void_vol);
            self.void_vol -= dv;
            self.t_c += rho_g(self.p) * h_fg(self.p) * dv / c_rcs;
        }
        // reflux condensation: steam from the core condenses in the SG tubes
        // and boils the secondary (the heat sink with stagnant loops)
        if self.void_vol > 0.0 {
            let ts_p = t_sat(self.p);
            let mut caps = [0.0; 2];
            for (i, s) in self.sg.iter().enumerate() {
                if sg_level(s) > 0.08 {
                    caps[i] = 1.2e6 * (ts_p - s.t).max(0.0) * (sg_level(s) / 0.3).min(1.0);
                }
            }
            let cap: f64 = caps.iter().sum();
            let avail = rho_g(self.p) * h_fg(self.p) * self.void_vol / dt;
            let q_rf = cap.min(avail);
            if q_rf > 0.0 {
                self.void_vol -= q_rf * dt / (rho_g(self.p) * h_fg(self.p));
                for i in 0..2 {
                    self.sg[i].q += q_rf * caps[i] / cap;
                }
            }
        }
        self.t_c = self.t_c.clamp(20.0, 360.0);

        // pressuriser and pressure
        let v_pl_now = (self.m_rcs / rho_l(self.t_c) + self.void_vol - V_RCS).clamp(0.0, V_PZR + 2.0);
        let surge = (v_pl_now - self.v_pl_prev) / dt;
        self.v_pl_prev = v_pl_now;
        let c_pzr = v_pl_now.min(V_PZR) * rho_l(self.t_pzr) * 6000.0 + 3.0e6;
        // heaters: proportional + backup, cut out below 14 % level
        let heat_power = self.bus_n || self.bus_1e;
        let heaters_on = heat_power && v_pl_now / V_PZR > 0.14 && !self.faults.contains(&SmrMalfunction::HeaterFail);
        self.heater_kw = if !heaters_on {
            0.0
        } else {
            match self.heaters {
                ValveMode::Auto => ((15.5 - self.p) / 0.2 * 150.0 + 75.0).clamp(0.0, 150.0) + if self.p < 15.3 || lvl > level_sp + 0.05 { 450.0 } else { 0.0 },
                ValveMode::Open => 600.0,
                ValveMode::Closed => 0.0,
            }
        };
        // spray (needs RCP head)
        let spray_cmd = match self.spray {
            ValveMode::Auto => ((self.p - 15.6) / 0.3).clamp(0.0, 1.0),
            ValveMode::Open => 1.0,
            ValveMode::Closed => 0.0,
        };
        self.spray_pos = if self.faults.contains(&SmrMalfunction::SprayStuck) { 0.6 } else { spray_cmd };
        let w_spray = self.spray_pos * 5.0 * self.rcps.iter().map(|r| r.speed).fold(0.0, f64::max);
        let steam_relief = if pzr_water { w_relief / 3.0 } else { w_relief };
        let q = self.heater_kw * 1e3 - w_spray * cp * (self.t_pzr - self.t_cold).max(0.0) - steam_relief * h_fg(self.p) + 1.0e8 * surge - 50e3;
        self.t_pzr += dt * q / c_pzr;
        if v_pl_now < 0.05 {
            // pressuriser empty: RCS saturation sets the pressure
            self.t_pzr = self.t_hot.max(self.t_pzr.min(self.t_hot + 5.0));
        }
        if self.void_vol > 0.05 * V_RCS {
            // saturated RCS: bulk coolant temperature sets the saturation pressure
            self.t_pzr = self.t_pzr.max(self.t_c + (t_hot_raw - self.t_c).min(4.0) - 2.0);
        }
        self.t_pzr = self.t_pzr.clamp(30.0, 370.0);
        let mut pres = p_sat(self.t_pzr);
        if v_pl_now > V_PZR {
            pres += 2000.0 * (v_pl_now - V_PZR) / V_RCS;
        }
        // open vessel after lower-head failure / large break equalises with containment
        let floor = self.cont.p + 0.01;
        self.p = pres.clamp(floor, 22.0);
        if self.m_rcs < 3000.0 {
            self.p = self.p.min(self.cont.p + 0.2);
        }

        // PRT (relief tank)
        let e_in = steam_relief * (h_fg(self.p) + 4200.0 * (t_sat(self.p) - self.prt_t).max(0.0))
            + (w_relief - steam_relief) * 4200.0 * (t_sat(self.p) - self.prt_t).max(0.0);
        if !self.prt_burst {
            self.prt_m += dt * w_relief;
            self.prt_t += dt * (e_in - 20e3) / (self.prt_m * 4200.0);
            if p_sat(self.prt_t) + 0.1 > 0.85 {
                self.prt_burst = true;
                self.sound("relief");
                self.log.add(self.t, Severity::Alarm, "RCS", "pressuriser relief tank RUPTURE DISK BURST - discharge to containment");
            }
        }
        let leak_seat = 84.0;
        let tp_target = if w_relief > 0.1 { t_sat(self.p.min(2.0) + 0.3) + 60.0 * (w_relief / 20.0).min(1.0) } else { leak_seat };
        self.tailpipe += (tp_target - self.tailpipe) * (dt / 20.0);

        // flows into containment
        let mut steam_in = 0.0;
        let mut water_in = 0.0;
        let mut energy_in = 0.0;
        let flash = |p_up: f64, t_up: f64| ((cp_l(t_up) * (t_up - 100.0)) / h_fg(0.1)).clamp(0.0, 1.0) * if p_up > 0.2 { 1.0 } else { 0.0 };
        let x = flash(self.p, self.t_c);
        steam_in += (self.w_break + seal) * x;
        water_in += (self.w_break + seal) * (1.0 - x);
        energy_in += (self.w_break + seal) * cp * (self.t_c - 100.0).max(0.0);
        if self.prt_burst {
            steam_in += steam_relief + (w_relief - steam_relief) * flash(self.p, t_sat(self.p));
            water_in += (w_relief - steam_relief) * (1.0 - flash(self.p, t_sat(self.p)));
        }
        // hydrogen leaves the RCS with the steam through the break or relief path
        let h2_out = (self.h2_rcs * ((self.w_break + seal + if self.prt_burst { w_relief } else { 0.0 }) / self.m_rcs.max(1000.0) * 20.0 * dt).min(1.0))
            .min(self.h2_rcs);
        self.h2_rcs -= h2_out;
        self.cont_in = (steam_in, water_in, energy_in, h2_out);

        // annunciator-facing derived values
        // letdown demineralisers clean up target activity over hours
        self.ext_activity *= 1.0 - dt / (6.0 * 3600.0);
        self.rcs_activity = 1.0 + (self.clad_failed * 0.03 + self.core_damage) * 4000.0 + self.ext_activity;
    }

    pub fn dnbr(&self) -> f64 {
        let q_rel = (self.p_core() / P_RATED * self.peaking).max(0.02);
        let margin = (t_sat(self.p) - self.t_hot) / 23.0;
        1.0 + 0.9 * margin.max(-1.0) * self.flow.max(0.01).sqrt() / q_rel
    }

    fn porv_logic(&mut self) {
        if self.faults.contains(&SmrMalfunction::PorvStuck) && !self.porv_stuck && self.porv_open {
            self.porv_stuck = true;
            self.info.note_cause(self.t, "pressuriser PORV stuck open after lifting");
            self.log.add(self.t, Severity::Info, "RCS", "PORV close demand");
        }
        let demand = match self.porv {
            ValveMode::Auto => {
                if self.p > 15.9 {
                    true
                } else if self.p < 15.5 {
                    false
                } else {
                    self.porv_demand
                }
            }
            ValveMode::Open => true,
            ValveMode::Closed => false,
        } && self.dc;
        if demand && !self.porv_demand {
            self.sound("relief");
            self.log.add(self.t, Severity::Warn, "RCS", "PORV open demand");
        }
        self.porv_demand = demand;
        self.porv_open = demand || self.porv_stuck;
    }

    // ---------------------------------------------------------------- secondary
    fn secondary(&mut self, dt: f64) {
        // turbine
        let p_hdr = self.sg.iter().filter(|s| s.msiv).map(|s| p_sat(s.t)).fold(0.0, f64::max);
        match self.turbine {
            TurbineState::Online => {
                if !self.grid && !self.house_load && !self.island {
                    self.turbine_trip("loss of grid");
                } else if !self.cond_avail {
                    self.turbine_trip("condenser vacuum low");
                } else if self.faults.contains(&SmrMalfunction::TurbineTrip) {
                    self.turbine_trip("turbine trip (instructor)");
                } else {
                    // the governor: load set point plus frequency response; in an
                    // island it must follow the site load directly and moves faster
                    let target = if self.house_load { 3.0 } else { self.load_sp + self.gov_bias };
                    let err = target - self.p_e;
                    // control valves open slowly but close fast (load rejection)
                    let (up, down) = if self.island { (0.05, 0.4) } else { (0.02, 0.02) };
                    self.tv = (self.tv + dt * ((if self.island { 0.008 } else { 0.004 }) * err).clamp(-down, up)).clamp(0.0, 1.0);
                }
            }
            TurbineState::Latched => {
                self.tv = 0.03;
                if self.grid && self.cond_avail && p_hdr > 4.5 {
                    self.turbine = TurbineState::Online;
                    self.was_online = true;
                    self.log.add(self.t, Severity::Info, "TURBINE", "generator synchronised");
                }
            }
            TurbineState::Tripped => self.tv = 0.0,
        }
        // steam dumps: Tavg mode after a load rejection
        let dump_cmd = if let (Some(target), true) = (self.cooldown_target, self.cond_avail) {
            // controlled cooldown: the target falls at 50 C/h, dumps track it
            let tgt = (target - 50.0 / 3600.0 * dt).max(60.0);
            self.cooldown_target = Some(tgt);
            ((self.t_c - tgt) / 6.0).clamp(0.0, 1.0)
        } else if self.dumps_auto && self.cond_avail {
            let tref = T_NOLOAD + (T_FULLLOAD - T_NOLOAD) * (self.p_e / PE_RATED).clamp(0.0, 1.0);
            ((self.t_c - tref - 1.5) / 8.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.dump_pos += (dump_cmd - self.dump_pos) * (dt / 2.0).min(1.0);
        let tdafw_steam = if self.afw_td { 1.5 } else { 0.0 };
        let fw_avail = self.mfw.iter().filter(|m| **m).count() as f64 * 52.0;
        let t_fw = 40.0 + 180.0 * (self.p_e / PE_RATED).clamp(0.0, 1.0);
        self.t_fw += (t_fw - self.t_fw) * dt / 120.0;
        let low_power = self.sg.iter().map(|s| s.w_steam).sum::<f64>() < 0.15 * 2.0 * W_ST_NOM;
        let mut w_turb_total = 0.0;
        let n_msiv = self.sg.iter().filter(|s| s.msiv).count().max(1) as f64;
        let afw_total = (if self.afw_md && self.bus_1e { 12.0 } else { 0.0 })
            + if self.afw_td && self.dc && p_hdr.max(self.sg.iter().map(|s| p_sat(s.t)).fold(0.0, f64::max)) > 0.8 { 12.0 } else { 0.0 };
        let afw_total = if self.cst > 0.0 { afw_total } else { 0.0 };
        let afw_demand: f64 = self.sg.iter().map(|s| s.afw_valve).sum::<f64>().max(1e-6);
        let fw_demand: f64 = self.sg.iter().map(|s| s.fw_valve).sum::<f64>().max(1e-6);
        for i in 0..2 {
            let fault_fw = self.faults.contains(&SmrMalfunction::FwControlFail) && i == 0;
            let s = &mut self.sg[i];
            let ps = p_sat(s.t);
            // steam outflows
            let w_tv = if s.msiv { self.tv * 8.53 * ps * 2.0 / n_msiv } else { 0.0 };
            let w_dump = if s.msiv { self.dump_pos * 2.9 * ps } else { 0.0 };
            let porv_open = match s.porv {
                ValveMode::Auto => {
                    if ps > 7.4 {
                        true
                    } else if ps < 7.1 {
                        false
                    } else {
                        s.porv_open
                    }
                }
                ValveMode::Open => true,
                ValveMode::Closed => false,
            };
            s.porv_open = porv_open;
            let w_porv = if porv_open { 4.35 / 7.0 * ps } else { 0.0 };
            s.safety_open = ps > 8.0 || (s.safety_open && ps > 7.7);
            let w_safe = if s.safety_open { 3.26 * ps } else { 0.0 };
            let w_brk = if i == 0 { self.msl_break * 1460.0 * ps } else { 0.0 };
            let w_out = w_tv + w_dump + w_porv + w_safe + w_brk + tdafw_steam / 2.0;
            w_turb_total += w_tv;
            s.w_steam = w_tv + w_dump + w_porv + w_safe + w_brk;
            s.to_atm = w_porv + w_safe;
            s.to_cont = w_brk;
            // feedwater (3-element in auto; unstable below 15 % flow)
            let lvl = sg_level(s);
            if s.fw_auto && !fault_fw {
                let err = 0.50 - lvl;
                s.fw_integral = (s.fw_integral + err * dt * 0.02).clamp(-0.5, 0.5);
                let ff = if low_power { 0.0 } else { s.w_steam / 55.0 };
                let gain = if low_power { 6.0 } else { 1.5 };
                s.fw_valve = (ff + gain * err + s.fw_integral).clamp(0.0, 1.0);
            }
            if fault_fw {
                s.fw_valve = 1.0;
            }
            let share = if fw_demand > 0.0 { (s.fw_valve * 55.0).min(fw_avail * s.fw_valve / fw_demand) } else { 0.0 };
            s.w_fw = if self.bus_n { share.max(0.0) } else { 0.0 };
            if s.afw_auto {
                s.afw_valve = ((0.55 - lvl) * 6.0).clamp(0.0, 1.0);
            }
            s.w_afw = afw_total * s.afw_valve / afw_demand.max(1.0);
            // energy and mass (saturated secondary)
            let cps = cp_l(s.t);
            let c_s = s.m.max(200.0) * cps + 2.0e7;
            let q = s.q;
            let hfg = h_fg(ps);
            let q_net = q - w_out * hfg - s.w_fw * cps * (s.t - self.t_fw) - s.w_afw * cps * (s.t - 40.0)
                + if i == 0 { self.w_sgtr * cp_l(self.t_c) * (self.t_c - s.t) } else { 0.0 };
            s.t = (s.t + dt * q_net / c_s).clamp(20.0, 340.0);
            s.m = (s.m + dt * (s.w_fw + s.w_afw - w_out + if i == 0 { self.w_sgtr } else { 0.0 })).max(0.0);
            if s.m < 1.0 {
                s.t = s.t.max(self.t_c - 1.0);
            }
        }
        self.cst = (self.cst - dt * self.sg.iter().map(|s| s.w_afw).sum::<f64>() / 400_000.0).max(0.0);
        // condenser back-pressure: warm cooling water costs turbine output
        let eta = 0.80 + 0.20 * self.cw_factor.clamp(0.0, 1.05);
        self.p_e = if self.turbine == TurbineState::Online { (w_turb_total * 0.544 * eta).max(0.0) } else { 0.0 };
        // MFW pump trips
        for i in 0..2 {
            let f = self.faults.contains(&SmrMalfunction::LossOfFeed);
            if f && self.mfw[i] {
                self.mfw[i] = false;
                self.mfw_tripped[i] = true;
                self.log.add(self.t, Severity::Alarm, "FEEDWATER", format!("main feedwater pump {} tripped", if i == 0 { "A" } else { "B" }));
            }
        }
    }

    // ---------------------------------------------------------------- ECCS
    fn eccs(&mut self, dt: f64) {
        let p = self.p;
        let suction = if self.recirc { self.cont.sump > 50_000.0 } else { self.rwst > 0.0 };
        if !suction && (self.hpi.iter().any(|x| *x) || self.lpi || self.cs) {
            if !self.eccs_cavitating {
                self.eccs_cavitating = true;
                self.log.add(self.t, Severity::Alarm, "ECCS", "ECCS pumps lost suction (RWST empty, no sump recirculation) - pumps damaged");
                self.info.note_cause(self.t, "ECCS suction not transferred to the sump before the RWST emptied");
            }
            self.hpi = [false, false];
            self.lpi = false;
            self.cs = false;
        }
        let pwr = self.bus_1e;
        let n_hpi = if pwr { self.hpi.iter().filter(|x| **x).count() as f64 } else { 0.0 };
        self.w_hpi = n_hpi * 15.0 * (1.0 - p / 17.5).max(0.0).sqrt();
        self.w_lpi = if pwr && self.lpi { 150.0 * (1.0 - p / 1.3).max(0.0).sqrt() } else { 0.0 };
        self.w_cs = if pwr && self.cs { 60.0 } else { 0.0 };
        // accumulators (nitrogen-charged, 4.2 MPa)
        let mut w_acc = 0.0;
        if !self.acc_isolated {
            for m in self.acc_m.iter_mut() {
                if *m > 0.0 {
                    let v_gas = 12.0 + (25_000.0 - *m) / 1000.0;
                    let pa = 4.2 * 12.0 / v_gas;
                    let w = (200.0 * (pa - p).max(0.0).sqrt()).min(*m / dt);
                    *m -= w * dt;
                    w_acc += w;
                }
            }
        }
        self.w_acc = w_acc;
        let draw = self.w_hpi + self.w_lpi + self.w_cs;
        if self.recirc {
            self.cont.sump = (self.cont.sump - dt * draw).max(0.0);
        } else {
            self.rwst = (self.rwst - dt * draw / 1.5e6).max(0.0);
        }
    }

    // ---------------------------------------------------------------- containment
    fn containment(&mut self, dt: f64) {
        let (steam_in, water_in, energy_in, h2_in) = self.cont_in;
        // after vessel failure the debris boils the sump water and attacks the
        // concrete basemat (steam plus non-condensable gas): slow pressurisation
        let (debris_steam, mcci_gas) = if self.vessel_failed {
            let q = P_RATED * self.kin.decay() * 0.8;
            (if self.cont.sump > 1000.0 { q / 2.26e6 } else { 0.0 }, 0.4)
        } else {
            (0.0, 0.0)
        };
        let c = &mut self.cont;
        let mut steam_in = steam_in + debris_steam;
        c.n_air += mcci_gas * dt;
        let mut energy_in = energy_in;
        for s in &self.sg {
            steam_in += s.to_cont;
            energy_in += s.to_cont * 2.0e6;
        }
        let _ = energy_in;
        c.m_steam += dt * steam_in;
        c.sump += dt * (water_in + self.w_cs);
        c.m_h2 += h2_in;
        // condensation on structures, sprays and fan coolers
        let hfg = 2.26e6;
        let w_wall = 4.0e6 * (c.t - c.t_wall).max(0.0) / hfg;
        let w_spray = self.w_cs * 4180.0 * (c.t - 40.0).max(0.0) / hfg;
        let fans = if self.bus_1e { 2.0 } else { 0.0 } * 4.0e6 * ((c.t - 45.0) / 60.0).clamp(0.0, 1.5) / hfg;
        let w_cond = ((w_wall + w_spray + fans) * dt).min((c.m_steam - 300.0).max(0.0));
        c.m_steam -= w_cond;
        c.sump += w_cond;
        c.t_wall += (w_wall * dt * hfg) / 8.0e9 - (c.t_wall - 40.0) * dt / 2.0e5;
        // saturated atmosphere temperature
        let mut tk = c.t + 273.15;
        for _ in 0..3 {
            let p_st = c.m_steam * 461.5 * tk / V_CONT / 1e6;
            tk = t_sat(p_st).max(40.0) + 273.15;
        }
        c.t = tk - 273.15;
        let p_air = c.n_air * R_GAS * tk / V_CONT / 1e6;
        let p_st = c.m_steam * 461.5 * tk / V_CONT / 1e6;
        let n_h2 = c.m_h2 / 0.002016;
        let p_h2 = n_h2 * R_GAS * tk / V_CONT / 1e6;
        c.burn_spike *= 1.0 - dt / 15.0;
        c.p = p_air + p_st + p_h2 + c.burn_spike;
        // hydrogen burns (no igniters, no recombiners)
        let n_st = c.m_steam / 0.018;
        let n_tot = c.n_air + n_st + n_h2;
        let x_h2 = n_h2 / n_tot;
        let x_st = n_st / n_tot;
        if x_h2 > 0.08 && x_st < 0.55 && (self.rng.random() < 0.01 * dt * 100.0 || x_h2 > 0.11) {
            let dp = 0.75 * (x_h2 / 0.1) * (1.0 - x_st);
            c.burn_spike += dp;
            c.m_steam += c.m_h2 * 9.0;
            c.m_h2 = 0.0;
            c.burns += 1;
            self.sound_serial += 1;
            self.sound_last = "burn".into();
            self.log.add(self.t, Severity::Alarm, "CONTAINMENT", format!("HYDROGEN BURN in containment: pressure spike {:.2} MPa", dp));
            self.info.queue_report(self.t, "Containment hydrogen burn", "hydrogen deflagration in SMR-1 containment");
        }
        let c = &mut self.cont;
        if c.p > CONT_FAIL_P && !c.failed {
            c.failed = true;
            self.log.add(self.t, Severity::Alarm, "CONTAINMENT", "CONTAINMENT FAILURE: overpressure");
            self.info
                .pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. General emergency. Containment failure at S M R one. Take shelter.");
            self.info.queue_report(self.t, "SMR-1 containment failure", "containment overpressure");
        }
        let c = &mut self.cont;
        // leakage / venting: fraction of the atmosphere per second
        let lam = if c.failed {
            2e-3
        } else if c.vent_open {
            3e-3
        } else if c.purge_open || !c.isolated && self.si {
            1e-4
        } else {
            3e-9 * ((c.p - 0.1) / 0.32).max(0.0)
        };
        if c.failed || c.vent_open {
            let f = (lam * dt).min(0.5) * ((c.p - 0.1) / c.p.max(0.1)).max(0.0);
            c.m_steam -= c.m_steam * f;
            c.m_h2 -= c.m_h2 * f;
            c.n_air = (c.n_air - c.n_air * f).max(N_AIR * 0.3);
        }
        self.cont_leak = lam;
        if self.faults.contains(&SmrMalfunction::PurgeOpen) {
            self.cont.purge_open = true;
        }
    }

    // ---------------------------------------------------------------- source term
    fn radiology(&mut self, dt: f64) {
        // fuel release fractions (I, NG, Cs)
        let gap = 0.03 * self.clad_failed;
        let melt = self.core_damage;
        let target = [gap + 0.6 * melt, gap + 0.95 * melt, gap * 0.5 + 0.5 * melt];
        for k in 0..3 {
            if target[k] > self.source.fuel_rel[k] {
                let d = target[k] - self.source.fuel_rel[k];
                self.source.fuel_rel[k] = target[k];
                self.source.rcs[k] += d * CORE_INV[k];
            }
        }
        // decay (I-131 effective 8 d, NG effective 2 d)
        let decay = [1e-6, 4e-6, 7e-10];
        // RCS -> containment / secondary with the outflows
        let m = self.m_rcs.max(1000.0);
        let w_cont = self.w_break + self.rcps.iter().map(|r| r.seal_leak).sum::<f64>() + if self.prt_burst { self.w_relief } else { 0.0 };
        let gas_out = (w_cont / m * 5.0 + if self.vessel_failed { 0.01 } else { 0.0 }).min(0.5);
        for k in 0..3 {
            let a = self.source.rcs[k];
            let to_cont = a * (if k == 1 { gas_out } else { w_cont / m }) * dt;
            let to_sec = a * (self.w_sgtr / m) * dt;
            self.source.rcs[k] = (a - to_cont - to_sec - a * decay[k] * dt).max(0.0);
            self.source.cont[k] += to_cont;
            self.sg[0].activity += to_sec / self.sg[0].m.max(1000.0);
        }
        // secondary activity released with atmospheric steam (iodine partition 0.01)
        let mut bypass = [0.0; 3];
        for s in self.sg.iter_mut() {
            let rel = s.activity * s.to_atm * dt;
            s.activity = (s.activity - s.activity * (s.w_steam + 1.0) / s.m.max(1000.0) * dt * 0.01 - s.activity * 1e-6 * dt).max(0.0);
            bypass[0] += rel * 0.01;
            bypass[1] += rel;
        }
        // containment removal and leakage
        let spray_removal = if self.w_cs > 0.0 { 3e-3 } else { 0.0 };
        let mut rel = [0.0; 3];
        for k in 0..3 {
            let a = self.source.cont[k];
            let removal = if k == 1 { 0.0 } else { 1e-4 + spray_removal };
            let leak = a * self.cont_leak * dt;
            self.source.cont[k] = (a - a * (removal + decay[k]) * dt - leak).max(0.0);
            rel[k] = leak + bypass[k];
            self.source.env[k] += rel[k];
        }
        // boundary dose: chi/Q 1e-3 s/m3, breathing 3.3e-4 m3/s
        let dose_sv = 1e-3 * (3.3e-4 * (7.4e-9 * rel[0] + 4.6e-9 * rel[2]) + 1.5e-17 * rel[1]);
        self.source.dose_msv += dose_sv * 1e3;
        self.source.dose_rate = self.source.dose_rate * (1.0 - dt / 60.0) + dose_sv * 1e3 / dt * (dt / 60.0) * 3600.0;
        if self.source.dose_msv > 1.0 && !self.counters.contains_key("dose_pa") {
            self.count("dose_pa");
            self.info.pa(
                crate::control::alarms::Priority::Emergency,
                "Attention all personnel. Radiological release from S M R one. Site boundary dose above one millisievert.",
            );
        }
    }

    /// INES rating estimate from the release and core state.
    pub fn ines(&self) -> u8 {
        let i_eq = self.source.env[0] + 40.0 * self.source.env[2];
        if i_eq > 5e16 {
            7
        } else if i_eq > 5e15 {
            6
        } else if i_eq > 5e14 || self.core_damage > 0.3 {
            5
        } else if self.core_damage > 0.01 || self.clad_failed > 0.1 || self.source.dose_msv > 1.0 {
            4
        } else if self.clad_failed > 0.0 || self.si {
            2
        } else {
            0
        }
    }

    // ---------------------------------------------------------------- reports
    fn pending_reports(&mut self) {
        let due: Vec<PendingReport> = {
            let t = self.t;
            let (d, keep): (Vec<_>, Vec<_>) = self.info.pending.drain(..).partition(|p| p.due <= t);
            self.info.pending = keep;
            d
        };
        for p in due {
            self.info.report_seq += 1;
            let year = self.clock(p.t0).get(..4).unwrap_or("2031").to_string();
            let mut r = EventReport {
                id: format!("SMR-{year}-{:03}", self.info.report_seq),
                t: p.t0,
                clock: self.clock(p.t0),
                title: p.title.clone(),
                initiating: p.initiating.clone(),
                plant_state: format!(
                    "{:.0} % power | {} | RCS {:.2} MPa, {:.0} C",
                    self.kin.n * 100.0,
                    if self.tripped { "TRIPPED" } else { "CRITICAL" },
                    self.p,
                    self.t_c
                ),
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
                r.equipment.push(f.description().to_string());
            }
            r.consequences.push(format!(
                "core: max clad {:.0} C, rods failed {:.1} %, core damage {:.1} %, Zr oxidised {:.1} %",
                self.t_clad,
                self.clad_failed * 100.0,
                self.core_damage * 100.0,
                self.ox * 100.0
            ));
            r.consequences.push(format!(
                "containment {:.3} MPa, H2 {:.1} %, burns {}{}",
                self.cont.p,
                self.v.h2_frac * 100.0,
                self.cont.burns,
                if self.cont.failed { ", FAILED" } else { "" }
            ));
            r.consequences.push(format!(
                "release: I-131 eq {:.2e} Bq, noble gas {:.2e} Bq; boundary dose {:.3} mSv; INES estimate {}",
                self.source.env[0],
                self.source.env[1],
                self.source.dose_msv,
                self.ines()
            ));
            r.dose_msv = self.source.dose_msv;
            if self.clad_failed > 0.0 || self.core_damage > 0.0 {
                r.actions.push("Core damage assessment (sample RCS and containment atmosphere); notify off-site authorities".into());
            }
            if self.si {
                r.actions.push("Evaluate SI termination criteria (subcooling, pressuriser level, heat sink) per EOP-1".into());
            }
            if self.edg_fts {
                r.actions.push("EDG failure investigation; single train - technical specification 3.8.1 action".into());
            }
            if self.sgtr_area > 0.0 {
                r.actions.push("Isolate ruptured SG A; cooldown and depressurise per EOP-3".into());
            }
            r.actions.push("Post-trip review before restart".into());
            self.info.reports.push(r);
            self.log.add(self.t, Severity::Info, "EVENT REPORT", format!("SMR event report drafted: {}", p.title));
        }
    }
}

fn rcp(tag: &str) -> Rcp {
    Rcp { tag: tag.into(), running: true, speed: 1.0, seal_hot: 0.0, seal_leak: 0.06, vib: 0.0, damaged: false }
}

fn sg(tag: &str) -> Sg {
    let t = 275.6;
    Sg {
        tag: tag.into(),
        m: SG_M_NOM,
        t,
        msiv: true,
        porv: ValveMode::Auto,
        porv_open: false,
        safety_open: false,
        fw_auto: true,
        fw_valve: 0.79,
        fw_integral: 0.0,
        afw_valve: 1.0,
        afw_auto: true,
        w_steam: W_ST_NOM,
        w_fw: W_ST_NOM,
        w_afw: 0.0,
        activity: 0.0,
        q: P_RATED / 2.0,
        to_atm: 0.0,
        to_cont: 0.0,
    }
}

/// Indicated narrow-range level (fraction) including swell.
pub fn sg_level(s: &Sg) -> f64 {
    (s.m / SG_M_SCALE + 0.08 * (s.w_steam / W_ST_NOM).min(2.0)).clamp(0.0, 1.0)
}

fn one() -> f64 {
    1.0
}

fn fuel_ref_default() -> f64 {
    fuel::FuelCycle::default().rho()
}
