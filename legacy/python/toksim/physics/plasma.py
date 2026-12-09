"""Core plasma model: 1.5-D transport of n_e, T_e, T_i coupled to 0-D current,
species, MHD-event and confinement-regime models.

The core thermal diffusivity is normalised so that the conducted-power confinement
time follows IPB98(y,2) times the regime/quality multiplier; profile shape, the edge
transport barrier, ELMs, sawteeth, NTMs and pellet/source physics are resolved on the
radial grid.  This is the approach used by many system and pulse-design codes when a
first-principles turbulence model is not required.
"""
from __future__ import annotations

import math
import random
from dataclasses import dataclass, field

import numpy as np

from . import geometry as geo
from . import radiation as rad
from . import reactivity as rx
from . import scalings as sc
from .constants import (E_DD_HE3, E_DD_HE3_NEUTRON, E_DD_T, E_DT, E_DT_ALPHA,
                        E_DT_NEUTRON, MEV_J, MU0, NT_TO_MJ)
from .transport import RadialGrid, solve_density, solve_energy

RHO_PED = 0.92
PED_WIDTH = 0.06
CHI_PED = 0.25          # edge transport barrier diffusivity [m^2/s]


@dataclass
class Actuators:
    v_loop: float = 0.0            # applied loop voltage from CS [V]
    p_nbi: float = 0.0             # injected NBI power [MW]
    e_nbi: float = 1000.0          # beam energy [keV]
    p_ec: float = 0.0              # launched ECRH power [MW]
    rho_ec: float = 0.35
    f_ec: float = 170.0            # GHz
    p_ic: float = 0.0              # launched ICRH power [MW]
    gas: float = 0.0               # gas fuelling [1e20 atoms/s]
    gas_tfrac: float = 0.5         # tritium fraction of fuelling
    pellets: list = field(default_factory=list)   # list of (atoms 1e20, tfrac, speed)
    seed: float = 0.0              # impurity seeding rate [1e20 atoms/s]
    seed_species: str = "Ne"
    pump: float = 1.0              # relative pumping speed
    rmp: bool = False
    b0: float = 5.3
    vs_ok: bool = True
    dms_fire: bool = False


@dataclass
class Event:
    kind: str
    message: str
    severity: str = "INFO"   # INFO / WARN / ALARM
    data: dict = field(default_factory=dict)


class Plasma:
    """State and evolution of the confined plasma.  One instance per discharge."""

    def __init__(self, cfg, n_grid: int = 41, seed: int | None = None):
        self.cfg = cfg
        m = cfg.machine
        self.rng = random.Random(seed)
        self.grid = RadialGrid(n_grid)
        self.rho = self.grid.rho
        self.R0, self.a, self.kappa, self.delta = m.R0, m.a, m.kappa, m.delta
        self.eps = self.a / self.R0
        self.vol = geo.plasma_volume(self.R0, self.a, self.kappa, self.delta)
        self.surf = geo.plasma_surface(self.R0, self.a, self.kappa)
        self.area = geo.cross_section_area(self.a, self.kappa)
        self.g1 = geo.grad_rho_sq(self.a, self.kappa)
        self.kappa_a = self.vol / (2.0 * math.pi ** 2 * self.R0 * self.a ** 2)
        n = n_grid
        self.alive = False
        self.te = np.full(n, 0.01)
        self.ti = np.full(n, 0.01)
        self.ne = np.full(n, 0.001)
        self.ip = 0.0              # MA
        self.li = 0.7
        self.q0 = 3.0
        self.f_t = 0.5             # tritium fraction of hydrogenic fuel
        self.n_he = 0.0            # inventory [1e20]
        self.n_seed = 0.0
        self.n_w = 0.0
        self.seed_species = "Ne"
        self.mode = "L"
        self.lh_timer = 0.0
        self.chi_scale = 1.0
        self.k_cal = 0.25           # slow calibration of the stiff-transport normalisation
        self.p_loss_sm = 1.0
        self.p_alpha_eff = 0.0
        self.elm_count = 0
        self.elm_times: list[float] = []
        self.last_elm_dw = 0.0
        self.last_elm_hif = 0.0
        self.elm_dump_energy = 0.0      # MJ deposited by ELMs since last plant read
        self.t = 0.0
        self.saw_count = 0
        self.saw_last = 0.0
        self.saw_period = 0.0
        self.ntm = {"m": 0, "n": 0, "w": 0.0, "locked": False, "lock_t": 0.0, "onset": 0.0}
        self.vde_timer = 0.0
        self.fg_timer = 0.0
        self.disrupt = None             # None or dict describing an ongoing disruption
        self.terminated_reason = ""
        self.cd = {"bs": 0.0, "nb": 0.0, "ec": 0.0}
        self.out: dict = {}
        self.profiles: dict = {}
        self.dms_fired = False
        self._gamma_out = 0.0
        self.p_net_heat = 0.0
        self.p_sep_sm = 0.0
        self.p_elm_avg = 0.0

    # ------------------------------------------------------------------ initiation
    def initiate(self, ip0, ne_avg, b0, f_t, seed_species):
        """Plasma formed after successful breakdown/burn-through."""
        r = self.rho
        self.alive = True
        self.t_init = self.t
        self.ip = ip0
        self.te = 0.05 + 0.35 * (1.0 - r ** 2)
        self.ti = 0.05 + 0.20 * (1.0 - r ** 2)
        self.ne = ne_avg * (1.2 - 0.6 * r ** 2)
        self.li = 0.65
        self.q0 = 3.0
        self.f_t = f_t
        self.seed_species = seed_species
        self.mode = "L"
        self.chi_scale = 1.0
        self.disrupt = None
        self._b0 = b0

    # ------------------------------------------------------------------ helpers
    def _q_profile(self, q95):
        q0 = min(self.q0, q95 * 0.95)
        qe = q0 + (q95 - q0) / 0.9025
        return q0 + (qe - q0) * self.rho ** 2

    def rho_of_q(self, qval, q95):
        q0 = min(self.q0, q95 * 0.95)
        qe = q0 + (q95 - q0) / 0.9025
        if qval <= q0 or qval >= qe:
            return None
        return math.sqrt((qval - q0) / (qe - q0))

    def _composition(self):
        """Returns dict of concentrations, mean charges, fuel dilution and Z_eff."""
        m = self.cfg.machine
        n_e_tot = max(self.grid.integrate(self.ne, self.vol), 1e-6)
        tavg = max(self.grid.integrate(self.ne * self.te, self.vol) / n_e_tot, 0.01)
        c_he = self.n_he / n_e_tot
        c_s = self.n_seed / n_e_tot
        c_w = self.n_w / n_e_tot
        z_s = float(rad.mean_charge(self.seed_species, tavg))
        z_w = float(rad.mean_charge("W", tavg))
        z_lz = rad.SPECIES[m.lowz_species]["Z"]
        c_lz = m.lowz_conc
        dil = 1.0 - 2.0 * c_he - z_s * c_s - z_w * c_w - z_lz * c_lz
        dil = max(dil, 0.05)
        zeff = dil + 4.0 * c_he + z_s ** 2 * c_s + z_w ** 2 * c_w + z_lz ** 2 * c_lz
        return dict(c_he=c_he, c_seed=c_s, c_w=c_w, z_seed=z_s, z_w=z_w, c_lz=c_lz,
                    dil=dil, zeff=zeff, n_e_tot=n_e_tot)

    # ------------------------------------------------------------------ main step
    def step(self, dt: float, act: Actuators) -> list[Event]:
        ev: list[Event] = []
        self.t += dt
        if not self.alive:
            return ev
        if self.disrupt is not None:
            self._disruption_step(dt, act, ev)
            return ev

        cfg = self.cfg
        b0 = max(act.b0, 0.05)
        self._b0 = b0
        r = self.rho
        comp = self._composition()
        zeff = comp["zeff"]
        n_fuel = self.ne * comp["dil"]
        n_d = n_fuel * (1.0 - self.f_t)
        n_t = n_fuel * self.f_t
        te, ti, ne = self.te, self.ti, self.ne
        vols = self.grid.volumes(self.vol)

        # --- fusion -----------------------------------------------------------
        sv_dt = rx.sigv_dt(ti)
        sv_ddp = rx.sigv_dd_pt(ti)
        sv_ddn = rx.sigv_dd_nhe3(ti)
        rate_dt = n_d * n_t * sv_dt * 1.0e40                    # reactions / m^3 / s
        rate_ddp = 0.5 * n_d ** 2 * sv_ddp * 1.0e40
        rate_ddn = 0.5 * n_d ** 2 * sv_ddn * 1.0e40
        p_fus_d = (rate_dt * E_DT + rate_ddp * E_DD_T + rate_ddn * E_DD_HE3) * MEV_J * 1e-6   # MW/m^3
        p_alpha_d = (rate_dt * E_DT_ALPHA + rate_ddp * E_DD_T + rate_ddn * (E_DD_HE3 - E_DD_HE3_NEUTRON)) * MEV_J * 1e-6
        p_neut_d = (rate_dt * E_DT_NEUTRON + rate_ddn * E_DD_HE3_NEUTRON) * MEV_J * 1e-6
        p_alpha_inst = float(np.sum(p_alpha_d * vols))
        tavg = self.grid.integrate(ne * te, self.vol) / max(self.grid.integrate(ne, self.vol), 1e-9)
        nbar = self._line_avg(ne)
        tau_sd = sc.alpha_slowing_time(tavg, nbar)
        self.p_alpha_eff += (p_alpha_inst - self.p_alpha_eff) * min(1.0, dt / max(tau_sd, dt))
        alpha_scale = self.p_alpha_eff / p_alpha_inst if p_alpha_inst > 1e-9 else 0.0
        p_alpha_dep = p_alpha_d * alpha_scale
        ec_alpha = sc.critical_energy(te, 4.0, self.f_t)
        fi_alpha = sc.stix_ion_fraction(3518.0, ec_alpha)

        # --- auxiliary heating -----------------------------------------------
        q_e = np.zeros_like(r)
        q_i = np.zeros_like(r)
        q_e += p_alpha_dep * (1.0 - fi_alpha)
        q_i += p_alpha_dep * fi_alpha
        # NBI
        lam = 0.15 * (act.e_nbi / 100.0) ** 0.8
        shine = math.exp(-max(nbar, 1e-3) * 2.6 * self.a / lam) if act.p_nbi > 0 else 0.0
        p_nb_abs = act.p_nbi * (1.0 - shine)
        rho_nb = float(np.clip(0.95 - 0.5 * lam / (self.a * max(nbar, 0.05)), 0.0, 0.85))
        prof_nb = self._gauss(rho_nb, 0.28)
        ec_b = sc.critical_energy(te, 2.0, self.f_t)
        fi_nb = sc.stix_ion_fraction(act.e_nbi, ec_b)
        q_nb = p_nb_abs * prof_nb
        q_e += q_nb * (1.0 - fi_nb)
        q_i += q_nb * fi_nb
        # ECRH: cut-off and resonance accessibility
        n_cut = (act.f_ec * 1e9) ** 2 / 80.6 / 1e20
        rho_ec = float(np.clip(act.rho_ec, 0.0, 0.9))
        ne_dep = float(np.interp(rho_ec, r, ne))
        mis = abs(b0 / cfg.machine.b0 - 1.0)
        absorb = float(np.clip(1.0 - (mis - 0.15) / 0.15, 0.0, 1.0))
        if ne_dep > n_cut:
            absorb *= 0.0
        elif ne_dep > 0.85 * n_cut:
            absorb *= (n_cut - ne_dep) / (0.15 * n_cut)
        p_ec_abs = act.p_ec * absorb
        prof_ec = self._gauss(rho_ec, 0.06)
        q_e += p_ec_abs * prof_ec
        # ICRH: coupling depends on density in front of antenna
        n_sep = ne[-1]
        ic_coup = float(np.clip(0.35 + 0.65 * n_sep / 0.25, 0.35, 1.0))
        p_ic_abs = act.p_ic * ic_coup
        prof_ic = self._gauss(0.12, 0.18)
        q_e += 0.4 * p_ic_abs * prof_ic
        q_i += 0.6 * p_ic_abs * prof_ic

        # --- ohmic -------------------------------------------------------------
        eps_r = np.maximum(r * self.eps, 1e-4)
        neo = np.minimum((1.0 - np.sqrt(eps_r)) ** -1.5, 4.0)
        eta = sc.spitzer_resistivity(te, zeff, ne) * neo
        sigma = 1.0 / eta
        dA = 2.0 * self.area * r * self.grid.dr
        dA[0] = self.area * (0.5 * self.grid.dr) ** 2
        # current density shape follows the internal inductance (resistive diffusion
        # is slow compared with the transport step): j ~ (1 - rho^2)^nu
        nu = float(np.clip((math.exp(self.li) - 1.65) / 0.89, 0.2, 3.0))
        jshape = (1.0 - r ** 2) ** nu
        i_ni = self.cd["bs"] + self.cd["nb"] + self.cd["ec"]
        i_ind = self.ip - i_ni
        j_ind = i_ind * 1e6 * jshape / max(float(np.sum(jshape * dA)), 1e-9)     # A/m^2
        p_oh_d = eta * j_ind ** 2 * 1e-6
        p_ohm = float(np.sum(p_oh_d * vols))
        v_res = p_ohm * 1e6 / (i_ind * 1e6) if abs(i_ind) > 1e-3 else 0.0
        g_cond = float(np.sum(sigma * dA))
        r_p = 2.0 * math.pi * self.R0 / g_cond
        q_e += p_oh_d

        # --- radiation -----------------------------------------------------------
        p_brem = rad.bremsstrahlung(ne, te, zeff)
        p_line = (rad.line_radiation(ne, comp["c_seed"], self.seed_species, te)
                  + rad.line_radiation(ne, comp["c_w"], "W", te)
                  + rad.line_radiation(ne, comp["c_lz"], cfg.machine.lowz_species, te)
                  + rad.line_radiation(ne, comp["c_he"], "He", te))
        p_sync = rad.synchrotron(ne, te, b0, self.a, cfg.machine.wall_reflectivity)
        p_rad_d = p_brem + p_line + p_sync
        # radiation enters the electron energy equation as an implicit sink linear in T_e,
        # which keeps T_e positive through a radiative collapse
        k_rad = p_rad_d / np.maximum(te, 1e-3)

        # --- equipartition (implicit in Te, explicit in Ti) ---------------------
        lnl = sc.coulomb_log(ne, te)
        m_i = 2.014 * (1 - self.f_t) + 3.016 * self.f_t
        k_ei = 0.2403 * ne ** 2 * lnl / (m_i * np.maximum(te, 0.01) ** 1.5) * comp["dil"]

        # --- transport coefficients --------------------------------------------
        q95 = geo.q95(self.R0, self.a, self.kappa, self.delta, b0, self.ip)
        p_heat = p_alpha_inst * alpha_scale + p_nb_abs + p_ec_abs + p_ic_abs + p_ohm
        p_rad_core = float(np.sum(p_rad_d * vols))
        m_eff = m_i
        p_loss = max(p_heat, 0.05)           # IPB98 convention: P_loss = P_heat - dW/dt
        self.p_loss_sm += (p_loss - self.p_loss_sm) * min(1.0, dt / 0.2)
        tau98 = sc.tau_ipb98y2(self.ip, b0, self.p_loss_sm, nbar * 10.0, m_eff,
                               self.R0, self.eps, self.kappa_a)
        fg = nbar / max(geo.greenwald_density(self.ip, self.a), 1e-6)
        h = cfg.machine.h98 if self.mode == "H" else 0.5
        if fg > 0.9:
            h *= max(0.35, 1.0 - 1.5 * (fg - 0.9))
        ntm_deg = 1.0 + (2.5 if self.ntm["n"] == 1 else 1.6) * self.ntm["w"] / self.a
        if act.rmp and self.mode == "H":
            h *= 0.95
        tau_target = h * tau98 / ntm_deg
        w_th = 1.5 * NT_TO_MJ * float(np.sum((ne * te + n_fuel * ti + comp["c_he"] * ne * ti) * vols))
        chi_shape = 0.4 + 1.8 * r ** 2
        # stiff core transport: the diffusivity responds immediately to the heating
        # power through the scaling-law power degradation; k_cal trims the profile-shape
        # dependent geometry factor on a slow time scale
        self.chi_scale = float(np.clip(self.k_cal * self.a ** 2 * self.kappa_a / max(tau_target, 1e-3), 0.01, 500.0))
        chi_e = self.chi_scale * chi_shape
        if self.mode == "H":
            ped = r >= RHO_PED - 1e-9
            chi_e = np.where(ped, CHI_PED, chi_e)
        chi_i = chi_e * 1.0 + 0.05
        chi_e_f = self.grid.face_avg(chi_e)
        chi_i_f = self.grid.face_avg(chi_i)
        d_f = 0.3 * chi_e_f
        if self.mode == "H":
            d_f = np.where(self.grid.rho_f >= RHO_PED, 0.03, d_f)

        # --- particle sources ------------------------------------------------------
        src = np.zeros_like(r)
        eta_gas = 0.1 if self.mode == "H" else 0.3
        gas_prof = self._gauss(0.97, 0.03)
        src += act.gas * eta_gas * gas_prof
        # recycling: the outflux returns as neutrals and is re-ionised near the edge;
        # the divertor cryopumps remove the remainder
        recyc = float(np.clip(1.0 - 0.06 * act.pump, 0.80, 0.995))
        src += recyc * max(self._gamma_out, 0.0) * gas_prof
        src += p_nb_abs / (act.e_nbi * 1.602e-16 * 1e20 / 1e6) * prof_nb if act.p_nbi > 0 else 0.0
        fuel_in = act.gas * eta_gas
        tfrac_in = act.gas_tfrac * fuel_in
        for atoms, tfrac, speed in act.pellets:
            depth = float(np.clip(0.06 + 0.12 * (speed / 300.0) ** 0.6 / (1.0 + 0.15 * te[int(0.85 * len(r))]), 0.04, 0.5))
            prof = self._gauss(1.0 - depth, 0.05)
            dn = 0.9 * atoms * prof
            n_new_p = self.ne + dn
            self.te = self.te * self.ne / n_new_p      # adiabatic pellet cooling
            self.ti = self.ti * self.ne / n_new_p
            self.ne = n_new_p
            fuel_in += 0.9 * atoms / dt
            tfrac_in += 0.9 * atoms * tfrac / dt
            if self.mode == "H" and self._alpha_ped(b0, q95) > 0.55 * self._alpha_crit(act.rmp, q95):
                self._elm(b0, mitigated=True, ev=ev, cause="pellet")
        if fuel_in > 1e-9:
            src_t = tfrac_in / fuel_in
        else:
            src_t = self.f_t
        ne = self.ne
        te, ti = self.te, self.ti

        # --- solve density -------------------------------------------------------
        f_sep = 0.4 if self.mode == "H" else 0.3
        n_edge = max(0.005, f_sep * nbar)
        ne_new, gamma_out = solve_density(self.grid, self.vol, self.g1, ne, d_f, 1.0, src, n_edge, dt)
        self._gamma_out = gamma_out

        # --- solve temperatures ----------------------------------------------------
        t_edge = 0.1 if self.mode == "H" else 0.06
        q_e_tot = q_e + k_ei * ti
        te_new, p_e_edge = solve_energy(self.grid, self.vol, self.g1, ne, ne_new, te, chi_e_f,
                                        q_e_tot, k_ei + k_rad, t_edge, dt, NT_TO_MJ)
        te_new = np.maximum(te_new, 0.005)
        ni_old = ne * comp["dil"]
        ni_new = ne_new * comp["dil"]
        q_i_tot = q_i + k_ei * te_new
        ti_new, p_i_edge = solve_energy(self.grid, self.vol, self.g1, ni_old, ni_new, ti, chi_i_f,
                                        q_i_tot, k_ei, t_edge, dt, NT_TO_MJ)
        ti_new = np.maximum(ti_new, 0.005)
        p_rad_core_eff = p_rad_core
        self.te, self.ti, self.ne = te_new, ti_new, ne_new
        p_cond = max(p_e_edge + p_i_edge, 1e-3)

        # --- confinement normalisation ------------------------------------------
        self.p_elm_avg *= math.exp(-dt / 1.0)
        tau_cond = w_th / max(p_cond + self.p_elm_avg + p_rad_core, 1e-3)
        relax = min(1.0, dt / max(4.0 * tau_target, 2.0))
        ratio = float(np.clip(tau_cond / max(tau_target, 1e-4), 0.5, 2.0))
        self.k_cal = float(np.clip(self.k_cal * ratio ** relax, 0.02, 3.0))

        # --- species -------------------------------------------------------------
        n_e_tot = comp["n_e_tot"]
        s_fus = float(np.sum(rate_dt * vols)) / 1e20
        tau_e = max(tau_cond, 0.01)
        elm_free = (self.mode == "H" and (not self.elm_times or self.t - self.elm_times[-1] > 3.0))
        pump = max(act.pump, 0.02)
        tau_he = cfg.fuelling.he_tau_ratio * tau_e / pump
        self.n_he += dt * (s_fus - self.n_he / max(tau_he, 0.05))
        tau_imp = 2.0 * tau_e * (4.0 if elm_free else 1.0)
        leak = {"N": 0.02, "Ne": 0.05, "Ar": 0.15, "Kr": 0.25}.get(self.seed_species, 0.05)
        self.n_seed += dt * (leak * act.seed - self.n_seed / max(tau_imp, 0.05))
        self.n_seed = max(self.n_seed, 0.0)
        self._w_source = getattr(self, "_w_source", 0.0)
        self.n_w += dt * (self._w_source - self.n_w / max(tau_imp, 0.05))
        self.n_w = max(self.n_w, 0.0)
        n_fuel_tot = n_e_tot * comp["dil"]
        mix = fuel_in / max(n_fuel_tot, 1e-6) + 1.0 / max(3.0 * tau_e * 4.0, 0.1)
        if fuel_in > 1e-9:
            self.f_t += (src_t - self.f_t) * min(1.0, dt * mix)
        self.f_t = float(np.clip(self.f_t, 0.0, 1.0))

        # --- current ----------------------------------------------------------------
        bp = geo.poloidal_field(self.ip, self.a, self.kappa)
        p_avg = (2.0 / 3.0) * w_th * 1e6 / self.vol
        beta_p = 2.0 * MU0 * p_avg / max(bp ** 2, 1e-9)
        beta_t = 2.0 * MU0 * p_avg / b0 ** 2
        beta_n = beta_t * 100.0 * self.a * b0 / max(self.ip, 1e-3)
        c_bs = 0.6 if self.mode == "H" else 0.4
        self.cd["bs"] = float(np.clip(c_bs * math.sqrt(self.eps) * beta_p, 0.0, 0.9)) * self.ip
        tavg_e = max(tavg, 0.1)
        g_nb = 0.30 * min(1.0, (act.e_nbi / 1000.0) ** 0.5) * min(2.0, (tavg_e / 10.0) ** 0.6)
        self.cd["nb"] = g_nb * p_nb_abs / max(nbar * self.R0, 1e-3)
        te_ec = float(np.interp(rho_ec, r, self.te))
        g_ec = 0.25 * te_ec / (10.0 + te_ec) * (1.0 - 0.6 * rho_ec)
        self.cd["ec"] = g_ec * p_ec_abs / max(nbar * self.R0, 1e-3)
        lp = geo.plasma_inductance(self.R0, self.a, self.kappa, self.li)
        dip = (act.v_loop - v_res) / lp * 1e-6 * dt
        ip_rate = dip / dt
        self.ip = max(self.ip + dip, 0.0)
        # internal inductance & q0 relaxation (resistive diffusion)
        tau_r = float(np.clip(1.5 * self.a ** 2 * (tavg_e / 3.0) ** 1.5, 0.5, 60.0))
        f_bs = self.cd["bs"] / max(self.ip, 1e-3)
        li_target = 1.0 - 0.45 * f_bs - 0.25 * np.clip(ip_rate * tau_r / max(self.ip, 0.3), -2.0, 1.0)
        li_target = float(np.clip(li_target, 0.5, 1.5))
        self.li += (li_target - self.li) * min(1.0, dt / tau_r)
        q0_eq = q95 * 0.24 / self.li ** 1.2
        self.q0 += (q0_eq - self.q0) * min(1.0, dt / tau_r)

        # --- MHD events ---------------------------------------------------------------
        beta_alpha = 0.0
        if self.p_alpha_eff > 0:
            beta_alpha = 2.0 * MU0 * (0.5 * self.p_alpha_eff * tau_sd / 3.0) * 1e6 / self.vol / b0 ** 2
        q_crit = 1.0 - min(0.08, 60.0 * beta_alpha)
        rho_q1 = self.rho_of_q(1.0, q95)
        if rho_q1 is not None and p_ec_abs > 2.0 and abs(rho_ec - rho_q1) < 0.06:
            q_crit = max(q_crit, 0.985)      # ECCD sawtooth pacing
        if self.q0 < q_crit and q95 > 1.5:
            self._sawtooth(q95, beta_n, ev)

        if self.mode == "H":
            if self._alpha_ped(b0, q95) > self._alpha_crit(act.rmp, q95):
                self._elm(b0, mitigated=act.rmp, ev=ev, cause="pb")
        self._ntm_step(dt, beta_n, q95, act, p_ec_abs, rho_ec, ev)

        # --- confinement regime ---------------------------------------------------------
        p_lh, n_min = sc.p_lh_martin08(nbar, b0, self.surf, m_i, self.ip, self.a, self.R0)
        p_sep = p_cond
        radiative_degrade = getattr(self, "_div_marfe", False)
        self.p_sep_sm += (p_sep - self.p_sep_sm) * min(1.0, dt / 0.3)
        p_net = p_heat - p_rad_core
        self.p_net_heat += (p_net - self.p_net_heat) * min(1.0, dt / 1.0)
        if self.mode == "L":
            if self.p_sep_sm > p_lh and not radiative_degrade:
                self.lh_timer += dt
                if self.lh_timer > 0.3:
                    self.mode = "H"
                    self.lh_timer = 0.0
                    ev.append(Event("LH", f"L-H transition  P_sep={self.p_sep_sm:.1f} MW  P_LH={p_lh:.1f} MW"))
            else:
                self.lh_timer = 0.0
        else:
            if self.p_net_heat < 0.75 * p_lh or radiative_degrade:
                self.lh_timer += dt
                if self.lh_timer > 1.0:
                    self.mode = "L"
                    self.lh_timer = 0.0
                    ev.append(Event("HL", f"H-L back-transition  P_loss={self.p_net_heat:.1f} MW  P_LH={p_lh:.1f} MW", "WARN"))
            else:
                self.lh_timer = 0.0

        # --- disruption triggers -----------------------------------------------------------
        fg_lim = 1.0
        if fg > fg_lim + 0.1:
            self.fg_timer += dt
        else:
            self.fg_timer = max(0.0, self.fg_timer - dt)
        if self.fg_timer > 0.4 and self.ip > 0.25 * cfg.machine.ip_max:
            self.trigger_disruption("density limit (MARFE / radiative collapse)", ev)
        elif q95 < 2.0 and self.ip > 0.5:
            self.trigger_disruption(f"low-q kink (q95={q95:.2f})", ev)
        elif beta_n > cfg.machine.beta_n_limit and self.ip > 0.5:
            self.trigger_disruption(f"ideal MHD beta limit (beta_N={beta_n:.2f})", ev)
        elif self.ntm["locked"] and self.t - self.ntm["lock_t"] > 1.2:
            self.trigger_disruption("locked mode", ev)
        elif tavg < 0.15 and self.ip > 1.0 and self.t - self.t_init > 3.0 and p_rad_core > 0.9 * p_heat:
            self.trigger_disruption("radiative collapse", ev)
        kappa_lim = cfg.machine.kappa_max - 0.6 * (self.li - 0.85)
        vs_margin = kappa_lim - self.kappa
        if vs_margin < 0 or not act.vs_ok:
            self.vde_timer += dt
            if self.vde_timer > (0.15 if not act.vs_ok else 0.6):
                self.trigger_disruption("vertical displacement event", ev, vde=True)
        else:
            self.vde_timer = 0.0
        if self.ip < 0.05 and self.disrupt is None:
            self.alive = False
            self.terminated_reason = "current ramp-down complete"
            ev.append(Event("END", "plasma terminated: current ramp-down complete"))
        if act.dms_fire and self.disrupt is None:
            self.dms_fired = True
            self.trigger_disruption("DMS triggered shutdown", ev, mitigated=True)

        # --- outputs ---------------------------------------------------------------------------
        p_fus = float(np.sum(p_fus_d * vols))
        p_neut = float(np.sum(p_neut_d * vols))
        p_aux_abs = p_nb_abs + p_ec_abs + p_ic_abs
        self.out = dict(
            t=self.t, ip=self.ip, q95=q95, q0=self.q0, li=self.li, b0=b0,
            nbar=nbar, ne0=float(self.ne[0]), fg=fg, n_gw=geo.greenwald_density(self.ip, self.a),
            te0=float(self.te[0]), ti0=float(self.ti[0]), te_avg=tavg, ti_ped=float(np.interp(RHO_PED, r, self.ti)),
            te_ped=float(np.interp(RHO_PED, r, self.te)), ne_ped=float(np.interp(RHO_PED, r, self.ne)),
            n_sep=float(self.ne[-1]),
            w_th=w_th, tau_e=tau_cond, tau98=tau98, h98=tau_cond / max(tau98, 1e-6),
            p_fus=p_fus, p_alpha=self.p_alpha_eff, p_neut=p_neut,
            p_nbi_abs=p_nb_abs, p_ec_abs=p_ec_abs, p_ic_abs=p_ic_abs, p_ohm=p_ohm, p_aux_abs=p_aux_abs,
            p_heat=p_heat, p_rad=p_rad_core_eff, p_brem=float(np.sum(p_brem * vols)),
            p_line=float(np.sum(p_line * vols)), p_sync=float(np.sum(p_sync * vols)),
            p_sep=p_sep, p_lh=p_lh, n_min_lh=n_min, mode=self.mode,
            q_plasma=p_fus / max(p_aux_abs + p_ohm, 1e-3),
            beta_t=beta_t * 100.0, beta_p=beta_p, beta_n=beta_n,
            v_loop=v_res / 1.0, r_p=r_p, i_bs=self.cd["bs"], i_nbcd=self.cd["nb"], i_eccd=self.cd["ec"],
            f_ni=min(1.0, (self.cd["bs"] + self.cd["nb"] + self.cd["ec"]) / max(self.ip, 1e-3)),
            zeff=zeff, c_he=comp["c_he"], c_seed=comp["c_seed"], c_w=comp["c_w"], dil=comp["dil"], f_t=self.f_t,
            shine=shine, ec_absorb=absorb, ic_coupling=ic_coup, rho_nb=rho_nb,
            gamma_out=gamma_out, fuel_in=fuel_in, s_fus=s_fus, n_e_tot=n_e_tot,
            elm_freq=self._elm_freq(), elm_dw=self.last_elm_dw, elm_count=self.elm_count,
            saw_period=self.saw_period, saw_count=self.saw_count,
            ntm=f"{self.ntm['m']}/{self.ntm['n']}" if self.ntm["m"] else "-", ntm_w=self.ntm["w"],
            locked=self.ntm["locked"], vs_margin=vs_margin, kappa_lim=kappa_lim,
            alpha_ped=self._alpha_ped(b0, q95), alpha_crit=self._alpha_crit(act.rmp, q95),
            rho_q1=rho_q1 or 0.0, rho_q32=self.rho_of_q(1.5, q95) or 0.0, rho_q21=self.rho_of_q(2.0, q95) or 0.0,
            lp=lp, tau_sd=tau_sd, chi_scale=self.chi_scale,
        )
        self.profiles = dict(
            rho=r, te=self.te, ti=self.ti, ne=self.ne, q=self._q_profile(q95),
            p_alpha=p_alpha_dep, p_aux=q_nb + p_ec_abs * prof_ec + p_ic_abs * prof_ic,
            p_ohm=p_oh_d, p_rad=p_rad_d, chi_e=chi_e, chi_i=chi_i, p_fus=p_fus_d,
        )
        return ev

    # ------------------------------------------------------------------ sub-models
    def _gauss(self, center, width):
        g = np.exp(-0.5 * ((self.rho - center) / width) ** 2)
        s = float(np.sum(g * self.grid.volumes(self.vol)))
        return g / max(s, 1e-12)            # normalised so that integral = 1 (per MW / per 1e20/s)

    def _line_avg(self, ne):
        return float(np.trapezoid(ne, self.rho))

    def _alpha_ped(self, b0, q95):
        p = 2.0 * NT_TO_MJ * 1e6 * self.ne * 0.5 * (self.te + self.ti)      # Pa
        i0 = int(np.searchsorted(self.rho, RHO_PED - PED_WIDTH))
        dpdr = (p[i0] - p[-1]) / ((1.0 - self.rho[i0]) * self.a)
        return 2.0 * MU0 * q95 ** 2 * self.R0 / b0 ** 2 * dpdr

    def _alpha_crit(self, rmp, q95=3.0):
        shape = 0.5 * (1.0 + self.kappa ** 2 * (1.0 + 5.0 * self.delta ** 2))
        # higher edge magnetic shear at large q95 raises the ballooning limit
        shear = max(1.0, q95 / 3.2) ** 1.5
        return self.cfg.machine.alpha_crit * shape * shear * (0.85 if rmp else 1.0)

    def _ped_energy(self):
        mask = self.rho >= RHO_PED - 2 * PED_WIDTH
        vols = self.grid.volumes(self.vol)
        return 1.5 * NT_TO_MJ * float(np.sum((self.ne * (self.te + self.ti))[mask] * vols[mask]))

    def _elm(self, b0, mitigated, ev, cause):
        frac = 0.03 if mitigated else 0.10 + 0.04 * self.rng.random()
        w = np.clip((self.rho - (RHO_PED - 2 * PED_WIDTH)) / (2 * PED_WIDTH + 1 - RHO_PED), 0.0, 1.0)
        vols = self.grid.volumes(self.vol)
        w_before = 1.5 * NT_TO_MJ * float(np.sum(self.ne * (self.te + self.ti) * vols))
        f = 1.0 - frac * 2.5 * w
        self.te = self.te * f
        self.ti = self.ti * f
        self.ne = self.ne * (1.0 - 0.2 * frac * 2.5 * w)
        self.n_w *= 0.97
        self.n_seed *= 0.99
        w_after = 1.5 * NT_TO_MJ * float(np.sum(self.ne * (self.te + self.ti) * vols))
        dw = max(w_before - w_after, 0.0)
        self.elm_count += 1
        self.elm_times.append(self.t)
        if len(self.elm_times) > 64:
            self.elm_times = self.elm_times[-64:]
        self.last_elm_dw = dw
        self.elm_dump_energy += dw
        self.p_elm_avg += dw / 1.0
        # divertor heat-impact factor of the transient (MJ m^-2 s^-0.5)
        lam = sc.eich_lambda_q(geo.poloidal_field(self.ip, self.a, self.kappa))
        a_elm = 2 * math.pi * self.R0 * lam * self.cfg.blanket.divertor_spread * 4.0
        self.last_elm_hif = 0.5 * dw / a_elm / math.sqrt(0.4e-3)

    def _elm_freq(self):
        ts = [t for t in self.elm_times if self.t - t < 2.0]
        if len(ts) < 2:
            return 0.0
        return (len(ts) - 1) / max(ts[-1] - ts[0], 1e-3)

    def _flatten(self, f, rmix):
        vols = self.grid.volumes(self.vol)
        mask = self.rho <= rmix
        if mask.sum() < 2:
            return f
        avg = float(np.sum(f[mask] * vols[mask]) / np.sum(vols[mask]))
        g = f.copy()
        g[mask] = avg
        return g

    def _sawtooth(self, q95, beta_n, ev):
        rq1 = self.rho_of_q(1.0, q95)
        if rq1 is None:
            rq1 = 0.3
        rmix = min(0.6, 1.4 * rq1)
        for name in ("te", "ti"):
            prof = getattr(self, name)
            pn = self._flatten(prof * self.ne, rmix)
            nflat = self._flatten(self.ne, rmix)
            setattr(self, name, pn / nflat)
        self.ne = self._flatten(self.ne, rmix)
        if self.saw_last > 0:
            self.saw_period = self.t - self.saw_last
        self.saw_last = self.t
        self.saw_count += 1
        self.q0 = 1.03
        # large sawteeth seed neoclassical tearing modes at high beta
        if self.ntm["m"] == 0:
            p = np.clip((beta_n - 1.9) / 1.2, 0.0, 0.85) * min(1.0, math.sqrt(max(self.saw_period, 0.0) / 8.0))
            if self.rng.random() < p:
                if beta_n > 2.4 and self.rng.random() < 0.4:
                    self._start_ntm(2, 1, ev)
                else:
                    self._start_ntm(3, 2, ev)

    def _start_ntm(self, m, n, ev):
        self.ntm.update(m=m, n=n, w=0.01 * self.a, locked=False, onset=self.t)
        ev.append(Event("NTM", f"{m}/{n} neoclassical tearing mode onset", "WARN"))

    def _ntm_step(self, dt, beta_n, q95, act, p_ec_abs, rho_ec, ev):
        nt = self.ntm
        if nt["m"] == 0:
            return
        q_res = nt["m"] / nt["n"]
        rho_s = self.rho_of_q(q_res, q95)
        beta_marg = 1.4 if nt["n"] == 2 else 1.1
        w_sat = 0.12 * self.a * max(0.0, (beta_n - beta_marg) / max(beta_n, 0.1)) * (1.5 if nt["n"] == 1 else 1.0)
        stab = 0.0
        if rho_s is not None and p_ec_abs > 0:
            align = math.exp(-((rho_ec - rho_s) / 0.04) ** 2)
            stab = p_ec_abs * align / (6.0 * (self.R0 / 6.2) * (1.5 if nt["n"] == 1 else 1.0))
        tau_w = 1.0 + 0.5 * self.a
        dw = ((w_sat - nt["w"]) - stab * 0.12 * self.a) / tau_w * dt
        nt["w"] = max(0.0, nt["w"] + dw)
        if nt["w"] < 0.004 * self.a and self.t - nt["onset"] > 0.5:
            ev.append(Event("NTM", f"{nt['m']}/{nt['n']} NTM stabilised", "INFO"))
            nt.update(m=0, n=0, w=0.0, locked=False)
            return
        if nt["n"] == 1 and not nt["locked"]:
            torque_ok = act.p_nbi > 0.25 * self.cfg.heating.nbi_max and act.p_nbi > 5.0
            if nt["w"] > 0.07 * self.a and not torque_ok:
                nt["locked"] = True
                nt["lock_t"] = self.t
                ev.append(Event("LOCK", "2/1 mode locked to wall (rotation lost)", "ALARM"))

    def trigger_disruption(self, cause, ev, vde=False, mitigated=False):
        if self.disrupt is not None:
            return
        w = self.out.get("w_th", 0.0) if self.out else 0.0
        mitigated = mitigated or self.dms_fired
        ip0 = self.ip
        p_re = 0.0 if mitigated else 1.0 - math.exp(-(ip0 / 6.0) ** 2)
        re = self.rng.random() < p_re
        tcq = self.cfg.machine.t_cq_min_ms * 1e-3 * (1.4 if mitigated else (0.7 if vde else 1.0))
        self.disrupt = dict(cause=cause, t0=self.t, w_tq=w, ip0=ip0, tcq=tcq, vde=vde,
                            mitigated=mitigated, re=re, i_re=0.0, phase="TQ", wall_energy=0.0)
        ev.append(Event("DISRUPTION", f"DISRUPTION: {cause}  (Ip={ip0:.2f} MA, W={w:.0f} MJ, "
                        f"{'mitigated' if mitigated else 'UNMITIGATED'})", "ALARM", dict(self.disrupt)))

    def _disruption_step(self, dt, act, ev):
        d = self.disrupt
        if d["phase"] == "TQ":
            self.te = np.full_like(self.te, 0.008)
            self.ti = np.full_like(self.ti, 0.008)
            d["phase"] = "CQ"
            if act.dms_fire and not d["mitigated"]:
                d["mitigated"] = True
        if d["phase"] == "CQ":
            self.ip *= math.exp(-dt / d["tcq"])
            if d["re"] and d["i_re"] == 0.0 and self.ip < 0.6 * d["ip0"]:
                d["i_re"] = 0.55 * d["ip0"]
                d["phase"] = "RE"
                ev.append(Event("RE", f"runaway electron beam formed  I_RE={d['i_re']:.1f} MA", "ALARM"))
            elif self.ip < 0.02:
                self._end_disruption(ev)
        elif d["phase"] == "RE":
            self.ip = d["i_re"]
            d["i_re"] *= math.exp(-dt / 0.35)
            if self.t - d["t0"] > 0.6 or d["i_re"] < 0.05:
                self._end_disruption(ev)
        self.out.update(ip=self.ip, w_th=0.0, p_fus=0.0, p_alpha=0.0, p_neut=0.0, te0=0.008, ti0=0.008,
                        mode="DIS", p_heat=0.0, p_rad=0.0, p_sep=0.0, beta_n=0.0, q_plasma=0.0)

    def _end_disruption(self, ev):
        self.alive = False
        self.terminated_reason = "disruption: " + self.disrupt["cause"]
        self.ip = 0.0
        self.ne = np.full_like(self.ne, 0.001)
        ev.append(Event("END", "plasma current quench complete", "WARN", dict(self.disrupt)))

    def set_w_source(self, rate):
        self._w_source = rate

    def set_marfe(self, flag: bool):
        self._div_marfe = flag
