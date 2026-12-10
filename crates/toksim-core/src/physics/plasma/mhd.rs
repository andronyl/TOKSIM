//! MHD events: ELMs, sawteeth, neoclassical tearing modes and disruptions.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl Plasma {
    // ------------------------------------------------------------------ sub-models
    /// Alpha pedestal.
    pub fn alpha_ped(&self, b0: f64, q95: f64) -> f64 {
        let i0 = self.grid.rho.iter().position(|&x| x >= RHO_PED - PED_WIDTH).unwrap_or(NR - 2);
        let p = |i: usize| 2.0 * NT_TO_MJ * 1e6 * self.ne[i] * 0.5 * (self.te[i] + self.ti[i]);
        let dpdr = (p(i0) - p(NR - 1)) / ((1.0 - self.grid.rho[i0]) * self.a);
        2.0 * MU0 * q95 * q95 * self.r0 / (b0 * b0) * dpdr
    }

    /// Alpha critical.
    pub fn alpha_crit(&self, rmp: bool, q95: f64) -> f64 {
        let shape = 0.5 * (1.0 + self.kappa * self.kappa * (1.0 + 5.0 * self.delta * self.delta));
        let shear = (q95 / 3.2).max(1.0).powf(1.5);
        self.cfg_alpha_crit * shape * shear * if rmp { 0.85 } else { 1.0 }
    }

    pub(super) fn elm(&mut self, mitigated: bool, ev: &mut Vec<PlasmaEvent>) {
        let frac = if mitigated { 0.03 } else { 0.10 + 0.04 * self.rng.random() };
        let vols = self.grid.volumes(self.vol);
        let mut w_before = 0.0;
        let mut w_after = 0.0;
        for i in 0..NR {
            w_before += self.ne[i] * (self.te[i] + self.ti[i]) * vols[i];
            let w = ((self.grid.rho[i] - (RHO_PED - 2.0 * PED_WIDTH)) / (2.0 * PED_WIDTH + 1.0 - RHO_PED)).clamp(0.0, 1.0);
            let f = 1.0 - frac * 2.5 * w;
            self.te[i] *= f;
            self.ti[i] *= f;
            self.ne[i] *= 1.0 - 0.2 * frac * 2.5 * w;
            w_after += self.ne[i] * (self.te[i] + self.ti[i]) * vols[i];
        }
        self.n_w *= 0.97;
        self.n_seed *= 0.99;
        let dw = (1.5 * NT_TO_MJ * (w_before - w_after)).max(0.0);
        self.elm_count += 1;
        self.elm_times.push(self.t);
        if self.elm_times.len() > 64 {
            let k = self.elm_times.len() - 64;
            self.elm_times.drain(..k);
        }
        self.last_elm_dw = dw;
        self.elm_dump_energy += dw;
        self.p_elm_avg += dw;
        let lam = sc::eich_lambda_q(geo::poloidal_field(self.ip, self.a, self.kappa));
        let a_elm = 2.0 * std::f64::consts::PI * self.r0 * lam * self.cfg_div_spread * 4.0;
        self.last_elm_hif = 0.5 * dw / a_elm / (0.4e-3f64).sqrt();
        ev.push(PlasmaEvent::new(PlasmaEventKind::Elm, String::new(), Severity::Info));
    }

    pub(super) fn elm_freq(&self) -> f64 {
        let ts: Vec<f64> = self.elm_times.iter().copied().filter(|&t| self.t - t < 2.0).collect();
        if ts.len() < 2 {
            return 0.0;
        }
        (ts.len() - 1) as f64 / (ts[ts.len() - 1] - ts[0]).max(1e-3)
    }

    pub(super) fn flatten(&self, f: &Prof, rmix: f64) -> Prof {
        let vols = self.grid.volumes(self.vol);
        let mut cnt = 0;
        let mut s = 0.0;
        let mut v = 0.0;
        for i in 0..NR {
            if self.grid.rho[i] <= rmix {
                cnt += 1;
                s += f[i] * vols[i];
                v += vols[i];
            }
        }
        if cnt < 2 {
            return *f;
        }
        let avg = s / v;
        let mut g = *f;
        for i in 0..NR {
            if self.grid.rho[i] <= rmix {
                g[i] = avg;
            }
        }
        g
    }

    pub(super) fn sawtooth(&mut self, q95: f64, beta_n: f64, ev: &mut Vec<PlasmaEvent>) {
        let rq1 = self.rho_of_q(1.0, q95).unwrap_or(0.3);
        let rmix = (1.4 * rq1).min(0.6);
        let nflat = self.flatten(&self.ne, rmix);
        let mut pe = [0.0; NR];
        let mut pi = [0.0; NR];
        for i in 0..NR {
            pe[i] = self.te[i] * self.ne[i];
            pi[i] = self.ti[i] * self.ne[i];
        }
        let te0_before = self.te[0];
        let pe = self.flatten(&pe, rmix);
        let pi = self.flatten(&pi, rmix);
        for i in 0..NR {
            self.te[i] = pe[i] / nflat[i];
            self.ti[i] = pi[i] / nflat[i];
        }
        self.ne = nflat;
        self.saw_crash_energy = (te0_before - self.te[0]).max(0.0);
        if self.saw_last > 0.0 {
            self.saw_period = self.t - self.saw_last;
        }
        self.saw_last = self.t;
        self.saw_count += 1;
        self.q0 = 1.03;
        ev.push(PlasmaEvent::new(PlasmaEventKind::Sawtooth, String::new(), Severity::Info));
        if self.ntm.m == 0 {
            let p = ((beta_n - 1.9) / 1.2).clamp(0.0, 0.85) * (self.saw_period.max(0.0) / 8.0).sqrt().min(1.0);
            if self.rng.random() < p {
                if beta_n > 2.4 && self.rng.random() < 0.4 {
                    self.start_ntm(2, 1, ev);
                } else {
                    self.start_ntm(3, 2, ev);
                }
            }
        }
    }

    pub(super) fn start_ntm(&mut self, m: u8, n: u8, ev: &mut Vec<PlasmaEvent>) {
        self.ntm = NtmState { m, n, w: 0.01 * self.a, locked: false, lock_t: self.ntm.lock_t, onset: self.t };
        ev.push(PlasmaEvent::new(PlasmaEventKind::Ntm, format!("{m}/{n} neoclassical tearing mode onset"), Severity::Warn));
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn ntm_step(&mut self, dt: f64, beta_n: f64, q95: f64, act: &Actuators, p_ec_abs: f64, rho_ec: f64, ev: &mut Vec<PlasmaEvent>) {
        if self.ntm.m == 0 {
            return;
        }
        let q_res = f64::from(self.ntm.m) / f64::from(self.ntm.n);
        let rho_s = self.rho_of_q(q_res, q95);
        let n1 = self.ntm.n == 1;
        let beta_marg = if self.ntm.n == 2 { 1.4 } else { 1.1 };
        let w_sat = 0.12 * self.a * ((beta_n - beta_marg) / beta_n.max(0.1)).max(0.0) * if n1 { 1.5 } else { 1.0 };
        let mut stab = 0.0;
        if let Some(rs) = rho_s
            && p_ec_abs > 0.0
        {
            let align = (-((rho_ec - rs) / 0.04).powi(2)).exp();
            stab = p_ec_abs * align / (6.0 * (self.r0 / 6.2) * if n1 { 1.5 } else { 1.0 });
        }
        let tau_w = 1.0 + 0.5 * self.a;
        let dw = ((w_sat - self.ntm.w) - stab * 0.12 * self.a) / tau_w * dt;
        self.ntm.w = (self.ntm.w + dw).max(0.0);
        if self.ntm.w < 0.004 * self.a && self.t - self.ntm.onset > 0.5 {
            ev.push(PlasmaEvent::new(PlasmaEventKind::Ntm, format!("{}/{} NTM stabilised", self.ntm.m, self.ntm.n), Severity::Info));
            self.ntm.m = 0;
            self.ntm.n = 0;
            self.ntm.w = 0.0;
            self.ntm.locked = false;
            return;
        }
        if n1 && !self.ntm.locked {
            let torque_ok = act.p_nbi > 0.25 * self.cfg_nbi_max && act.p_nbi > 5.0;
            if self.ntm.w > 0.07 * self.a && !torque_ok {
                self.ntm.locked = true;
                self.ntm.lock_t = self.t;
                ev.push(PlasmaEvent::new(PlasmaEventKind::Lock, "2/1 mode locked to wall (rotation lost)".into(), Severity::Alarm));
            }
        }
    }

    /// Trigger the disruption.
    pub fn trigger_disruption(&mut self, cause: &str, ev: &mut Vec<PlasmaEvent>, vde: bool, mitigated: bool) {
        if self.disrupt.is_some() {
            return;
        }
        let w = if self.has_out { self.out.w_th } else { 0.0 };
        let mitigated = mitigated || self.dms_fired;
        let ip0 = self.ip;
        let p_re = if mitigated { 0.0 } else { 1.0 - (-(ip0 / 6.0).powi(2)).exp() };
        let re = self.rng.random() < p_re;
        let tcq = self.cfg_t_cq_min_ms
            * 1e-3
            * if mitigated {
                1.4
            } else if vde {
                0.7
            } else {
                1.0
            };
        let d = DisruptionInfo {
            cause: cause.to_string(),
            t0: self.t,
            w_tq: w,
            ip0,
            tcq,
            vde,
            mitigated,
            re,
            i_re: 0.0,
            i_re_peak: 0.0,
            phase: DisruptionPhase::Tq,
        };
        let msg = format!("DISRUPTION: {cause}  (Ip={ip0:.2} MA, W={w:.0} MJ, {})", if mitigated { "mitigated" } else { "UNMITIGATED" });
        ev.push(PlasmaEvent { kind: PlasmaEventKind::Disruption, message: msg, severity: Severity::Alarm, disruption: Some(d.clone()) });
        self.disrupt = Some(d);
    }

    pub(super) fn disruption_step(&mut self, dt: f64, act: &Actuators, ev: &mut Vec<PlasmaEvent>) {
        let mut end = false;
        {
            let t = self.t;
            let Some(d) = self.disrupt.as_mut() else {
                return;
            };
            if d.phase == DisruptionPhase::Tq {
                self.te = [0.008; NR];
                self.ti = [0.008; NR];
                d.phase = DisruptionPhase::Cq;
                if act.dms_fire && !d.mitigated {
                    d.mitigated = true;
                }
            }
            if d.phase == DisruptionPhase::Cq {
                self.ip *= (-dt / d.tcq).exp();
                if d.re && d.i_re == 0.0 && self.ip < 0.6 * d.ip0 {
                    d.i_re = 0.55 * d.ip0;
                    d.i_re_peak = d.i_re;
                    d.phase = DisruptionPhase::Re;
                    ev.push(PlasmaEvent::new(PlasmaEventKind::RunawayBeam, format!("runaway electron beam formed  I_RE={:.1} MA", d.i_re), Severity::Alarm));
                } else if self.ip < 0.02 {
                    end = true;
                }
            } else if d.phase == DisruptionPhase::Re {
                self.ip = d.i_re;
                d.i_re *= (-dt / 0.35).exp();
                if t - d.t0 > 0.6 || d.i_re < 0.05 {
                    end = true;
                }
            }
            if d.vde {
                self.zpos += dt * 2.0 * self.a;
            }
        }
        if end {
            self.end_disruption(ev);
        }
        let o = &mut self.out;
        o.ip = self.ip;
        o.w_th = 0.0;
        o.p_fus = 0.0;
        o.p_alpha = 0.0;
        o.p_neut = 0.0;
        o.te0 = 0.008;
        o.ti0 = 0.008;
        o.mode = Mode::Dis;
        o.p_heat = 0.0;
        o.p_rad = 0.0;
        o.p_sep = 0.0;
        o.beta_n = 0.0;
        o.q_plasma = 0.0;
        o.zpos = self.zpos;
    }

    pub(super) fn end_disruption(&mut self, ev: &mut Vec<PlasmaEvent>) {
        self.alive = false;
        let d = self.disrupt.clone().unwrap_or_default();
        self.terminated_reason = format!("disruption: {}", d.cause);
        self.ip = 0.0;
        self.ne = [0.001; NR];
        ev.push(PlasmaEvent { kind: PlasmaEventKind::End, message: "plasma current quench complete".into(), severity: Severity::Warn, disruption: Some(d) });
    }
}
