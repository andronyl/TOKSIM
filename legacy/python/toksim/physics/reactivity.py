"""Maxwellian-averaged fusion reactivities.

Parameterisation of H.-S. Bosch and G. M. Hale, Nucl. Fusion 32 (1992) 611,
valid for 0.2 <= T <= 100 keV (D-T, D-D) and 0.5 <= T <= 190 keV (D-He3).
Outside that range the input temperature is clamped.

All functions take ion temperature in keV (scalar or ndarray) and return
<sigma v> in m^3/s.
"""
from __future__ import annotations

import numpy as np

# name: (B_G [keV^0.5], m_r c^2 [keV], C1..C7, T_min, T_max)
_COEFFS = {
    "DT": (34.3827, 1124656.0,
           (1.17302e-9, 1.51361e-2, 7.51886e-2, 4.60643e-3, 1.35000e-2, -1.06750e-4, 1.36600e-5),
           0.2, 100.0),
    "DD_pT": (31.3970, 937814.0,
              (5.65718e-12, 3.41267e-3, 1.99167e-3, 0.0, 1.05060e-5, 0.0, 0.0),
              0.2, 100.0),
    "DD_nHe3": (31.3970, 937814.0,
                (5.43360e-12, 5.85778e-3, 7.68222e-3, 0.0, -2.96400e-6, 0.0, 0.0),
                0.2, 100.0),
    "DHe3": (68.7508, 1124572.0,
             (5.51036e-10, 6.41918e-3, -2.02896e-3, -1.91080e-5, 1.35776e-4, 0.0, 0.0),
             0.5, 190.0),
}


def _bosch_hale(T, key: str):
    bg, mrc2, c, tmin, tmax = _COEFFS[key]
    T = np.clip(np.asarray(T, dtype=float), tmin, tmax)
    c1, c2, c3, c4, c5, c6, c7 = c
    num = T * (c2 + T * (c4 + T * c6))
    den = 1.0 + T * (c3 + T * (c5 + T * c7))
    theta = T / (1.0 - num / den)
    xi = (bg * bg / (4.0 * theta)) ** (1.0 / 3.0)
    sv_cm3 = c1 * theta * np.sqrt(xi / (mrc2 * T ** 3)) * np.exp(-3.0 * xi)
    return sv_cm3 * 1.0e-6


def sigv_dt(T):
    """D + T -> He4 (3.52 MeV) + n (14.07 MeV)."""
    return _bosch_hale(T, "DT")


def sigv_dd_pt(T):
    """D + D -> T (1.01 MeV) + p (3.02 MeV)."""
    return _bosch_hale(T, "DD_pT")


def sigv_dd_nhe3(T):
    """D + D -> He3 (0.82 MeV) + n (2.45 MeV)."""
    return _bosch_hale(T, "DD_nHe3")


def sigv_dhe3(T):
    """D + He3 -> He4 (3.6 MeV) + p (14.7 MeV)."""
    return _bosch_hale(T, "DHe3")
