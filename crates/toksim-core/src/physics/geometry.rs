//! Plasma shape, flux-surface geometry and engineering scalings.
use super::constants::MU0;
use std::f64::consts::PI;

/// Plasma volume \[m^3\] of a shaped cross-section.
pub fn plasma_volume(r0: f64, a: f64, kappa: f64, delta: f64) -> f64 {
    2.0 * PI * PI * r0 * a * a * kappa * (1.0 - 0.08 * delta)
}
/// Plasma surface area \[m^2\].
pub fn plasma_surface(r0: f64, a: f64, kappa: f64) -> f64 {
    4.0 * PI * PI * r0 * a * (0.5 * (1.0 + kappa * kappa)).sqrt()
}
/// Poloidal cross-section area \[m^2\].
pub fn cross_section_area(a: f64, kappa: f64) -> f64 {
    PI * a * a * kappa
}
/// Poloidal circumference of the boundary \[m\].
pub fn poloidal_circumference(a: f64, kappa: f64) -> f64 {
    2.0 * PI * a * (0.5 * (1.0 + kappa * kappa)).sqrt()
}
/// ITER Physics Basis q95 shaping formula.
pub fn q95(r0: f64, a: f64, kappa: f64, delta: f64, b0: f64, ip: f64) -> f64 {
    if ip <= 1.0e-3 {
        return 99.0;
    }
    let eps = a / r0;
    let shape = 0.5 * (1.0 + kappa * kappa * (1.0 + 2.0 * delta * delta - 1.2 * delta.powi(3)));
    let aspect = (1.17 - 0.65 * eps) / (1.0 - eps * eps).powi(2);
    (5.0 * a * a * b0 / (r0 * ip) * shape * aspect).min(99.0)
}
/// Greenwald density limit \[1e20 m^-3\].
pub fn greenwald_density(ip: f64, a: f64) -> f64 {
    ip / (PI * a * a)
}
/// Average poloidal field at the boundary \[T\] for plasma current `ip` \[MA\].
pub fn poloidal_field(ip: f64, a: f64, kappa: f64) -> f64 {
    MU0 * ip * 1.0e6 / poloidal_circumference(a, kappa)
}
/// External + internal self-inductance \[H\].
pub fn plasma_inductance(r0: f64, a: f64, kappa: f64, li: f64) -> f64 {
    MU0 * r0 * ((8.0 * r0 / (a * kappa.sqrt())).ln() - 2.0 + 0.5 * li)
}
/// <|grad rho|^2> for an elliptical cross-section \[1/m^2\].
pub fn grad_rho_sq(a: f64, kappa: f64) -> f64 {
    (1.0 + kappa * kappa) / (2.0 * kappa * kappa * a * a)
}

/// Miller-parameterised flux surface (R, Z).
pub fn flux_surface(r0: f64, a: f64, kappa: f64, delta: f64, rho: f64, shift: f64, n: usize, zoff: f64) -> (Vec<f64>, Vec<f64>) {
    let k = 1.0 + (kappa - 1.0) * (0.55 + 0.45 * rho);
    let d = (delta * rho.powf(1.5)).clamp(-0.95, 0.95).asin();
    let r = rho * a;
    let mut rr = Vec::with_capacity(n);
    let mut zz = Vec::with_capacity(n);
    for i in 0..n {
        let th = 2.0 * PI * i as f64 / (n - 1) as f64;
        rr.push(r0 + shift * (1.0 - rho * rho) + r * (th + d * th.sin()).cos());
        zz.push(zoff + k * r * th.sin());
    }
    (rr, zz)
}

/// Approximate single-null separatrix (closed part with a sharpened X-point).
pub fn separatrix(r0: f64, a: f64, kappa: f64, delta: f64, n: usize, zoff: f64) -> (Vec<f64>, Vec<f64>) {
    let dd = delta.clamp(-0.95, 0.95).asin();
    let mut rr = Vec::with_capacity(n);
    let mut zz = Vec::with_capacity(n);
    for i in 0..n {
        let th = 2.0 * PI * i as f64 / (n - 1) as f64;
        rr.push(r0 + a * (th + dd * th.sin()).cos());
        let s = th.sin();
        let z = if s < 0.0 { kappa * a * 1.08 * -s.abs().powf(0.82) } else { kappa * a * s };
        zz.push(z + zoff);
    }
    (rr, zz)
}
