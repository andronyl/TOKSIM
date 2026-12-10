//! Radiative losses: bremsstrahlung, coronal line radiation (log-normal fits to
//! published L_z(Te) tabulations, factor ~2 accuracy) and synchrotron.
use serde::{Deserialize, Serialize};

/// Impurity species.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub enum Species {
    /// Helium.
    He,
    /// Beryllium.
    Be,
    /// Nitrogen.
    N,
    /// Neon.
    Ne,
    /// Argon.
    Ar,
    /// Krypton.
    Kr,
    /// Tungsten.
    W,
}

/// Species that can be seeded to radiate in the divertor.
pub const SEED_SPECIES: [Species; 4] = [Species::N, Species::Ne, Species::Ar, Species::Kr];

impl Species {
    /// Parse.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "He" => Species::He,
            "Be" => Species::Be,
            "N" => Species::N,
            "Ne" => Species::Ne,
            "Ar" => Species::Ar,
            "Kr" => Species::Kr,
            "W" => Species::W,
            _ => return None,
        })
    }
    /// Name.
    pub fn name(self) -> &'static str {
        match self {
            Species::He => "He",
            Species::Be => "Be",
            Species::N => "N",
            Species::Ne => "Ne",
            Species::Ar => "Ar",
            Species::Kr => "Kr",
            Species::W => "W",
        }
    }
    /// Z.
    pub fn z(self) -> f64 {
        match self {
            Species::He => 2.0,
            Species::Be => 4.0,
            Species::N => 7.0,
            Species::Ne => 10.0,
            Species::Ar => 18.0,
            Species::Kr => 36.0,
            Species::W => 74.0,
        }
    }
    /// (log10 Te_peak \[keV\], peak L_z \[W m^3\], width \[decades\])
    fn lines(self) -> &'static [(f64, f64, f64)] {
        match self {
            Species::He => &[(-2.0, 2.0e-33, 0.30)],
            Species::Be => &[(-2.0, 3.0e-32, 0.30), (-1.3, 1.0e-33, 0.40)],
            Species::N => &[(-1.9, 1.0e-31, 0.30), (-1.2, 5.0e-33, 0.30), (0.5, 1.0e-34, 0.50)],
            Species::Ne => &[(-1.5, 5.0e-32, 0.30), (-0.8, 6.0e-33, 0.30), (0.5, 3.0e-34, 0.60)],
            Species::Ar => &[(-1.7, 2.0e-31, 0.35), (-0.6, 3.0e-32, 0.30), (0.3, 6.0e-33, 0.60)],
            Species::Kr => &[(-1.4, 2.5e-31, 0.40), (0.0, 5.0e-32, 0.40), (1.0, 1.5e-32, 0.60)],
            Species::W => &[(-1.2, 1.5e-31, 0.50), (0.2, 5.0e-32, 0.35), (1.3, 1.5e-32, 1.00)],
        }
    }
}

/// Line radiation cooling rate L_z \[W m^3\].
pub fn cooling_rate(sp: Species, te: f64) -> f64 {
    let lt = te.max(1.0e-3).log10();
    let mut total = 0.0;
    for &(lpk, amp, w) in sp.lines() {
        let x = (lt - lpk) / w;
        total += amp * (-0.5 * x * x).exp();
    }
    total
}

/// Mean ionisation state in coronal equilibrium.
pub fn mean_charge(sp: Species, te: f64) -> f64 {
    let te = te.max(1.0e-3);
    let t_half = match sp {
        Species::He => 0.002,
        Species::Be => 0.004,
        Species::N => 0.006,
        Species::Ne => 0.02,
        Species::Ar => 0.08,
        Species::Kr => 0.4,
        Species::W => return (14.0 + 18.0 * (1.0 + 10.0 * te).log10()).clamp(1.0, 74.0),
    };
    sp.z() * te / (te + t_half)
}

/// Bremsstrahlung \[MW/m^3\].
#[inline]
pub fn bremsstrahlung(ne20: f64, te: f64, zeff: f64) -> f64 {
    5.35e-3 * zeff * ne20 * ne20 * te.max(1.0e-3).sqrt()
}

/// Line radiation \[MW/m^3\] for n_z = conc * n_e, with L_z evaluated at T_e >= t_floor.
#[inline]
pub fn line_radiation(ne20: f64, conc: f64, sp: Species, te: f64, t_floor: f64) -> f64 {
    if conc <= 0.0 {
        return 0.0;
    }
    1.0e34 * ne20 * ne20 * conc * cooling_rate(sp, te.max(t_floor))
}

/// Net synchrotron loss \[MW/m^3\] with an opacity/wall-reflection factor; writes into `out`.
pub fn synchrotron_into(ne: &[f64], te: &[f64], b_t: f64, a: f64, refl: f64, out: &mut [f64]) {
    let nbar = (ne.iter().map(|&x| x.max(1.0e-4)).sum::<f64>() / ne.len() as f64).max(1.0e-3);
    for i in 0..ne.len() {
        let n = ne[i].max(1.0e-4);
        let t = te[i];
        let raw = 6.2e-17 * b_t * b_t * n * 1.0e20 * t * (1.0 + t / 204.0) * 1.0e-6;
        let tr = 0.0076 * ((1.0 - refl) * b_t / (a * nbar)).sqrt() * (t.max(0.0) / 10.0).sqrt();
        out[i] = raw * tr.clamp(0.0, 1.0);
    }
}
