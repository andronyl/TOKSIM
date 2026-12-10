//! Core physics: reactivity, voids and the density-wave oscillation, fuel
//! temperature, neutron monitoring, control rods and thermal limits.
use std::f64::consts::TAU;

use super::props::{h_fg, rho_g, rho_l, t_sat};
use super::{C_F, DT, GROUP_WORTH, ModeSwitch, N_GROUPS, NOTCH_MAX, P_FIS, P_NOM, P_RATED, R_F, Severity, Smr, SmrMalfunction, W_CORE_NOM};

/// Void reactivity coefficient \[pcm per % void\].
pub const VOID_COEF: f64 = 110.0;
/// Doppler coefficient \[pcm/K fuel\].
pub const DOPPLER: f64 = 2.8;
/// Fuel temperature at the rated reference \[C\].
pub const T_FUEL_REF: f64 = 600.0;
/// Moderator temperature coefficient below saturation \[pcm/K\].
pub const MTC: f64 = 5.0;
/// Oscillation frequency of the density wave \[Hz\].
pub const OSC_HZ: f64 = 0.5;

/// Core-average void fraction for heat `q` \[W\] into flow `w` \[kg/s\] at
/// pressure `p` \[MPa\] with inlet subcooling `dh_sub` \[J/kg\]: boiling
/// boundary, linear quality rise and a slip-ratio void-quality relation.
pub fn void_avg(q: f64, w: f64, p: f64, dh_sub: f64) -> f64 {
    if q <= 0.0 || w <= 1.0 {
        return 0.0;
    }
    let p = p.max(0.11);
    let hfg = h_fg(p).max(2e5);
    let r = rho_g(p) / rho_l(t_sat(p));
    let dh = q / w;
    if dh <= dh_sub {
        return 0.0;
    }
    // slip rises at low flow (drift velocity matters more): flattens the rod lines
    let slip = 1.6 * (W_CORE_NOM / w).powf(0.4);
    let zb = dh_sub / dh;
    let xe = ((dh - dh_sub) / hfg).min(1.0);
    let mut sum = 0.0;
    for k in 0..6 {
        let x = xe * (f64::from(k) + 0.5) / 6.0;
        sum += x / (x + (1.0 - x) * r * slip);
    }
    ((1.0 - zb) * sum / 6.0).clamp(0.0, 0.95)
}

/// Integral rod worth shape: fraction of a group's worth withdrawn at `z` 0..1.
pub fn rod_shape(z: f64) -> f64 {
    let z = z.clamp(0.0, 1.0);
    z - (TAU * z).sin() / TAU
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// IRM range full scale as a fraction of rated power (range 10 = 15 %).
pub fn irm_full_scale(range: u8) -> f64 {
    0.15 / 10f64.powf((10.0 - f64::from(range.clamp(1, 10))) / 2.0)
}

impl Smr {
    /// Reactivity components \[pcm\], without the bias.
    pub fn reactivity_terms(&self) -> [(&'static str, f64); 8] {
        let rods: f64 = (0..N_GROUPS).map(|g| -GROUP_WORTH[g] * (1.0 - rod_shape(self.rods.pos[g] / NOTCH_MAX))).sum();
        let void = (self.void + self.osc.0).clamp(0.0, 0.95);
        [
            ("control rods", rods),
            ("void", -VOID_COEF * 100.0 * void),
            ("Doppler", -DOPPLER * (self.t_fuel - T_FUEL_REF)),
            ("moderator", -MTC * (self.t_w - t_sat(P_NOM)).min(0.0)),
            ("xenon", -2700.0 * self.kin.xenon_rel()),
            ("samarium", -700.0 * self.kin.samarium_rel()),
            ("boron", -10.0 * self.boron),
            ("burn-up", self.fuel.rho() - self.fuel_ref),
        ]
    }

    /// Core power density map peaking (rod pattern and oscillation).
    pub fn peaking(&self) -> f64 {
        let m = self.rods.mean_out();
        let spread = self.rods.pos.iter().map(|p| (p / NOTCH_MAX - m).abs()).sum::<f64>() / N_GROUPS as f64;
        0.9 + 0.4 * spread + 0.6 * self.osc.0.abs()
    }

    /// Heat to the coolant \[W\].
    pub fn q_core(&self) -> f64 {
        let n = self.kin.n * P_FIS;
        let d = self.kin.decay() * P_FIS;
        let cover = 1.0 - self.sa.uncovered;
        ((self.t_fuel - self.t_w) / R_F).max(0.0) * cover + 0.025 * n + 0.1 * d
    }

    pub(super) fn neutronics(&mut self, dt: f64) {
        let n = self.kin.n * P_FIS;
        let d = self.kin.decay() * P_FIS;
        let cover = 1.0 - self.sa.uncovered;
        // boiling transition degrades heat transfer
        let film = if self.bt_time > 0.0 { 0.35 } else { 1.0 };
        let q_fc = ((self.t_fuel - self.t_w) / R_F).max(0.0) * cover * film;
        self.t_fuel += dt * (0.975 * n + 0.9 * d - q_fc) / C_F;
        if cover < 1.0 {
            // the uncovered part runs hot; its heat goes to the cladding model
            self.t_fuel = self.t_fuel.min(self.t_clad.max(self.t_w) + 900.0);
        }
        // voids
        let q = self.q_core();
        let w = self.flow * W_CORE_NOM;
        let dh_sub = self.inlet_subcooling(w, self.w_fw + self.eccs_injection(), self.t_fw);
        let a_ss = void_avg(q, w, self.p, dh_sub) * cover.max(0.2);
        self.void += (a_ss - self.void) * (dt / 0.6).min(1.0);
        // density-wave oscillation: damping falls with power / flow
        let pf = q / P_RATED;
        let wf = self.flow.max(0.05);
        let s = ((pf / wf - 0.9) / 0.75).max(0.0) * smoothstep(0.25, 0.40, pf);
        let (y, yd) = self.osc;
        let zeta = 0.12 - 0.104 * s.min(1.4) + 600.0 * y * y;
        let w0 = TAU * OSC_HZ;
        let noise = self.rng.gauss(0.0, 1.0) * 2e-4 * w0 * dt.sqrt();
        let mut yd = yd + dt * (-w0 * w0 * y - 2.0 * zeta * w0 * yd) + noise * if pf > 0.05 { 1.0 } else { 0.0 };
        let mut y = y + dt * yd;
        if pf < 0.05 {
            y *= 1.0 - dt;
            yd *= 1.0 - dt;
        }
        self.osc = (y.clamp(-0.08, 0.08), yd.clamp(-2.0, 2.0));
        // kinetics
        self.rho_pcm = self.bias_pcm + self.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
        self.kin.step(self.rho_pcm * 1e-5, dt);
        // xenon and samarium follow the kinetics step; burn-up
        if self.kin.n > 0.01 {
            self.fuel.burnup += self.kin.n.min(1.2) * dt / 86_400.0;
        }
        self.oprm_step(dt);
        self.thermal_limits(dt);
    }

    fn oprm_step(&mut self, _dt: f64) {
        let pf = self.q_core() / P_RATED;
        let o = &mut self.oprm;
        o.armed = pf > 0.25 && self.flow < 0.60;
        let n = self.kin.n.max(1e-9);
        if o.avg <= 0.0 {
            o.avg = n;
            o.prev = 1.0;
        }
        o.avg += (n - o.avg) * (DT / 20.0);
        let x = n / o.avg;
        if o.rising && x < o.prev {
            let period = self.t - o.last_peak;
            let amp = o.prev;
            if amp > 1.02 && (1.0..=3.5).contains(&period) && (o.last_period == 0.0 || (period - o.last_period).abs() <= 0.3) {
                o.count += 1;
            } else if amp > 1.02 {
                o.count = 1;
            } else {
                o.count = 0;
            }
            o.last_period = period;
            o.last_peak = self.t;
            o.amp = amp;
        }
        o.rising = x > o.prev;
        o.prev = x;
        if !o.armed {
            o.count = 0;
        }
    }

    /// (MCPR, LHGR kW/m, MAPLHGR kW/m)
    pub fn limits(&self) -> (f64, f64, f64) {
        let pf = (self.q_core() / P_RATED).max(1e-4);
        let wf = self.flow.max(0.05);
        let peak = self.peaking();
        let pcorr = 1.0 + 0.03 * (P_NOM - self.p).clamp(-1.0, 3.0);
        let mcpr = (1.45 * wf.powf(0.45) * pcorr / (pf * peak)).clamp(0.3, 9.99);
        let lhgr = 38.0 * self.kin.n.max(0.0) * peak;
        (mcpr, lhgr, lhgr * 0.87)
    }

    fn thermal_limits(&mut self, dt: f64) {
        let (mcpr, ..) = self.limits();
        if mcpr < 1.07 && self.kin.n > 0.2 && self.sa.uncovered < 0.01 {
            if self.bt_time == 0.0 {
                self.log.add(self.t, Severity::Alarm, "CORE", format!("MCPR {mcpr:.2} below the safety limit 1.07: boiling transition"));
                self.info.queue_report(self.t, "SBR-1 MCPR safety limit violation", "boiling transition on the hot bundles");
            }
            self.bt_time += dt;
            if self.bt_time > 5.0 {
                self.sa.clad_failed = (self.sa.clad_failed + dt * 0.002).min(0.05);
            }
        } else {
            self.bt_time = (self.bt_time - dt).max(0.0);
        }
        if self.sa.uncovered < 0.01 {
            let target = self.t_w + 15.0 * (self.q_core() / P_RATED).clamp(0.0, 3.0) * self.peaking() + if self.bt_time > 0.0 { 350.0 } else { 0.0 };
            self.t_clad += (target - self.t_clad) * (dt / 3.0).min(1.0);
        }
    }

    // ---------------------------------------------------------------- neutron monitoring
    /// Source range count rate \[cps\].
    pub fn srm_cps(&self) -> f64 {
        let k = if self.nms.srm_inserted { 1e10 } else { 1e3 };
        (k * self.kin.n + 0.3).clamp(0.1, 1e6)
    }

    /// IRM reading on its 0-125 scale for channel `ch`.
    pub fn irm(&self, ch: usize) -> f64 {
        (125.0 * self.kin.n / irm_full_scale(self.nms.irm_range[ch])).clamp(0.0, 130.0)
    }

    /// APRM \[% rated\].
    pub fn aprm(&self) -> f64 {
        (self.kin.n * 100.0).clamp(0.0, 200.0)
    }

    /// APRM flow-biased scram set point \[%\] (RUN).
    pub fn aprm_scram_sp(&self) -> f64 {
        (0.66 * self.flow * 100.0 + 71.0).min(120.0)
    }

    /// APRM flow-biased rod block set point \[%\] (RUN).
    pub fn aprm_block_sp(&self) -> f64 {
        (0.66 * self.flow * 100.0 + 58.0).min(108.0)
    }

    /// LPRM reading \[% of rated local\] for string 0..4, level 0..4 (A bottom .. D top).
    pub fn lprm(&self, string: usize, level: usize) -> f64 {
        let axial_void = [1.18, 1.08, 0.93, 0.78];
        let axial_cold = [0.9, 1.05, 1.05, 0.9];
        let w = (self.void / 0.4).clamp(0.0, 1.0);
        let ax = axial_cold[level] * (1.0 - w) + axial_void[level] * w;
        // deep rods (groups 11, 12) depress strings 0 and 1 near the bottom
        let deep = (1.0 - self.rods.pos[10] / NOTCH_MAX) * 0.08 + (1.0 - self.rods.pos[11] / NOTCH_MAX) * 0.08;
        let radial = [1.04 - deep, 1.02 - deep * 0.5, 0.98, 0.96][string];
        if self.nms.lprm_bypass.contains(&(string, level)) || self.has(SmrMalfunction::LprmFail) && string == 2 && level == 1 {
            return 0.0;
        }
        self.aprm() * ax * radial
    }

    /// Reactor period based startup rate \[decades per minute\].
    pub fn startup_rate(&self) -> f64 {
        self.v.sur
    }

    // ---------------------------------------------------------------- control rods
    /// Rod withdrawal blocks in force.
    pub fn rod_blocks(&self) -> Vec<&'static str> {
        let mut b = Vec::new();
        if self.mode == ModeSwitch::Shutdown {
            b.push("mode switch in SHUTDOWN");
        }
        if self.tripped {
            b.push("scram not reset");
        }
        if self.rods.sdv > 0.3 {
            b.push("scram discharge volume level high");
        }
        if self.mode == ModeSwitch::Run {
            if self.aprm() > self.aprm_block_sp() {
                b.push("APRM upscale (flow biased)");
            }
            if self.aprm() < 5.0 {
                b.push("APRM downscale");
            }
        } else {
            if (0..2).any(|c| self.irm(c) > 108.0) {
                b.push("IRM upscale");
            }
            if (0..2).any(|c| self.irm(c) < 5.0 && self.nms.irm_range[c] > 1) {
                b.push("IRM downscale");
            }
            if self.nms.srm_inserted && self.srm_cps() > 1e5 {
                b.push("SRM upscale");
            }
            let irm_low = self.nms.irm_range.iter().any(|r| *r < 3);
            if irm_low && !self.nms.srm_inserted {
                b.push("SRM detectors not full in");
            }
            if irm_low && self.srm_cps() < 3.0 {
                b.push("SRM downscale");
            }
            if self.aprm() > 12.0 {
                b.push("APRM upscale (STARTUP)");
            }
        }
        if self.rods.insert_errors >= 2 && self.rwm_active() {
            b.push("RWM: insert errors");
        }
        if !self.rods.crd_pump {
            b.push("CRD drive water pump off");
        }
        b
    }

    /// The rod worth minimiser enforces the sequence below 10 % power.
    pub fn rwm_active(&self) -> bool {
        !self.rods.rwm_bypass && self.aprm() < 10.0 && matches!(self.mode, ModeSwitch::Startup | ModeSwitch::Run)
    }

    /// Rod worth minimiser / rod sequence control check for moving group `g` to `new`.
    pub fn rwm_check(&self, g: usize, new: f64) -> Result<(), crate::error::Refused> {
        if !self.rwm_active() || new <= self.rods.pos[g] {
            return Ok(());
        }
        // groups 1-6 are withdrawn fully one at a time
        for h in 0..g.min(6) {
            if self.rods.pos[h] < NOTCH_MAX {
                return Err(format!("RWM withdraw block: group {} must be fully out before group {}", h + 1, g + 1).into());
            }
        }
        // groups 7-12 are withdrawn in banks of 12 notches (rod sequence control)
        if g >= 6 {
            for h in 6..g {
                if self.rods.pos[h] < new.min(NOTCH_MAX) {
                    return Err(format!("RSCS: group {} must reach notch {:02.0} before group {} moves past it", h + 1, new, g + 1).into());
                }
            }
            let bank = ((self.rods.pos[g] / 12.0).floor() + 1.0) * 12.0;
            if new > bank && (6..N_GROUPS).filter(|&h| h != g).any(|h| self.rods.pos[h] < bank && h < g) {
                return Err("RSCS: banked withdrawal limit".into());
            }
        }
        Ok(())
    }

    /// Insert errors: groups later in the sequence withdrawn while an earlier one is not.
    pub(super) fn count_insert_errors(&mut self) {
        if !self.rwm_active() {
            self.rods.insert_errors = 0;
            return;
        }
        let mut e = 0;
        for g in 0..6 {
            if self.rods.pos[g] < NOTCH_MAX && self.rods.pos[g + 1..].iter().any(|p| *p > 0.0) {
                e += 1;
            }
        }
        self.rods.insert_errors = e;
    }

    pub(super) fn rod_motion(&mut self, dt: f64) {
        let hyd_lock = self.has(SmrMalfunction::AtwsHydraulic) && self.rods.sdv > 0.5;
        let elec_fail = self.has(SmrMalfunction::AtwsElectrical);
        let rate = if self.rods.accum_ok {
            16.0
        } else if self.p > 4.0 {
            8.0
        } else {
            3.0
        };
        let mut insert = 0.0;
        if self.tripped && !elec_fail && !hyd_lock {
            insert = rate;
        }
        if self.rods.ari && !hyd_lock {
            insert = f64::max(insert, NOTCH_MAX / 25.0);
        }
        if insert > 0.0 {
            for p in &mut self.rods.pos {
                *p = (*p - insert * dt).max(0.0);
            }
        }
        if !self.rods.driving_in.is_empty() && self.rods.crd_pump && self.elec.bus_n {
            let groups = self.rods.driving_in.clone();
            for g in groups {
                self.rods.pos[g] = (self.rods.pos[g] - 1.2 * dt).max(0.0);
            }
            let pos = self.rods.pos;
            self.rods.driving_in.retain(|g| pos[*g] > 0.0);
        }
        // scram discharge volume fills on a scram and drains once reset
        if self.tripped && !hyd_lock {
            self.rods.sdv = (self.rods.sdv + dt / 20.0).min(1.0);
        } else if self.rods.sdv_drain && !self.tripped {
            self.rods.sdv = (self.rods.sdv - dt / 120.0).max(0.0);
            if self.rods.sdv < 0.2 && self.faults.remove(&SmrMalfunction::AtwsHydraulic) {
                self.log.add(self.t, Severity::Info, "RPS", "scram discharge volume drained: hydraulic lock cleared");
            }
        }
        self.rods.crd_pump = self.rods.crd_pump && self.elec.bus_n;
        self.count_insert_errors();
    }

    /// A sequence-ordered rod pattern giving withdrawn worth `w` \[pcm\].
    pub fn pattern_for_worth(w: f64) -> [f64; N_GROUPS] {
        let mut pat = [0.0; N_GROUPS];
        let mut left = w.max(0.0);
        for g in 0..N_GROUPS {
            if left <= 0.0 {
                break;
            }
            if left >= GROUP_WORTH[g] {
                pat[g] = NOTCH_MAX;
                left -= GROUP_WORTH[g];
            } else {
                // invert the S-shape by bisection, then round to an even notch
                let (mut a, mut b) = (0.0, 1.0);
                for _ in 0..40 {
                    let m = 0.5 * (a + b);
                    if rod_shape(m) * GROUP_WORTH[g] < left {
                        a = m;
                    } else {
                        b = m;
                    }
                }
                pat[g] = ((a * NOTCH_MAX / 2.0).round() * 2.0).min(NOTCH_MAX);
                left = 0.0;
            }
        }
        pat
    }
}
