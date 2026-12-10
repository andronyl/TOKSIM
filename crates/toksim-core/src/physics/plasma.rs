//! Core plasma model: 1.5-D transport of n_e, T_e, T_i coupled to 0-D current,
//! species, MHD-event and confinement-regime models.
//!
//! The core diffusivity is normalised so that the conducted-power confinement time
//! follows IPB98(y,2) times the regime/quality factor; profile shape, the edge
//! transport barrier, ELMs, sawteeth, NTMs and pellet/source physics are resolved
//! on the radial grid.

use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

use super::constants::{E_DD_HE3, E_DD_HE3_NEUTRON, E_DD_T, E_DT, E_DT_ALPHA, E_DT_NEUTRON, MEV_J, MU0, NT_TO_MJ};
use super::geometry as geo;
use super::radiation::{self as rad, Species};
use super::reactivity as rx;
use super::scalings as sc;
use super::transport::{FaceProf, NF, NR, Prof, RadialGrid, solve_density, solve_energy};
use crate::Severity;
use crate::config::Config;
use crate::rng::Rng;

pub const RHO_PED: f64 = 0.92;
pub const PED_WIDTH: f64 = 0.06;
pub const CHI_PED: f64 = 0.25;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pellet {
    pub atoms: f64,
    pub tfrac: f64,
    pub speed: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Actuators {
    pub v_loop: f64,
    pub p_nbi: f64,
    pub e_nbi: f64,
    pub p_ec: f64,
    pub rho_ec: f64,
    pub f_ec: f64,
    pub p_ic: f64,
    pub gas: f64,
    pub gas_tfrac: f64,
    pub pellets: Vec<Pellet>,
    pub seed: f64,
    pub seed_species: Species,
    pub pump: f64,
    pub rmp: bool,
    pub b0: f64,
    pub vs_ok: bool,
    pub dms_fire: bool,
    /// Extra impurity influx from in-vessel events (water/air ingress) [1e20 atoms/s, as O]
    pub ingress: f64,
}

impl Default for Actuators {
    fn default() -> Self {
        Self {
            v_loop: 0.0,
            p_nbi: 0.0,
            e_nbi: 1000.0,
            p_ec: 0.0,
            rho_ec: 0.35,
            f_ec: 170.0,
            p_ic: 0.0,
            gas: 0.0,
            gas_tfrac: 0.5,
            pellets: Vec::new(),
            seed: 0.0,
            seed_species: Species::Ne,
            pump: 1.0,
            rmp: false,
            b0: 5.3,
            vs_ok: true,
            dms_fire: false,
            ingress: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    L,
    H,
    Dis,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::L => "L",
            Mode::H => "H",
            Mode::Dis => "DIS",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum PlasmaEventKind {
    LH,
    HL,
    Ntm,
    Lock,
    Disruption,
    RunawayBeam,
    End,
    Sawtooth,
    Elm,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum DisruptionPhase {
    #[default]
    Tq,
    Cq,
    Re,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DisruptionInfo {
    pub cause: String,
    pub t0: f64,
    pub w_tq: f64,
    pub ip0: f64,
    pub tcq: f64,
    pub vde: bool,
    pub mitigated: bool,
    pub re: bool,
    pub i_re: f64,
    pub i_re_peak: f64,
    pub phase: DisruptionPhase,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlasmaEvent {
    pub kind: PlasmaEventKind,
    pub message: String,
    pub severity: Severity,
    pub disruption: Option<DisruptionInfo>,
}

impl PlasmaEvent {
    fn new(kind: PlasmaEventKind, message: String, severity: Severity) -> Self {
        Self { kind, message, severity, disruption: None }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PlasmaOut {
    pub t: f64,
    pub ip: f64,
    pub q95: f64,
    pub q0: f64,
    pub li: f64,
    pub b0: f64,
    pub nbar: f64,
    pub ne0: f64,
    pub fg: f64,
    pub n_gw: f64,
    pub te0: f64,
    pub ti0: f64,
    pub te_avg: f64,
    pub ti_ped: f64,
    pub te_ped: f64,
    pub ne_ped: f64,
    pub n_sep: f64,
    pub w_th: f64,
    pub tau_e: f64,
    pub tau98: f64,
    pub h98: f64,
    pub p_fus: f64,
    pub p_alpha: f64,
    pub p_neut: f64,
    pub p_nbi_abs: f64,
    pub p_ec_abs: f64,
    pub p_ic_abs: f64,
    pub p_ohm: f64,
    pub p_aux_abs: f64,
    pub p_heat: f64,
    pub p_rad: f64,
    pub p_brem: f64,
    pub p_line: f64,
    pub p_sync: f64,
    pub p_sep: f64,
    pub p_lh: f64,
    pub n_min_lh: f64,
    pub mode: Mode,
    pub q_plasma: f64,
    pub beta_t: f64,
    pub beta_p: f64,
    pub beta_n: f64,
    pub v_loop: f64,
    pub r_p: f64,
    pub i_bs: f64,
    pub i_nbcd: f64,
    pub i_eccd: f64,
    pub f_ni: f64,
    pub zeff: f64,
    pub c_he: f64,
    pub c_seed: f64,
    pub c_w: f64,
    pub c_o: f64,
    pub dil: f64,
    pub f_t: f64,
    pub shine: f64,
    pub ec_absorb: f64,
    pub ic_coupling: f64,
    pub rho_nb: f64,
    pub gamma_out: f64,
    pub fuel_in: f64,
    pub s_fus: f64,
    pub n_e_tot: f64,
    pub elm_freq: f64,
    pub elm_dw: f64,
    pub elm_count: u64,
    pub saw_period: f64,
    pub saw_count: u64,
    pub ntm: Option<(u8, u8)>,
    pub ntm_w: f64,
    pub locked: bool,
    pub vs_margin: f64,
    pub kappa_lim: f64,
    pub alpha_ped: f64,
    pub alpha_crit: f64,
    pub rho_q1: f64,
    pub rho_q32: f64,
    pub rho_q21: f64,
    pub lp: f64,
    pub tau_sd: f64,
    pub chi_scale: f64,
    pub zpos: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profiles {
    #[serde(with = "BigArray")]
    pub rho: Prof,
    #[serde(with = "BigArray")]
    pub te: Prof,
    #[serde(with = "BigArray")]
    pub ti: Prof,
    #[serde(with = "BigArray")]
    pub ne: Prof,
    #[serde(with = "BigArray")]
    pub q: Prof,
    #[serde(with = "BigArray")]
    pub p_alpha: Prof,
    #[serde(with = "BigArray")]
    pub p_aux: Prof,
    #[serde(with = "BigArray")]
    pub p_ohm: Prof,
    #[serde(with = "BigArray")]
    pub p_rad: Prof,
    #[serde(with = "BigArray")]
    pub chi_e: Prof,
    #[serde(with = "BigArray")]
    pub chi_i: Prof,
    #[serde(with = "BigArray")]
    pub p_fus: Prof,
}

impl Default for Profiles {
    fn default() -> Self {
        let z = [0.0; NR];
        Self { rho: z, te: z, ti: z, ne: z, q: z, p_alpha: z, p_aux: z, p_ohm: z, p_rad: z, chi_e: z, chi_i: z, p_fus: z }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NtmState {
    pub m: u8,
    pub n: u8,
    pub w: f64,
    pub locked: bool,
    pub lock_t: f64,
    pub onset: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CurrentDrive {
    pub bs: f64,
    pub nb: f64,
    pub ec: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plasma {
    #[serde(skip, default)]
    grid: RadialGrid,
    cfg_alpha_crit: f64,
    cfg_b0: f64,
    cfg_h98: f64,
    cfg_beta_n_limit: f64,
    cfg_ip_max: f64,
    cfg_kappa_max: f64,
    cfg_t_cq_min_ms: f64,
    cfg_lowz: Species,
    cfg_lowz_conc: f64,
    cfg_refl: f64,
    cfg_he_tau_ratio: f64,
    cfg_nbi_max: f64,
    cfg_div_spread: f64,
    pub rng: Rng,
    pub r0: f64,
    pub a: f64,
    pub kappa: f64,
    pub delta: f64,
    pub eps: f64,
    pub vol: f64,
    pub surf: f64,
    pub area: f64,
    pub g1: f64,
    pub kappa_a: f64,
    pub alive: bool,
    #[serde(with = "BigArray")]
    pub te: Prof,
    #[serde(with = "BigArray")]
    pub ti: Prof,
    #[serde(with = "BigArray")]
    pub ne: Prof,
    pub ip: f64,
    pub li: f64,
    pub q0: f64,
    pub f_t: f64,
    pub n_he: f64,
    pub n_seed: f64,
    pub n_w: f64,
    /// oxygen-equivalent impurity inventory from water/air ingress [1e20]
    pub n_o: f64,
    pub seed_species: Species,
    pub mode: Mode,
    pub lh_timer: f64,
    pub chi_scale: f64,
    pub k_cal: f64,
    pub p_loss_sm: f64,
    pub p_alpha_eff: f64,
    pub elm_count: u64,
    pub elm_times: Vec<f64>,
    pub last_elm_dw: f64,
    pub last_elm_hif: f64,
    pub elm_dump_energy: f64,
    pub t: f64,
    pub t_init: f64,
    pub saw_count: u64,
    pub saw_last: f64,
    pub saw_period: f64,
    pub ntm: NtmState,
    pub vde_timer: f64,
    pub fg_timer: f64,
    pub disrupt: Option<DisruptionInfo>,
    pub terminated_reason: String,
    pub cd: CurrentDrive,
    pub out: PlasmaOut,
    pub has_out: bool,
    pub profiles: Profiles,
    pub dms_fired: bool,
    pub gamma_out: f64,
    pub p_net_heat: f64,
    pub p_sep_sm: f64,
    pub p_elm_avg: f64,
    pub w_source: f64,
    pub marfe: bool,
    pub zpos: f64,
    pub saw_crash_energy: f64,
}

fn gauss_raw(rho: &Prof, center: f64, width: f64) -> Prof {
    let mut g = [0.0; NR];
    for i in 0..NR {
        let x = (rho[i] - center) / width;
        g[i] = (-0.5 * x * x).exp();
    }
    g
}

impl Plasma {
    pub fn new(cfg: &Config, seed: u64) -> Self {
        let m = &cfg.machine;
        let grid = RadialGrid::new();
        let vol = geo::plasma_volume(m.r0, m.a, m.kappa, m.delta);
        Self {
            grid,
            cfg_alpha_crit: m.alpha_crit,
            cfg_b0: m.b0,
            cfg_h98: m.h98,
            cfg_beta_n_limit: m.beta_n_limit,
            cfg_ip_max: m.ip_max,
            cfg_kappa_max: m.kappa_max,
            cfg_t_cq_min_ms: m.t_cq_min_ms,
            cfg_lowz: m.lowz_species,
            cfg_lowz_conc: m.lowz_conc,
            cfg_refl: m.wall_reflectivity,
            cfg_he_tau_ratio: cfg.fuelling.he_tau_ratio,
            cfg_nbi_max: cfg.heating.nbi_max,
            cfg_div_spread: cfg.blanket.divertor_spread,
            rng: Rng::new(seed, crate::rng::PLASMA),
            r0: m.r0,
            a: m.a,
            kappa: m.kappa,
            delta: m.delta,
            eps: m.a / m.r0,
            vol,
            surf: geo::plasma_surface(m.r0, m.a, m.kappa),
            area: geo::cross_section_area(m.a, m.kappa),
            g1: geo::grad_rho_sq(m.a, m.kappa),
            kappa_a: vol / (2.0 * std::f64::consts::PI.powi(2) * m.r0 * m.a * m.a),
            alive: false,
            te: [0.01; NR],
            ti: [0.01; NR],
            ne: [0.001; NR],
            ip: 0.0,
            li: 0.7,
            q0: 3.0,
            f_t: 0.5,
            n_he: 0.0,
            n_seed: 0.0,
            n_w: 0.0,
            n_o: 0.0,
            seed_species: Species::Ne,
            mode: Mode::L,
            lh_timer: 0.0,
            chi_scale: 1.0,
            k_cal: 0.25,
            p_loss_sm: 1.0,
            p_alpha_eff: 0.0,
            elm_count: 0,
            elm_times: Vec::new(),
            last_elm_dw: 0.0,
            last_elm_hif: 0.0,
            elm_dump_energy: 0.0,
            t: 0.0,
            t_init: 0.0,
            saw_count: 0,
            saw_last: 0.0,
            saw_period: 0.0,
            ntm: NtmState::default(),
            vde_timer: 0.0,
            fg_timer: 0.0,
            disrupt: None,
            terminated_reason: String::new(),
            cd: CurrentDrive::default(),
            out: PlasmaOut::default(),
            has_out: false,
            profiles: Profiles::default(),
            dms_fired: false,
            gamma_out: 0.0,
            p_net_heat: 0.0,
            p_sep_sm: 0.0,
            p_elm_avg: 0.0,
            w_source: 0.0,
            marfe: false,
            zpos: 0.0,
            saw_crash_energy: 0.0,
        }
    }

    /// Grid is not serialised; call after deserialising.
    pub fn grid(&self) -> &RadialGrid {
        &self.grid
    }

    /// Plasma formed after successful breakdown/burn-through.
    pub fn initiate(&mut self, ip0: f64, ne_avg: f64, _b0: f64, f_t: f64, sp: Species) {
        let r = self.grid.rho;
        self.alive = true;
        self.t_init = self.t;
        self.ip = ip0;
        for i in 0..NR {
            let x = 1.0 - r[i] * r[i];
            self.te[i] = 0.05 + 0.35 * x;
            self.ti[i] = 0.05 + 0.20 * x;
            self.ne[i] = ne_avg * (1.2 - 0.6 * r[i] * r[i]);
        }
        self.li = 0.65;
        self.q0 = 3.0;
        self.f_t = f_t;
        self.seed_species = sp;
        self.mode = Mode::L;
        self.chi_scale = 1.0;
        self.disrupt = None;
    }

    fn q_profile(&self, q95: f64) -> Prof {
        let q0 = self.q0.min(q95 * 0.95);
        let qe = q0 + (q95 - q0) / 0.9025;
        let mut q = [0.0; NR];
        for i in 0..NR {
            q[i] = q0 + (qe - q0) * self.grid.rho[i] * self.grid.rho[i];
        }
        q
    }

    pub fn rho_of_q(&self, qval: f64, q95: f64) -> Option<f64> {
        let q0 = self.q0.min(q95 * 0.95);
        let qe = q0 + (q95 - q0) / 0.9025;
        if qval <= q0 || qval >= qe {
            return None;
        }
        Some(((qval - q0) / (qe - q0)).sqrt())
    }

    fn gauss(&self, center: f64, width: f64) -> Prof {
        let mut g = gauss_raw(&self.grid.rho, center, width);
        let vols = self.grid.volumes(self.vol);
        let s: f64 = (0..NR).map(|i| g[i] * vols[i]).sum::<f64>().max(1e-12);
        for x in &mut g {
            *x /= s;
        }
        g
    }

    fn line_avg(&self, ne: &Prof) -> f64 {
        let mut s = 0.0;
        for i in 0..NR - 1 {
            s += 0.5 * (ne[i] + ne[i + 1]) * self.grid.dr;
        }
        s
    }

    pub fn set_w_source(&mut self, rate: f64) {
        self.w_source = rate;
    }

    pub fn set_marfe(&mut self, on: bool) {
        self.marfe = on;
    }

    // ------------------------------------------------------------------ main step
    pub fn step(&mut self, dt: f64, act: &Actuators) -> Vec<PlasmaEvent> {
        let mut ev = Vec::new();
        self.t += dt;
        if !self.alive {
            return ev;
        }
        if self.disrupt.is_some() {
            self.disruption_step(dt, act, &mut ev);
            return ev;
        }
        let b0 = act.b0.max(0.05);
        let r = self.grid.rho;
        let vols = self.grid.volumes(self.vol);

        // --- composition
        let n_e_tot = self.grid.integrate(&self.ne, self.vol).max(1e-6);
        let mut nete = [0.0; NR];
        for i in 0..NR {
            nete[i] = self.ne[i] * self.te[i];
        }
        let tavg_c = (self.grid.integrate(&nete, self.vol) / n_e_tot).max(0.01);
        let c_he = self.n_he / n_e_tot;
        let c_s = self.n_seed / n_e_tot;
        let c_w = self.n_w / n_e_tot;
        let c_o = self.n_o / n_e_tot;
        let z_s = rad::mean_charge(self.seed_species, tavg_c);
        let z_w = rad::mean_charge(Species::W, tavg_c);
        let z_o = 8.0 * tavg_c / (tavg_c + 0.01);
        let z_lz = self.cfg_lowz.z();
        let c_lz = self.cfg_lowz_conc;
        let dil = (1.0 - 2.0 * c_he - z_s * c_s - z_w * c_w - z_lz * c_lz - z_o * c_o).max(0.05);
        let zeff = dil + 4.0 * c_he + z_s * z_s * c_s + z_w * z_w * c_w + z_lz * z_lz * c_lz + z_o * z_o * c_o;

        let te = self.te;
        let ti = self.ti;
        let ne = self.ne;
        let mut n_fuel = [0.0; NR];
        let mut n_d = [0.0; NR];
        let mut n_t = [0.0; NR];
        for i in 0..NR {
            n_fuel[i] = ne[i] * dil;
            n_d[i] = n_fuel[i] * (1.0 - self.f_t);
            n_t[i] = n_fuel[i] * self.f_t;
        }

        // --- fusion
        let mut rate_dt = [0.0; NR];
        let mut p_fus_d = [0.0; NR];
        let mut p_alpha_d = [0.0; NR];
        let mut p_neut_d = [0.0; NR];
        for i in 0..NR {
            let sv_dt = rx::sigv_dt(ti[i]);
            let sv_ddp = rx::sigv_dd_pt(ti[i]);
            let sv_ddn = rx::sigv_dd_nhe3(ti[i]);
            rate_dt[i] = n_d[i] * n_t[i] * sv_dt * 1.0e40;
            let rate_ddp = 0.5 * n_d[i] * n_d[i] * sv_ddp * 1.0e40;
            let rate_ddn = 0.5 * n_d[i] * n_d[i] * sv_ddn * 1.0e40;
            p_fus_d[i] = (rate_dt[i] * E_DT + rate_ddp * E_DD_T + rate_ddn * E_DD_HE3) * MEV_J * 1e-6;
            p_alpha_d[i] = (rate_dt[i] * E_DT_ALPHA + rate_ddp * E_DD_T + rate_ddn * (E_DD_HE3 - E_DD_HE3_NEUTRON)) * MEV_J * 1e-6;
            p_neut_d[i] = (rate_dt[i] * E_DT_NEUTRON + rate_ddn * E_DD_HE3_NEUTRON) * MEV_J * 1e-6;
        }
        let p_alpha_inst: f64 = (0..NR).map(|i| p_alpha_d[i] * vols[i]).sum();
        let tavg = self.grid.integrate(&nete, self.vol) / self.grid.integrate(&ne, self.vol).max(1e-9);
        let nbar = self.line_avg(&ne);
        let tau_sd = sc::alpha_slowing_time(tavg, nbar);
        self.p_alpha_eff += (p_alpha_inst - self.p_alpha_eff) * (dt / tau_sd.max(dt)).min(1.0);
        let alpha_scale = if p_alpha_inst > 1e-9 { self.p_alpha_eff / p_alpha_inst } else { 0.0 };
        let mut p_alpha_dep = [0.0; NR];
        let mut q_e = [0.0; NR];
        let mut q_i = [0.0; NR];
        for i in 0..NR {
            p_alpha_dep[i] = p_alpha_d[i] * alpha_scale;
            let ec_alpha = sc::critical_energy(te[i], 4.0, self.f_t);
            let fi = sc::stix_ion_fraction(3518.0, ec_alpha);
            q_e[i] += p_alpha_dep[i] * (1.0 - fi);
            q_i[i] += p_alpha_dep[i] * fi;
        }

        // --- NBI
        let lam = 0.15 * (act.e_nbi / 100.0).powf(0.8);
        let shine = if act.p_nbi > 0.0 { (-(nbar.max(1e-3)) * 2.6 * self.a / lam).exp() } else { 0.0 };
        let p_nb_abs = act.p_nbi * (1.0 - shine);
        let rho_nb = (0.95 - 0.5 * lam / (self.a * nbar.max(0.05))).clamp(0.0, 0.85);
        let prof_nb = self.gauss(rho_nb, 0.28);
        let mut q_nb = [0.0; NR];
        for i in 0..NR {
            let ec_b = sc::critical_energy(te[i], 2.0, self.f_t);
            let fi = sc::stix_ion_fraction(act.e_nbi, ec_b);
            q_nb[i] = p_nb_abs * prof_nb[i];
            q_e[i] += q_nb[i] * (1.0 - fi);
            q_i[i] += q_nb[i] * fi;
        }
        // --- ECRH
        let n_cut = (act.f_ec * 1e9).powi(2) / 80.6 / 1e20;
        let rho_ec = act.rho_ec.clamp(0.0, 0.9);
        let ne_dep = self.grid.interp(&ne, rho_ec);
        let mis = (b0 / self.cfg_b0 - 1.0).abs();
        let mut absorb = (1.0 - (mis - 0.15) / 0.15).clamp(0.0, 1.0);
        if ne_dep > n_cut {
            absorb = 0.0;
        } else if ne_dep > 0.85 * n_cut {
            absorb *= (n_cut - ne_dep) / (0.15 * n_cut);
        }
        let p_ec_abs = act.p_ec * absorb;
        let prof_ec = self.gauss(rho_ec, 0.06);
        for i in 0..NR {
            q_e[i] += p_ec_abs * prof_ec[i];
        }
        // --- ICRH
        let n_sep = ne[NR - 1];
        let ic_coup = (0.35 + 0.65 * n_sep / 0.25).clamp(0.35, 1.0);
        let p_ic_abs = act.p_ic * ic_coup;
        let prof_ic = self.gauss(0.12, 0.18);
        for i in 0..NR {
            q_e[i] += 0.4 * p_ic_abs * prof_ic[i];
            q_i[i] += 0.6 * p_ic_abs * prof_ic[i];
        }

        // --- ohmic
        let nu = ((self.li.exp() - 1.65) / 0.89).clamp(0.2, 3.0);
        let mut eta = [0.0; NR];
        let mut da = [0.0; NR];
        let mut jshape = [0.0; NR];
        for i in 0..NR {
            let eps_r = (r[i] * self.eps).max(1e-4);
            let neo = (1.0 - eps_r.sqrt()).powf(-1.5).min(4.0);
            eta[i] = sc::spitzer_resistivity(te[i], zeff, ne[i]) * neo;
            da[i] = 2.0 * self.area * r[i] * self.grid.dr;
            jshape[i] = (1.0 - r[i] * r[i]).max(0.0).powf(nu);
        }
        da[0] = self.area * (0.5 * self.grid.dr).powi(2);
        let i_ni = self.cd.bs + self.cd.nb + self.cd.ec;
        let i_ind = self.ip - i_ni;
        let jnorm: f64 = (0..NR).map(|i| jshape[i] * da[i]).sum::<f64>().max(1e-9);
        let mut p_oh_d = [0.0; NR];
        let mut p_ohm = 0.0;
        let mut g_cond = 0.0;
        for i in 0..NR {
            let j = i_ind * 1e6 * jshape[i] / jnorm;
            p_oh_d[i] = eta[i] * j * j * 1e-6;
            p_ohm += p_oh_d[i] * vols[i];
            g_cond += da[i] / eta[i];
            q_e[i] += p_oh_d[i];
        }
        let v_res = if i_ind.abs() > 1e-3 { p_ohm * 1e6 / (i_ind * 1e6) } else { 0.0 };
        let r_p = 2.0 * std::f64::consts::PI * self.r0 / g_cond;

        // --- radiation
        let mut p_brem = [0.0; NR];
        let mut p_line = [0.0; NR];
        let mut p_sync = [0.0; NR];
        rad::synchrotron_into(&ne, &te, b0, self.a, self.cfg_refl, &mut p_sync);
        let mut p_rad_d = [0.0; NR];
        let mut k_rad = [0.0; NR];
        for i in 0..NR {
            p_brem[i] = rad::bremsstrahlung(ne[i], te[i], zeff);
            p_line[i] = rad::line_radiation(ne[i], c_s, self.seed_species, te[i], 0.05)
                + rad::line_radiation(ne[i], c_w, Species::W, te[i], 0.05)
                + rad::line_radiation(ne[i], c_lz, self.cfg_lowz, te[i], 0.05)
                + rad::line_radiation(ne[i], c_he, Species::He, te[i], 0.05)
                + rad::line_radiation(ne[i], c_o, Species::N, te[i], 0.05) * 1.4;
            p_rad_d[i] = p_brem[i] + p_line[i] + p_sync[i];
            k_rad[i] = p_rad_d[i] / te[i].max(1e-3);
        }

        // --- equipartition
        let m_i = 2.014 * (1.0 - self.f_t) + 3.016 * self.f_t;
        let mut k_ei = [0.0; NR];
        for i in 0..NR {
            let lnl = sc::coulomb_log(ne[i], te[i]);
            k_ei[i] = 0.2403 * ne[i] * ne[i] * lnl / (m_i * te[i].max(0.01).powf(1.5)) * dil;
        }

        // --- transport coefficients
        let q95 = geo::q95(self.r0, self.a, self.kappa, self.delta, b0, self.ip);
        let p_heat = p_alpha_inst * alpha_scale + p_nb_abs + p_ec_abs + p_ic_abs + p_ohm;
        let p_rad_core: f64 = (0..NR).map(|i| p_rad_d[i] * vols[i]).sum();
        let p_loss = p_heat.max(0.05);
        self.p_loss_sm += (p_loss - self.p_loss_sm) * (dt / 0.2).min(1.0);
        let tau98 = sc::tau_ipb98y2(self.ip, b0, self.p_loss_sm, nbar * 10.0, m_i, self.r0, self.eps, self.kappa_a);
        let fg = nbar / geo::greenwald_density(self.ip, self.a).max(1e-6);
        let mut h = if self.mode == Mode::H { self.cfg_h98 } else { 0.5 };
        if fg > 0.9 {
            h *= (1.0 - 1.5 * (fg - 0.9)).max(0.35);
        }
        let ntm_deg = 1.0 + (if self.ntm.n == 1 { 2.5 } else { 1.6 }) * self.ntm.w / self.a;
        if act.rmp && self.mode == Mode::H {
            h *= 0.95;
        }
        let tau_target = h * tau98 / ntm_deg;
        let mut wsum = 0.0;
        for i in 0..NR {
            wsum += (ne[i] * te[i] + n_fuel[i] * ti[i] + c_he * ne[i] * ti[i]) * vols[i];
        }
        let w_th = 1.5 * NT_TO_MJ * wsum;
        self.chi_scale = (self.k_cal * self.a * self.a * self.kappa_a / tau_target.max(1e-3)).clamp(0.01, 500.0);
        let mut chi_e = [0.0; NR];
        let mut chi_i = [0.0; NR];
        for i in 0..NR {
            chi_e[i] = self.chi_scale * (0.4 + 1.8 * r[i] * r[i]);
            if self.mode == Mode::H && r[i] >= RHO_PED - 1e-9 {
                chi_e[i] = CHI_PED;
            }
            chi_i[i] = chi_e[i] + 0.05;
        }
        let chi_e_f = self.grid.face_avg(&chi_e);
        let chi_i_f = self.grid.face_avg(&chi_i);
        let mut d_f: FaceProf = [0.0; NF];
        for i in 0..NF {
            d_f[i] = 0.3 * chi_e_f[i];
            if self.mode == Mode::H && self.grid.rho_f[i] >= RHO_PED {
                d_f[i] = 0.03;
            }
        }

        // --- particle sources
        let mut src = [0.0; NR];
        let eta_gas = if self.mode == Mode::H { 0.1 } else { 0.3 };
        let gas_prof = self.gauss(0.97, 0.03);
        let recyc = (1.0 - 0.06 * act.pump).clamp(0.80, 0.995);
        for i in 0..NR {
            src[i] += act.gas * eta_gas * gas_prof[i];
            src[i] += recyc * self.gamma_out.max(0.0) * gas_prof[i];
            if act.p_nbi > 0.0 {
                src[i] += p_nb_abs / (act.e_nbi * 1.602e-16 * 1e20 / 1e6) * prof_nb[i];
            }
        }
        let mut fuel_in = act.gas * eta_gas;
        let mut tfrac_in = act.gas_tfrac * fuel_in;
        let te_ped_probe = te[(0.85 * NR as f64) as usize];
        for pel in &act.pellets {
            let depth = (0.06 + 0.12 * (pel.speed / 300.0).powf(0.6) / (1.0 + 0.15 * te_ped_probe)).clamp(0.04, 0.5);
            let prof = self.gauss(1.0 - depth, 0.05);
            for i in 0..NR {
                let n_new_p = self.ne[i] + 0.9 * pel.atoms * prof[i];
                self.te[i] = self.te[i] * self.ne[i] / n_new_p;
                self.ti[i] = self.ti[i] * self.ne[i] / n_new_p;
                self.ne[i] = n_new_p;
            }
            fuel_in += 0.9 * pel.atoms / dt;
            tfrac_in += 0.9 * pel.atoms * pel.tfrac / dt;
            if self.mode == Mode::H && self.alpha_ped(b0, q95) > 0.55 * self.alpha_crit(act.rmp, q95) {
                self.elm(true, &mut ev);
            }
        }
        let src_t = if fuel_in > 1e-9 { tfrac_in / fuel_in } else { self.f_t };
        let ne = self.ne;
        let te_p = self.te;
        let ti_p = self.ti;

        // --- density
        let f_sep = if self.mode == Mode::H { 0.4 } else { 0.3 };
        let n_edge = (f_sep * nbar).max(0.005);
        let (ne_new, gamma_out) = solve_density(&self.grid, self.vol, self.g1, &ne, &d_f, 1.0, &src, n_edge, dt);
        self.gamma_out = gamma_out;

        // --- temperatures
        let t_edge = if self.mode == Mode::H { 0.1 } else { 0.06 };
        let mut q_e_tot = [0.0; NR];
        let mut k_e = [0.0; NR];
        for i in 0..NR {
            q_e_tot[i] = q_e[i] + k_ei[i] * ti_p[i];
            k_e[i] = k_ei[i] + k_rad[i];
        }
        let (mut te_new, p_e_edge) = solve_energy(&self.grid, self.vol, self.g1, &ne, &ne_new, &te_p, &chi_e_f, &q_e_tot, &k_e, t_edge, dt, NT_TO_MJ);
        let mut ni_old = [0.0; NR];
        let mut ni_new = [0.0; NR];
        let mut q_i_tot = [0.0; NR];
        for i in 0..NR {
            te_new[i] = te_new[i].max(0.005);
            ni_old[i] = ne[i] * dil;
            ni_new[i] = ne_new[i] * dil;
            q_i_tot[i] = q_i[i] + k_ei[i] * te_new[i];
        }
        let (mut ti_new, p_i_edge) = solve_energy(&self.grid, self.vol, self.g1, &ni_old, &ni_new, &ti_p, &chi_i_f, &q_i_tot, &k_ei, t_edge, dt, NT_TO_MJ);
        for x in &mut ti_new {
            *x = x.max(0.005);
        }
        self.te = te_new;
        self.ti = ti_new;
        self.ne = ne_new;
        let p_cond = (p_e_edge + p_i_edge).max(1e-3);

        // --- confinement normalisation
        self.p_elm_avg *= (-dt / 1.0).exp();
        let tau_cond = w_th / (p_cond + self.p_elm_avg + p_rad_core).max(1e-3);
        let relax = (dt / (4.0 * tau_target).max(2.0)).min(1.0);
        let ratio = (tau_cond / tau_target.max(1e-4)).clamp(0.5, 2.0);
        self.k_cal = (self.k_cal * ratio.powf(relax)).clamp(0.02, 3.0);

        // --- species
        let s_fus: f64 = (0..NR).map(|i| rate_dt[i] * vols[i]).sum::<f64>() / 1e20;
        let tau_e = tau_cond.max(0.01);
        let elm_free = self.mode == Mode::H && self.elm_times.last().is_none_or(|&t| self.t - t > 3.0);
        let pump = act.pump.max(0.02);
        let tau_he = self.cfg_he_tau_ratio * tau_e / pump;
        self.n_he += dt * (s_fus - self.n_he / tau_he.max(0.05));
        let tau_imp = 2.0 * tau_e * if elm_free { 4.0 } else { 1.0 };
        let leak = match self.seed_species {
            Species::N => 0.02,
            Species::Ne => 0.05,
            Species::Ar => 0.15,
            Species::Kr => 0.25,
            _ => 0.05,
        };
        self.n_seed = (self.n_seed + dt * (leak * act.seed - self.n_seed / tau_imp.max(0.05))).max(0.0);
        self.n_w = (self.n_w + dt * (self.w_source - self.n_w / tau_imp.max(0.05))).max(0.0);
        self.n_o = (self.n_o + dt * (0.3 * act.ingress - self.n_o / tau_imp.max(0.05))).max(0.0);
        let n_fuel_tot = n_e_tot * dil;
        let mix = fuel_in / n_fuel_tot.max(1e-6) + 1.0 / (3.0 * tau_e * 4.0).max(0.1);
        if fuel_in > 1e-9 {
            self.f_t += (src_t - self.f_t) * (dt * mix).min(1.0);
        }
        self.f_t = self.f_t.clamp(0.0, 1.0);

        // --- current
        let bp = geo::poloidal_field(self.ip, self.a, self.kappa);
        let p_avg = (2.0 / 3.0) * w_th * 1e6 / self.vol;
        let beta_p = 2.0 * MU0 * p_avg / (bp * bp).max(1e-9);
        let beta_t = 2.0 * MU0 * p_avg / (b0 * b0);
        let beta_n = beta_t * 100.0 * self.a * b0 / self.ip.max(1e-3);
        let c_bs = if self.mode == Mode::H { 0.6 } else { 0.4 };
        self.cd.bs = (c_bs * self.eps.sqrt() * beta_p).clamp(0.0, 0.9) * self.ip;
        let tavg_e = tavg.max(0.1);
        let g_nb = 0.30 * (act.e_nbi / 1000.0).powf(0.5).min(1.0) * (tavg_e / 10.0).powf(0.6).min(2.0);
        self.cd.nb = g_nb * p_nb_abs / (nbar * self.r0).max(1e-3);
        let te_ec = self.grid.interp(&self.te, rho_ec);
        let g_ec = 0.25 * te_ec / (10.0 + te_ec) * (1.0 - 0.6 * rho_ec);
        self.cd.ec = g_ec * p_ec_abs / (nbar * self.r0).max(1e-3);
        let lp = geo::plasma_inductance(self.r0, self.a, self.kappa, self.li);
        let dip = (act.v_loop - v_res) / lp * 1e-6 * dt;
        let ip_rate = dip / dt;
        self.ip = (self.ip + dip).max(0.0);
        let tau_r = (1.5 * self.a * self.a * (tavg_e / 3.0).powf(1.5)).clamp(0.5, 60.0);
        let f_bs = self.cd.bs / self.ip.max(1e-3);
        let li_target = (1.0 - 0.45 * f_bs - 0.25 * (ip_rate * tau_r / self.ip.max(0.3)).clamp(-2.0, 1.0)).clamp(0.5, 1.5);
        self.li += (li_target - self.li) * (dt / tau_r).min(1.0);
        let q0_eq = q95 * 0.24 / self.li.powf(1.2);
        self.q0 += (q0_eq - self.q0) * (dt / tau_r).min(1.0);

        // --- MHD events
        let mut beta_alpha = 0.0;
        if self.p_alpha_eff > 0.0 {
            beta_alpha = 2.0 * MU0 * (0.5 * self.p_alpha_eff * tau_sd / 3.0) * 1e6 / self.vol / (b0 * b0);
        }
        let mut q_crit = 1.0 - (60.0 * beta_alpha).min(0.08);
        let rho_q1 = self.rho_of_q(1.0, q95);
        if let Some(rq) = rho_q1
            && p_ec_abs > 2.0
            && (rho_ec - rq).abs() < 0.06
        {
            q_crit = q_crit.max(0.985);
        }
        if self.q0 < q_crit && q95 > 1.5 {
            self.sawtooth(q95, beta_n, &mut ev);
        }
        if self.mode == Mode::H && self.alpha_ped(b0, q95) > self.alpha_crit(act.rmp, q95) {
            self.elm(act.rmp, &mut ev);
        }
        self.ntm_step(dt, beta_n, q95, act, p_ec_abs, rho_ec, &mut ev);

        // --- confinement regime
        let (p_lh, n_min) = sc::p_lh_martin08(nbar, b0, self.surf, m_i, self.ip, self.a, self.r0);
        let p_sep = p_cond;
        self.p_sep_sm += (p_sep - self.p_sep_sm) * (dt / 0.3).min(1.0);
        let p_net = p_heat - p_rad_core;
        self.p_net_heat += (p_net - self.p_net_heat) * (dt / 1.0).min(1.0);
        if self.mode == Mode::L {
            if self.p_sep_sm > p_lh && !self.marfe {
                self.lh_timer += dt;
                if self.lh_timer > 0.3 {
                    self.mode = Mode::H;
                    self.lh_timer = 0.0;
                    ev.push(PlasmaEvent::new(
                        PlasmaEventKind::LH,
                        format!("L-H transition  P_sep={:.1} MW  P_LH={:.1} MW", self.p_sep_sm, p_lh),
                        Severity::Info,
                    ));
                }
            } else {
                self.lh_timer = 0.0;
            }
        } else if self.p_net_heat < 0.75 * p_lh || self.marfe {
            self.lh_timer += dt;
            if self.lh_timer > 1.0 {
                self.mode = Mode::L;
                self.lh_timer = 0.0;
                ev.push(PlasmaEvent::new(
                    PlasmaEventKind::HL,
                    format!("H-L back-transition  P_loss={:.1} MW  P_LH={:.1} MW", self.p_net_heat, p_lh),
                    Severity::Warn,
                ));
            }
        } else {
            self.lh_timer = 0.0;
        }

        // --- disruption triggers
        if fg > 1.1 {
            self.fg_timer += dt;
        } else {
            self.fg_timer = (self.fg_timer - dt).max(0.0);
        }
        if self.fg_timer > 0.4 && self.ip > 0.25 * self.cfg_ip_max {
            self.trigger_disruption("density limit (MARFE / radiative collapse)", &mut ev, false, false);
        } else if q95 < 2.0 && self.ip > 0.5 {
            self.trigger_disruption(&format!("low-q kink (q95={q95:.2})"), &mut ev, false, false);
        } else if beta_n > self.cfg_beta_n_limit && self.ip > 0.5 {
            self.trigger_disruption(&format!("ideal MHD beta limit (beta_N={beta_n:.2})"), &mut ev, false, false);
        } else if self.ntm.locked && self.t - self.ntm.lock_t > 1.2 {
            self.trigger_disruption("locked mode", &mut ev, false, false);
        } else if tavg < 0.15 && self.ip > 1.0 && self.t - self.t_init > 3.0 && p_rad_core > 0.9 * p_heat {
            self.trigger_disruption("radiative collapse", &mut ev, false, false);
        } else if c_o > 0.03 && self.ip > 0.5 {
            self.trigger_disruption("impurity influx (in-vessel ingress)", &mut ev, false, false);
        }
        let kappa_lim = self.cfg_kappa_max - 0.6 * (self.li - 0.85);
        let vs_margin = kappa_lim - self.kappa;
        if vs_margin < 0.0 || !act.vs_ok {
            self.vde_timer += dt;
            self.zpos += dt * (if act.vs_ok { 0.05 } else { 0.6 }) * self.a;
            let lim = if act.vs_ok { 0.6 } else { 0.15 };
            if self.vde_timer > lim {
                self.trigger_disruption("vertical displacement event", &mut ev, true, false);
            }
        } else {
            self.vde_timer = 0.0;
            self.zpos *= (-dt / 0.05).exp();
        }
        if self.ip < 0.05 && self.disrupt.is_none() {
            self.alive = false;
            self.terminated_reason = "current ramp-down complete".into();
            ev.push(PlasmaEvent::new(PlasmaEventKind::End, "plasma terminated: current ramp-down complete".into(), Severity::Info));
        }
        if act.dms_fire && self.disrupt.is_none() {
            self.dms_fired = true;
            self.trigger_disruption("DMS triggered shutdown", &mut ev, false, true);
        }

        // --- outputs
        let p_fus: f64 = (0..NR).map(|i| p_fus_d[i] * vols[i]).sum();
        let p_neut: f64 = (0..NR).map(|i| p_neut_d[i] * vols[i]).sum();
        let p_aux_abs = p_nb_abs + p_ec_abs + p_ic_abs;
        let g = &self.grid;
        let w_keep = self.out.w_th;
        self.out = PlasmaOut {
            t: self.t,
            ip: self.ip,
            q95,
            q0: self.q0,
            li: self.li,
            b0,
            nbar,
            ne0: self.ne[0],
            fg,
            n_gw: geo::greenwald_density(self.ip, self.a),
            te0: self.te[0],
            ti0: self.ti[0],
            te_avg: tavg,
            ti_ped: g.interp(&self.ti, RHO_PED),
            te_ped: g.interp(&self.te, RHO_PED),
            ne_ped: g.interp(&self.ne, RHO_PED),
            n_sep: self.ne[NR - 1],
            w_th,
            tau_e: tau_cond,
            tau98,
            h98: tau_cond / tau98.max(1e-6),
            p_fus,
            p_alpha: self.p_alpha_eff,
            p_neut,
            p_nbi_abs: p_nb_abs,
            p_ec_abs,
            p_ic_abs,
            p_ohm,
            p_aux_abs,
            p_heat,
            p_rad: p_rad_core,
            p_brem: (0..NR).map(|i| p_brem[i] * vols[i]).sum(),
            p_line: (0..NR).map(|i| p_line[i] * vols[i]).sum(),
            p_sync: (0..NR).map(|i| p_sync[i] * vols[i]).sum(),
            p_sep,
            p_lh,
            n_min_lh: n_min,
            mode: self.mode,
            q_plasma: p_fus / (p_aux_abs + p_ohm).max(1e-3),
            beta_t: beta_t * 100.0,
            beta_p,
            beta_n,
            v_loop: v_res,
            r_p,
            i_bs: self.cd.bs,
            i_nbcd: self.cd.nb,
            i_eccd: self.cd.ec,
            f_ni: ((self.cd.bs + self.cd.nb + self.cd.ec) / self.ip.max(1e-3)).min(1.0),
            zeff,
            c_he,
            c_seed: c_s,
            c_w,
            c_o,
            dil,
            f_t: self.f_t,
            shine,
            ec_absorb: absorb,
            ic_coupling: ic_coup,
            rho_nb,
            gamma_out,
            fuel_in,
            s_fus,
            n_e_tot,
            elm_freq: self.elm_freq(),
            elm_dw: self.last_elm_dw,
            elm_count: self.elm_count,
            saw_period: self.saw_period,
            saw_count: self.saw_count,
            ntm: if self.ntm.m > 0 { Some((self.ntm.m, self.ntm.n)) } else { None },
            ntm_w: self.ntm.w,
            locked: self.ntm.locked,
            vs_margin,
            kappa_lim,
            alpha_ped: self.alpha_ped(b0, q95),
            alpha_crit: self.alpha_crit(act.rmp, q95),
            rho_q1: rho_q1.unwrap_or(0.0),
            rho_q32: self.rho_of_q(1.5, q95).unwrap_or(0.0),
            rho_q21: self.rho_of_q(2.0, q95).unwrap_or(0.0),
            lp,
            tau_sd,
            chi_scale: self.chi_scale,
            zpos: self.zpos,
        };
        let _ = w_keep;
        self.has_out = true;
        let mut p_aux_prof = [0.0; NR];
        for i in 0..NR {
            p_aux_prof[i] = q_nb[i] + p_ec_abs * prof_ec[i] + p_ic_abs * prof_ic[i];
        }
        self.profiles = Profiles {
            rho: r,
            te: self.te,
            ti: self.ti,
            ne: self.ne,
            q: self.q_profile(q95),
            p_alpha: p_alpha_dep,
            p_aux: p_aux_prof,
            p_ohm: p_oh_d,
            p_rad: p_rad_d,
            chi_e,
            chi_i,
            p_fus: p_fus_d,
        };
        ev
    }

    // ------------------------------------------------------------------ sub-models
    pub fn alpha_ped(&self, b0: f64, q95: f64) -> f64 {
        let i0 = self.grid.rho.iter().position(|&x| x >= RHO_PED - PED_WIDTH).unwrap_or(NR - 2);
        let p = |i: usize| 2.0 * NT_TO_MJ * 1e6 * self.ne[i] * 0.5 * (self.te[i] + self.ti[i]);
        let dpdr = (p(i0) - p(NR - 1)) / ((1.0 - self.grid.rho[i0]) * self.a);
        2.0 * MU0 * q95 * q95 * self.r0 / (b0 * b0) * dpdr
    }

    pub fn alpha_crit(&self, rmp: bool, q95: f64) -> f64 {
        let shape = 0.5 * (1.0 + self.kappa * self.kappa * (1.0 + 5.0 * self.delta * self.delta));
        let shear = (q95 / 3.2).max(1.0).powf(1.5);
        self.cfg_alpha_crit * shape * shear * if rmp { 0.85 } else { 1.0 }
    }

    fn elm(&mut self, mitigated: bool, ev: &mut Vec<PlasmaEvent>) {
        let frac = if mitigated { 0.03 } else { 0.10 + 0.04 * self.rng.random() };
        let vols = self.grid.volumes(self.vol);
        let mut w_before = 0.0;
        let mut w_after = 0.0;
        for i in 0..NR {
            w_before += self.ne[i] * (self.te[i] + self.ti[i]) * vols[i];
            let w = ((self.grid.rho[i] - (RHO_PED - 2.0 * PED_WIDTH)) / (2.0 * PED_WIDTH + 1.0 - RHO_PED)).clamp(0.0, 1.0);
            let f = 1.0 - frac * 2.5 * w;
            self.te[i] *= f;
            self.ti[i] *= f;
            self.ne[i] *= 1.0 - 0.2 * frac * 2.5 * w;
            w_after += self.ne[i] * (self.te[i] + self.ti[i]) * vols[i];
        }
        self.n_w *= 0.97;
        self.n_seed *= 0.99;
        let dw = (1.5 * NT_TO_MJ * (w_before - w_after)).max(0.0);
        self.elm_count += 1;
        self.elm_times.push(self.t);
        if self.elm_times.len() > 64 {
            let k = self.elm_times.len() - 64;
            self.elm_times.drain(..k);
        }
        self.last_elm_dw = dw;
        self.elm_dump_energy += dw;
        self.p_elm_avg += dw;
        let lam = sc::eich_lambda_q(geo::poloidal_field(self.ip, self.a, self.kappa));
        let a_elm = 2.0 * std::f64::consts::PI * self.r0 * lam * self.cfg_div_spread * 4.0;
        self.last_elm_hif = 0.5 * dw / a_elm / (0.4e-3f64).sqrt();
        ev.push(PlasmaEvent::new(PlasmaEventKind::Elm, String::new(), Severity::Info));
    }

    fn elm_freq(&self) -> f64 {
        let ts: Vec<f64> = self.elm_times.iter().copied().filter(|&t| self.t - t < 2.0).collect();
        if ts.len() < 2 {
            return 0.0;
        }
        (ts.len() - 1) as f64 / (ts[ts.len() - 1] - ts[0]).max(1e-3)
    }

    fn flatten(&self, f: &Prof, rmix: f64) -> Prof {
        let vols = self.grid.volumes(self.vol);
        let mut cnt = 0;
        let mut s = 0.0;
        let mut v = 0.0;
        for i in 0..NR {
            if self.grid.rho[i] <= rmix {
                cnt += 1;
                s += f[i] * vols[i];
                v += vols[i];
            }
        }
        if cnt < 2 {
            return *f;
        }
        let avg = s / v;
        let mut g = *f;
        for i in 0..NR {
            if self.grid.rho[i] <= rmix {
                g[i] = avg;
            }
        }
        g
    }

    fn sawtooth(&mut self, q95: f64, beta_n: f64, ev: &mut Vec<PlasmaEvent>) {
        let rq1 = self.rho_of_q(1.0, q95).unwrap_or(0.3);
        let rmix = (1.4 * rq1).min(0.6);
        let nflat = self.flatten(&self.ne, rmix);
        let mut pe = [0.0; NR];
        let mut pi = [0.0; NR];
        for i in 0..NR {
            pe[i] = self.te[i] * self.ne[i];
            pi[i] = self.ti[i] * self.ne[i];
        }
        let te0_before = self.te[0];
        let pe = self.flatten(&pe, rmix);
        let pi = self.flatten(&pi, rmix);
        for i in 0..NR {
            self.te[i] = pe[i] / nflat[i];
            self.ti[i] = pi[i] / nflat[i];
        }
        self.ne = nflat;
        self.saw_crash_energy = (te0_before - self.te[0]).max(0.0);
        if self.saw_last > 0.0 {
            self.saw_period = self.t - self.saw_last;
        }
        self.saw_last = self.t;
        self.saw_count += 1;
        self.q0 = 1.03;
        ev.push(PlasmaEvent::new(PlasmaEventKind::Sawtooth, String::new(), Severity::Info));
        if self.ntm.m == 0 {
            let p = ((beta_n - 1.9) / 1.2).clamp(0.0, 0.85) * (self.saw_period.max(0.0) / 8.0).sqrt().min(1.0);
            if self.rng.random() < p {
                if beta_n > 2.4 && self.rng.random() < 0.4 {
                    self.start_ntm(2, 1, ev);
                } else {
                    self.start_ntm(3, 2, ev);
                }
            }
        }
    }

    fn start_ntm(&mut self, m: u8, n: u8, ev: &mut Vec<PlasmaEvent>) {
        self.ntm = NtmState { m, n, w: 0.01 * self.a, locked: false, lock_t: self.ntm.lock_t, onset: self.t };
        ev.push(PlasmaEvent::new(PlasmaEventKind::Ntm, format!("{m}/{n} neoclassical tearing mode onset"), Severity::Warn));
    }

    #[allow(clippy::too_many_arguments)]
    fn ntm_step(&mut self, dt: f64, beta_n: f64, q95: f64, act: &Actuators, p_ec_abs: f64, rho_ec: f64, ev: &mut Vec<PlasmaEvent>) {
        if self.ntm.m == 0 {
            return;
        }
        let q_res = f64::from(self.ntm.m) / f64::from(self.ntm.n);
        let rho_s = self.rho_of_q(q_res, q95);
        let n1 = self.ntm.n == 1;
        let beta_marg = if self.ntm.n == 2 { 1.4 } else { 1.1 };
        let w_sat = 0.12 * self.a * ((beta_n - beta_marg) / beta_n.max(0.1)).max(0.0) * if n1 { 1.5 } else { 1.0 };
        let mut stab = 0.0;
        if let Some(rs) = rho_s
            && p_ec_abs > 0.0
        {
            let align = (-((rho_ec - rs) / 0.04).powi(2)).exp();
            stab = p_ec_abs * align / (6.0 * (self.r0 / 6.2) * if n1 { 1.5 } else { 1.0 });
        }
        let tau_w = 1.0 + 0.5 * self.a;
        let dw = ((w_sat - self.ntm.w) - stab * 0.12 * self.a) / tau_w * dt;
        self.ntm.w = (self.ntm.w + dw).max(0.0);
        if self.ntm.w < 0.004 * self.a && self.t - self.ntm.onset > 0.5 {
            ev.push(PlasmaEvent::new(PlasmaEventKind::Ntm, format!("{}/{} NTM stabilised", self.ntm.m, self.ntm.n), Severity::Info));
            self.ntm.m = 0;
            self.ntm.n = 0;
            self.ntm.w = 0.0;
            self.ntm.locked = false;
            return;
        }
        if n1 && !self.ntm.locked {
            let torque_ok = act.p_nbi > 0.25 * self.cfg_nbi_max && act.p_nbi > 5.0;
            if self.ntm.w > 0.07 * self.a && !torque_ok {
                self.ntm.locked = true;
                self.ntm.lock_t = self.t;
                ev.push(PlasmaEvent::new(PlasmaEventKind::Lock, "2/1 mode locked to wall (rotation lost)".into(), Severity::Alarm));
            }
        }
    }

    pub fn trigger_disruption(&mut self, cause: &str, ev: &mut Vec<PlasmaEvent>, vde: bool, mitigated: bool) {
        if self.disrupt.is_some() {
            return;
        }
        let w = if self.has_out { self.out.w_th } else { 0.0 };
        let mitigated = mitigated || self.dms_fired;
        let ip0 = self.ip;
        let p_re = if mitigated { 0.0 } else { 1.0 - (-(ip0 / 6.0).powi(2)).exp() };
        let re = self.rng.random() < p_re;
        let tcq = self.cfg_t_cq_min_ms
            * 1e-3
            * if mitigated {
                1.4
            } else if vde {
                0.7
            } else {
                1.0
            };
        let d = DisruptionInfo {
            cause: cause.to_string(),
            t0: self.t,
            w_tq: w,
            ip0,
            tcq,
            vde,
            mitigated,
            re,
            i_re: 0.0,
            i_re_peak: 0.0,
            phase: DisruptionPhase::Tq,
        };
        let msg = format!("DISRUPTION: {cause}  (Ip={ip0:.2} MA, W={w:.0} MJ, {})", if mitigated { "mitigated" } else { "UNMITIGATED" });
        ev.push(PlasmaEvent { kind: PlasmaEventKind::Disruption, message: msg, severity: Severity::Alarm, disruption: Some(d.clone()) });
        self.disrupt = Some(d);
    }

    fn disruption_step(&mut self, dt: f64, act: &Actuators, ev: &mut Vec<PlasmaEvent>) {
        let mut end = false;
        {
            let t = self.t;
            let Some(d) = self.disrupt.as_mut() else {
                return;
            };
            if d.phase == DisruptionPhase::Tq {
                self.te = [0.008; NR];
                self.ti = [0.008; NR];
                d.phase = DisruptionPhase::Cq;
                if act.dms_fire && !d.mitigated {
                    d.mitigated = true;
                }
            }
            if d.phase == DisruptionPhase::Cq {
                self.ip *= (-dt / d.tcq).exp();
                if d.re && d.i_re == 0.0 && self.ip < 0.6 * d.ip0 {
                    d.i_re = 0.55 * d.ip0;
                    d.i_re_peak = d.i_re;
                    d.phase = DisruptionPhase::Re;
                    ev.push(PlasmaEvent::new(PlasmaEventKind::RunawayBeam, format!("runaway electron beam formed  I_RE={:.1} MA", d.i_re), Severity::Alarm));
                } else if self.ip < 0.02 {
                    end = true;
                }
            } else if d.phase == DisruptionPhase::Re {
                self.ip = d.i_re;
                d.i_re *= (-dt / 0.35).exp();
                if t - d.t0 > 0.6 || d.i_re < 0.05 {
                    end = true;
                }
            }
            if d.vde {
                self.zpos += dt * 2.0 * self.a;
            }
        }
        if end {
            self.end_disruption(ev);
        }
        let o = &mut self.out;
        o.ip = self.ip;
        o.w_th = 0.0;
        o.p_fus = 0.0;
        o.p_alpha = 0.0;
        o.p_neut = 0.0;
        o.te0 = 0.008;
        o.ti0 = 0.008;
        o.mode = Mode::Dis;
        o.p_heat = 0.0;
        o.p_rad = 0.0;
        o.p_sep = 0.0;
        o.beta_n = 0.0;
        o.q_plasma = 0.0;
        o.zpos = self.zpos;
    }

    fn end_disruption(&mut self, ev: &mut Vec<PlasmaEvent>) {
        self.alive = false;
        let d = self.disrupt.clone().unwrap_or_default();
        self.terminated_reason = format!("disruption: {}", d.cause);
        self.ip = 0.0;
        self.ne = [0.001; NR];
        ev.push(PlasmaEvent { kind: PlasmaEventKind::End, message: "plasma current quench complete".into(), severity: Severity::Warn, disruption: Some(d) });
    }
}
