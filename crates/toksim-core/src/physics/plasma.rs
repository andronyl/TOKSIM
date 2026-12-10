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
mod mhd;
mod step;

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
}
