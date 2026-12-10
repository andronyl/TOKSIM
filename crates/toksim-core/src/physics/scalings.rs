//! Empirical scalings and reduced kinetic models.
use std::f64::consts::PI;

/// IPB98(y,2) thermal energy confinement time \[s\].
#[allow(clippy::too_many_arguments)]
pub fn tau_ipb98y2(ip: f64, b0: f64, p: f64, nbar19: f64, m: f64, r0: f64, eps: f64, kappa_a: f64) -> f64 {
    let p = p.max(0.05);
    let nbar19 = nbar19.max(0.05);
    let ip = ip.max(0.05);
    0.0562 * ip.powf(0.93) * b0.powf(0.15) * p.powf(-0.69) * nbar19.powf(0.41) * m.powf(0.19) * r0.powf(1.97) * eps.powf(0.58) * kappa_a.powf(0.78)
}

/// L-H threshold (Martin 2008, isotope corrected, low-density branch). Returns (P_LH, n_min).
pub fn p_lh_martin08(nbar20: f64, b0: f64, surface: f64, m_amu: f64, ip: f64, a: f64, r0: f64) -> (f64, f64) {
    let nbar20 = nbar20.max(1.0e-3);
    let n_min = 0.07 * ip.max(0.1).powf(0.34) * b0.powf(0.62) * a.powf(-0.95) * (r0 / a).powf(0.4);
    let n_eff = nbar20.max(n_min);
    let mut p = 0.0488 * n_eff.powf(0.717) * b0.powf(0.803) * surface.powf(0.941) * (2.0 / m_amu);
    if nbar20 < n_min {
        p *= (n_min / nbar20).powf(1.5);
    }
    (p, n_min)
}

/// Fraction of a fast ion's energy given to thermal ions (Stix).
#[inline]
pub fn stix_ion_fraction(e0: f64, ec: f64) -> f64 {
    let x = (e0 / ec.max(1.0e-6)).max(1.0e-6);
    let sx = x.sqrt();
    let s3 = 3.0f64.sqrt();
    let g = (1.0 / x) * ((1.0 / 3.0) * ((1.0 - sx + x) / ((1.0 + sx) * (1.0 + sx))).ln() + (2.0 / s3) * (((2.0 * sx - 1.0) / s3).atan() + PI / 6.0));
    g.clamp(0.0, 1.0)
}

/// Slowing-down critical energy \[keV\].
#[inline]
pub fn critical_energy(te: f64, a_fast: f64, f_t: f64) -> f64 {
    let s = (1.0 - f_t) / 2.014 + f_t / 3.016;
    14.8 * a_fast * te.max(1.0e-3) * s.powf(2.0 / 3.0)
}

/// Coulomb logarithm for density `ne20` \[1e20 m^-3\] and electron temperature `te` \[keV\].
#[inline]
pub fn coulomb_log(ne20: f64, te: f64) -> f64 {
    (15.2 - 0.5 * ne20.max(1.0e-4).ln() + te.max(1.0e-3).ln()).clamp(8.0, 25.0)
}

/// Parallel Spitzer resistivity \[Ohm m\].
#[inline]
pub fn spitzer_resistivity(te: f64, zeff: f64, ne20: f64) -> f64 {
    1.65e-9 * zeff * coulomb_log(ne20, te) / te.max(5.0e-3).powf(1.5)
}

/// Alpha particle slowing-down time \[s\].
pub fn alpha_slowing_time(te: f64, ne20: f64) -> f64 {
    let lnl = coulomb_log(ne20, te);
    let ts = 6.27e8 * 4.0 * (1000.0 * te.max(0.05)).powf(1.5) / (4.0 * ne20.max(1e-3) * 1.0e14 * lnl);
    let x = 3518.0 / (33.0 * te.max(0.05));
    ts / 3.0 * (1.0 + x.powf(1.5)).ln()
}

/// Scrape-off-layer power width \[m\] (Eich 2013).
pub fn eich_lambda_q(bpol: f64) -> f64 {
    0.63e-3 * bpol.max(0.05).powf(-1.19)
}
