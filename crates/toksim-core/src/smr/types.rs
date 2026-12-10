//! Plant component state for SBR-1.
use serde::{Deserialize, Serialize};

use super::{N_GROUPS, NOTCH_MAX};

/// Reactor mode switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModeSwitch {
    /// scram; rod withdrawal blocked
    Shutdown,
    /// refuelling interlocks; one rod out
    Refuel,
    /// IRM trips active, APRM set-down scram at 15 %
    Startup,
    /// power operation: APRM flow-biased scram, MSIV low-pressure isolation
    Run,
}

impl ModeSwitch {
    /// All positions in switch order.
    pub const ALL: [ModeSwitch; 4] = [ModeSwitch::Shutdown, ModeSwitch::Refuel, ModeSwitch::Startup, ModeSwitch::Run];
    /// Engraving.
    pub fn label(self) -> &'static str {
        match self {
            ModeSwitch::Shutdown => "SHUTDOWN",
            ModeSwitch::Refuel => "REFUEL",
            ModeSwitch::Startup => "STARTUP",
            ModeSwitch::Run => "RUN",
        }
    }
}

/// Turbine-generator state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurbineState {
    /// stop valves closed
    Tripped,
    /// latched and rolling up to speed
    Latched,
    /// generator breaker closed
    Online,
}

impl TurbineState {
    /// Display text.
    pub fn label(self) -> &'static str {
        match self {
            TurbineState::Tripped => "TRIPPED",
            TurbineState::Latched => "ROLLING",
            TurbineState::Online => "ON LINE",
        }
    }
}

/// Emergency diesel state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EdgState {
    /// ready
    Standby,
    /// cranking (about 10 s)
    Starting,
    /// running and loaded
    Running,
    /// failed
    Failed,
}

impl EdgState {
    /// Display text.
    pub fn label(self) -> &'static str {
        match self {
            EdgState::Standby => "STANDBY",
            EdgState::Starting => "STARTING",
            EdgState::Running => "RUNNING",
            EdgState::Failed => "FAILED",
        }
    }
}

/// Three-position valve control switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValveMode {
    /// automatic
    Auto,
    /// held open
    Open,
    /// held closed
    Closed,
}

impl ValveMode {
    /// Display text.
    pub fn label(self) -> &'static str {
        match self {
            ValveMode::Auto => "AUTO",
            ValveMode::Open => "OPEN",
            ValveMode::Closed => "CLOSED",
        }
    }
}

/// Residual heat removal train line-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RhrMode {
    /// lined up for automatic low-pressure injection
    Standby,
    /// low-pressure coolant injection into the vessel
    Lpci,
    /// shutdown cooling (vessel below 0.9 MPa)
    Sdc,
    /// suppression pool cooling
    Spc,
    /// drywell spray (also floods the drywell)
    DwSpray,
    /// wetwell spray
    WwSpray,
}

impl RhrMode {
    /// All line-ups.
    pub const ALL: [RhrMode; 6] = [RhrMode::Standby, RhrMode::Lpci, RhrMode::Sdc, RhrMode::Spc, RhrMode::DwSpray, RhrMode::WwSpray];
    /// Display text.
    pub fn label(self) -> &'static str {
        match self {
            RhrMode::Standby => "STANDBY (LPCI)",
            RhrMode::Lpci => "LPCI",
            RhrMode::Sdc => "SHUTDOWN COOLING",
            RhrMode::Spc => "POOL COOLING",
            RhrMode::DwSpray => "D/W SPRAY",
            RhrMode::WwSpray => "W/W SPRAY",
        }
    }
}

/// A reactor recirculation pump with variable-speed drive.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RecircPump {
    /// tag
    pub tag: String,
    /// running
    pub running: bool,
    /// speed 0..1
    pub speed: f64,
    /// speed demand 0..1
    pub demand: f64,
    /// tripped by protection (needs reset)
    pub tripped: bool,
}

impl RecircPump {
    /// A pump running at `speed`.
    pub fn new(tag: &str, speed: f64) -> Self {
        Self { tag: tag.into(), running: true, speed, demand: speed, tripped: false }
    }
}

/// A motor-driven reactor feed pump.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FwPump {
    /// tag
    pub tag: String,
    /// running
    pub running: bool,
    /// tripped by protection
    pub tripped: bool,
}

impl FwPump {
    /// A pump.
    pub fn new(tag: &str, running: bool) -> Self {
        Self { tag: tag.into(), running, tripped: false }
    }
}

/// Feedwater level control.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FwControl {
    /// automatic level control
    pub auto: bool,
    /// three-element (level, steam flow, feed flow) rather than level only
    pub three_element: bool,
    /// level set point \[m\]
    pub level_sp: f64,
    /// manual feed demand \[kg/s\]
    pub manual: f64,
    /// controller integral \[kg/s\]
    pub integral: f64,
    /// level set-down after a scram: until this time
    pub setdown_until: f64,
}

impl Default for FwControl {
    fn default() -> Self {
        Self { auto: true, three_element: true, level_sp: super::L_NWL, manual: 0.0, integral: 0.0, setdown_until: -1.0 }
    }
}

/// A safety relief valve.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Srv {
    /// tag
    pub tag: String,
    /// open now
    pub open: bool,
    /// control switch
    pub mode: ValveMode,
    /// relief set point \[MPa\]
    pub setpoint: f64,
    /// one of the ADS valves
    pub ads: bool,
    /// stuck open
    pub stuck: bool,
    /// lifts counted
    pub lifts: u32,
}

impl Srv {
    /// The six valves: relief set points 7.6..7.85 MPa, the first three on ADS.
    pub fn bank() -> [Srv; 6] {
        std::array::from_fn(|i| Srv {
            tag: format!("SRV-{}", i + 1),
            open: false,
            mode: ValveMode::Auto,
            setpoint: 7.6 + 0.05 * i as f64,
            ads: i < 3,
            stuck: false,
            lifts: 0,
        })
    }
}

/// Automatic depressurisation system.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Ads {
    /// timer started (seconds of the 120 s delay elapsed)
    pub timer: Option<f64>,
    /// operator inhibit switch
    pub inhibit: bool,
    /// ADS valves opened
    pub actuated: bool,
    /// sustained low-level confirmation timer \[s\] (bypasses the drywell signal)
    pub low_level_s: f64,
}

/// Control rods: notch positions by group (00 = in, 48 = out).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rods {
    /// notch position by group
    pub pos: [f64; N_GROUPS],
    /// selected group for manual movement
    pub selected: usize,
    /// rod worth minimiser bypassed
    pub rwm_bypass: bool,
    /// RWM insert errors outstanding
    pub insert_errors: u32,
    /// alternate rod insertion actuated
    pub ari: bool,
    /// scram discharge volume level 0..1
    pub sdv: f64,
    /// SDV vent and drain valves open (closed while scrammed)
    pub sdv_drain: bool,
    /// scram accumulator pressure OK
    pub accum_ok: bool,
    /// CRD hydraulic pump running
    pub crd_pump: bool,
    /// groups being driven in by the operator (emergency insert)
    pub driving_in: Vec<usize>,
}

impl Rods {
    /// Rods at a pattern.
    pub fn at(pos: [f64; N_GROUPS]) -> Self {
        Self {
            pos,
            selected: 0,
            rwm_bypass: false,
            insert_errors: 0,
            ari: false,
            sdv: 0.0,
            sdv_drain: true,
            accum_ok: true,
            crd_pump: true,
            driving_in: Vec::new(),
        }
    }
    /// Mean withdrawal 0..1.
    pub fn mean_out(&self) -> f64 {
        self.pos.iter().sum::<f64>() / (NOTCH_MAX * N_GROUPS as f64)
    }
    /// All rods fully inserted.
    pub fn all_in(&self) -> bool {
        self.pos.iter().all(|p| *p <= 0.0)
    }
}

/// Latched scram signals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpsFlags {
    /// APRM high flux (flow biased in RUN)
    pub aprm_hi: bool,
    /// APRM set-down (15 %) in STARTUP / REFUEL
    pub aprm_setdown: bool,
    /// IRM high-high in STARTUP / REFUEL
    pub irm_hihi: bool,
    /// reactor pressure high
    pub p_hi: bool,
    /// reactor water level low (L3)
    pub level_lo: bool,
    /// MSIV closure in RUN
    pub msiv: bool,
    /// turbine stop / control valve fast closure
    pub tsv: bool,
    /// drywell pressure high
    pub dw_p: bool,
    /// scram discharge volume high
    pub sdv: bool,
    /// oscillation power range monitor
    pub oprm: bool,
    /// mode switch in SHUTDOWN
    pub mode_sd: bool,
    /// seismic
    pub seismic: bool,
    /// manual
    pub manual: bool,
}

impl RpsFlags {
    /// Any scram signal.
    pub fn any(&self) -> bool {
        self.aprm_hi
            || self.aprm_setdown
            || self.irm_hihi
            || self.p_hi
            || self.level_lo
            || self.msiv
            || self.tsv
            || self.dw_p
            || self.sdv
            || self.oprm
            || self.mode_sd
            || self.seismic
            || self.manual
    }
}

/// Oscillation power range monitor (period-based detection).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Oprm {
    /// armed (power above 25 %, flow below 60 %)
    pub armed: bool,
    /// trip function enabled (not bypassed)
    pub bypassed: bool,
    /// slow average of the cell signal
    pub avg: f64,
    /// previous normalised signal
    pub prev: f64,
    /// signal rising
    pub rising: bool,
    /// time of the last peak \[s\]
    pub last_peak: f64,
    /// last period \[s\]
    pub last_period: f64,
    /// successive period confirmations
    pub count: u32,
    /// last peak amplitude (normalised)
    pub amp: f64,
}

/// Neutron monitoring system.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Nms {
    /// SRM detectors inserted in the core
    pub srm_inserted: bool,
    /// IRM range switches (1..10), channels A and B
    pub irm_range: [u8; 2],
    /// LPRM detectors bypassed (string, level)
    pub lprm_bypass: Vec<(usize, usize)>,
}

impl Default for Nms {
    fn default() -> Self {
        Self { srm_inserted: false, irm_range: [10, 10], lprm_bypass: Vec::new() }
    }
}

/// Steam flows out of the dome \[kg/s\].
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SteamFlows {
    /// to the turbine
    pub turbine: f64,
    /// bypass to the condenser
    pub bypass: f64,
    /// SRVs to the suppression pool
    pub srv: f64,
    /// RCIC turbine
    pub rcic: f64,
    /// steam line break
    pub brk: f64,
}

impl SteamFlows {
    /// Total.
    pub fn total(&self) -> f64 {
        self.turbine + self.bypass + self.srv + self.rcic + self.brk
    }
}

/// A motor-driven injection pump (HPCF, core spray).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct InjPump {
    /// tag
    pub tag: String,
    /// running
    pub running: bool,
    /// automatic initiation armed (not overridden)
    pub auto: bool,
    /// injection valve open
    pub inject: bool,
    /// flow \[kg/s\]
    pub flow: f64,
    /// suction from the suppression pool (else the CST)
    pub suction_pool: bool,
}

impl InjPump {
    /// A pump in standby.
    pub fn new(tag: &str) -> Self {
        Self { tag: tag.into(), running: false, auto: true, inject: true, flow: 0.0, suction_pool: false }
    }
}

/// Reactor core isolation cooling.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rcic {
    /// running
    pub running: bool,
    /// tripped (overspeed, high exhaust pressure, isolation)
    pub tripped: bool,
    /// trip reason
    pub trip_why: String,
    /// automatic initiation armed
    pub auto: bool,
    /// flow \[kg/s\]
    pub flow: f64,
    /// suction from the pool
    pub suction_pool: bool,
}

impl Default for Rcic {
    fn default() -> Self {
        Self { running: false, tripped: false, trip_why: String::new(), auto: true, flow: 0.0, suction_pool: false }
    }
}

/// A residual heat removal train.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rhr {
    /// tag
    pub tag: String,
    /// electrical division (0 = I, 1 = II)
    pub div: usize,
    /// pump running
    pub running: bool,
    /// line-up
    pub mode: RhrMode,
    /// flow \[kg/s\]
    pub flow: f64,
    /// heat exchanger duty \[W\]
    pub q_hx: f64,
}

/// Emergency core cooling and related systems.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Eccs {
    /// ECCS initiation signal (L1 or drywell high pressure) sealed in
    pub init: bool,
    /// high-pressure core flooder
    pub hpcf: InjPump,
    /// low-pressure core spray
    pub cs: InjPump,
    /// reactor core isolation cooling
    pub rcic: Rcic,
    /// RHR trains A, B, C
    pub rhr: [Rhr; 3],
    /// standby liquid control pumps A, B
    pub slc: [bool; 2],
    /// SLC tank level 0..1
    pub slc_tank: f64,
    /// reactor water cleanup in service
    pub rwcu: bool,
    /// RWCU reject to radwaste \[kg/s\] (level control during heat-up)
    pub rwcu_reject: f64,
    /// shutdown cooling heat removal this step \[W\]
    pub q_sdc: f64,
    /// alternative injection into the vessel this step \[kg/s\]
    pub w_alt: f64,
    /// fire protection system cross-tie to RHR open (diesel fire pump)
    pub fp_crosstie: bool,
    /// site fire main pressure \[bar\] (set by the site)
    #[serde(default)]
    pub fire_main_bar: f64,
}

impl Default for Eccs {
    fn default() -> Self {
        let rhr = |tag: &str, div: usize| Rhr { tag: tag.into(), div, running: false, mode: RhrMode::Standby, flow: 0.0, q_hx: 0.0 };
        Self {
            init: false,
            hpcf: InjPump::new("HPCF"),
            cs: InjPump::new("LPCS"),
            rcic: Rcic::default(),
            rhr: [rhr("RHR-A", 0), rhr("RHR-B", 1), rhr("RHR-C", 1)],
            slc: [false, false],
            slc_tank: 1.0,
            rwcu: true,
            rwcu_reject: 0.0,
            q_sdc: 0.0,
            w_alt: 0.0,
            fp_crosstie: false,
            fire_main_bar: 9.0,
        }
    }
}

/// Primary containment (drywell, wetwell), reactor building and filtered vent.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Containment {
    /// drywell nitrogen \[mol\]
    pub dw_n2: f64,
    /// drywell oxygen \[mol\]
    pub dw_o2: f64,
    /// drywell steam \[kg\]
    pub dw_steam: f64,
    /// drywell hydrogen \[kg\]
    pub dw_h2: f64,
    /// drywell gas temperature \[C\]
    pub dw_t: f64,
    /// drywell structures temperature \[C\]
    pub dw_wall: f64,
    /// water on the drywell floor / pedestal \[m\]
    pub dw_floor: f64,
    /// wetwell nitrogen \[mol\]
    pub ww_n2: f64,
    /// wetwell oxygen \[mol\]
    pub ww_o2: f64,
    /// wetwell hydrogen \[kg\]
    pub ww_h2: f64,
    /// suppression pool water \[kg\]
    pub pool_m: f64,
    /// suppression pool temperature \[C\]
    pub pool_t: f64,
    /// drywell pressure \[MPa abs\]
    pub p_dw: f64,
    /// wetwell pressure \[MPa abs\]
    pub p_ww: f64,
    /// drywell coolers running
    pub dw_coolers: bool,
    /// containment isolated
    pub isolated: bool,
    /// containment failed (over-pressure or over-temperature)
    pub failed: bool,
    /// why it failed
    pub fail_why: String,
    /// leak rate to the reactor building \[1/s of the gas inventory\]
    pub leak: f64,
    /// filtered vent valves open
    pub fcvs_open: bool,
    /// vent from the drywell rather than the wetwell
    pub fcvs_dw: bool,
    /// vent flow \[kg/s\]
    pub fcvs_flow: f64,
    /// valves opened by hand (no power needed, takes time)
    pub fcvs_manual_at: Option<f64>,
    /// reactor building hydrogen \[kg\]
    pub rb_h2: f64,
    /// reactor building damaged by a hydrogen explosion
    pub rb_damaged: bool,
    /// reactor building blowout panel / top vent open
    pub rb_vent: bool,
    /// passive autocatalytic recombiners serviceable
    pub par_ok: bool,
    /// hydrogen burns in containment
    pub burns: u32,
}

/// Wetwell gas space \[m3\] and drywell volume \[m3\].
pub const V_WW: f64 = 3500.0;
/// Drywell free volume \[m3\].
pub const V_DW: f64 = 5000.0;
/// Reactor building free volume \[m3\].
pub const V_RB: f64 = 40_000.0;

impl Default for Containment {
    fn default() -> Self {
        // nitrogen-inerted at 0.104 MPa, 57 C drywell, 32 C wetwell, 2 % oxygen
        let n = |v: f64, t: f64| 0.104e6 * v / (8.314 * (t + 273.15));
        let (ndw, nww) = (n(V_DW, 57.0), n(V_WW, 32.0));
        Self {
            dw_n2: ndw * 0.98,
            dw_o2: ndw * 0.02,
            dw_steam: 60.0,
            dw_h2: 0.0,
            dw_t: 57.0,
            dw_wall: 57.0,
            dw_floor: 0.0,
            ww_n2: nww * 0.98,
            ww_o2: nww * 0.02,
            ww_h2: 0.0,
            pool_m: 8.0e5,
            pool_t: 32.0,
            p_dw: 0.105,
            p_ww: 0.105,
            dw_coolers: true,
            isolated: false,
            failed: false,
            fail_why: String::new(),
            leak: 0.0,
            fcvs_open: false,
            fcvs_dw: false,
            fcvs_flow: 0.0,
            fcvs_manual_at: None,
            rb_h2: 0.0,
            rb_damaged: false,
            rb_vent: false,
            par_ok: true,
            burns: 0,
        }
    }
}

/// Electrical supplies of the unit.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Electrical {
    /// off-site power at the unit switchyard
    pub grid: bool,
    /// normal 6.9 kV buses (recirculation, feed, condensate, CRD)
    pub bus_n: bool,
    /// emergency buses, divisions I and II
    pub bus_1e: [bool; 2],
    /// emergency diesels A and B
    pub edg: [EdgState; 2],
    /// diesel start timers \[s\]
    pub edg_timer: [f64; 2],
    /// diesel latent fail-to-start
    pub edg_fts: [bool; 2],
    /// station battery charge 0..1
    pub battery: f64,
    /// DC load shed (extends the battery)
    pub load_shed: bool,
    /// DC available
    pub dc: bool,
    /// a power supply truck feeds division I (kVA)
    pub truck_kva: f64,
}

impl Default for Electrical {
    fn default() -> Self {
        Self {
            grid: true,
            bus_n: true,
            bus_1e: [true, true],
            edg: [EdgState::Standby, EdgState::Standby],
            edg_timer: [0.0, 0.0],
            edg_fts: [false, false],
            battery: 1.0,
            load_shed: false,
            dc: true,
            truck_kva: 0.0,
        }
    }
}

/// Core degradation state.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SevereState {
    /// fraction of the core uncovered
    pub uncovered: f64,
    /// zirconium oxidised fraction
    pub ox: f64,
    /// fuel rods failed fraction
    pub clad_failed: f64,
    /// molten / relocated fraction of the core
    pub core_damage: f64,
    /// melt has relocated to the lower plenum
    pub relocated: bool,
    /// lower head thermal attack \[s\]
    pub lower_head: f64,
    /// reactor vessel failed
    pub vessel_failed: bool,
    /// hydrogen in the vessel \[kg\]
    pub h2_rpv: f64,
    /// core debris in the pedestal (fraction of the core)
    pub debris: f64,
    /// concrete eroded by the debris \[m\]
    pub mcci: f64,
    /// severe accident guidelines entered
    pub samg: bool,
    /// time SAMG was entered \[s\]
    pub samg_t: f64,
}

/// Kind of portable equipment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortableKind {
    /// fire engine pumper (about 20 kg/s at 1 MPa)
    FireEngine,
    /// 500 kVA power supply truck (DC chargers, instruments, SLC, MCC)
    PowerTruckSmall,
    /// 4000 kVA power supply truck (one division I pump)
    PowerTruckLarge,
}

impl PortableKind {
    /// Display text.
    pub fn label(self) -> &'static str {
        match self {
            PortableKind::FireEngine => "fire engine",
            PortableKind::PowerTruckSmall => "power supply truck 500 kVA",
            PortableKind::PowerTruckLarge => "power supply truck 4000 kVA",
        }
    }
}

/// Where portable equipment is connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortTarget {
    /// vessel injection through the RHR / LPCI line
    RpvInjection,
    /// drywell spray header (containment flooding)
    DwSpray,
    /// suppression pool / CST makeup
    PoolMakeup,
    /// division I emergency bus
    Bus1e,
}

impl PortTarget {
    /// Display text.
    pub fn label(self) -> &'static str {
        match self {
            PortTarget::RpvInjection => "vessel injection (LPCI line)",
            PortTarget::DwSpray => "drywell spray / containment flooding",
            PortTarget::PoolMakeup => "CST / pool makeup",
            PortTarget::Bus1e => "division I emergency bus",
        }
    }
}

/// Deployment state of portable equipment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PortState {
    /// on the way; arrives at this time \[s\]
    EnRoute(f64),
    /// hoses or cables being connected; done at this time \[s\]
    Connecting(f64),
    /// connected and working
    Connected,
}

/// A piece of portable equipment brought to the unit.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Portable {
    /// equipment
    pub kind: PortableKind,
    /// connection point
    pub target: PortTarget,
    /// deployment state
    pub state: PortState,
    /// where it came from
    pub from: String,
    /// flow delivered \[kg/s\] (pumpers)
    pub flow: f64,
}

/// Fission products: iodine-equivalent, noble gas and caesium \[Bq\].
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SourceTerm {
    /// fraction of the core inventory released from the fuel
    pub fuel_rel: [f64; 3],
    /// in the reactor vessel
    pub rcs: [f64; 3],
    /// in the containment (drywell, wetwell gas space and pool)
    pub cont: [f64; 3],
    /// in the reactor building
    pub rb: [f64; 3],
    /// released to the environment (cumulative)
    pub env: [f64; 3],
    /// site boundary dose \[mSv\]
    pub dose_msv: f64,
    /// site boundary dose rate \[mSv/h\]
    pub dose_rate: f64,
}
