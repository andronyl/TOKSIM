//! SBR-1 process values as seen by the annunciator, the displays and the historian.
use serde::{Deserialize, Serialize};

use super::props::t_sat;
use super::{EdgState, ModeSwitch, N_GROUPS, P_RATED, RhrMode, RpsFlags, Smr, TurbineState};

/// Process values (all instruments read through here).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SmrView {
    /// time \[s\]
    pub t: f64,
    /// neutron power fraction
    pub n: f64,
    /// core thermal power to the coolant \[MWt\]
    pub p_core: f64,
    /// decay heat fraction
    pub decay: f64,
    /// reactivity \[pcm\]
    pub rho: f64,
    /// startup rate \[decades per minute\]
    pub sur: f64,
    /// mode switch
    pub mode: Option<ModeSwitch>,
    /// SRM count rate \[cps\]
    pub srm: f64,
    /// IRM readings (0-125) and ranges
    pub irm: [f64; 2],
    /// IRM ranges
    pub irm_range: [u8; 2],
    /// APRM \[%\]
    pub aprm: f64,
    /// APRM flow-biased scram and rod block set points \[%\]
    pub aprm_scram: f64,
    /// APRM rod block set point \[%\]
    pub aprm_block: f64,
    /// LPRM readings, indexed \[string\]\[level\]
    pub lprm: [[f64; 4]; 4],
    /// OPRM armed, confirmation count, amplitude
    pub oprm_armed: bool,
    /// OPRM period confirmations
    pub oprm_count: u32,
    /// OPRM peak amplitude
    pub oprm_amp: f64,
    /// power oscillation amplitude \[% peak to peak\]
    pub osc_pp: f64,
    /// stability margin metric (0 stable .. 1 at the boundary)
    pub stability: f64,
    /// rod group positions
    pub rods: [f64; N_GROUPS],
    /// selected group
    pub rod_sel: usize,
    /// rod blocks in force
    pub rod_blocks: Vec<String>,
    /// RWM active / insert errors
    pub rwm_active: bool,
    /// RWM insert errors
    pub rwm_errors: u32,
    /// all rods in
    pub all_rods_in: bool,
    /// ARI actuated
    pub ari: bool,
    /// scram discharge volume level
    pub sdv: f64,
    /// SLC boron \[ppm\] and tank level
    pub boron: f64,
    /// SLC tank level
    pub slc_tank: f64,
    /// SLC injecting
    pub slc_on: bool,
    /// xenon relative to equilibrium
    pub xenon: f64,
    /// samarium relative to equilibrium
    pub samarium: f64,
    /// core average void \[fraction\]
    pub void_frac: f64,
    /// MCPR, fraction of limits
    pub mcpr: f64,
    /// MFLCPR
    pub mflcpr: f64,
    /// LHGR \[kW/m\]
    pub lhgr: f64,
    /// MFLPD
    pub mflpd: f64,
    /// MAPRAT
    pub maprat: f64,
    /// fuel / clad / core exit temperatures \[C\]
    pub t_fuel: f64,
    /// hot spot cladding \[C\]
    pub t_clad: f64,
    /// core exit thermocouples \[C\]
    pub t_cet: f64,
    /// RPV pressure \[MPa\]
    pub p: f64,
    /// saturation temperature / water temperature \[C\]
    pub t_sat: f64,
    /// vessel water temperature \[C\]
    pub t_w: f64,
    /// heat-up / cooldown rate \[C/h\] (filtered)
    pub heat_rate: f64,
    /// narrow-range level \[m above TAF\]
    pub level: f64,
    /// wide-range / fuel-zone composite level \[m above TAF\] (always available)
    pub level_fz: f64,
    /// level set point
    pub level_sp: f64,
    /// core flow \[fraction\]
    pub flow: f64,
    /// recirculation pump speeds
    pub recirc_speed: [f64; 2],
    /// recirculation pumps running / tripped
    pub recirc_run: [bool; 2],
    /// recirculation pumps tripped
    pub recirc_trip: [bool; 2],
    /// master flow control automatic
    pub flow_auto: bool,
    /// steam flow \[kg/s\] total, turbine, bypass, SRVs
    pub steam: f64,
    /// to the turbine
    pub steam_turbine: f64,
    /// bypass
    pub steam_bypass: f64,
    /// SRVs
    pub steam_srv: f64,
    /// feedwater flow \[kg/s\] and temperature \[C\]
    pub fw_flow: f64,
    /// feedwater temperature
    pub t_fw: f64,
    /// feed pumps running / tripped
    pub fw_run: [bool; 2],
    /// feed pumps tripped
    pub fw_trip: [bool; 2],
    /// feedwater auto / three element
    pub fw_auto: bool,
    /// three-element control
    pub fw_3e: bool,
    /// MSIV positions
    pub msiv: [f64; 2],
    /// SRVs open
    pub srv_open: [bool; 6],
    /// ADS timer \[s\] / actuated / inhibited
    pub ads_timer: f64,
    /// ADS actuated
    pub ads: bool,
    /// ADS inhibited
    pub ads_inhibit: bool,
    /// turbine state
    pub turbine: Option<TurbineState>,
    /// turbine speed \[rpm\]
    pub turb_speed: f64,
    /// TCV and bypass positions
    pub tcv: f64,
    /// bypass valve position
    pub bpv: f64,
    /// pressure set point
    pub p_sp: f64,
    /// generator \[MWe\]
    pub p_e: f64,
    /// load set point
    pub load_sp: f64,
    /// generator on line
    pub gen_online: bool,
    /// condenser available / hotwell
    pub cond_avail: bool,
    /// hotwell level
    pub hotwell: f64,
    /// ECCS initiation
    pub eccs_init: bool,
    /// RCIC flow \[kg/s\], running, tripped
    pub rcic: f64,
    /// RCIC running
    pub rcic_run: bool,
    /// RCIC tripped
    pub rcic_trip: bool,
    /// HPCF flow / running
    pub hpcf: f64,
    /// HPCF running
    pub hpcf_run: bool,
    /// core spray flow / running
    pub cs: f64,
    /// core spray running
    pub cs_run: bool,
    /// RHR flows, modes and running
    pub rhr_flow: [f64; 3],
    /// RHR line-ups
    pub rhr_mode: [Option<RhrMode>; 3],
    /// RHR pumps running
    pub rhr_run: [bool; 3],
    /// RHR heat exchanger duty \[MW\]
    pub rhr_q: f64,
    /// CRD flow \[kg/s\]
    pub crd: f64,
    /// alternative injection \[kg/s\]
    pub alt_inj: f64,
    /// CST level
    pub cst: f64,
    /// drywell pressure \[MPa abs\] / temperature
    pub p_dw: f64,
    /// drywell temperature
    pub t_dw: f64,
    /// wetwell pressure
    pub p_ww: f64,
    /// pool temperature / level (mass relative)
    pub pool_t: f64,
    /// pool level relative to normal \[m\]
    pub pool_level: f64,
    /// drywell floor water \[m\]
    pub dw_floor: f64,
    /// hydrogen and oxygen in drywell / wetwell \[fraction\]
    pub h2_dw: f64,
    /// drywell oxygen
    pub o2_dw: f64,
    /// wetwell hydrogen
    pub h2_ww: f64,
    /// wetwell oxygen
    pub o2_ww: f64,
    /// reactor building hydrogen
    pub h2_rb: f64,
    /// containment radiation \[Sv/h, indicative\]
    pub cont_rad: f64,
    /// filtered vent flow \[kg/s\] / open
    pub fcvs_flow: f64,
    /// filtered vent open
    pub fcvs_open: bool,
    /// containment isolated / failed
    pub cont_isolated: bool,
    /// containment failed
    pub cont_failed: bool,
    /// reactor building damaged
    pub rb_damaged: bool,
    /// HCTL: pool heat capacity temperature limit exceeded
    pub hctl: bool,
    /// electrical: grid, normal buses, divisions, diesels, battery, DC
    pub grid: bool,
    /// normal buses
    pub bus_n: bool,
    /// division buses
    pub bus_1e: [bool; 2],
    /// diesels
    pub edg: [Option<EdgState>; 2],
    /// battery
    pub battery: f64,
    /// DC available
    pub dc: bool,
    /// power truck kVA
    pub truck_kva: f64,
    /// scram latched / first out
    pub tripped: bool,
    /// first out signal
    pub first_out: String,
    /// latched scram signals
    pub rps: RpsFlags,
    /// severe accident: uncovered, core damage, oxidation, clad failed
    pub uncovered: f64,
    /// core damage
    pub core_damage: f64,
    /// Zr oxidised
    pub ox: f64,
    /// fuel failed
    pub clad_failed: f64,
    /// vessel failed
    pub vessel_failed: bool,
    /// debris in pedestal
    pub debris: f64,
    /// concrete eroded \[m\]
    pub mcci: f64,
    /// SAMG entered
    pub samg: bool,
    /// release and dose
    pub dose_msv: f64,
    /// boundary dose rate \[mSv/h\]
    pub dose_rate: f64,
    /// iodine released \[Bq\]
    pub release_i: f64,
    /// INES estimate
    pub ines: u8,
    /// main steam line radiation high
    pub msl_rad: bool,
    /// was on line before the last trip
    pub was_online: bool,
}

/// Heat capacity temperature limit: maximum pool temperature \[C\] for an RPV pressure \[MPa\]
/// such that an emergency depressurisation would not overpressure the containment.
pub fn hctl(p_rpv: f64) -> f64 {
    (120.0 - 6.0 * p_rpv.clamp(0.0, 8.0)).max(70.0)
}

impl Smr {
    /// Refresh the process values.
    pub fn update_view(&mut self) {
        let (mcpr, lhgr, maplhgr) = self.limits();
        let ines = self.ines();
        let ((h_dw, o_dw), (h_ww, o_ww)) = self.gas_fractions();
        let h_rb = self.rb_h2_frac();
        let lprm: [[f64; 4]; 4] = std::array::from_fn(|s| std::array::from_fn(|l| self.lprm(s, l)));
        let blocks: Vec<String> = self.rod_blocks().into_iter().map(String::from).collect();
        let pf = self.q_core() / P_RATED;
        let stability = (((pf / self.flow.max(0.05)) - 0.9) / 0.75).clamp(0.0, 2.0) * if pf > 0.25 { 1.0 } else { 0.0 };
        let (srm, irm, aprm, sp_s, sp_b) = (self.srm_cps(), [self.irm(0), self.irm(1)], self.aprm(), self.aprm_scram_sp(), self.aprm_block_sp());
        let (rwm, crd, cet) = (self.rwm_active(), self.crd_flow(), self.cet());
        let old_t = self.v.t_w;
        let old_n = self.v.n;
        let old_time = self.v.t;
        let v = &mut self.v;
        v.t = self.t;
        v.n = self.kin.n;
        if old_n > 0.0 && self.t > old_time {
            let r = (self.kin.n.max(1e-12) / old_n.max(1e-12)).log10() / (self.t - old_time) * 60.0;
            v.sur += (r.clamp(-5.0, 10.0) - v.sur) * 0.02;
            v.heat_rate += ((self.t_w - old_t) / (self.t - old_time) * 3600.0 - v.heat_rate) * 0.001;
        }
        v.p_core = pf * P_RATED / 1e6;
        v.decay = self.kin.decay();
        v.rho = self.rho_pcm;
        v.mode = Some(self.mode);
        v.srm = srm;
        v.irm = irm;
        v.irm_range = self.nms.irm_range;
        v.aprm = aprm;
        v.aprm_scram = sp_s;
        v.aprm_block = sp_b;
        v.lprm = lprm;
        v.oprm_armed = self.oprm.armed;
        v.oprm_count = self.oprm.count;
        v.oprm_amp = self.oprm.amp;
        v.osc_pp = self.osc.0.abs() * 2.0 * VOID_PP_GAIN * 100.0;
        v.stability = stability;
        v.rods = self.rods.pos;
        v.rod_sel = self.rods.selected;
        v.rod_blocks = blocks;
        v.rwm_active = rwm;
        v.rwm_errors = self.rods.insert_errors;
        v.all_rods_in = self.rods.all_in();
        v.ari = self.rods.ari;
        v.sdv = self.rods.sdv;
        v.boron = self.boron;
        v.slc_tank = self.eccs.slc_tank;
        v.slc_on = self.eccs.slc.iter().any(|s| *s);
        v.xenon = self.kin.xenon_rel();
        v.samarium = self.kin.samarium_rel();
        v.void_frac = self.void;
        v.mcpr = mcpr;
        v.mflcpr = 1.30 / mcpr;
        v.lhgr = lhgr;
        v.mflpd = lhgr / 44.0;
        v.maprat = maplhgr / 38.0;
        v.t_fuel = self.t_fuel;
        v.t_clad = self.t_clad;
        v.t_cet = cet;
        v.p = self.p;
        v.t_sat = t_sat(self.p.max(0.006));
        v.t_w = self.t_w;
        v.level = if self.elec.dc { self.level.clamp(-1.0, 6.0) } else { f64::NAN };
        v.level_fz = self.level.clamp(-4.5, 6.5);
        v.level_sp = self.fwc.level_sp;
        v.flow = self.flow;
        v.recirc_speed = [self.recirc[0].speed, self.recirc[1].speed];
        v.recirc_run = [self.recirc[0].running, self.recirc[1].running];
        v.recirc_trip = [self.recirc[0].tripped, self.recirc[1].tripped];
        v.flow_auto = self.flow_auto;
        v.steam = self.w_steam.total();
        v.steam_turbine = self.w_steam.turbine;
        v.steam_bypass = self.w_steam.bypass;
        v.steam_srv = self.w_steam.srv;
        v.fw_flow = self.w_fw;
        v.t_fw = self.t_fw;
        v.fw_run = [self.fw[0].running, self.fw[1].running];
        v.fw_trip = [self.fw[0].tripped, self.fw[1].tripped];
        v.fw_auto = self.fwc.auto;
        v.fw_3e = self.fwc.three_element;
        v.msiv = self.msiv;
        v.srv_open = std::array::from_fn(|i| self.srv[i].open);
        v.ads_timer = self.ads.timer.unwrap_or(0.0);
        v.ads = self.ads.actuated;
        v.ads_inhibit = self.ads.inhibit;
        v.turbine = Some(self.turbine);
        v.turb_speed = self.turb_speed;
        v.tcv = self.tv;
        v.bpv = self.bp_pos;
        v.p_sp = self.p_sp;
        v.p_e = self.p_e;
        v.load_sp = self.load_sp;
        v.gen_online = self.turbine == TurbineState::Online;
        v.cond_avail = self.cond_avail;
        v.hotwell = self.hotwell;
        let e = &self.eccs;
        v.eccs_init = e.init;
        v.rcic = e.rcic.flow;
        v.rcic_run = e.rcic.running;
        v.rcic_trip = e.rcic.tripped;
        v.hpcf = e.hpcf.flow;
        v.hpcf_run = e.hpcf.running;
        v.cs = e.cs.flow;
        v.cs_run = e.cs.running;
        v.rhr_flow = std::array::from_fn(|i| e.rhr[i].flow);
        v.rhr_mode = std::array::from_fn(|i| Some(e.rhr[i].mode));
        v.rhr_run = std::array::from_fn(|i| e.rhr[i].running);
        v.rhr_q = e.rhr.iter().map(|r| r.q_hx).sum::<f64>() / 1e6;
        v.crd = crd;
        v.alt_inj = e.w_alt;
        v.cst = self.cst;
        let c = &self.cont;
        v.p_dw = c.p_dw;
        v.t_dw = c.dw_t;
        v.p_ww = c.p_ww;
        v.pool_t = c.pool_t;
        v.pool_level = (c.pool_m - 8.0e5) / 1000.0 / 300.0;
        v.dw_floor = c.dw_floor;
        v.h2_dw = h_dw;
        v.o2_dw = o_dw;
        v.h2_ww = h_ww;
        v.o2_ww = o_ww;
        v.h2_rb = h_rb;
        v.cont_rad = (self.source.cont[1] * 1e-16 + self.source.cont[0] * 3e-16).max(0.0);
        v.fcvs_flow = c.fcvs_flow;
        v.fcvs_open = c.fcvs_open;
        v.cont_isolated = c.isolated;
        v.cont_failed = c.failed;
        v.rb_damaged = c.rb_damaged;
        v.hctl = c.pool_t > hctl(self.p);
        v.grid = self.elec.grid;
        v.bus_n = self.elec.bus_n;
        v.bus_1e = self.elec.bus_1e;
        v.edg = [Some(self.elec.edg[0]), Some(self.elec.edg[1])];
        v.battery = self.elec.battery;
        v.dc = self.elec.dc;
        v.truck_kva = self.elec.truck_kva;
        v.tripped = self.tripped;
        v.first_out.clone_from(&self.first_out);
        v.rps = self.rps;
        let sa = &self.sa;
        v.uncovered = sa.uncovered;
        v.core_damage = sa.core_damage;
        v.ox = sa.ox;
        v.clad_failed = sa.clad_failed;
        v.vessel_failed = sa.vessel_failed;
        v.debris = sa.debris;
        v.mcci = sa.mcci;
        v.samg = sa.samg;
        v.dose_msv = self.source.dose_msv;
        v.dose_rate = self.source.dose_rate;
        v.release_i = self.source.env[0];
        v.ines = ines;
        v.msl_rad = self.source.rcs[1] > 1e15;
        v.was_online = self.was_online;
    }
}

/// Void oscillation to power swing gain (for the display).
pub const VOID_PP_GAIN: f64 = 20.0;

type SmrChannelFn = fn(&SmrView) -> f64;

macro_rules! ch {
    ($n:expr, $u:expr, $f:expr) => {
        ($n, $u, $f as SmrChannelFn)
    };
}

/// Historian channels: name, unit, accessor.
pub const SMR_CHANNELS: &[(&str, &str, SmrChannelFn)] = &[
    ch!("aprm", "%", |v| v.aprm),
    ch!("p_core", "MWt", |v| v.p_core),
    ch!("rho", "pcm", |v| v.rho),
    ch!("flow", "%", |v| v.flow * 100.0),
    ch!("void", "%", |v| v.void_frac * 100.0),
    ch!("p", "MPa", |v| v.p),
    ch!("level", "m", |v| if v.level.is_finite() { v.level } else { v.level_fz }),
    ch!("level_fz", "m", |v| v.level_fz),
    ch!("steam", "kg/s", |v| v.steam),
    ch!("fw_flow", "kg/s", |v| v.fw_flow),
    ch!("t_fw", "C", |v| v.t_fw),
    ch!("p_e", "MWe", |v| v.p_e),
    ch!("t_w", "C", |v| v.t_w),
    ch!("t_fuel", "C", |v| v.t_fuel),
    ch!("t_clad", "C", |v| v.t_clad),
    ch!("t_cet", "C", |v| v.t_cet),
    ch!("mcpr", "-", |v| v.mcpr.min(5.0)),
    ch!("mflcpr", "-", |v| v.mflcpr),
    ch!("lhgr", "kW/m", |v| v.lhgr),
    ch!("srm", "cps", |v| v.srm),
    ch!("irm_a", "/125", |v| v.irm[0]),
    ch!("lprm_osc", "%", |v| v.osc_pp),
    ch!("oprm_count", "-", |v| f64::from(v.oprm_count)),
    ch!("boron", "ppm", |v| v.boron),
    ch!("xenon", "rel", |v| v.xenon),
    ch!("rcic", "kg/s", |v| v.rcic),
    ch!("hpcf", "kg/s", |v| v.hpcf),
    ch!("lpci", "kg/s", |v| v.rhr_flow.iter().sum::<f64>()),
    ch!("alt_inj", "kg/s", |v| v.alt_inj),
    ch!("steam_srv", "kg/s", |v| v.steam_srv),
    ch!("p_dw", "MPa", |v| v.p_dw),
    ch!("t_dw", "C", |v| v.t_dw),
    ch!("p_ww", "MPa", |v| v.p_ww),
    ch!("pool_t", "C", |v| v.pool_t),
    ch!("h2_dw", "%", |v| v.h2_dw * 100.0),
    ch!("h2_rb", "%", |v| v.h2_rb * 100.0),
    ch!("fcvs", "kg/s", |v| v.fcvs_flow),
    ch!("core_damage", "%", |v| v.core_damage * 100.0),
    ch!("dose", "mSv", |v| v.dose_msv),
    ch!("battery", "%", |v| v.battery * 100.0),
    ch!("heat_rate", "C/h", |v| v.heat_rate),
];

/// Index of a historian channel.
pub fn channel(name: &str) -> Option<usize> {
    SMR_CHANNELS.iter().position(|c| c.0 == name)
}
