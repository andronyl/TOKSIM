"""Plasma shape, flux-surface geometry and engineering scalings."""
from __future__ import annotations

import math

import numpy as np

from .constants import MU0


def plasma_volume(R0, a, kappa, delta=0.0):
    return 2.0 * math.pi ** 2 * R0 * a * a * kappa * (1.0 - 0.08 * delta)


def plasma_surface(R0, a, kappa):
    return 4.0 * math.pi ** 2 * R0 * a * math.sqrt(0.5 * (1.0 + kappa ** 2))


def cross_section_area(a, kappa):
    return math.pi * a * a * kappa


def poloidal_circumference(a, kappa):
    return 2.0 * math.pi * a * math.sqrt(0.5 * (1.0 + kappa ** 2))


def q95(R0, a, kappa, delta, b0, ip_ma):
    """ITER Physics Basis q95 shaping formula."""
    if ip_ma <= 1.0e-3:
        return 99.0
    eps = a / R0
    shape = 0.5 * (1.0 + kappa ** 2 * (1.0 + 2.0 * delta ** 2 - 1.2 * delta ** 3))
    aspect = (1.17 - 0.65 * eps) / (1.0 - eps ** 2) ** 2
    return min(99.0, 5.0 * a * a * b0 / (R0 * ip_ma) * shape * aspect)


def greenwald_density(ip_ma, a):
    """Greenwald density limit [1e20 m^-3]."""
    return ip_ma / (math.pi * a * a)


def poloidal_field(ip_ma, a, kappa):
    return MU0 * ip_ma * 1.0e6 / poloidal_circumference(a, kappa)


def plasma_inductance(R0, a, kappa, li):
    """External + internal self-inductance [H]."""
    return MU0 * R0 * (math.log(8.0 * R0 / (a * math.sqrt(kappa))) - 2.0 + 0.5 * li)


def grad_rho_sq(a, kappa):
    """Flux-surface average <|grad rho|^2> for an elliptical cross-section [1/m^2]."""
    return (1.0 + kappa ** 2) / (2.0 * kappa ** 2 * a * a)


def flux_surface(R0, a, kappa, delta, rho, shift, n=96, zoff=0.0):
    """Miller-parameterised flux surface. Returns (R, Z) arrays.

    Elongation and triangularity are ramped from the axis outwards as observed in
    equilibrium reconstructions; the Shafranov shift is largest on axis.
    """
    th = np.linspace(0.0, 2.0 * math.pi, n)
    k = 1.0 + (kappa - 1.0) * (0.55 + 0.45 * rho)
    d = delta * rho ** 1.5
    r = rho * a
    R = R0 + shift * (1.0 - rho ** 2) + r * np.cos(th + np.arcsin(np.clip(d, -0.95, 0.95)) * np.sin(th))
    Z = zoff + k * r * np.sin(th)
    return R, Z


def separatrix(R0, a, kappa, delta, n=160, double_null=False, zoff=0.0):
    """Approximate single-null separatrix (closed LCFS part plus divertor legs)."""
    th = np.linspace(0.0, 2.0 * math.pi, n)
    dd = math.asin(max(-0.95, min(0.95, delta)))
    R = R0 + a * np.cos(th + dd * np.sin(th))
    Z = kappa * a * np.sin(th)
    if not double_null:
        # sharpen lower half into an X-point
        lower = Z < 0
        s = np.sin(th[lower])
        Z[lower] = kappa * a * 1.08 * -np.abs(s) ** 0.82
    return R, Z + zoff
