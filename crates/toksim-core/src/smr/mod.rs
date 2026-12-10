//! SBR-1: a small boiling water reactor (180 MWt / 56 MWe), the research
//! site's power station. Fictional design in the style of a late
//! jet-pump BWR with Japanese post-2011 upgrades.
//!
//! * Core: six-group point kinetics with a strong void coefficient, Doppler,
//!   moderator temperature, xenon and samarium; void dynamics with a
//!   density-wave oscillator that makes the high-power / low-flow corner of
//!   the power-flow map unstable; thermal limits (MCPR, LHGR, MAPLHGR).
//! * Neutron monitoring: SRM, IRM (ten ranges), APRM and LPRM strings, with an
//!   oscillation power range monitor (OPRM) trip.
//! * Control rods in twelve groups (notches 00-48) under a rod worth
//!   minimiser and rod sequence control, scram accumulators and the scram
//!   discharge volume, alternate rod insertion and standby liquid control.
//! * Reactor mode switch (Shutdown / Refuel / Startup / Run) with interlocks.
//! * Two recirculation pumps driving jet pumps (core flow drives power),
//!   steam separators and dryers, three-element feedwater control, MSIVs,
//!   turbine bypass, six SRVs with ADS, and a startup from cold.
//! * ECCS: RCIC, HPCF, core spray, three RHR trains (LPCI, shutdown cooling,
//!   suppression pool cooling, containment spray), CRD and SLC.
//! * Containment: nitrogen-inerted drywell and wetwell with the suppression
//!   pool, a filtered containment vent, hydrogen control (PARs) and the
//!   reactor building.
//! * Severe accidents: core uncovery and heat-up, zirconium oxidation, melt,
//!   vessel failure, debris in the pedestal, SAMG and portable equipment.
//!
//! The internal module keeps the name `smr` (it is still the site's small
//! modular reactor); the plant tag is SBR-1.
pub mod annunciator;
pub mod commands;
mod containment;
mod eccs;
mod electrical;
pub mod fuel;
mod hydraulics;
pub mod procedures;
pub mod props;
mod protection;
mod reactor;
mod report;
pub mod severe;
pub mod types;
pub mod view;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;
use crate::engine::info::PlantInfo;
use crate::engine::trend::Trend;
use crate::rng::Rng;
use annunciator::Annunciator;
pub use commands::{SmrCommand, SmrMalfunction};
use props::{Kinetics, STARTUP_SOURCE, cp_l, rho_g, t_sat};
pub use types::*;
pub use view::{SMR_CHANNELS, SmrView};

/// Integration step \[s\].
pub const DT: f64 = 0.01;
/// Rated thermal power \[W\].
pub const P_RATED: f64 = 180e6;
/// Fission power at 100 % neutron flux \[W\]: with equilibrium decay heat the
/// core then makes its rated thermal power.
pub const P_FIS: f64 = P_RATED / 1.06;
/// Rated gross electrical output \[MWe\].
pub const PE_RATED: f64 = 56.0;
/// Rated core flow \[kg/s\].
pub const W_CORE_NOM: f64 = 800.0;
/// Rated steam flow \[kg/s\].
pub const W_ST_NOM: f64 = 96.4;
/// Rated dome pressure \[MPa\].
pub const P_NOM: f64 = 7.0;
/// Steam dome volume \[m3\].
pub const V_DOME: f64 = 45.0;
/// Fuel-to-coolant thermal resistance \[K/W\] and fuel heat capacity \[J/K\].
pub const R_F: f64 = 1.79e-6;
/// Lumped fuel heat capacity \[J/K\].
pub const C_F: f64 = 3.35e6;
/// Vessel and internals metal heat capacity \[J/K\].
pub const C_METAL: f64 = 1.6e8;
/// Water level set points \[m above the top of active fuel\].
pub const L_NWL: f64 = 4.6;
/// High level trip (turbine, feedwater, RCIC).
pub const L8: f64 = 5.1;
/// High level alarm.
pub const L7: f64 = 4.9;
/// Low level alarm.
pub const L4: f64 = 4.4;
/// Low level scram.
pub const L3: f64 = 4.15;
/// Low-low level: RCIC start, recirculation trip, isolation.
pub const L2: f64 = 3.5;
/// MSIV closure and HPCF start.
pub const L1_5: f64 = 2.9;
/// Low-low-low level: core spray, LPCI, diesels, ADS permissive.
pub const L1: f64 = 1.5;
/// Bottom of active fuel \[m above TAF\].
pub const BAF: f64 = -3.7;
/// Vessel volume below the bottom of the fuel \[m3\].
pub const V_BELOW_BAF: f64 = 20.0;
/// Free volume of the core region \[m3\].
pub const V_CORE: f64 = 14.0;
/// Vessel cross-section above the top of the fuel \[m2\].
pub const A_UP: f64 = 5.0;
/// Two-phase volume (core, chimney, separators) \[m3\].
pub const V_2PH: f64 = 12.0;
/// Number of control rod groups.
pub const N_GROUPS: usize = 12;
/// Fully withdrawn notch position.
pub const NOTCH_MAX: f64 = 48.0;
/// Integral worth of each rod group \[pcm\].
pub const GROUP_WORTH: [f64; N_GROUPS] = [900.0, 900.0, 1100.0, 1100.0, 1400.0, 1400.0, 1500.0, 1500.0, 1600.0, 1700.0, 1500.0, 1400.0];
/// Rod pattern at rated power (notches per group).
pub const RATED_PATTERN: [f64; N_GROUPS] = [48.0, 48.0, 48.0, 48.0, 48.0, 48.0, 48.0, 48.0, 48.0, 48.0, 24.0, 12.0];
/// Containment failure pressure \[MPa abs\].
pub const CONT_FAIL_P: f64 = 0.85;
/// Drywell high pressure set point \[MPa abs\].
pub const DW_HI_P: f64 = 0.1186;
/// Initial core fission-product inventory: iodine-equivalent, noble gas, caesium \[Bq\].
pub const CORE_INV: [f64; 3] = [1.9e17, 4.4e17, 2.2e16];

/// The reactor plant.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Smr {
    /// simulation time \[s\]
    pub t: f64,
    /// plant clock time \[s since the plant epoch\]
    pub plant_time: f64,
    /// display name
    pub name: String,
    /// random seed
    pub seed: u64,
    /// reactor mode switch
    pub mode: ModeSwitch,
    /// neutron kinetics
    pub kin: Kinetics,
    /// control rods
    pub rods: Rods,
    /// a scram is latched (rods driven in; cleared by scram reset)
    pub tripped: bool,
    /// time of the last scram \[s\]
    pub trip_time: f64,
    /// first-out scram signal
    pub first_out: String,
    /// latched scram signals
    pub rps: RpsFlags,
    /// boron from standby liquid control in the vessel \[ppm\]
    pub boron: f64,
    /// reactivity bias making the reference state critical \[pcm\]
    pub bias_pcm: f64,
    /// total reactivity \[pcm\]
    pub rho_pcm: f64,
    /// core average void fraction (slow part)
    pub void: f64,
    /// density-wave oscillation state (void perturbation) and its rate
    pub osc: (f64, f64),
    /// oscillation power range monitor
    pub oprm: Oprm,
    /// neutron monitoring (SRM, IRM, APRM, LPRM)
    pub nms: Nms,
    /// fuel average temperature \[C\]
    pub t_fuel: f64,
    /// hot-spot cladding temperature \[C\]
    pub t_clad: f64,
    /// time spent below the MCPR safety limit (boiling transition) \[s\]
    pub bt_time: f64,
    /// liquid temperature in the vessel \[C\]
    pub t_w: f64,
    /// water inventory in the vessel \[kg\]
    pub m_w: f64,
    /// steam in the dome \[kg\]
    pub m_s: f64,
    /// dome pressure \[MPa\]
    pub p: f64,
    /// downcomer (narrow range) level \[m above TAF\]
    pub level: f64,
    /// core flow fraction of rated
    pub flow: f64,
    /// RPV head vent open (cold shutdown)
    pub head_vent: bool,
    /// recirculation pumps A and B
    pub recirc: [RecircPump; 2],
    /// master flow control in automatic (load following)
    pub flow_auto: bool,
    /// master flow demand 0..1
    pub flow_demand: f64,
    /// feedwater pumps A and B
    pub fw: [FwPump; 2],
    /// feedwater level control
    pub fwc: FwControl,
    /// feedwater temperature \[C\]
    pub t_fw: f64,
    /// feedwater flow \[kg/s\]
    pub w_fw: f64,
    /// condenser hotwell inventory 0..1
    pub hotwell: f64,
    /// MSIV positions (line A, line B), 1 = open
    pub msiv: [f64; 2],
    /// MSIV commanded open
    pub msiv_cmd: [bool; 2],
    /// safety relief valves
    pub srv: [Srv; 6],
    /// automatic depressurisation
    pub ads: Ads,
    /// turbine state
    pub turbine: TurbineState,
    /// turbine speed \[rpm\]
    pub turb_speed: f64,
    /// turbine control valve position 0..1
    pub tv: f64,
    /// bypass valve position 0..1
    pub bp_pos: f64,
    /// EHC pressure set point \[MPa\]
    pub p_sp: f64,
    /// EHC pressure regulator integral
    pub pr_int: f64,
    /// load set point \[MWe\]
    pub load_sp: f64,
    /// gross electrical output \[MWe\]
    pub p_e: f64,
    /// steam flows: turbine, bypass, SRVs, RCIC turbine, breaks \[kg/s\]
    pub w_steam: SteamFlows,
    /// the unit carries its own auxiliaries (house load)
    pub house_load: bool,
    /// the generator carries the site electrical island
    #[serde(default)]
    pub island: bool,
    /// governor frequency response requested by the site network \[MWe\]
    #[serde(default)]
    pub gov_bias: f64,
    /// condenser cooling from the site circulating water (1 = design)
    #[serde(default = "one")]
    pub cw_factor: f64,
    /// seawater for the RHR heat exchangers and diesels (1 = design)
    #[serde(default = "one")]
    pub seawater: f64,
    /// the generator was on line before the last turbine trip
    pub was_online: bool,
    /// condenser vacuum available
    pub cond_avail: bool,
    /// cooldown in progress: target rate \[C/h\]
    #[serde(default)]
    pub cooldown_target: Option<f64>,
    /// emergency core cooling and related systems
    pub eccs: Eccs,
    /// condensate storage tank level 0..1
    pub cst: f64,
    /// containment, reactor building and filtered vent
    pub cont: Containment,
    /// electrical supplies
    pub elec: Electrical,
    /// severe-accident state
    pub sa: SevereState,
    /// portable equipment (fire engines, power supply trucks)
    pub portable: Vec<Portable>,
    /// fission products
    pub source: SourceTerm,
    /// fuel cycle and outage
    #[serde(default)]
    pub fuel: fuel::FuelCycle,
    /// burn-up reactivity at the reference state
    #[serde(default = "fuel_ref_default")]
    pub fuel_ref: f64,
    /// coolant activity from outside the fuel (failed isotope targets)
    #[serde(default)]
    pub ext_activity: f64,
    /// isolations that are bypassed by engineers
    pub bypass: BTreeSet<String>,
    /// annunciator
    pub ann: Annunciator,
    /// active malfunctions
    pub faults: BTreeSet<SmrMalfunction>,
    /// plant information (procedures, audit, reports, PA)
    pub info: PlantInfo,
    /// event log
    pub log: EventLog,
    /// random numbers
    pub rng: Rng,
    /// event counters
    pub counters: BTreeMap<String, u64>,
    /// historian
    #[serde(skip)]
    pub trend: Option<Trend>,
    /// process values
    #[serde(skip)]
    pub v: SmrView,
    /// liquid and steam leaving through breaks into the drywell this step \[kg/s\]
    #[serde(skip)]
    pub brk_liq: f64,
    /// steam through breaks into the drywell this step \[kg/s\]
    #[serde(skip)]
    pub brk_steam: f64,
    /// RHR to the containment this step: drywell spray, wetwell spray \[kg/s\], heat exchanger duty \[W\]
    #[serde(skip)]
    pub cont_spray: (f64, f64, f64),
    /// one-shot sound serial for the workstation audio
    pub sound_serial: u64,
    /// last one-shot sound
    pub sound_last: String,
}

pub(crate) fn one() -> f64 {
    1.0
}

fn fuel_ref_default() -> f64 {
    fuel::FuelCycle::default().rho()
}

impl Smr {
    /// At rated power, equilibrium xenon and samarium.
    pub fn new(seed: u64) -> Self {
        let p = P_NOM;
        let t_w = t_sat(p);
        let mut s = Self {
            t: 0.0,
            plant_time: 0.0,
            name: "SBR-1  Small BWR".into(),
            seed,
            mode: ModeSwitch::Run,
            kin: Kinetics::equilibrium(1.0, true),
            rods: Rods::at(RATED_PATTERN),
            tripped: false,
            trip_time: -1e9,
            first_out: String::new(),
            rps: RpsFlags::default(),
            boron: 0.0,
            bias_pcm: 0.0,
            rho_pcm: 0.0,
            void: 0.0,
            osc: (0.0, 0.0),
            oprm: Oprm::default(),
            nms: Nms::default(),
            t_fuel: 0.0,
            t_clad: t_w + 15.0,
            bt_time: 0.0,
            t_w,
            m_w: 0.0,
            m_s: rho_g(p) * V_DOME,
            p,
            level: L_NWL,
            flow: 1.0,
            head_vent: false,
            recirc: [RecircPump::new("RIP-A", 1.0), RecircPump::new("RIP-B", 1.0)],
            flow_auto: false,
            flow_demand: 1.0,
            fw: [FwPump::new("FWP-A", true), FwPump::new("FWP-B", true)],
            fwc: FwControl::default(),
            t_fw: 215.0,
            w_fw: W_ST_NOM,
            hotwell: 1.0,
            msiv: [1.0, 1.0],
            msiv_cmd: [true, true],
            srv: Srv::bank(),
            ads: Ads::default(),
            turbine: TurbineState::Online,
            turb_speed: 1500.0,
            tv: W_ST_NOM / (TCV_CAP * p),
            bp_pos: 0.0,
            p_sp: p,
            pr_int: 0.0,
            load_sp: PE_RATED,
            p_e: PE_RATED,
            w_steam: SteamFlows { turbine: W_ST_NOM, ..Default::default() },
            house_load: false,
            island: false,
            gov_bias: 0.0,
            cw_factor: 1.0,
            seawater: 1.0,
            was_online: true,
            cond_avail: true,
            cooldown_target: None,
            eccs: Eccs::default(),
            cst: 0.9,
            cont: Containment::default(),
            elec: Electrical::default(),
            sa: SevereState::default(),
            portable: Vec::new(),
            source: SourceTerm::default(),
            fuel: fuel::FuelCycle::default(),
            fuel_ref: fuel_ref_default(),
            ext_activity: 0.0,
            bypass: BTreeSet::new(),
            ann: Annunciator::new(),
            faults: BTreeSet::new(),
            info: PlantInfo::default(),
            log: EventLog::default(),
            rng: Rng::new(seed, 41),
            counters: BTreeMap::new(),
            trend: None,
            v: SmrView::default(),
            brk_liq: 0.0,
            brk_steam: 0.0,
            cont_spray: (0.0, 0.0, 0.0),
            sound_serial: 0,
            sound_last: String::new(),
        };
        s.settle_rated();
        s.post_load();
        s.ann_turnover();
        s.log.add(0.0, Severity::Info, "SBR", "SBR-1 at rated power in RUN, equilibrium xenon and samarium");
        s
    }

    /// Rated steady state: fuel temperature, voids, inventory, critical bias.
    fn settle_rated(&mut self) {
        let q = P_RATED;
        self.t_fuel = self.t_w + (0.975 + 0.9 * self.kin.decay()) * P_FIS * R_F;
        let dh_sub = self.inlet_subcooling(W_CORE_NOM, W_ST_NOM, self.t_fw);
        self.void = reactor::void_avg(q, W_CORE_NOM, self.p, dh_sub);
        self.m_w = hydraulics::mass_for_level(L_NWL, self.t_w, self.void);
        self.level = L_NWL;
        self.bias_pcm = 0.0;
        self.bias_pcm = -self.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
        self.rho_pcm = 0.0;
        self.fwc.integral = 0.0;
        self.pr_int = self.tv;
    }

    /// Standing alarms are acknowledged at turnover.
    fn ann_turnover(&mut self) {
        self.update_view();
        let v = self.v.clone();
        self.ann.step(&v, 60.0);
        self.ann.acknowledge();
        self.ann.reset(&v);
        self.ann.silence();
    }

    /// Hot standby: critical at about 3 % power in STARTUP, pressure held at
    /// 7 MPa by the bypass valves, turbine off line, no xenon.
    pub fn hot_standby(seed: u64) -> Self {
        let mut s = Self::new(seed);
        s.kin = Kinetics::equilibrium(0.03, false);
        s.kin.d = [0.0; 7];
        s.kin.d[6] = 0.002;
        s.mode = ModeSwitch::Startup;
        s.turbine = TurbineState::Tripped;
        s.turb_speed = 0.0;
        s.was_online = false;
        s.tv = 0.0;
        s.p_e = 0.0;
        s.load_sp = 0.0;
        s.fw[1].running = false;
        s.fwc.three_element = false;
        s.t_fw = 60.0;
        for r in &mut s.recirc {
            r.speed = 0.3;
            r.demand = 0.3;
        }
        s.flow_demand = 0.3;
        s.flow = 0.3;
        s.nms.irm_range = [10, 10];
        s.nms.srm_inserted = false;
        // a critical rod pattern for 3 % hot, xenon free: groups 1-6 out, 7 part
        let mut pat = [0.0; N_GROUPS];
        for g in pat.iter_mut().take(6) {
            *g = NOTCH_MAX;
        }
        s.rods = Rods::at(pat);
        s.rods.selected = 6;
        let q = 0.03 * P_FIS;
        s.t_fuel = s.t_w + q * 0.975 * R_F;
        let dh_sub = s.inlet_subcooling(0.3 * W_CORE_NOM, 0.03 * W_ST_NOM, s.t_fw);
        s.void = reactor::void_avg(q, 0.3 * W_CORE_NOM, s.p, dh_sub);
        s.m_w = hydraulics::mass_for_level(L_NWL, s.t_w, s.void);
        // find the group 7 position that makes it critical
        let mut best = (f64::MAX, 0.0);
        for k in 0..=48 {
            s.rods.pos[6] = f64::from(k);
            let r = (s.bias_pcm + s.reactivity_terms().iter().map(|x| x.1).sum::<f64>()).abs();
            if r < best.0 {
                best = (r, f64::from(k));
            }
        }
        s.rods.pos[6] = best.1;
        let r = s.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
        s.bias_pcm = -r;
        s.rho_pcm = 0.0;
        s.p_sp = P_NOM;
        s.pr_int = 0.0;
        s.bp_pos = 0.03 * W_ST_NOM / (BPV_CAP * s.p);
        s.w_steam = SteamFlows { bypass: 0.03 * W_ST_NOM, ..Default::default() };
        s.w_fw = 0.03 * W_ST_NOM;
        s.log = EventLog::default();
        s.log.add(0.0, Severity::Info, "SBR", "SBR-1 hot standby: STARTUP mode, critical at about 3 %, bypass holding 7 MPa");
        s.ann = Annunciator::new();
        s.v = SmrView::default();
        s.ann_turnover();
        s
    }

    /// Cold shutdown after a long outage: 40 C, head vent open, all rods in,
    /// mode switch SHUTDOWN, RHR shutdown cooling in service, MSIVs closed.
    pub fn cold_shutdown(seed: u64) -> Self {
        let mut s = Self::new(seed);
        s.kin = Kinetics::equilibrium(1e-9, false);
        s.kin.d = [0.0; 7];
        s.kin.d[6] = 0.001;
        s.mode = ModeSwitch::Shutdown;
        s.tripped = false;
        s.rods = Rods::at([0.0; N_GROUPS]);
        s.t_w = 40.0;
        s.t_fuel = 40.0;
        s.t_clad = 40.0;
        s.p = 0.101;
        s.p_sp = 0.5;
        s.head_vent = true;
        s.m_s = rho_g(0.101) * V_DOME;
        s.void = 0.0;
        s.osc = (0.0, 0.0);
        s.m_w = hydraulics::mass_for_level(L_NWL, 40.0, 0.0);
        s.level = L_NWL;
        s.turbine = TurbineState::Tripped;
        s.turb_speed = 0.0;
        s.was_online = false;
        s.tv = 0.0;
        s.bp_pos = 0.0;
        s.p_e = 0.0;
        s.load_sp = 0.0;
        s.w_steam = SteamFlows::default();
        s.msiv = [0.0, 0.0];
        s.msiv_cmd = [false, false];
        for f in &mut s.fw {
            f.running = false;
        }
        s.w_fw = 0.0;
        s.fwc.three_element = false;
        s.fwc.auto = false;
        s.t_fw = 30.0;
        for r in &mut s.recirc {
            r.speed = 0.3;
            r.demand = 0.3;
        }
        s.flow_demand = 0.3;
        s.flow = 0.3;
        s.eccs.rhr[0].running = true;
        s.eccs.rhr[0].mode = RhrMode::Sdc;
        s.nms.irm_range = [1, 1];
        s.nms.srm_inserted = true;
        // excess reactivity: critical at about 40 % of the withdrawal sequence (cold, xenon free)
        let other: f64 = s.reactivity_terms().iter().map(|x| x.1).sum();
        let mut pat = [0.0; N_GROUPS];
        for g in pat.iter_mut().take(5) {
            *g = NOTCH_MAX;
        }
        pat[5] = 24.0;
        let saved = s.rods.clone();
        s.rods = Rods::at(pat);
        let crit: f64 = s.reactivity_terms().iter().map(|x| x.1).sum();
        s.rods = saved;
        s.bias_pcm = -crit;
        s.rho_pcm = s.bias_pcm + other;
        s.log = EventLog::default();
        s.log.add(0.0, Severity::Info, "SBR", "SBR-1 cold shutdown: 40 C, head vent open, all rods in, shutdown cooling on RHR A");
        s.ann = Annunciator::new();
        s.v = SmrView::default();
        s.ann_turnover();
        s
    }

    /// Rebuild what is not saved.
    pub fn post_load(&mut self) {
        self.kin.source = self.kin.source.max(STARTUP_SOURCE);
        if self.trend.is_none() {
            self.trend = Some(Trend::with_channels(48_000, SMR_CHANNELS.len()));
        }
        self.update_view();
    }

    /// Plant clock text at simulation time `t`.
    pub fn clock(&self, t: f64) -> String {
        crate::clock::iso(self.plant_time - self.t + t)
    }

    pub(crate) fn sound(&mut self, what: &str) {
        self.sound_serial += 1;
        self.sound_last = what.to_string();
    }

    pub(crate) fn count(&mut self, k: &str) {
        *self.counters.entry(k.to_string()).or_insert(0) += 1;
    }

    /// Whether a malfunction is active.
    pub fn has(&self, m: SmrMalfunction) -> bool {
        self.faults.contains(&m)
    }

    /// Vessel head off for refuelling.
    pub fn open_vessel(&self) -> bool {
        matches!(self.fuel.outage.as_ref().map(|o| o.step), Some(fuel::OutageStep::Vent | fuel::OutageStep::Refuel | fuel::OutageStep::Reassemble))
    }

    /// Advance one step. `grid`: off-site power at the unit switchyard.
    pub fn step(&mut self, grid: bool) {
        let dt = DT;
        self.t += dt;
        self.plant_time += dt;
        self.info.set_clock(self.t);
        self.elec.grid = grid && !self.has(SmrMalfunction::Loop) && !self.has(SmrMalfunction::Sbo);
        self.electrical(dt);
        if self.open_vessel() {
            self.outage_hold(dt);
        } else {
            self.protection(dt);
            self.rod_motion(dt);
            self.neutronics(dt);
            self.hydraulics(dt);
            self.containment(dt);
            self.severe(dt);
            self.radiology(dt);
            self.portable_step(dt);
        }
        self.outage_step();
        self.pending_reports();
        self.update_view();
        let new = self.ann.step(&self.v, dt);
        for i in new {
            let w = &annunciator::windows()[i];
            self.log.add(self.t, Severity::Warn, "ANNUNCIATOR", format!("{}  {}", w.id, w.text.replace('|', " ")));
        }
        if let Some(tr) = self.trend.as_mut()
            && ((self.t * 100.0).round() as u64).is_multiple_of(10)
        {
            let row: Vec<f64> = SMR_CHANNELS.iter().map(|c| (c.2)(&self.v)).collect();
            tr.append_row(self.t, &row);
        }
    }

    /// Refuelling: head off, cavity flooded, shutdown cooling.
    fn outage_hold(&mut self, dt: f64) {
        self.kin.step(-0.2, dt);
        self.p = 0.101;
        self.t_w += (40.0 - self.t_w) * (dt / 3600.0).min(1.0);
        self.t_fuel = self.t_w;
        self.t_clad = self.t_w;
        self.void = 0.0;
        self.level = L8 + 10.0;
        self.eccs.q_sdc = self.kin.decay() * P_FIS;
    }

    /// Outage sequence: time-driven steps advance on their own.
    fn outage_step(&mut self) {
        let Some(o) = self.fuel.outage.as_mut() else { return };
        let el = self.t - o.step_started;
        use fuel::OutageStep::{Reassemble, Refuel, Vent};
        match o.step {
            Vent if el > 4.0 * 3600.0 => {
                o.step = Refuel;
                o.step_started = self.t;
                self.log.add(self.t, Severity::Info, "OUTAGE", "vessel head removed, reactor well flooded: refuelling");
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
            Reassemble if el > 6.0 * 3600.0 => self.complete_outage(),
            _ => {}
        }
    }

    /// The outage step's plant condition (display and OutageAdvance).
    pub fn outage_condition(&self) -> (bool, String) {
        use fuel::OutageStep::{Cooldown, Reassemble, Refuel, Rhr, Shutdown, Vent};
        let Some(o) = self.fuel.outage.as_ref() else { return (false, "no outage".into()) };
        match o.step {
            Shutdown => (
                self.mode == ModeSwitch::Shutdown && self.turbine == TurbineState::Tripped,
                format!("mode switch {}, turbine {}", self.mode.label(), self.turbine.label()),
            ),
            Cooldown => (self.t_w < 150.0 && self.p < 0.9, format!("RPV {:.0} C (< 150), {:.2} MPa (< 0.9)", self.t_w, self.p)),
            Rhr => (
                self.eccs.rhr.iter().any(|r| r.running && r.mode == RhrMode::Sdc) && self.t_w < 60.0,
                format!(
                    "shutdown cooling {}, RPV {:.0} C (< 60)",
                    if self.eccs.rhr.iter().any(|r| r.running && r.mode == RhrMode::Sdc) { "in service" } else { "OFF" },
                    self.t_w
                ),
            ),
            Vent => (false, format!("head removal {:.0} %", ((self.t - o.step_started) / (4.0 * 3600.0) * 100.0).min(100.0))),
            Refuel => (false, format!("{} / {} fuel moves", o.moves, fuel::RELOAD_MOVES)),
            Reassemble => (false, format!("reassembly {:.0} %", ((self.t - o.step_started) / (6.0 * 3600.0) * 100.0).min(100.0))),
        }
    }

    /// End of the outage: a fresh reload in cold shutdown.
    fn complete_outage(&mut self) {
        let mut cs = Smr::cold_shutdown(self.seed ^ u64::from(self.fuel.cycle));
        cs.t = self.t;
        cs.plant_time = self.plant_time;
        cs.name.clone_from(&self.name);
        cs.log = std::mem::take(&mut self.log);
        cs.info = std::mem::take(&mut self.info);
        cs.counters = std::mem::take(&mut self.counters);
        cs.trend = self.trend.take();
        cs.fuel = fuel::FuelCycle { cycle: self.fuel.cycle + 1, burnup: 0.0, outages: self.fuel.outages + 1, ..Default::default() };
        cs.fuel_ref = cs.fuel.rho();
        cs.log.add(self.t, Severity::Info, "OUTAGE", format!("REFUELLING OUTAGE COMPLETE: cycle {} in cold shutdown", cs.fuel.cycle));
        *self = cs;
        self.update_view();
    }

    /// Inlet enthalpy subcooling \[J/kg\] from feedwater mixing in the downcomer.
    pub(crate) fn inlet_subcooling(&self, w_core: f64, w_fw: f64, t_fw: f64) -> f64 {
        let ts = t_sat(self.p);
        let mix = (w_fw / w_core.max(1.0)).clamp(0.0, 1.0);
        cp_l(ts) * (mix * (self.t_w - t_fw).max(0.0) + (ts - self.t_w).max(0.0))
    }
}

/// Turbine control valve capacity \[kg/s per MPa\] at full opening.
pub const TCV_CAP: f64 = 1.05 * W_ST_NOM / P_NOM;
/// Bypass valve capacity \[kg/s per MPa\] (30 % of rated steam).
pub const BPV_CAP: f64 = 0.30 * W_ST_NOM / P_NOM;
/// SRV capacity each \[kg/s per MPa\].
pub const SRV_CAP: f64 = 0.16 * W_ST_NOM / 7.7;
