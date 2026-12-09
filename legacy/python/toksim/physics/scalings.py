"""Empirical scalings and reduced kinetic models."""
from __future__ import annotations

import math

import numpy as np


def tau_ipb98y2(ip_ma, b0, p_mw, nbar19, m_amu, R0, eps, kappa_a):
    """IPB98(y,2) H-mode thermal energy confinement time [s]."""
    p_mw = max(p_mw, 0.05)
    nbar19 = max(nbar19, 0.05)
    ip_ma = max(ip_ma, 0.05)
    return (0.0562 * ip_ma ** 0.93 * b0 ** 0.15 * p_mw ** -0.69 * nbar19 ** 0.41
            * m_amu ** 0.19 * R0 ** 1.97 * eps ** 0.58 * kappa_a ** 0.78)


def p_lh_martin08(nbar20, b0, surface, m_amu, ip_ma, a, R0):
    """L-H power threshold (Martin 2008) with isotope correction and the
    low-density branch of Ryter et al. (2014).  Returns (P_LH [MW], n_min [1e20])."""
    nbar20 = max(nbar20, 1.0e-3)
    n_min = 0.07 * max(ip_ma, 0.1) ** 0.34 * b0 ** 0.62 * a ** -0.95 * (R0 / a) ** 0.4
    n_eff = max(nbar20, n_min)
    p = 0.0488 * n_eff ** 0.717 * b0 ** 0.803 * surface ** 0.941 * (2.0 / m_amu)
    if nbar20 < n_min:
        p *= (n_min / nbar20) ** 1.5
    return p, n_min


def stix_ion_fraction(e0_kev, ec_kev):
    """Fraction of a fast ion's energy deposited on thermal ions during slowing down
    (Stix 1972).  x = E0/Ec."""
    x = np.maximum(np.asarray(e0_kev, dtype=float) / np.maximum(ec_kev, 1.0e-6), 1.0e-6)
    sx = np.sqrt(x)
    g = (1.0 / x) * ((1.0 / 3.0) * np.log((1.0 - sx + x) / (1.0 + sx) ** 2)
                     + (2.0 / math.sqrt(3.0)) * (np.arctan((2.0 * sx - 1.0) / math.sqrt(3.0)) + math.pi / 6.0))
    return np.clip(g, 0.0, 1.0)


def critical_energy(te_kev, a_fast, f_t):
    """Slowing-down critical energy [keV] for a fast ion of mass a_fast in a D-T plasma."""
    s = (1.0 - f_t) / 2.014 + f_t / 3.016
    return 14.8 * a_fast * np.maximum(te_kev, 1.0e-3) * s ** (2.0 / 3.0)


def coulomb_log(ne20, te_kev):
    return np.clip(15.2 - 0.5 * np.log(np.maximum(ne20, 1.0e-4)) + np.log(np.maximum(te_kev, 1.0e-3)), 8.0, 25.0)


def spitzer_resistivity(te_kev, zeff, ne20):
    """Parallel Spitzer resistivity [Ohm m]."""
    lnl = coulomb_log(ne20, te_kev)
    return 1.65e-9 * zeff * lnl / np.maximum(te_kev, 5.0e-3) ** 1.5


def alpha_slowing_time(te_kev, ne20):
    """Alpha particle slowing-down (thermalisation) time [s]."""
    lnl = coulomb_log(ne20, te_kev)
    ts = 6.27e8 * 4.0 * (1000.0 * max(te_kev, 0.05)) ** 1.5 / (4.0 * max(ne20, 1e-3) * 1.0e14 * lnl)
    x = 3518.0 / (33.0 * max(te_kev, 0.05))
    return ts / 3.0 * math.log(1.0 + x ** 1.5)


def eich_lambda_q(bpol):
    """Scrape-off-layer power width [m] (Eich 2013, regression #14)."""
    return 0.63e-3 * max(bpol, 0.05) ** -1.19
