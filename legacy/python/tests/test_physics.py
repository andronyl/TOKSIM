import math

import numpy as np
import pytest

from toksim.physics import geometry as geo
from toksim.physics import radiation as rad
from toksim.physics import reactivity as rx
from toksim.physics import scalings as sc
from toksim.physics.transport import RadialGrid, solve_energy, thomas


@pytest.mark.parametrize("t_kev, ref", [(10.0, 1.136e-22), (20.0, 4.330e-22), (50.0, 8.649e-22)])
def test_dt_reactivity_bosch_hale(t_kev, ref):
    assert float(rx.sigv_dt(t_kev)) == pytest.approx(ref, rel=0.02)


def test_dd_branches_comparable_and_below_dt():
    t = 20.0
    assert float(rx.sigv_dd_pt(t)) == pytest.approx(float(rx.sigv_dd_nhe3(t)), rel=0.3)
    assert float(rx.sigv_dd_pt(t)) < 0.02 * float(rx.sigv_dt(t))


def test_ipb98_iter_baseline():
    # ITER Q=10 baseline: about 3.6-3.7 s at H98 = 1
    tau = sc.tau_ipb98y2(15.0, 5.3, 87.0, 10.1, 2.5, 6.2, 2.0 / 6.2, 1.7)
    assert 3.0 < tau < 4.3


def test_greenwald_and_q95():
    assert geo.greenwald_density(15.0, 2.0) == pytest.approx(15.0 / (math.pi * 4.0))
    q95 = geo.q95(6.2, 2.0, 1.7, 0.33, 5.3, 15.0)
    assert 2.8 < q95 < 3.3


def test_line_radiation_tungsten_dominates_at_equal_concentration():
    ne = np.array([1.0])
    te = np.array([10.0])
    w = rad.line_radiation(ne, 1e-5, "W", te)[0]
    ne_ = rad.line_radiation(ne, 1e-5, "Ne", te)[0]
    assert w > 10 * ne_


def test_thomas_solver():
    n = 20
    a = np.full(n, -1.0)
    b = np.full(n, 4.0)
    c = np.full(n, -1.0)
    x_true = np.linspace(1, 2, n)
    d = b * x_true
    d[1:] += a[1:] * x_true[:-1]
    d[:-1] += c[:-1] * x_true[1:]
    a[0] = 0.0
    c[-1] = 0.0
    assert np.allclose(thomas(a, b, c, d), x_true)


def test_energy_equation_relaxes_to_edge_without_source():
    g = RadialGrid(41)
    vol = 800.0
    g1 = 0.2
    n = np.ones(41)
    t = 10.0 * (1 - g.rho ** 2) + 0.1
    chi = np.ones(len(g.rho_f)) * 1.0
    for _ in range(400):
        t, _ = solve_energy(g, vol, g1, n, n, t, chi, np.zeros(41), np.zeros(41), 0.1, 0.05, 0.016)
    assert np.all(t > 0)
    assert np.max(t) < 0.5
