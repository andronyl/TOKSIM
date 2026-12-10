//! Magnet circuits, quenches and beam dynamics.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl Collider {
    // ----------------------------------------------------------- magnets / cryo
    pub(super) fn magnets(&mut self, dt: f64) {
        let target_i = self.energy / E_TOP;
        let grid = self.grid;
        let mut events: Vec<(usize, &'static str)> = Vec::new();
        for (i, s) in self.sectors.iter_mut().enumerate() {
            // cryogenics: 1.9 K superfluid helium
            if !grid || s.cryo_tripped || !s.cryo_on {
                s.temp += dt * 0.6 / 60.0 * if s.temp < 4.5 { 1.0 } else { 3.0 };
            } else if s.state != SectorState::Damaged {
                let floor = 1.9;
                let supply = self.cryo_supply.clamp(0.0, 1.5);
                let rate = if s.temp > 4.5 { 4.0 / 3600.0 } else { 1.2 / 3600.0 } * supply.min(1.0);
                s.temp = (s.temp - rate * dt * (s.temp - floor + 0.05) * 3.0).max(floor);
                // refrigeration deficit from the shared cryoplant: the sector drifts warm
                if supply < 1.0 {
                    s.temp += dt * (1.0 - supply) * 0.15 / 60.0;
                }
            }
            s.temp = s.temp.min(300.0);
            match s.state {
                SectorState::On | SectorState::Ramping => {
                    let rate = 1.0 / 900.0; // full range in ~15 min
                    let d = target_i - s.current;
                    s.current += d.clamp(-rate * dt, rate * dt);
                    s.state = if d.abs() > 1e-4 { SectorState::Ramping } else { SectorState::On };
                    if !grid {
                        s.state = SectorState::Discharge;
                        events.push((i, "powering failure: fast power abort"));
                    } else if s.temp > 2.15 {
                        s.state = SectorState::Discharge;
                        events.push((i, "cryo conditions lost: slow power abort"));
                    }
                }
                SectorState::Discharge => {
                    s.current = (s.current - s.current * dt / 120.0 - dt * 1e-4).max(0.0);
                    if s.current <= 0.0 {
                        s.state = SectorState::Off;
                    }
                }
                SectorState::Quench => {
                    // energy extraction into the dump resistors (tau 100 s); the
                    // quench heats the magnets, cryo recovers in hours
                    s.current = (s.current - s.current * dt / 100.0 - dt * 1e-4).max(0.0);
                    s.temp = s.temp.max(20.0 + 20.0 * s.current);
                    if s.current <= 0.0 {
                        s.state = SectorState::Off;
                    }
                }
                SectorState::Off => s.current = (s.current - dt / 60.0).max(0.0),
                SectorState::Damaged => {
                    s.current = 0.0;
                    if s.repair_h > 0.0 {
                        s.repair_h -= dt / 3600.0;
                        if s.repair_h <= 0.0 {
                            s.state = SectorState::Off;
                            s.splice = 0.4;
                            s.qps_ok = true;
                            s.vacuum_ok = true;
                            s.temp = 4.5;
                            events.push((i, "repair complete: sector available (cool-down)"));
                        }
                    }
                }
            }
        }
        for (i, why) in events {
            let tag = self.sectors[i].tag.clone();
            self.log.add(self.t, Severity::Alarm, "POWERING", format!("{tag}: {why}"));
            self.precycled = false;
        }
        // splice failure: a high-resistance interconnect at high current burns through
        for i in 0..8 {
            let s = &self.sectors[i];
            if s.splice > 50.0 && s.current > 0.55 && matches!(s.state, SectorState::On | SectorState::Ramping) {
                self.splice_burn(i);
            }
        }
        // training quench during ramps at high field (rare)
        if self.mode == BeamMode::Ramp && self.energy > 3500.0 {
            let p = if self.faults.contains(&ColMalfunction::TrainingQuench) { 0.02 } else { 2e-6 };
            if self.rng.random() < p * dt * 100.0 {
                let i = self.rng.below(8) as usize;
                self.faults.remove(&ColMalfunction::TrainingQuench);
                self.quench(i, "training quench during the ramp");
            }
        }
    }

    /// Quench.
    pub fn quench(&mut self, i: usize, why: &str) {
        let s = &mut self.sectors[i];
        if !matches!(s.state, SectorState::On | SectorState::Ramping) {
            return;
        }
        s.quenches += 1;
        let tag = s.tag.clone();
        let current = s.current;
        if s.qps_ok && !self.faults.contains(&ColMalfunction::QpsFail) {
            s.state = SectorState::Quench;
            self.log.add(self.t, Severity::Alarm, "QPS", format!("{tag}: QUENCH ({why}) - heaters fired, energy extraction open"));
            self.info.soe(self.t, "QPS", &format!("{tag} quench: {why}"), true);
            self.info.queue_report(self.t, &format!("Magnet quench in {tag}"), why);
            self.sound("quench");
        } else {
            // undetected quench: the hot spot burns through at full current
            s.state = SectorState::Damaged;
            s.repair_h = 2400.0;
            s.he_released += 6000.0 * current;
            s.vacuum_ok = false;
            self.log.add(self.t, Severity::Alarm, "QPS", format!("{tag}: QUENCH NOT DETECTED - magnet burn-through, helium release"));
            self.info.queue_report(self.t, &format!("Magnet destruction in {tag}"), &format!("{why}; quench protection failed"));
            self.info.pa(Priority::Emergency, "Attention all personnel. Helium release in the collider tunnel. Evacuate the tunnel.");
            self.sound("splice");
        }
        self.precycled = false;
    }

    pub(super) fn splice_burn(&mut self, i: usize) {
        let s = &mut self.sectors[i];
        let tag = s.tag.clone();
        let current = s.current;
        s.state = SectorState::Damaged;
        s.repair_h = 4000.0;
        s.he_released += 6000.0 * current + 2000.0;
        s.vacuum_ok = false;
        s.temp = 80.0;
        self.precycled = false;
        self.count("splice");
        self.sound("splice");
        self.log.add(self.t, Severity::Alarm, "QPS", format!("{tag}: INTERCONNECT SPLICE FAILURE - electrical arc, helium release, magnets displaced"));
        self.info.soe(self.t, "QPS", &format!("{tag}: splice arc"), true);
        self.info.queue_report(self.t, &format!("Interconnect splice failure in {tag}"), "high-resistance busbar splice burnt through during the ramp");
        self.info.note_cause(self.t, "busbar interconnect splice resistance far above specification (not measured since installation)");
        self.info.pa(Priority::Emergency, "Attention all personnel. Major helium release in the collider tunnel. Evacuate the tunnel immediately.");
    }

    pub(super) fn count(&mut self, k: &str) {
        *self.counters.entry(k.to_string()).or_insert(0) += 1;
    }

    // ----------------------------------------------------------- beams
    pub(super) fn beam_dynamics(&mut self, dt: f64) {
        // RF
        let rf_fault = self.faults.contains(&ColMalfunction::RfTrip);
        if (rf_fault || !self.grid) && self.rf_ok {
            self.rf_ok = false;
            self.log.add(self.t, Severity::Alarm, "RF", "RF cavities tripped");
        }
        // orbit and tune
        let fb = self.orbit_fb && !self.faults.contains(&ColMalfunction::OrbitDrift);
        if fb {
            self.orbit_rms += (12.0 - self.orbit_rms) * dt / 5.0;
        } else {
            let drift = if self.faults.contains(&ColMalfunction::OrbitDrift) { 40.0 } else { 6.0 };
            self.orbit_rms += dt * drift / 60.0 * (1.0 + 0.3 * self.rng.gauss(0.0, 1.0));
        }
        self.orbit_rms = self.orbit_rms.clamp(5.0, 3000.0);
        let ramping = matches!(self.mode, BeamMode::Ramp | BeamMode::Squeeze);
        if self.tune_fb {
            self.tune_dev *= 1.0 - dt / 3.0;
        } else if ramping {
            self.tune_dev += dt * 0.0004;
        }
        if !self.beam_present() {
            self.loss = 0.0;
            self.ufo = 0.0;
            self.stored_mj = 0.0;
            return;
        }
        let e = self.energy;
        let intensity = self.beams.iter().map(Beam::protons).sum::<f64>() / 4.6e14;
        // UFO loss spikes: falling dust grains, more frequent at high intensity
        let ufo_rate = (4.0 + if self.faults.contains(&ColMalfunction::UfoStorm) { 400.0 } else { 0.0 }) / 3600.0 * intensity.max(0.05);
        if self.rng.random() < ufo_rate * dt {
            let mu = if self.faults.contains(&ColMalfunction::UfoStorm) { -0.5 } else { -2.0 };
            let a = (self.rng.gauss(mu, 0.95)).exp();
            self.ufo = self.ufo.max(a);
            self.count("ufo");
        }
        self.ufo *= 1.0 - (dt / 0.004).min(1.0) * 0.4;
        // collimation inefficiency and orbit/tune excursions
        let coll = if self.coll_ok && !self.faults.contains(&ColMalfunction::CollimatorFault) { 1.0 } else { 6.0 };
        let base = 0.04 * coll * intensity.max(0.02) * (e / E_TOP).powf(0.6) + (self.orbit_rms / 400.0).powi(2) + (self.tune_dev / 0.01).powi(2);
        let rf = if self.rf_ok && self.rf_on { 0.0 } else { (0.3 + 0.05 * self.mode_t_rf()).min(8.0) * (e / E_TOP) };
        self.loss = base + rf + self.ufo;
        self.loss_peak = self.loss_peak.max(self.loss) * (1.0 - dt / 60.0) + self.loss * dt / 60.0;
        // beam lifetime: burn-off, residual gas, losses
        let l_tot: f64 = self.exps.iter().map(|x| x.lumi).sum::<f64>() * 1e34;
        let gas = if self.sectors.iter().all(|s| s.vacuum_ok) { 1.0 / (150.0 * 3600.0) } else { 1.0 / 60.0 };
        let loss_life = base * 1.0 / (30.0 * 3600.0) + rf / 600.0;
        for b in 0..2 {
            let n = self.beams[b].protons();
            if n <= 0.0 {
                continue;
            }
            let burn = l_tot * SIGMA_INEL / n;
            let rate = burn + gas + loss_life;
            self.beams[b].n_pb *= 1.0 - rate * dt;
            // intra-beam scattering growth (faster at injection energy)
            let ibs = if e < 1000.0 { 0.12 } else { 0.025 } / 3600.0;
            self.beams[b].emit *= 1.0 + ibs * dt;
            if self.beams[b].n_pb < 1e8 {
                self.beams[b] = Beam::empty();
            }
        }
        // quench from losses (beam-induced): quench level falls with energy
        let q_level = 3.0 * (E_TOP / e).powf(0.7);
        if self.loss > q_level * 1.0 && e > 2000.0 {
            let i = self.rng.below(8) as usize;
            self.quench(i, "beam-induced quench (losses above the quench level)");
        }
        // collision debris on detectors that are not in a safe state
        let dangerous = matches!(self.mode, BeamMode::Injection | BeamMode::BeamDump) || self.ufo > 0.8;
        if dangerous {
            for x in &mut self.exps {
                if x.hv == Hv::On && self.loss > 0.5 {
                    x.damage = (x.damage + dt * 0.002 * self.loss).min(1.0);
                }
            }
        }
        self.stored_mj = self.beam_energy(0) + self.beam_energy(1);
    }

    pub(super) fn mode_t_rf(&self) -> f64 {
        if self.rf_ok && self.rf_on { 0.0 } else { self.mode_t.min(60.0) }
    }
}
