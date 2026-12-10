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

/// Normalised radius of the pedestal top.
pub const RHO_PED: f64 = 0.92;
/// Pedestal width in normalised radius.
pub const PED_WIDTH: f64 = 0.06;
/// Heat diffusivity inside the H-mode pedestal \[m^2/s\].
pub const CHI_PED: f64 = 0.25;

/// A fuel pellet on its way into the plasma.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pellet {
    /// Atoms \[1e20\].
    pub atoms: f64,
    /// Tritium fraction.
    pub tfrac: f64,
    /// Speed.
    pub speed: f64,
}

/// Everything the plant does to the plasma in one step.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Actuators {
    /// Loop voltage.
    pub v_loop: f64,
    /// NBI power.
    pub p_nbi: f64,
    /// NBI energy.
    pub e_nbi: f64,
    /// Electron cyclotron power.
    pub p_ec: f64,
    /// Electron cyclotron radius.
    pub rho_ec: f64,
    /// Electron cyclotron fraction.
    pub f_ec: f64,
    /// Ion cyclotron power.
    pub p_ic: f64,
    /// Gas.
    pub gas: f64,
    /// Gas tritium fraction.
    pub gas_tfrac: f64,
    /// Pellets.
    pub pellets: Vec<Pellet>,
    /// Random seed.
    pub seed: f64,
    /// Seed species.
    pub seed_species: Species,
    /// Pump.
    pub pump: f64,
    /// Whether RMP coils on.
    pub rmp: bool,
    /// Toroidal field on axis \[T\].
    pub b0: f64,
    /// Whether vertical stability is healthy.
    pub vs_ok: bool,
    /// Whether disruption mitigation fire.
    pub dms_fire: bool,
    /// Extra impurity influx from in-vessel events (water/air ingress) \[1e20 atoms/s, as O\]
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

/// Plasma confinement mode.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Mode {
    /// Low confinement (L-mode).
    #[default]
    L,
    /// High confinement (H-mode).
    H,
    /// Disrupting.
    Dis,
}

impl Mode {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Mode::L => "L",
            Mode::H => "H",
            Mode::Dis => "DIS",
        }
    }
}

/// Kinds of plasma events.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum PlasmaEventKind {
    /// L-H transition.
    LH,
    /// H-L back-transition.
    HL,
    /// A neoclassical tearing mode started.
    Ntm,
    /// A tearing mode locked.
    Lock,
    /// A disruption.
    Disruption,
    /// A runaway electron beam formed.
    RunawayBeam,
    /// The plasma ended.
    End,
    /// A sawtooth crash.
    Sawtooth,
    /// An edge-localised mode.
    Elm,
}

/// Phase of a disruption: thermal quench, current quench, runaway beam.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum DisruptionPhase {
    /// Thermal quench.
    #[default]
    Tq,
    /// Current quench.
    Cq,
    /// Runaway electron beam.
    Re,
}

/// What a disruption did, for the plant's consequence models.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DisruptionInfo {
    /// Cause.
    pub cause: String,
    /// Start time \[s\].
    pub t0: f64,
    /// Tq energy.
    pub w_tq: f64,
    /// Ip0.
    pub ip0: f64,
    /// Tcq.
    pub tcq: f64,
    /// Whether VDE.
    pub vde: bool,
    /// Whether it is mitigated.
    pub mitigated: bool,
    /// Whether runaway electron.
    pub re: bool,
    /// Runaway electron current.
    pub i_re: f64,
    /// Runaway electron peak current.
    pub i_re_peak: f64,
    /// Phase.
    pub phase: DisruptionPhase,
}

/// Something that happened to the plasma in a step.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlasmaEvent {
    /// Kind.
    pub kind: PlasmaEventKind,
    /// Message.
    pub message: String,
    /// Severity.
    pub severity: Severity,
    /// Disruption, if any.
    pub disruption: Option<DisruptionInfo>,
}

impl PlasmaEvent {
    fn new(kind: PlasmaEventKind, message: String, severity: Severity) -> Self {
        Self { kind, message, severity, disruption: None }
    }
}

/// Plasma outputs of a step: powers, profiles summary, stability margins.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PlasmaOut {
    /// Time \[s\].
    pub t: f64,
    /// Plasma current \[MA\].
    pub ip: f64,
    /// Edge safety factor q95.
    pub q95: f64,
    /// Central safety factor.
    pub q0: f64,
    /// Internal inductance.
    pub li: f64,
    /// Toroidal field on axis \[T\].
    pub b0: f64,
    /// Line-averaged density \[1e20 m^-3\].
    pub nbar: f64,
    /// Central electron density \[1e20 m^-3\].
    pub ne0: f64,
    /// Greenwald fraction.
    pub fg: f64,
    /// Number of Greenwald.
    pub n_gw: f64,
    /// Central electron temperature \[keV\].
    pub te0: f64,
    /// Central ion temperature \[keV\].
    pub ti0: f64,
    /// Electron temperature average.
    pub te_avg: f64,
    /// Ion temperature pedestal.
    pub ti_ped: f64,
    /// Electron temperature pedestal.
    pub te_ped: f64,
    /// Electron density pedestal.
    pub ne_ped: f64,
    /// Number of separatrix.
    pub n_sep: f64,
    /// Stored thermal energy \[MJ\].
    pub w_th: f64,
    /// Energy time constant.
    pub tau_e: f64,
    /// IPB98(y,2) confinement time \[s\].
    pub tau98: f64,
    /// Confinement enhancement factor H98.
    pub h98: f64,
    /// Fusion power \[MW\].
    pub p_fus: f64,
    /// Alpha heating power \[MW\].
    pub p_alpha: f64,
    /// Neutron power \[MW\].
    pub p_neut: f64,
    /// NBI absorbed power.
    pub p_nbi_abs: f64,
    /// Electron cyclotron absorbed power.
    pub p_ec_abs: f64,
    /// Ion cyclotron absorbed power.
    pub p_ic_abs: f64,
    /// Ohmic power \[MW\].
    pub p_ohm: f64,
    /// Auxiliary absorbed power.
    pub p_aux_abs: f64,
    /// Total heating power \[MW\].
    pub p_heat: f64,
    /// Radiated power \[MW\].
    pub p_rad: f64,
    /// Bremsstrahlung power.
    pub p_brem: f64,
    /// Line power.
    pub p_line: f64,
    /// Synchrotron power.
    pub p_sync: f64,
    /// Power crossing the separatrix \[MW\].
    pub p_sep: f64,
    /// L-H power.
    pub p_lh: f64,
    /// Number of minimum L-H.
    pub n_min_lh: f64,
    /// Operating mode.
    pub mode: Mode,
    /// Fusion gain Q.
    pub q_plasma: f64,
    /// Beta time.
    pub beta_t: f64,
    /// Beta power.
    pub beta_p: f64,
    /// Normalised beta.
    pub beta_n: f64,
    /// Loop voltage.
    pub v_loop: f64,
    /// R power.
    pub r_p: f64,
    /// Bootstrap current.
    pub i_bs: f64,
    /// NBI current drive current.
    pub i_nbcd: f64,
    /// ECCD current.
    pub i_eccd: f64,
    /// Ion density fraction.
    pub f_ni: f64,
    /// Effective charge.
    pub zeff: f64,
    /// Helium concentration.
    pub c_he: f64,
    /// Seed concentration.
    pub c_seed: f64,
    /// Energy concentration.
    pub c_w: f64,
    /// O concentration.
    pub c_o: f64,
    /// Dilution.
    pub dil: f64,
    /// Time fraction.
    pub f_t: f64,
    /// Shine.
    pub shine: f64,
    /// Electron cyclotron absorb.
    pub ec_absorb: f64,
    /// Ion cyclotron coupling.
    pub ic_coupling: f64,
    /// Number of bunches radius.
    pub rho_nb: f64,
    /// Gamma output.
    pub gamma_out: f64,
    /// Fuel in.
    pub fuel_in: f64,
    /// S fusion.
    pub s_fus: f64,
    /// Number of energy tot.
    pub n_e_tot: f64,
    /// ELM freq.
    pub elm_freq: f64,
    /// ELM energy change.
    pub elm_dw: f64,
    /// ELM count.
    pub elm_count: u64,
    /// Sawtooth period.
    pub saw_period: f64,
    /// Sawtooth count.
    pub saw_count: u64,
    /// NTM, if any.
    pub ntm: Option<(u8, u8)>,
    /// NTM energy.
    pub ntm_w: f64,
    /// Whether it is locked.
    pub locked: bool,
    /// Vertical stability margin.
    pub vs_margin: f64,
    /// Kappa limit.
    pub kappa_lim: f64,
    /// Alpha pedestal.
    pub alpha_ped: f64,
    /// Alpha critical.
    pub alpha_crit: f64,
    /// Q1 radius.
    pub rho_q1: f64,
    /// Q32 radius.
    pub rho_q32: f64,
    /// Q21 radius.
    pub rho_q21: f64,
    /// Loop index.
    pub lp: f64,
    /// Sd time constant.
    pub tau_sd: f64,
    /// Chi scale.
    pub chi_scale: f64,
    /// Vertical position \[m\].
    pub zpos: f64,
}

/// Radial profiles for display.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profiles {
    /// Normalised minor radius.
    #[serde(with = "BigArray")]
    pub rho: Prof,
    /// Electron temperature profile \[keV\].
    #[serde(with = "BigArray")]
    pub te: Prof,
    /// Ion temperature profile \[keV\].
    #[serde(with = "BigArray")]
    pub ti: Prof,
    /// Electron density profile \[1e20 m^-3\].
    #[serde(with = "BigArray")]
    pub ne: Prof,
    /// Heat flux.
    #[serde(with = "BigArray")]
    pub q: Prof,
    /// Alpha heating power \[MW\].
    #[serde(with = "BigArray")]
    pub p_alpha: Prof,
    /// Auxiliary heating power \[MW\].
    #[serde(with = "BigArray")]
    pub p_aux: Prof,
    /// Ohmic power \[MW\].
    #[serde(with = "BigArray")]
    pub p_ohm: Prof,
    /// Radiated power \[MW\].
    #[serde(with = "BigArray")]
    pub p_rad: Prof,
    /// Chi energy.
    #[serde(with = "BigArray")]
    pub chi_e: Prof,
    /// Chi current.
    #[serde(with = "BigArray")]
    pub chi_i: Prof,
    /// Fusion power \[MW\].
    #[serde(with = "BigArray")]
    pub p_fus: Prof,
}

impl Default for Profiles {
    fn default() -> Self {
        let z = [0.0; NR];
        Self { rho: z, te: z, ti: z, ne: z, q: z, p_alpha: z, p_aux: z, p_ohm: z, p_rad: z, chi_e: z, chi_i: z, p_fus: z }
    }
}

/// A neoclassical tearing mode island.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NtmState {
    /// M.
    pub m: u8,
    /// Count.
    pub n: u8,
    /// Energy.
    pub w: f64,
    /// Whether it is locked.
    pub locked: bool,
    /// Lock time.
    pub lock_t: f64,
    /// Onset.
    pub onset: f64,
}

/// Driven current fractions.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CurrentDrive {
    /// Bootstrap.
    pub bs: f64,
    /// Number of bunches.
    pub nb: f64,
    /// Electron cyclotron.
    pub ec: f64,
}

/// The 1.5-D plasma model: transport, heating, fusion, radiation and MHD.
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
    /// Random number generator.
    pub rng: Rng,
    /// Major radius \[m\].
    pub r0: f64,
    /// Minor radius \[m\].
    pub a: f64,
    /// Elongation.
    pub kappa: f64,
    /// Triangularity.
    pub delta: f64,
    /// Eps.
    pub eps: f64,
    /// Volume.
    pub vol: f64,
    /// Surface.
    pub surf: f64,
    /// Area.
    pub area: f64,
    /// G1.
    pub g1: f64,
    /// Kappa a.
    pub kappa_a: f64,
    /// Whether alive.
    pub alive: bool,
    /// Electron temperature profile \[keV\].
    #[serde(with = "BigArray")]
    pub te: Prof,
    /// Ion temperature profile \[keV\].
    #[serde(with = "BigArray")]
    pub ti: Prof,
    /// Electron density profile \[1e20 m^-3\].
    #[serde(with = "BigArray")]
    pub ne: Prof,
    /// Plasma current \[MA\].
    pub ip: f64,
    /// Internal inductance.
    pub li: f64,
    /// Central safety factor.
    pub q0: f64,
    /// Time fraction.
    pub f_t: f64,
    /// Number of helium.
    pub n_he: f64,
    /// Number of seed.
    pub n_seed: f64,
    /// Number of energy.
    pub n_w: f64,
    /// oxygen-equivalent impurity inventory from water/air ingress \[1e20\]
    pub n_o: f64,
    /// Seed species.
    pub seed_species: Species,
    /// Operating mode.
    pub mode: Mode,
    /// L-H timer.
    pub lh_timer: f64,
    /// Chi scale.
    pub chi_scale: f64,
    /// K cal.
    pub k_cal: f64,
    /// Loss samarium power.
    pub p_loss_sm: f64,
    /// Alpha efficiency power.
    pub p_alpha_eff: f64,
    /// ELM count.
    pub elm_count: u64,
    /// ELM times.
    pub elm_times: Vec<f64>,
    /// Last ELM energy change.
    pub last_elm_dw: f64,
    /// Last ELM high-intensity.
    pub last_elm_hif: f64,
    /// ELM dump energy.
    pub elm_dump_energy: f64,
    /// Time \[s\].
    pub t: f64,
    /// Time of init \[s\].
    pub t_init: f64,
    /// Sawtooth count.
    pub saw_count: u64,
    /// Sawtooth last.
    pub saw_last: f64,
    /// Sawtooth period.
    pub saw_period: f64,
    /// NTM.
    pub ntm: NtmState,
    /// VDE timer.
    pub vde_timer: f64,
    /// Greenwald fraction timer.
    pub fg_timer: f64,
    /// Disrupt, if any.
    pub disrupt: Option<DisruptionInfo>,
    /// Terminated reason.
    pub terminated_reason: String,
    /// Cd.
    pub cd: CurrentDrive,
    /// Outputs of the last step.
    pub out: PlasmaOut,
    /// Whether it has output.
    pub has_out: bool,
    /// Profiles.
    pub profiles: Profiles,
    /// Whether disruption mitigation fired.
    pub dms_fired: bool,
    /// Gamma output.
    pub gamma_out: f64,
    /// Net heat power.
    pub p_net_heat: f64,
    /// Separatrix samarium power.
    pub p_sep_sm: f64,
    /// ELM average power.
    pub p_elm_avg: f64,
    /// Source energy.
    pub w_source: f64,
    /// Whether MARFE.
    pub marfe: bool,
    /// Vertical position \[m\].
    pub zpos: f64,
    /// Sawtooth crash energy.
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
    /// Create a new plasma.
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

    /// Of heat flux radius.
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

    /// Set the source energy.
    pub fn set_w_source(&mut self, rate: f64) {
        self.w_source = rate;
    }

    /// Set the MARFE.
    pub fn set_marfe(&mut self, on: bool) {
        self.marfe = on;
    }
}
