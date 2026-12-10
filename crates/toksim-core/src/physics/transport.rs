//! Finite-volume radial transport (1.5-D, flux-surface averaged), fully implicit.
/// Number of radial grid points.
pub const NR: usize = 41;
/// Number of cell faces between grid points.
pub const NF: usize = NR - 1;
/// A radial profile on the grid points.
pub type Prof = [f64; NR];
/// A radial profile on the cell faces.
pub type FaceProf = [f64; NF];

/// The radial grid in normalised minor radius.
#[derive(Clone, Debug)]
pub struct RadialGrid {
    /// Normalised minor radius.
    pub rho: Prof,
    /// Dr.
    pub dr: f64,
    /// Fraction radius.
    pub rho_f: FaceProf,
    /// Volume fraction.
    pub vol_frac: Prof,
}

impl Default for RadialGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl RadialGrid {
    /// Create a new radial grid.
    pub fn new() -> Self {
        let dr = 1.0 / (NR - 1) as f64;
        let mut rho = [0.0; NR];
        for (i, r) in rho.iter_mut().enumerate() {
            *r = i as f64 * dr;
        }
        let mut rho_f = [0.0; NF];
        for (i, r) in rho_f.iter_mut().enumerate() {
            *r = (i as f64 + 0.5) * dr;
        }
        let mut vol_frac = [0.0; NR];
        for i in 0..NR {
            let lo = if i == 0 { 0.0 } else { rho_f[i - 1] };
            let hi = if i == NR - 1 { 1.0 } else { rho_f[i] };
            vol_frac[i] = hi * hi - lo * lo;
        }
        Self { rho, dr, rho_f, vol_frac }
    }
    /// Volumes.
    pub fn volumes(&self, vtot: f64) -> Prof {
        let mut v = [0.0; NR];
        for i in 0..NR {
            v[i] = vtot * self.vol_frac[i];
        }
        v
    }
    /// Face geom.
    pub fn face_geom(&self, vtot: f64, g1: f64) -> FaceProf {
        let mut g = [0.0; NF];
        for i in 0..NF {
            g[i] = 2.0 * vtot * self.rho_f[i] * g1 / self.dr;
        }
        g
    }
    /// Integrate.
    pub fn integrate(&self, f: &Prof, vtot: f64) -> f64 {
        let mut s = 0.0;
        for i in 0..NR {
            s += f[i] * vtot * self.vol_frac[i];
        }
        s
    }
    /// Face average.
    pub fn face_avg(&self, f: &Prof) -> FaceProf {
        let mut g = [0.0; NF];
        for i in 0..NF {
            g[i] = 0.5 * (f[i] + f[i + 1]);
        }
        g
    }
    /// Linear interpolation of a node profile at rho = x.
    pub fn interp(&self, f: &Prof, x: f64) -> f64 {
        if x <= 0.0 {
            return f[0];
        }
        if x >= 1.0 {
            return f[NR - 1];
        }
        let s = x / self.dr;
        let i = (s.floor() as usize).min(NR - 2);
        let w = s - i as f64;
        f[i] * (1.0 - w) + f[i + 1] * w
    }
}

/// Tridiagonal solve (a: sub-diagonal, a\[0\] unused; c: super-diagonal, c\[n-1\] unused).
pub fn thomas(a: &[f64], b: &[f64], c: &[f64], d: &[f64], x: &mut [f64]) {
    let n = d.len();
    let mut cp = [0.0f64; NR];
    let mut dp = [0.0f64; NR];
    debug_assert!(n <= NR);
    cp[0] = c[0] / b[0];
    dp[0] = d[0] / b[0];
    for i in 1..n {
        let m = b[i] - a[i] * cp[i - 1];
        cp[i] = c[i] / m;
        dp[i] = (d[i] - a[i] * dp[i - 1]) / m;
    }
    x[n - 1] = dp[n - 1];
    for i in (0..n - 1).rev() {
        x[i] = dp[i] - cp[i] * x[i + 1];
    }
}

/// Advance one species temperature: 1.5 C d(nT)/dt = div(C n chi grad T) + Q - K T.
/// Returns new temperature and the conducted power through the boundary \[MW\].
#[allow(clippy::too_many_arguments)]
pub fn solve_energy(
    g: &RadialGrid,
    vtot: f64,
    g1: f64,
    n_old: &Prof,
    n_new: &Prof,
    t_old: &Prof,
    chi_f: &FaceProf,
    q_src: &Prof,
    k_imp: &Prof,
    t_edge: f64,
    dt: f64,
    c_nt: f64,
) -> (Prof, f64) {
    let m = NR - 1;
    let vol = g.volumes(vtot);
    let gg = g.face_geom(vtot, g1);
    let nf = g.face_avg(n_new);
    let mut aa = [0.0; NF];
    for i in 0..NF {
        aa[i] = gg[i] * c_nt * nf[i] * chi_f[i];
    }
    let mut a = [0.0; NF];
    let mut b = [0.0; NF];
    let mut c = [0.0; NF];
    let mut d = [0.0; NF];
    for i in 0..m {
        let acc = 1.5 * c_nt * vol[i] / dt;
        b[i] = acc * n_new[i] + k_imp[i] * vol[i] + aa[i];
        d[i] = acc * n_old[i] * t_old[i] + q_src[i] * vol[i];
        if i >= 1 {
            b[i] += aa[i - 1];
            a[i] = -aa[i - 1];
        }
        if i < m - 1 {
            c[i] = -aa[i];
        }
    }
    d[m - 1] += aa[m - 1] * t_edge;
    let mut sol = [0.0; NF];
    thomas(&a, &b, &c, &d, &mut sol);
    let mut t_new = [0.0; NR];
    t_new[..m].copy_from_slice(&sol);
    t_new[m] = t_edge;
    let p_edge = aa[m - 1] * (t_new[m - 1] - t_edge);
    (t_new, p_edge)
}

/// Advance electron density with diffusion and an inward pinch.
/// Returns new density and the outward particle flux at the boundary \[1e20/s\].
#[allow(clippy::too_many_arguments)]
pub fn solve_density(g: &RadialGrid, vtot: f64, g1: f64, n_old: &Prof, d_f: &FaceProf, pinch: f64, src: &Prof, n_edge: f64, dt: f64) -> (Prof, f64) {
    let m = NR - 1;
    let vol = g.volumes(vtot);
    let gg = g.face_geom(vtot, g1);
    let mut lo = [0.0; NF];
    let mut hi = [0.0; NF];
    for i in 0..NF {
        let gd = gg[i] * d_f[i];
        let p = pinch * g.rho_f[i] * g.dr;
        lo[i] = gd * (1.0 - 0.5 * p);
        hi[i] = gd * (1.0 + 0.5 * p);
    }
    let mut a = [0.0; NF];
    let mut b = [0.0; NF];
    let mut c = [0.0; NF];
    let mut d = [0.0; NF];
    for i in 0..m {
        b[i] = vol[i] / dt + lo[i];
        d[i] = vol[i] / dt * n_old[i] + src[i] * vol[i];
        if i >= 1 {
            b[i] += hi[i - 1];
            a[i] = -lo[i - 1];
        }
        if i < m - 1 {
            c[i] = -hi[i];
        }
    }
    d[m - 1] += hi[m - 1] * n_edge;
    let mut sol = [0.0; NF];
    thomas(&a, &b, &c, &d, &mut sol);
    let mut n_new = [0.0; NR];
    for i in 0..m {
        n_new[i] = sol[i].max(1.0e-4);
    }
    n_new[m] = n_edge;
    let gamma = lo[m - 1] * n_new[m - 1] - hi[m - 1] * n_edge;
    (n_new, gamma)
}
