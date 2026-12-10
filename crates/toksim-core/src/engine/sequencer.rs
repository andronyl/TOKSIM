//! Pulse sequencer, PCS wiring, pulse statistics and archive.
use std::io::Write;

use super::{Engine, Phase, PulseRecord, archive};
use crate::Severity;
use crate::config::FuelMode;
use crate::control::alarms::Priority;
use crate::control::pcs::LoopTag;
use crate::physics::geometry as geo;
use crate::physics::plasma::Plasma;
use crate::plant::fuelling::PA_M3_TO_ATOMS20;
use crate::plant::heating::HcdState;

impl Engine {
    pub(crate) fn sequencer(&mut self, dt: f64) {
        let p = self.cfg.pulse.clone();
        self.phase_t += dt;
        let fast = self.x.fast;
        match self.phase {
            Phase::PrePulseCheck => {
                if self.phase_t >= 1.0 {
                    self.set_phase(Phase::GasPrefill);
                }
            }
            Phase::GasPrefill => {
                self.fuel.prefill_pa = (self.fuel.prefill_pa + 5e-3 * dt / 0.8).min(5e-3);
                if self.phase_t >= 1.0 {
                    self.set_phase(Phase::Breakdown);
                }
            }
            Phase::Breakdown => {
                self.v_cs = (0.6 * self.cfg.magnets.cs_vmax).min(0.35 * 2.0 * std::f64::consts::PI * self.cfg.machine.r0);
                if self.phase_t >= 0.6 {
                    let assist = self.ecrh.sys.available() > 1.5 && self.ecrh.sys.enabled && self.ecrh.sys.state != HcdState::Tripped;
                    let mut p_ok = if assist { 0.97 } else { 0.75 };
                    if self.mag.b0() < 0.8 * self.cfg.machine.b0 {
                        p_ok *= 0.2;
                    }
                    if !self.vessel.vacuum_ok() {
                        p_ok = 0.0;
                    }
                    if self.rng_seq.random() < p_ok {
                        let mut pl = Plasma::new(&self.cfg, self.rng_seq.next_u64());
                        let ng = geo::greenwald_density(p.ip_breakdown, self.cfg.machine.a);
                        pl.t = self.t;
                        pl.initiate(p.ip_breakdown, 0.3 * ng, self.mag.b0(), p.tritium_frac, self.fuel.seed_species);
                        self.plasma = Some(pl);
                        self.refs.ip = p.ip_breakdown;
                        self.fuel.prefill_pa = 0.0;
                        self.log.add(
                            self.t,
                            Severity::Info,
                            "SEQUENCER",
                            format!("breakdown and burn-through achieved{}: Ip={:.2} MA", if assist { " (EC-assisted)" } else { "" }, p.ip_breakdown),
                        );
                        self.info.pa(Priority::Low, "Plasma breakdown.");
                        self.x.fast = false;
                        self.stop_reason.clear();
                        self.set_phase(Phase::RampUp);
                        self.x.fg_cmd = p.density_fg.min(0.5);
                        for t in [LoopTag::Ip, LoopTag::Ne, LoopTag::Ft] {
                            self.pcs.get_mut(t).active = true;
                        }
                    } else {
                        self.abort_no_plasma("breakdown failed: no current formation");
                    }
                }
            }
            Phase::RampUp => {
                // divertor seeding control starts with the auxiliary heating
                if p.seeding && self.refs.ip >= p.heating_at * p.ip_flattop {
                    self.pcs.get_mut(LoopTag::Qdiv).active = true;
                }
                self.refs.ip_rate = p.ip_ramp_rate;
                self.refs.ip = (self.refs.ip + p.ip_ramp_rate * dt).min(p.ip_flattop);
                let ip = self.plasma.as_ref().map_or(0.0, |x| x.ip);
                if self.refs.ip >= p.ip_flattop && self.plasma.is_some() && (ip - p.ip_flattop).abs() < 0.03 * p.ip_flattop {
                    self.refs.ip_rate = 0.0;
                    self.set_phase(Phase::FlatTop);
                    self.pcs.get_mut(LoopTag::Pfus).active = p.pfus_control;
                    self.pcs.get_mut(LoopTag::Qdiv).active = p.seeding;
                    if p.fuel_mode != FuelMode::Gas {
                        // pellets fuel the core far more efficiently than edge gas puffing:
                        // rescale the NE integrator so the hand-over is bumpless in particles
                        let ne = self.pcs.get_mut(LoopTag::Ne);
                        ne.integ *= if p.fuel_mode == FuelMode::Pellet { 0.25 } else { 0.5 };
                    }
                    self.info.pa(Priority::Low, "Flat-top.");
                }
            }
            Phase::FlatTop => {
                self.refs.ip_rate = 0.0;
                if self.phase_t >= p.flattop {
                    self.stop_reason = "programmed end of flat-top".into();
                    self.set_phase(Phase::RampDown);
                } else if self.mag.cs_frac() < 0.06 {
                    self.stop_reason = "CS flux exhausted".into();
                    self.log.add(self.t, Severity::Warn, "SEQUENCER", "CS flux below reserve - automatic soft stop");
                    self.set_phase(Phase::RampDown);
                } else if self.techspec.safe_state_required() {
                    self.stop_reason = "technical specification completion time exceeded".into();
                    self.log.add(self.t, Severity::Warn, "SEQUENCER", "LCO completion time exceeded - automatic soft stop");
                    self.set_phase(Phase::RampDown);
                }
            }
            Phase::RampDown => {
                let rate = p.ip_rampdown_rate * if fast { 4.0 } else { 1.0 };
                self.refs.ip_rate = -rate;
                self.refs.ip = (self.refs.ip - rate * dt).max(0.0);
                self.pcs.get_mut(LoopTag::Pfus).active = false;
                self.fuel.pump_avail = 3.0;
                let end = self.plasma.as_ref().is_some_and(|pl| pl.alive && pl.disrupt.is_none() && pl.ip < (0.2 * p.ip_flattop).max(0.15));
                if end {
                    if let Some(pl) = self.plasma.as_mut() {
                        pl.alive = false;
                        pl.terminated_reason = "controlled termination (soft landing)".into();
                    }
                    self.fuel.pump_avail = 1.0;
                    self.plasma_ended();
                }
            }
            Phase::PostDisruption => {
                if self.phase_t >= 10.0 {
                    self.set_phase(Phase::Dwell);
                }
            }
            Phase::Dwell => {
                if self.mag.cs_frac() >= 0.999 && self.phase_t >= 15.0 {
                    self.set_phase(Phase::Idle);
                }
            }
            Phase::Idle => {
                if self.auto_cycle && self.phase_t > 2.0 && self.precheck().iter().all(|c| c.1) {
                    let _ = self.start_pulse();
                }
            }
            Phase::Termination => {}
        }

        // density reference and heating programme
        let alive = self.plasma.as_ref().is_some_and(|x| x.alive);
        if alive && matches!(self.phase, Phase::RampUp | Phase::FlatTop | Phase::RampDown) {
            let ng_ref = geo::greenwald_density(self.refs.ip.max(0.1), self.cfg.machine.a);
            let frac = (self.refs.ip / p.ip_flattop).min(1.0);
            let mode_h = self.plasma.as_ref().is_some_and(|x| x.mode == crate::physics::plasma::Mode::H);
            let fg = match self.phase {
                Phase::RampUp => 0.35 + (p.density_fg.min(0.5) - 0.35) * frac * frac,
                Phase::FlatTop => {
                    if mode_h {
                        self.x.fg_cmd = (self.x.fg_cmd + 0.02 * dt).min(p.density_fg);
                    } else {
                        self.x.fg_cmd = self.x.fg_cmd.min(0.45f64.max(p.density_fg.min(0.5)));
                    }
                    self.x.fg_cmd
                }
                _ => self.x.fg_cmd.min(0.25 + (p.density_fg.min(0.85) - 0.25) * frac * frac),
            };
            self.refs.ne = fg * ng_ref;
            let heat_on = frac >= p.heating_at;
            let hscale = match self.phase {
                Phase::RampDown => {
                    if fast {
                        0.0
                    } else {
                        ((frac - 0.3) / 0.7).max(0.0)
                    }
                }
                Phase::RampUp => {
                    if heat_on {
                        ((frac - p.heating_at) / (1.0 - p.heating_at).max(1e-3) * 2.0 + 0.3).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                }
                _ => 1.0,
            };
            let scale = if self.pcs.get(LoopTag::Pfus).active { self.x.pfus_scale } else { 1.0 };
            let nbar = self.meas.nbar;
            let lam = 0.15 * (self.nbi.energy_kev / 100.0).powf(0.8);
            let shine_est = (-(nbar.max(1e-3)) * 2.6 * self.cfg.machine.a / lam).exp();
            let nbi_ok = shine_est < 0.6 * self.nbi.shine_limit;
            self.prog.nbi = if nbi_ok { p.nbi * hscale * scale } else { 0.0 };
            self.prog.ecrh = if heat_on || self.phase != Phase::RampUp { p.ecrh * hscale } else { 0.0 };
            self.prog.icrh = p.icrh * hscale * scale;
        } else {
            self.prog = super::Prog::default();
            self.refs.ne = 0.0;
        }
    }

    pub(crate) fn abort_no_plasma(&mut self, msg: &str) {
        self.log.add(self.t, Severity::Warn, "SEQUENCER", msg);
        self.fuel.prefill_pa = 0.0;
        self.v_cs = 0.0;
        if let Some(cp) = self.cur_pulse.as_mut() {
            cp.reason = msg.to_string();
        }
        self.finish_pulse();
        self.set_phase(Phase::Dwell);
    }

    pub(crate) fn pcs_step(&mut self, dt: f64) {
        let mut fuel_rate = 0.0;
        let mut tfrac = self.refs.ft;
        let mut seed = 0.0;
        let active =
            self.plasma.as_ref().is_some_and(|p| p.alive && p.disrupt.is_none()) && matches!(self.phase, Phase::RampUp | Phase::FlatTop | Phase::RampDown);
        let live = self.plasma.as_ref().filter(|_| active).map(|pl| (pl.out.lp.max(1e-7), pl.ntm.clone(), pl.out.rho_q1, pl.out.q95));
        if let Some((lp, ntm, rho_q1, q95)) = live {
            let m = self.meas.clone();
            let ff = m.v_loop + lp * 1e6 * self.refs.ip_rate;
            let mut v = self.pcs.get_mut(LoopTag::Ip).update(dt, self.refs.ip, m.ip, ff);
            if self.mag.cs_remaining() <= 0.0 && v > 0.0 {
                v = 0.0;
            }
            self.v_cs = v;
            fuel_rate = self.pcs.get_mut(LoopTag::Ne).update(dt, self.refs.ne, m.nbar, 0.0);
            tfrac = if self.refs.ft > 0.0 { self.pcs.get_mut(LoopTag::Ft).update(dt, self.refs.ft, m.f_t, self.refs.ft) } else { 0.0 };
            self.x.pfus_scale = if self.pcs.get(LoopTag::Pfus).active {
                let r = self.refs.pfus;
                self.pcs.get_mut(LoopTag::Pfus).update(dt, r, m.p_fus, 0.0)
            } else {
                1.0
            };
            if self.cfg.pulse.seeding {
                let r = self.refs.q_div;
                seed = self.pcs.get_mut(LoopTag::Qdiv).update(dt, r, m.q_div, 0.0);
            }
            // supervisory ECRH steering: NTM suppression first, then sawtooth pacing
            let mut rho_auto = None;
            if self.pcs.ntm_control && ntm.m > 0 {
                let q_res = f64::from(ntm.m) / f64::from(ntm.n);
                rho_auto = self.plasma.as_ref().and_then(|p| p.rho_of_q(q_res, q95));
                if rho_auto.is_some() {
                    self.ecrh.sys.p_request = self.prog.ecrh.max(self.ecrh.sys.available());
                }
            } else if self.pcs.saw_control && rho_q1 > 0.05 {
                rho_auto = Some(rho_q1);
            }
            self.ecrh.rho_auto = rho_auto;
            // DMS
            let locked_long = ntm.locked && self.t - ntm.lock_t > 0.8;
            if self.pcs.dms_armed && self.pcs.dms_auto && !self.pcs.dms_fired && (m.risk > self.pcs.dms_threshold || locked_long) {
                self.pcs.dms_fired = true;
                self.log.add(self.t, Severity::Alarm, "DMS", format!("DMS auto-fire: disruption predictor {:.2}", m.risk));
                self.info.soe(self.t, "DMS-FIRE", "disruption mitigation system auto-fire", false);
            }
        } else {
            if self.phase != Phase::Breakdown {
                self.v_cs = 0.0;
            }
            for l in &mut self.pcs.loops {
                l.pv = 0.0;
            }
            self.ecrh.rho_auto = None;
        }
        // fuel allocation
        let mut mode = self.cfg.pulse.fuel_mode;
        if self.phase != Phase::FlatTop {
            mode = FuelMode::Gas;
        }
        let pel = &mut self.fuel.pellets;
        let mut gas = match mode {
            FuelMode::Pellet => {
                pel.freq_cmd = 0.9 * fuel_rate / pel.size;
                0.1 * fuel_rate
            }
            FuelMode::Mixed => {
                pel.freq_cmd = 0.5 * fuel_rate / pel.size;
                0.5 * fuel_rate
            }
            FuelMode::Gas => {
                pel.freq_cmd = 0.0;
                fuel_rate
            }
        };
        if pel.jammed || !pel.enabled {
            gas = fuel_rate;
        }
        pel.tfrac = tfrac;
        let gas_pam3 = gas / PA_M3_TO_ATOMS20;
        self.fuel.d2.cmd = gas_pam3 * (1.0 - tfrac);
        self.fuel.t2.cmd = gas_pam3 * tfrac;
        self.fuel.seed.cmd = seed / PA_M3_TO_ATOMS20 * 2.0;
        self.x.seed_cmd = seed;
    }

    pub(crate) fn plasma_ended(&mut self) {
        let (reason, disr_state) = match self.plasma.as_ref() {
            Some(p) => (p.terminated_reason.clone(), p.disrupt.clone()),
            None => return,
        };
        let disr = reason.starts_with("disruption");
        if disr && let Some(mut info) = self.x.last_disr.clone() {
            if let Some(d) = disr_state.as_ref() {
                info.mitigated = d.mitigated;
                info.i_re_peak = d.i_re_peak;
            }
            let ip_max = self.cfg.machine.ip_max;
            let dmg = self.health.apply_disruption(&info, self.a_fw, info.w_tq, ip_max);
            self.disruption_consequences(&info, &dmg);
        }
        self.log.add(self.t, if disr { Severity::Warn } else { Severity::Info }, "SEQUENCER", format!("plasma terminated: {reason}"));
        if let Some(cp) = self.cur_pulse.as_mut() {
            cp.reason = if self.stop_reason.is_empty() || disr { reason.clone() } else { format!("{reason} ({})", self.stop_reason) };
        }
        if !disr {
            self.info.pa(Priority::Low, "Plasma terminated.");
        }
        self.finish_pulse();
        self.v_cs = 0.0;
        self.x.fast = false;
        self.nbi.sys.p = 0.0;
        self.ecrh.sys.p = 0.0;
        self.icrh.sys.p = 0.0;
        if disr {
            self.info.queue_report(self.t, "Plasma disruption", &reason);
        }
        self.set_phase(if disr { Phase::PostDisruption } else { Phase::Dwell });
    }

    pub(crate) fn pulse_stats(&mut self, dt: f64) {
        let Some(cp) = self.cur_pulse.as_mut() else { return };
        let Some(pl) = self.plasma.as_ref().filter(|p| p.alive) else { return };
        let o = &pl.out;
        cp.max_ip = cp.max_ip.max(o.ip);
        cp.max_pfus = cp.max_pfus.max(o.p_fus);
        cp.max_w = cp.max_w.max(o.w_th);
        cp.e_fus += o.p_fus * dt / 1000.0;
        cp.e_aux += (self.nbi.sys.p + self.ecrh.sys.p + self.icrh.sys.p) * dt / 1000.0;
        cp.elms = pl.elm_count;
        self.x.q_avg += (o.q_plasma - self.x.q_avg) * (dt / 1.0).min(1.0);
        if self.phase == Phase::FlatTop {
            cp.t_flattop += dt;
            cp.max_q = cp.max_q.max(self.x.q_avg);
        }
        if o.mode == crate::physics::plasma::Mode::H {
            cp.h_mode_time += dt;
        }
        if o.q_plasma > 5.0 {
            cp.burn_t += dt;
        }
    }

    pub(crate) fn finish_pulse(&mut self) {
        let Some(mut cp) = self.cur_pulse.take() else { return };
        cp.t_end = self.t;
        cp.duration = self.t - cp.t_start;
        cp.e_gross_mwh = self.pht.e_gross;
        if self.archive_enabled {
            match self.write_archive(&cp) {
                Ok(stem) => {
                    cp.archive.clone_from(&stem);
                    self.log.add(self.t, Severity::Info, "ARCHIVE", format!("pulse {} archived to {stem}.csv", cp.pulse));
                }
                Err(e) => self.log.add(self.t, Severity::Warn, "ARCHIVE", format!("pulse archive write failed: {e}")),
            }
        }
        self.info.shift_auto(self.t, format!("Pulse {} ended after {:.1} s: {}", cp.pulse, cp.duration, cp.reason));
        self.pulses.push(cp);
    }

    fn write_archive(&self, cp: &PulseRecord) -> std::io::Result<String> {
        let d = archive::data_dir().join("pulses");
        std::fs::create_dir_all(&d)?;
        let ts = jiff::Zoned::now().strftime("%Y%m%dT%H%M%S");
        let stem = d.join(format!("pulse_{:05}_{ts}", cp.pulse));
        let mut f = std::fs::File::create(stem.with_extension("json"))?;
        let js = serde_json::to_string_pretty(cp).map_err(std::io::Error::other)?;
        f.write_all(js.as_bytes())?;
        self.export_csv(&stem.with_extension("csv"), Some(cp.t_start - 1.0))?;
        Ok(stem.display().to_string())
    }

    /// Start the Pulse number.
    pub fn start_pulse(&mut self) -> Result<(), crate::error::Refused> {
        if self.phase != Phase::Idle {
            return Err(format!("start refused: sequencer in {}", self.phase.label()).into());
        }
        let failed: Vec<&str> = self.precheck().into_iter().filter(|c| !c.1).map(|c| c.0).collect();
        if !failed.is_empty() {
            return Err(format!("pre-pulse check failed: {}", failed.join("; ")).into());
        }
        self.pulse_no += 1;
        self.set_phase(Phase::PrePulseCheck);
        self.pcs.reset_pulse();
        self.nbi.sys.energy = 0.0;
        self.ecrh.sys.energy = 0.0;
        self.icrh.sys.energy = 0.0;
        self.protection.trip_latched = false;
        self.x.q_avg = 0.0;
        self.cur_pulse = Some(PulseRecord { pulse: self.pulse_no, t_start: self.t, scenario: self.cfg.machine.name.clone(), ..Default::default() });
        self.log.add(self.t, Severity::Info, "SEQUENCER", format!("pulse {} started", self.pulse_no));
        self.info.pa(Priority::Low, &format!("Pulse {} countdown started.", self.pulse_no));
        Ok(())
    }

    /// Soft stop.
    pub fn soft_stop(&mut self, reason: &str) -> Result<(), crate::error::Refused> {
        match self.phase {
            Phase::RampUp | Phase::FlatTop => {
                self.stop_reason = reason.into();
                self.set_phase(Phase::RampDown);
                self.log.add(self.t, Severity::Warn, "SEQUENCER", format!("soft stop: {reason}"));
                Ok(())
            }
            Phase::PrePulseCheck | Phase::GasPrefill | Phase::Breakdown => {
                self.abort_no_plasma(&format!("pulse aborted before plasma: {reason}"));
                Ok(())
            }
            _ => Err(format!("soft stop not applicable in {}", self.phase.label()).into()),
        }
    }

    /// Fast shutdown.
    pub fn fast_shutdown(&mut self, reason: &str) -> Result<(), crate::error::Refused> {
        if self.plasma_alive() && matches!(self.phase, Phase::RampUp | Phase::FlatTop | Phase::RampDown) {
            if self.x.fast {
                return Ok(());
            }
            self.stop_reason = format!("FAST SHUTDOWN: {reason}");
            self.x.fast = true;
            self.set_phase(Phase::RampDown);
            self.log.add(self.t, Severity::Alarm, "SEQUENCER", format!("FAST SHUTDOWN: {reason}"));
            self.info.soe(self.t, "FSD", reason, false);
            return Ok(());
        }
        self.soft_stop(reason)
    }
}
