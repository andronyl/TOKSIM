//! SMR process values as seen by the annunciator, the displays and the historian.
use serde::{Deserialize, Serialize};

use super::props::{p_sat, t_sat};
use super::*;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SmrView {
    pub t: f64,
    pub n: f64,
    pub n_log: f64,
    pub p_core: f64,
    pub decay: f64,
    pub rho: f64,
    pub qptr: f64,
    pub rods_cb: f64,
    pub rods_sb: f64,
    pub rod_ril: bool,
    pub rod_fail: bool,
    pub boron: f64,
    pub mtc: f64,
    pub xenon: f64,
    pub xe_rate: f64,
    pub t_avg: f64,
    pub t_ref: f64,
    pub t_hot: f64,
    pub t_cold: f64,
    pub t_fuel: f64,
    pub t_clad: f64,
    pub t_cet: f64,
    pub flow: f64,
    pub subcool: f64,
    pub dnbr: f64,
    pub shutdown: bool,
    pub rcs_activity: f64,
    pub leak_unid: f64,
    pub tripped: bool,
    pub trip_demand: bool,
    pub p: f64,
    pub pzr_level: f64,
    pub rvlis: f64,
    pub void_frac: f64,
    pub heaters_on: bool,
    pub heater_kw: f64,
    pub porv_demand: bool,
    pub porv_actual: bool,
    pub tailpipe: f64,
    pub prt_p: f64,
    pub prt_level: f64,
    pub prt_t: f64,
    pub charging: f64,
    pub letdown: bool,
    pub si: bool,
    pub heat_trace_trouble: bool,
    pub diluting: bool,
    pub rcp_trouble: [bool; 2],
    pub seal_leak: f64,
    pub ccw_dp_hi: bool,
    pub sg_level: [f64; 2],
    pub sg_p: [f64; 2],
    pub steam_flow: [f64; 2],
    pub fw_flow: [f64; 2],
    pub afw_flow: [f64; 2],
    pub msl_rad: bool,
    pub air_ej_rad: bool,
    pub p_steam_min: f64,
    pub sg_porv_open: bool,
    pub msiv_closed: bool,
    pub mfw_trip: bool,
    pub afw_running: bool,
    pub tdafw_trip: bool,
    pub turb_tripped: bool,
    pub was_online: bool,
    pub cond_avail: bool,
    pub gen_online: bool,
    pub p_e: f64,
    pub cst: f64,
    pub hpi_running: bool,
    pub w_hpi: f64,
    pub w_lpi: f64,
    pub acc_flow: f64,
    pub w_break: f64,
    pub w_relief: f64,
    pub rwst: f64,
    pub cont_p: f64,
    pub cont_t: f64,
    pub cs_running: bool,
    pub sump: f64,
    pub cont_rad: f64,
    pub h2_frac: f64,
    pub steam_frac: f64,
    pub cont_isol_open: bool,
    pub edg_running: bool,
    pub edg_failed: bool,
    pub bus_1e: bool,
    pub bus_n: bool,
    pub battery: f64,
    pub battery_discharging: bool,
    pub rm4_failed: bool,
    pub rps: RpsFlags,
    /// first-out window id (set by the trip that came first)
    pub first_out: String,
    /// startup rate, decades per minute
    pub sur: f64,
    pub ox: f64,
    pub core_damage: f64,
    pub clad_failed: f64,
    pub uncovered: f64,
    pub dose_msv: f64,
    pub dose_rate: f64,
    pub release_i: f64,
    pub ines: u8,
    pub m_rcs: f64,
}

impl Smr {
    pub fn update_view(&mut self) {
        let (p_core, mtc, dnbr, ines) = (self.p_core(), self.mtc(), self.dnbr(), self.ines());
        let v = &mut self.v;
        let old_xe = v.xenon;
        v.t = self.t;
        v.n = self.kin.n;
        v.p_core = p_core / 1e6;
        v.decay = self.kin.decay();
        v.rho = self.rho_pcm;
        v.qptr = if self.peaking > 1.2 { 1.0 + 0.1 * (self.peaking - 1.0) } else { 1.0 };
        v.rods_cb = self.rods_cb;
        v.rods_sb = self.rods_sb;
        let ril = 0.10 + 0.45 * self.kin.n.clamp(0.0, 1.0);
        v.rod_ril = !self.tripped && self.kin.n > 0.05 && self.rods_cb < ril;
        v.rod_fail = self.faults.contains(&SmrMalfunction::RodControl);
        v.boron = self.boron;
        v.mtc = mtc;
        v.xenon = self.kin.xenon_rel();
        // xenon trend [1/h], filtered; no trend on the very first reading
        if old_xe > 0.0 {
            let r = (v.xenon - old_xe) / super::DT * 3600.0;
            v.xe_rate += (r - v.xe_rate) * 0.01;
        }
        v.t_avg = self.t_c;
        v.t_ref = T_NOLOAD + (T_FULLLOAD - T_NOLOAD) * (self.p_e / PE_RATED).clamp(0.0, 1.0);
        v.t_hot = self.t_hot;
        v.t_cold = self.t_cold;
        v.t_fuel = self.t_fuel;
        v.t_clad = self.t_clad;
        // core exit thermocouples read the hot leg until the core is uncovered (max 1260 C range)
        v.t_cet = if self.uncovered > 0.0 { self.t_clad.min(1260.0).max(self.t_hot) } else { self.t_hot }.min(1260.0);
        v.flow = self.flow;
        v.subcool = t_sat(self.p) - v.t_cet;
        // DNB ratio has no meaning without heat flux: report the instrument ceiling
        v.dnbr = if p_core < 0.05 * P_RATED { 9.99 } else { dnbr };
        v.shutdown = self.tripped || (self.rods_cb < 0.02 && self.rods_sb < 0.02);
        v.rcs_activity = self.rcs_activity;
        v.leak_unid = self.w_break + if self.sgtr_area > 0.0 { self.w_sgtr } else { 0.0 };
        v.tripped = self.tripped;
        v.trip_demand = self.trip_demand;
        v.p = self.p;
        let v_pl = (self.m_rcs / super::props::rho_l(self.t_c) + self.void_vol - V_RCS).clamp(0.0, V_PZR);
        v.pzr_level = v_pl / V_PZR;
        v.void_frac = (self.void_vol / V_RCS).clamp(0.0, 1.0);
        // reactor vessel level (installed after 1981): collapsed level in the vessel
        v.rvlis = (1.0 - self.uncovered * 0.55 - v.void_frac * 0.3).clamp(0.0, 1.0);
        v.heaters_on = self.heater_kw > 1.0;
        v.heater_kw = self.heater_kw;
        v.porv_demand = self.porv_demand;
        v.porv_actual = self.porv_open && self.porv_block;
        v.tailpipe = self.tailpipe;
        v.prt_t = self.prt_t;
        v.prt_p = if self.prt_burst { self.cont.p } else { p_sat(self.prt_t) + 0.1 };
        v.prt_level = (self.prt_m / 40_000.0).clamp(0.0, 1.0);
        v.charging = self.charging;
        v.letdown = self.letdown;
        v.si = self.si;
        v.heat_trace_trouble = (self.t / 1700.0).sin() > 0.93 || (self.t / 431.0).sin() > 0.985;
        v.diluting = self.makeup == Makeup::Dilute && self.makeup_rate > 0.0 || self.faults.contains(&SmrMalfunction::Dilution);
        for i in 0..2 {
            let r = &self.rcps[i];
            v.rcp_trouble[i] = r.vib > 5.0 || r.seal_leak > 0.3 || r.damaged;
        }
        v.seal_leak = self.rcps.iter().map(|r| r.seal_leak).sum();
        v.ccw_dp_hi = true;
        for i in 0..2 {
            let s = &self.sg[i];
            v.sg_level[i] = sg_level(s);
            v.sg_p[i] = p_sat(s.t);
            v.steam_flow[i] = s.w_steam / W_ST_NOM;
            v.fw_flow[i] = (s.w_fw + s.w_afw) / W_ST_NOM;
            v.afw_flow[i] = s.w_afw;
        }
        v.msl_rad = self.sg[0].activity > 1e6;
        v.air_ej_rad = self.w_sgtr > 0.05 && self.turbine != TurbineState::Tripped || self.sg[0].activity > 1e7;
        v.p_steam_min = v.sg_p[0].min(v.sg_p[1]);
        v.sg_porv_open = self.sg.iter().any(|s| s.porv_open || s.safety_open);
        v.msiv_closed = self.sg.iter().any(|s| !s.msiv);
        v.mfw_trip = self.mfw_tripped.iter().any(|x| *x) || (!self.mfw[0] && !self.mfw[1] && self.was_online);
        v.afw_running = self.afw_md || self.afw_td;
        v.tdafw_trip = self.tdafw_trip;
        v.turb_tripped = self.turbine == TurbineState::Tripped;
        v.was_online = self.was_online;
        v.cond_avail = self.cond_avail;
        v.gen_online = self.turbine == TurbineState::Online;
        v.p_e = self.p_e;
        v.cst = self.cst;
        v.hpi_running = self.w_hpi > 0.1 || self.hpi.iter().any(|x| *x) && self.bus_1e;
        v.w_hpi = self.w_hpi;
        v.w_lpi = self.w_lpi;
        v.acc_flow = self.w_acc;
        v.w_break = self.w_break;
        v.w_relief = self.w_relief;
        v.rwst = self.rwst;
        v.cont_p = self.cont.p;
        v.cont_t = self.cont.t;
        v.cs_running = self.w_cs > 0.0;
        v.sump = self.cont.sump / 1e6;
        let ca = self.source.cont[0] + self.source.cont[1] * 0.02 + self.source.cont[2];
        v.cont_rad = ca / 1e12 + if self.w_break > 0.0 { 0.5 } else { 0.0 } * (self.rcs_activity / 100.0);
        let n_st = self.cont.m_steam / 0.018;
        let n_h2 = self.cont.m_h2 / 0.002016;
        let n_tot = self.cont.n_air + n_st + n_h2;
        v.h2_frac = n_h2 / n_tot;
        v.steam_frac = n_st / n_tot;
        v.cont_isol_open = !self.cont.isolated || self.cont.purge_open;
        v.edg_running = self.edg == EdgState::Running;
        v.edg_failed = self.edg == EdgState::Failed;
        v.bus_1e = self.bus_1e;
        v.bus_n = self.bus_n;
        v.battery = self.battery;
        v.battery_discharging = !self.bus_1e;
        v.rm4_failed = true;
        v.rps = self.rps;
        v.first_out = match self.first_out.as_str() {
            "power range high flux" => "F-1",
            "power range positive rate" => "F-2",
            "pressuriser pressure high" => "F-3",
            "pressuriser pressure low" => "F-4",
            "RCS flow low" => "F-5",
            "steam generator level low-low" => "F-6",
            "overtemperature delta-T" => "F-7",
            "turbine trip" => "F-8",
            "safety injection" => "F-9",
            "manual trip" => "F-10",
            _ => "",
        }
        .to_string();
        let new_log = self.kin.n.max(1e-11).log10();
        let sur = (new_log - v.n_log) / super::DT * 60.0;
        v.sur += (sur - v.sur) * 0.002;
        v.n_log = new_log;
        v.ox = self.ox;
        v.core_damage = self.core_damage;
        v.clad_failed = self.clad_failed;
        v.uncovered = self.uncovered;
        v.dose_msv = self.source.dose_msv;
        v.dose_rate = self.source.dose_rate;
        v.release_i = self.source.env[0];
        v.ines = ines;
        v.m_rcs = self.m_rcs;
    }
}

pub type SmrChannelFn = fn(&SmrView) -> f64;

macro_rules! ch {
    ($name:literal, $unit:literal, $e:expr) => {
        ($name, $unit, $e as SmrChannelFn)
    };
}

pub const SMR_CHANNELS: &[(&str, &str, SmrChannelFn)] = &[
    ch!("power", "%", |v| v.n * 100.0),
    ch!("p_core", "MWt", |v| v.p_core),
    ch!("rho", "pcm", |v| v.rho),
    ch!("rods_cb", "%", |v| v.rods_cb * 100.0),
    ch!("boron", "ppm", |v| v.boron),
    ch!("xenon", "rel", |v| v.xenon),
    ch!("t_avg", "C", |v| v.t_avg),
    ch!("t_ref", "C", |v| v.t_ref),
    ch!("t_hot", "C", |v| v.t_hot),
    ch!("t_cold", "C", |v| v.t_cold),
    ch!("t_fuel", "C", |v| v.t_fuel),
    ch!("t_cet", "C", |v| v.t_cet),
    ch!("t_clad", "C", |v| v.t_clad),
    ch!("p", "MPa", |v| v.p),
    ch!("pzr_level", "%", |v| v.pzr_level * 100.0),
    ch!("subcool", "C", |v| v.subcool),
    ch!("flow", "%", |v| v.flow * 100.0),
    ch!("rvlis", "%", |v| v.rvlis * 100.0),
    ch!("void", "%", |v| v.void_frac * 100.0),
    ch!("sg_level_a", "%", |v| v.sg_level[0] * 100.0),
    ch!("sg_level_b", "%", |v| v.sg_level[1] * 100.0),
    ch!("sg_p_a", "MPa", |v| v.sg_p[0]),
    ch!("sg_p_b", "MPa", |v| v.sg_p[1]),
    ch!("steam_flow", "%", |v| (v.steam_flow[0] + v.steam_flow[1]) * 50.0),
    ch!("fw_flow", "%", |v| (v.fw_flow[0] + v.fw_flow[1]) * 50.0),
    ch!("p_e", "MWe", |v| v.p_e),
    ch!("w_hpi", "kg/s", |v| v.w_hpi),
    ch!("w_break", "kg/s", |v| v.w_break),
    ch!("w_relief", "kg/s", |v| v.w_relief),
    ch!("charging", "kg/s", |v| v.charging),
    ch!("cont_p", "MPa", |v| v.cont_p),
    ch!("cont_t", "C", |v| v.cont_t),
    ch!("h2", "%", |v| v.h2_frac * 100.0),
    ch!("tailpipe", "C", |v| v.tailpipe),
    ch!("prt_p", "MPa", |v| v.prt_p),
    ch!("dnbr", "-", |v| v.dnbr.min(5.0)),
    ch!("core_damage", "%", |v| v.core_damage * 100.0),
    ch!("dose", "mSv", |v| v.dose_msv),
    ch!("battery", "%", |v| v.battery * 100.0),
    ch!("rwst", "%", |v| v.rwst * 100.0),
];

pub fn smr_channel(name: &str) -> Option<usize> {
    SMR_CHANNELS.iter().position(|c| c.0 == name)
}
