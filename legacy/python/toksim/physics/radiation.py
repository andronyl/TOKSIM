"""Radiative loss models.

* Bremsstrahlung: standard non-relativistic hydrogenic expression.
* Line radiation: coronal-equilibrium cooling rates L_z(Te) represented as a sum of
  log-normal components fitted by eye to published tabulations (Post et al. 1977,
  Puetterich et al. 2010, Mavrin 2018).  Accuracy is roughly a factor of 2, which is
  adequate for a plant-level simulator but not for detailed divertor design.
* Synchrotron: Trubnikov-type local estimate with a global wall-reflection /
  opacity transparency factor.
"""
from __future__ import annotations

import numpy as np

# Species data: Z_max, (log10 Te_peak [keV], peak L_z [W m^3], width [decades]) components
SPECIES = {
    "He": {"Z": 2, "A": 4.0, "lines": [(-2.0, 2.0e-33, 0.30)]},
    "Be": {"Z": 4, "A": 9.0, "lines": [(-2.0, 3.0e-32, 0.30), (-1.3, 1.0e-33, 0.40)]},
    "N": {"Z": 7, "A": 14.0, "lines": [(-1.9, 1.0e-31, 0.30), (-1.2, 5.0e-33, 0.30), (0.5, 1.0e-34, 0.50)]},
    "Ne": {"Z": 10, "A": 20.2, "lines": [(-1.5, 5.0e-32, 0.30), (-0.8, 6.0e-33, 0.30), (0.5, 3.0e-34, 0.60)]},
    "Ar": {"Z": 18, "A": 39.9, "lines": [(-1.7, 2.0e-31, 0.35), (-0.6, 3.0e-32, 0.30), (0.3, 6.0e-33, 0.60)]},
    "Kr": {"Z": 36, "A": 83.8, "lines": [(-1.4, 2.5e-31, 0.40), (0.0, 5.0e-32, 0.40), (1.0, 1.5e-32, 0.60)]},
    "W": {"Z": 74, "A": 183.8, "lines": [(-1.2, 1.5e-31, 0.50), (0.2, 5.0e-32, 0.35), (1.3, 1.5e-32, 1.00)]},
}

SEED_SPECIES = ("N", "Ne", "Ar", "Kr")


def cooling_rate(species: str, te_kev):
    """Line-radiation cooling rate L_z [W m^3] at electron temperature te_kev."""
    te = np.maximum(np.asarray(te_kev, dtype=float), 1.0e-3)
    lt = np.log10(te)
    total = np.zeros_like(lt)
    for lpk, amp, w in SPECIES[species]["lines"]:
        total = total + amp * np.exp(-0.5 * ((lt - lpk) / w) ** 2)
    return total


def mean_charge(species: str, te_kev):
    """Approximate mean ionisation state in coronal equilibrium."""
    te = np.maximum(np.asarray(te_kev, dtype=float), 1.0e-3)
    zmax = SPECIES[species]["Z"]
    if species == "W":
        return np.clip(14.0 + 18.0 * np.log10(1.0 + 10.0 * te), 1.0, 74.0)
    t_half = {"He": 0.002, "Be": 0.004, "N": 0.006, "Ne": 0.02, "Ar": 0.08, "Kr": 0.4}[species]
    return zmax * te / (te + t_half)


def bremsstrahlung(ne20, te_kev, zeff):
    """Bremsstrahlung power density [MW/m^3]."""
    return 5.35e-3 * zeff * ne20 ** 2 * np.sqrt(np.maximum(te_kev, 1.0e-3))


def line_radiation(ne20, conc, species: str, te_kev, t_floor=0.05):
    """Line radiation power density [MW/m^3] for impurity with n_z = conc * n_e.

    Inside the separatrix the cooling rate is evaluated no lower than t_floor: the
    low-temperature emission peaks belong to the scrape-off layer and divertor,
    which are handled by the divertor model, and transient cold pellet clouds are
    far from coronal equilibrium."""
    return 1.0e34 * ne20 ** 2 * conc * cooling_rate(species, np.maximum(te_kev, t_floor))


def synchrotron(ne20, te_kev, b_t, a_minor, wall_reflectivity=0.6):
    """Net synchrotron loss density [MW/m^3] including an opacity/reflection factor."""
    ne20 = np.maximum(ne20, 1.0e-4)
    raw = 6.2e-17 * b_t ** 2 * ne20 * 1.0e20 * te_kev * (1.0 + te_kev / 204.0) * 1.0e-6
    nbar = max(float(np.mean(ne20)), 1.0e-3)
    transparency = 0.0076 * np.sqrt((1.0 - wall_reflectivity) * b_t / (a_minor * nbar)) \
        * np.sqrt(np.maximum(te_kev, 0.0) / 10.0)
    return raw * np.clip(transparency, 0.0, 1.0)
