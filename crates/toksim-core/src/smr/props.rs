//! Water and steam property fits (good to a few percent between 0.1 and 18 MPa)
//! and six-group point reactor kinetics with an unconditionally stable implicit
//! integrator.
use serde::{Deserialize, Serialize};

/// Clausius-Clapeyron constant \[K\] matched to 100 C at 0.1013 MPa and 179.9 C at 1 MPa.
const CC_K: f64 = 4845.0;

/// Saturation temperature \[C\] at pressure \[MPa\]: Clausius-Clapeyron below
/// 1 MPa, a power law above (good to a few kelvin up to 18 MPa).
pub fn t_sat(p_mpa: f64) -> f64 {
    let p = p_mpa.max(0.005);
    if p >= 1.0 { 179.9 * p.powf(0.24) } else { 1.0 / (1.0 / 373.15 - (p / 0.101_325).ln() / CC_K) - 273.15 }
}

/// Saturation pressure \[MPa\] at temperature \[C\] (inverse of `t_sat`).
pub fn p_sat(t_c: f64) -> f64 {
    if t_c >= 179.9 {
        (t_c / 179.9).powf(1.0 / 0.24)
    } else {
        let tk = t_c.max(5.0) + 273.15;
        0.101_325 * (CC_K * (1.0 / 373.15 - 1.0 / tk)).exp()
    }
}

/// Compressed / saturated liquid density \[kg/m3\].
pub fn rho_l(t_c: f64) -> f64 {
    let t = t_c.clamp(10.0, 360.0);
    (1001.0 - 0.08 * t - 0.0029 * t * t).max(520.0)
}

/// Saturated steam density \[kg/m3\].
pub fn rho_g(p_mpa: f64) -> f64 {
    (5.0 * p_mpa + 0.02 * p_mpa * p_mpa).max(0.05)
}

/// Liquid specific heat \[J/kg K\].
pub fn cp_l(t_c: f64) -> f64 {
    let t = t_c.clamp(10.0, 345.0);
    4200.0 + 0.0145 * t * t
}

/// Latent heat \[J/kg\] at pressure \[MPa\] (Watson correlation).
pub fn h_fg(p_mpa: f64) -> f64 {
    let ts = t_sat(p_mpa).min(373.0);
    2.257e6 * ((374.1 - ts) / 274.1).max(0.0).powf(0.38)
}

/// Critical (choked) mass flux \[kg/m2 s\] for a break: subcooled liquid,
/// two-phase (quality-weighted) or steam.
pub fn break_flux(p_mpa: f64, p_back_mpa: f64, rho_liq: f64, void: f64) -> f64 {
    let dp = ((p_mpa - p_back_mpa) * 1e6).max(0.0);
    let g_liq = 0.61 * (2.0 * rho_liq * dp).sqrt();
    let g_steam = 1460.0 * p_mpa.max(0.0);
    let a = void.clamp(0.0, 1.0);
    // two-phase critical flow falls steeply with void (homogeneous equilibrium)
    g_liq * (1.0 - a).powi(2) * 0.6 + g_liq * 0.4 * (1.0 - a) + g_steam * a * a
}

/// Delayed neutron fractions of the six precursor groups.
pub const BETA: [f64; 6] = [0.000215, 0.001424, 0.001274, 0.002568, 0.000748, 0.000273];
/// Decay constants of the six precursor groups \[1/s\].
pub const LAMBDA: [f64; 6] = [0.0124, 0.0305, 0.111, 0.301, 1.14, 3.01];
/// Total delayed neutron fraction.
pub const BETA_T: f64 = 0.0065;
/// prompt neutron generation time \[s\]
pub const GEN_TIME: f64 = 2.0e-5;

/// Decay heat groups (fraction of operating power, decay constant 1/s);
/// fit to the standard curve for long irradiation: 6 % at shutdown, 1.4 % at
/// 1 h, 0.6 % at 10 h, 0.5 % at 1 day.
pub const DECAY: [(f64, f64); 7] = [(0.012, 1.0), (0.012, 0.1), (0.010, 0.01), (0.010, 1e-3), (0.0085, 1e-4), (0.0045, 1e-5), (0.003, 1e-6)];
/// Decay heat fraction just after shutdown.
pub const DECAY_SUM: f64 = 0.06;

/// Point kinetics with six delayed neutron groups.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Kinetics {
    /// neutron population, normalised to 1 at rated fission power
    pub n: f64,
    /// Concentration.
    pub c: [f64; 6],
    /// decay-heat precursors (fraction of rated power)
    pub d: [f64; 7],
    /// iodine-135 and xenon-135, normalised (Sigma_f phi at rated = 1)
    pub iodine: f64,
    /// Xenon.
    pub xenon: f64,
    /// external neutron source (startup source), normalised
    pub source: f64,
    /// promethium-149 and samarium-149, normalised like xenon
    #[serde(default)]
    pub pm: f64,
    /// Samarium.
    #[serde(default)]
    pub sm: f64,
}

/// Startup neutron source strength \[n/s, normalised\]: about 1e-9 of rated flux
/// at a 5 % shutdown margin, so subcritical multiplication is visible on the
/// source range as criticality is approached.
pub const STARTUP_SOURCE: f64 = 2.5e-6;

/// I-135 decay constant \[1/s\].
pub const XE_LAMBDA_I: f64 = 2.87e-5;
/// Xe-135 decay constant \[1/s\].
pub const XE_LAMBDA_X: f64 = 2.09e-5;
/// Xe-135 burn-up rate at full power \[1/s\].
pub const XE_SIGMA_PHI: f64 = 6.0e-5;
/// I-135 fission yield.
pub const XE_GAMMA_I: f64 = 0.061;
/// Direct Xe-135 fission yield.
pub const XE_GAMMA_X: f64 = 0.003;

/// Pm-149 decay constant \[1/s\].
pub const SM_LAMBDA_PM: f64 = 3.63e-6;
/// Pm-149 fission yield.
pub const SM_GAMMA_PM: f64 = 0.0113;
/// Sm-149 burn-up rate at full power \[1/s\].
pub const SM_SIGMA_PHI: f64 = 1.1e-5;

/// Equilibrium promethium and samarium at power `n`.
pub fn samarium_eq(n: f64) -> (f64, f64) {
    let n = n.max(1e-3);
    (SM_GAMMA_PM * n / SM_LAMBDA_PM, SM_GAMMA_PM / SM_SIGMA_PHI)
}

/// Equilibrium iodine and xenon concentrations at relative power `n`.
pub fn xenon_eq(n: f64) -> (f64, f64) {
    let n = n.max(0.0);
    (XE_GAMMA_I * n / XE_LAMBDA_I, (XE_GAMMA_I + XE_GAMMA_X) * n / (XE_LAMBDA_X + XE_SIGMA_PHI * n))
}

impl Kinetics {
    /// Equilibrium at power fraction `n` (with equilibrium xenon if `xe`).
    pub fn equilibrium(n: f64, xe: bool) -> Self {
        let mut c = [0.0; 6];
        for i in 0..6 {
            c[i] = BETA[i] * n / (GEN_TIME * LAMBDA[i]);
        }
        let mut d = [0.0; 7];
        for (i, (a, _)) in DECAY.iter().enumerate() {
            d[i] = a * n;
        }
        let (iodine, xenon) = if xe { xenon_eq(n) } else { (0.0, 0.0) };
        let (pm, sm) = if xe { samarium_eq(n) } else { (0.0, 0.0) };
        Self { n, c, d, iodine, xenon, source: STARTUP_SOURCE, pm, sm }
    }

    /// Advance by `dt` with reactivity `rho` (absolute, not pcm), using
    /// implicit Euler substeps (stable for prompt-supercritical excursions).
    pub fn step(&mut self, rho: f64, dt: f64) {
        let sub = if rho > 0.5 * BETA_T { 40 } else { 10 };
        let h = dt / f64::from(sub);
        for _ in 0..sub {
            let mut num = self.n + h * self.source;
            let mut den = 1.0 - h * (rho - BETA_T) / GEN_TIME;
            for i in 0..6 {
                let k = 1.0 + h * LAMBDA[i];
                num += h * LAMBDA[i] * self.c[i] / k;
                den -= h * LAMBDA[i] * h * BETA[i] / GEN_TIME / k;
            }
            let n_new = (num / den).clamp(0.0, 1e4);
            for i in 0..6 {
                self.c[i] = (self.c[i] + h * BETA[i] / GEN_TIME * n_new) / (1.0 + h * LAMBDA[i]);
            }
            self.n = n_new;
        }
        // decay heat and xenon (slow; explicit is fine at 10 ms)
        for (i, (a, l)) in DECAY.iter().enumerate() {
            self.d[i] += dt * l * (a * self.n.min(3.0) - self.d[i]);
        }
        let phi = self.n.min(3.0);
        let di = XE_GAMMA_I * phi - XE_LAMBDA_I * self.iodine;
        let dx = XE_GAMMA_X * phi + XE_LAMBDA_I * self.iodine - XE_LAMBDA_X * self.xenon - XE_SIGMA_PHI * phi * self.xenon;
        self.iodine = (self.iodine + dt * di).max(0.0);
        self.xenon = (self.xenon + dt * dx).max(0.0);
        let dp = SM_GAMMA_PM * phi - SM_LAMBDA_PM * self.pm;
        let ds = SM_LAMBDA_PM * self.pm - SM_SIGMA_PHI * phi * self.sm;
        self.pm = (self.pm + dt * dp).max(0.0);
        self.sm = (self.sm + dt * ds).max(0.0);
    }

    /// Samarium relative to equilibrium at rated power.
    pub fn samarium_rel(&self) -> f64 {
        self.sm / samarium_eq(1.0).1
    }

    /// Decay heat as a fraction of rated thermal power.
    pub fn decay(&self) -> f64 {
        self.d.iter().sum()
    }

    /// Xenon relative to equilibrium at rated power.
    pub fn xenon_rel(&self) -> f64 {
        self.xenon / xenon_eq(1.0).1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saturation_fits() {
        assert!((t_sat(15.5) - 344.8).abs() < 4.0);
        assert!((t_sat(7.0) - 285.8).abs() < 3.0);
        assert!((t_sat(0.101_325) - 100.0).abs() < 0.2);
        assert!((t_sat(0.5) - 151.8).abs() < 4.0);
        assert!((p_sat(t_sat(0.3)) - 0.3).abs() < 1e-6);
        assert!((t_sat(0.999) - t_sat(1.001)).abs() < 0.2);
        assert!((p_sat(t_sat(6.0)) - 6.0).abs() < 1e-6);
        assert!((h_fg(7.0) - 1.505e6).abs() < 0.08e6);
    }

    #[test]
    fn kinetics_equilibrium_is_steady_and_step_responds() {
        let mut k = Kinetics::equilibrium(1.0, true);
        for _ in 0..1000 {
            k.step(0.0, 0.01);
        }
        assert!((k.n - 1.0).abs() < 1e-3, "{}", k.n);
        // +100 pcm: positive stable period, power rises
        k.step(0.001, 1.0);
        assert!(k.n > 1.05 && k.n < 2.0, "{}", k.n);
        // scram: -5000 pcm, prompt drop to about beta/(beta-rho)
        let mut k = Kinetics::equilibrium(1.0, true);
        k.step(-0.05, 0.05);
        assert!(k.n < 0.2, "{}", k.n);
        // decay heat after a long shutdown
        let mut k = Kinetics::equilibrium(1.0, true);
        for _ in 0..3600 {
            k.step(-0.05, 1.0);
        }
        assert!((k.decay() - 0.0135).abs() < 0.003, "{}", k.decay());
        // xenon builds up after shutdown and peaks about 8 h later
        assert!(k.xenon_rel() > 1.05, "{}", k.xenon_rel());
        for _ in 0..(7 * 3600) {
            k.step(-0.05, 1.0);
        }
        assert!(k.xenon_rel() > 1.5, "xenon peak {}", k.xenon_rel());
    }
}
