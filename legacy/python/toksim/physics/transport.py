"""Finite-volume radial transport solver (1.5-D, flux-surface averaged).

Grid: N nodes on normalised minor radius rho in [0, 1].  Node N-1 is the
separatrix and carries a Dirichlet boundary value.  Equations are advanced with a
fully implicit (backward Euler) step, which is unconditionally stable for the stiff
diffusion coefficients that appear during transport events.
"""
from __future__ import annotations

import numpy as np


def thomas(a, b, c, d):
    """Solve a tridiagonal system. a: sub-diagonal (a[0] unused), b: diagonal,
    c: super-diagonal (c[-1] unused), d: right-hand side.  Pure-Python loops are faster
    than numpy for the small systems used here."""
    n = len(d)
    cp = [0.0] * n
    dp = [0.0] * n
    cp[0] = c[0] / b[0]
    dp[0] = d[0] / b[0]
    for i in range(1, n):
        m = b[i] - a[i] * cp[i - 1]
        cp[i] = c[i] / m
        dp[i] = (d[i] - a[i] * dp[i - 1]) / m
    x = [0.0] * n
    x[-1] = dp[-1]
    for i in range(n - 2, -1, -1):
        x[i] = dp[i] - cp[i] * x[i + 1]
    return np.array(x)


class RadialGrid:
    def __init__(self, n: int = 41):
        self.n = n
        self.rho = np.linspace(0.0, 1.0, n)
        self.dr = 1.0 / (n - 1)
        self.rho_f = (np.arange(n - 1) + 0.5) * self.dr          # interior faces
        edges = np.concatenate(([0.0], self.rho_f, [1.0]))
        self.vol_frac = edges[1:] ** 2 - edges[:-1] ** 2        # fraction of total volume per cell

    def volumes(self, vtot):
        return vtot * self.vol_frac

    def face_geom(self, vtot, g1):
        """V'(rho_f) * <|grad rho|^2> / d_rho  [m]."""
        return 2.0 * vtot * self.rho_f * g1 / self.dr

    def integrate(self, f, vtot):
        """Volume integral of a node quantity."""
        return float(np.sum(f * self.volumes(vtot)))

    def face_avg(self, f):
        return 0.5 * (f[:-1] + f[1:])


def solve_energy(grid, vtot, g1, n_old, n_new, t_old, chi_f, q_src, k_imp, t_edge, dt, c_nt):
    """Advance one species temperature.

    1.5 C d(nT)/dt = div(C n chi grad T) + Q - K T          (MW/m^3)

    chi_f : face diffusivity [m^2/s]
    q_src : explicit source [MW/m^3] at nodes
    k_imp : implicit linear sink coefficient [MW/m^3/keV] at nodes (>=0)
    Returns new temperature array and the conducted power through the boundary [MW].
    """
    n = grid.n
    m = n - 1
    vol = grid.volumes(vtot)[:m]
    G = grid.face_geom(vtot, g1)
    nf = grid.face_avg(n_new)
    A = G * c_nt * nf * chi_f                          # MW/keV per face
    acc = 1.5 * c_nt * vol / dt
    a = np.zeros(m)
    b = acc * n_new[:m] + k_imp[:m] * vol
    c = np.zeros(m)
    d = acc * n_old[:m] * t_old[:m] + q_src[:m] * vol
    b[:m] += A[:m]
    b[1:m] += A[:m - 1]
    a[1:m] = -A[:m - 1]
    c[:m - 1] = -A[:m - 1]
    d[m - 1] += A[m - 1] * t_edge
    sol = thomas(a.tolist(), b.tolist(), c.tolist(), d.tolist())
    t_new = np.empty(n)
    t_new[:m] = sol
    t_new[m] = t_edge
    p_edge = A[m - 1] * (t_new[m - 1] - t_edge)
    return t_new, p_edge


def solve_density(grid, vtot, g1, n_old, d_f, pinch, src, n_edge, dt):
    """Advance electron density.  Flux = -D <|grad rho|^2> (dn/drho + pinch*rho*n).
    Returns new density and the outward particle flux at the boundary [1e20/s]."""
    n = grid.n
    m = n - 1
    vol = grid.volumes(vtot)[:m]
    G = grid.face_geom(vtot, g1) * d_f
    p = pinch * grid.rho_f * grid.dr
    lo = G * (1.0 - 0.5 * p)     # coefficient multiplying inner node in outward flux
    hi = G * (1.0 + 0.5 * p)     # coefficient multiplying outer node
    a = np.zeros(m)
    b = vol / dt
    c = np.zeros(m)
    dd = vol / dt * n_old[:m] + src[:m] * vol
    b = b + lo[:m]
    b[1:m] += hi[:m - 1]
    a[1:m] = -lo[:m - 1]
    c[:m - 1] = -hi[:m - 1]
    dd[m - 1] += hi[m - 1] * n_edge
    sol = thomas(a.tolist(), b.tolist(), c.tolist(), dd.tolist())
    n_new = np.empty(n)
    n_new[:m] = np.maximum(sol, 1.0e-4)
    n_new[m] = n_edge
    gamma_edge = lo[m - 1] * n_new[m - 1] - hi[m - 1] * n_edge
    return n_new, gamma_edge
