//! Maxwellian-averaged fusion reactivities (Bosch & Hale, Nucl. Fusion 32 (1992) 611).
//! Input ion temperature in keV, output `<sigma v>` in m^3/s.

struct Coeffs {
    bg: f64,
    mrc2: f64,
    c: [f64; 7],
    tmin: f64,
    tmax: f64,
}

const DT: Coeffs =
    Coeffs { bg: 34.3827, mrc2: 1124656.0, c: [1.17302e-9, 1.51361e-2, 7.51886e-2, 4.60643e-3, 1.35000e-2, -1.06750e-4, 1.36600e-5], tmin: 0.2, tmax: 100.0 };
const DD_PT: Coeffs = Coeffs { bg: 31.3970, mrc2: 937814.0, c: [5.65718e-12, 3.41267e-3, 1.99167e-3, 0.0, 1.05060e-5, 0.0, 0.0], tmin: 0.2, tmax: 100.0 };
const DD_NHE3: Coeffs = Coeffs { bg: 31.3970, mrc2: 937814.0, c: [5.43360e-12, 5.85778e-3, 7.68222e-3, 0.0, -2.96400e-6, 0.0, 0.0], tmin: 0.2, tmax: 100.0 };
const DHE3: Coeffs =
    Coeffs { bg: 68.7508, mrc2: 1124572.0, c: [5.51036e-10, 6.41918e-3, -2.02896e-3, -1.91080e-5, 1.35776e-4, 0.0, 0.0], tmin: 0.5, tmax: 190.0 };

#[inline]
fn bosch_hale(t: f64, k: &Coeffs) -> f64 {
    let t = t.clamp(k.tmin, k.tmax);
    let [c1, c2, c3, c4, c5, c6, c7] = k.c;
    let num = t * (c2 + t * (c4 + t * c6));
    let den = 1.0 + t * (c3 + t * (c5 + t * c7));
    let theta = t / (1.0 - num / den);
    let xi = (k.bg * k.bg / (4.0 * theta)).powf(1.0 / 3.0);
    let sv_cm3 = c1 * theta * (xi / (k.mrc2 * t * t * t)).sqrt() * (-3.0 * xi).exp();
    sv_cm3 * 1.0e-6
}

/// D-T fusion reactivity `<sigma v>` \[m^3/s\] at ion temperature `t` \[keV\].
pub fn sigv_dt(t: f64) -> f64 {
    bosch_hale(t, &DT)
}
/// D-D (to T and p) reactivity \[m^3/s\] at `t` \[keV\].
pub fn sigv_dd_pt(t: f64) -> f64 {
    bosch_hale(t, &DD_PT)
}
/// D-D (to He-3 and n) reactivity \[m^3/s\] at `t` \[keV\].
pub fn sigv_dd_nhe3(t: f64) -> f64 {
    bosch_hale(t, &DD_NHE3)
}
/// D-He3 reactivity \[m^3/s\] at `t` \[keV\].
pub fn sigv_dhe3(t: f64) -> f64 {
    bosch_hale(t, &DHE3)
}
