//! Machine protection, beam dumps, the mode sequencer and the experiments.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl Collider {
    // ----------------------------------------------------------- protection
    pub(super) fn bis_inputs(&self) -> [(bool, &'static str); 9] {
        let powering_ok = self.sectors.iter().all(|s| matches!(s.state, SectorState::On | SectorState::Ramping));
        let qps_ok = self.sectors.iter().all(|s| s.state != SectorState::Quench && s.state != SectorState::Damaged);
        let blm_ok = self.loss < 1.0 * self.blm_factor;
        let vac_ok = self.sectors.iter().all(|s| s.vacuum_ok) && !self.faults.contains(&ColMalfunction::VacuumLeak);
        let rf_ok = self.rf_ok && self.rf_on;
        let lbds_ok = self.lbds_armed;
        let access_ok = !self.access_mode && self.patrol_ok && !self.breach;
        let injecting = matches!(self.mode, BeamMode::Injection | BeamMode::Setup);
        let exp_ok = !injecting || self.exps.iter().all(|x| x.inj_ready);
        let sis_ok = self.orbit_rms < 300.0 || self.energy < 1000.0;
        [
            (powering_ok, "powering interlock: circuit not powered"),
            (qps_ok, "quench protection"),
            (blm_ok, "beam loss above BLM threshold"),
            (vac_ok, "vacuum valve closing"),
            (rf_ok, "RF trip"),
            (lbds_ok, "beam dump system not ready"),
            (access_ok, "access system: beam zone not secure"),
            (exp_ok, "experiment not ready for injection"),
            (sis_ok, "software interlock: orbit out of tolerance"),
        ]
    }

    pub(super) fn machine_protection(&mut self, dt: f64) {
        if self.faults.contains(&ColMalfunction::VacuumLeak) && self.sectors[5].vacuum_ok {
            self.sectors[5].vacuum_ok = false;
            self.log.add(self.t, Severity::Alarm, "VACUUM", "S67: beam vacuum pressure rise - sector valves closing");
        }
        let inputs = self.bis_inputs();
        let mut ok = true;
        let mut reason = String::new();
        for (i, (good, why)) in inputs.iter().enumerate() {
            if !good && !self.masked.contains(BIS_INPUTS[i]) {
                ok = false;
                if reason.is_empty() {
                    reason = why.to_string();
                }
            }
        }
        // spontaneous kicker firing (erratic) gives an asynchronous dump
        if self.faults.contains(&ColMalfunction::KickerErratic) && self.beam_present() {
            self.faults.remove(&ColMalfunction::KickerErratic);
            self.dump(true, "dump kicker erratic (spontaneous firing)");
        }
        if self.permit && !ok {
            self.log.add(self.t, Severity::Alarm, "BIS", format!("BEAM PERMIT REMOVED: {reason}"));
            self.info.soe(self.t, "BIS", &reason, self.beam_present());
        }
        self.permit = ok;
        self.bis_reason.clone_from(&reason);
        if !ok && self.beam_present() && self.dump_pending.is_none() {
            self.dump(false, &reason);
        }
        // a failed dump: the beam stays in the machine until the orbit or a
        // quench drives it into the aperture
        if let Some((t0, why)) = self.dump_pending.clone() {
            let since = self.t - t0;
            let lost =
                since > 2.0 && (self.sectors.iter().any(|s| !matches!(s.state, SectorState::On | SectorState::Ramping)) || self.loss > 1.0 || since > 20.0);
            if lost && self.beam_present() {
                self.uncontrolled_loss(&why);
            }
        }
        // dump block cools down
        self.tde_temp += (25.0 - self.tde_temp) * dt / 7200.0;
    }

    /// Dump.
    pub fn dump(&mut self, forced_async: bool, why: &str) {
        if !self.beam_present() {
            return;
        }
        if self.faults.contains(&ColMalfunction::DumpFail) {
            if self.dump_pending.is_none() {
                self.dump_pending = Some((self.t, why.to_string()));
                self.log.add(self.t, Severity::Alarm, "LBDS", format!("DUMP REQUEST ({why}) - KICKERS DID NOT FIRE (both trigger channels)"));
                self.info.queue_report(self.t, "Beam dump failure", "LBDS trigger failed on both redundant channels");
                self.info.pa(Priority::Emergency, "Attention collider control room. Beam dump failure. Beam dump failure.");
            }
            return;
        }
        let energy = self.stored_mj;
        let asynch = forced_async || self.rng.random() < 0.003;
        self.dumps += 1;
        self.tde_temp += energy * 0.9;
        self.log.add(self.t, Severity::Warn, "LBDS", format!("beams dumped ({why}); {energy:.0} MJ into the dump blocks"));
        self.info.soe(self.t, "LBDS", &format!("beam dump: {why}"), false);
        self.sound("dump");
        if asynch {
            self.async_dumps += 1;
            self.log.add(self.t, Severity::Alarm, "LBDS", "ASYNCHRONOUS DUMP: beam swept across the extraction aperture");
            if self.tcdq_ok && !self.faults.contains(&ColMalfunction::TcdqMispositioned) {
                // the protection absorber takes the swept bunches; nearby magnets quench
                let i = 5;
                if self.energy > 2000.0 {
                    self.quench(i, "asynchronous dump: losses on the extraction protection");
                }
            } else {
                let i = 5;
                self.sectors[i].state = SectorState::Damaged;
                self.sectors[i].repair_h = 1500.0;
                self.sectors[i].vacuum_ok = false;
                self.log.add(self.t, Severity::Alarm, "LBDS", "extraction protection out of position: swept beam hit the superconducting magnets (S67)");
                self.info.queue_report(self.t, "Asynchronous dump with absorber out of position", "swept beam damaged magnets downstream of the extraction");
            }
            self.info.queue_report(self.t, "Asynchronous beam dump", why);
        }
        self.beams = [Beam::empty(), Beam::empty()];
        self.separation = 1.0;
        self.set_mode(BeamMode::BeamDump);
    }

    pub(super) fn uncontrolled_loss(&mut self, why: &str) {
        let energy = self.stored_mj;
        let i = self.rng.below(8) as usize;
        let s = &mut self.sectors[i];
        s.state = SectorState::Damaged;
        s.repair_h = 6000.0;
        s.vacuum_ok = false;
        s.he_released += 4000.0;
        s.temp = 60.0;
        let tag = s.tag.clone();
        self.beams = [Beam::empty(), Beam::empty()];
        self.dump_pending = None;
        self.uncontrolled_losses += 1;
        self.count("uncontrolled");
        self.sound("splice");
        self.log.add(
            self.t,
            Severity::Alarm,
            "MACHINE PROTECTION",
            format!("UNCONTROLLED BEAM LOSS: {energy:.0} MJ deposited in {tag} - vacuum chamber perforated, magnets destroyed"),
        );
        self.info.queue_report(self.t, &format!("Uncontrolled beam loss in {tag}"), &format!("beam not extracted after dump request ({why})"));
        self.info.note_cause(self.t, "beam dump kickers failed on both trigger channels");
        self.info.pa(Priority::Emergency, "Attention all personnel. Uncontrolled beam loss in the collider. Helium release. Evacuate the tunnel.");
        self.set_mode(BeamMode::Recovery);
    }

    // ----------------------------------------------------------- sequencer
    pub(super) fn sequencer(&mut self, dt: f64) {
        if self.precycle_t > 0.0 {
            self.precycle_t -= dt;
            if self.precycle_t <= 0.0 {
                self.precycled = true;
                self.log.add(self.t, Severity::Info, "POWERING", "precycle complete: magnets at injection current");
            }
        }
        match self.mode {
            BeamMode::Injection => {
                // trains of 144 bunches every 20 s until the filling scheme is complete
                if self.auto_fill && self.permit && self.injector_ok && !self.faults.contains(&ColMalfunction::InjectorFault) && self.mode_t > 20.0 {
                    let k = ((self.mode_t / 20.0) as u64).saturating_sub(1);
                    let b = (k % 2) as usize;
                    let want = self.fill_bunches;
                    let next = (self.beams[b].n_bunches + 144).min(want);
                    if self.beams[b].n_bunches < want && self.mode_t % 20.0 < dt * 1.5 {
                        if self.beams[b].n_bunches == 0 {
                            self.beams[b].n_pb = self.fill_npb;
                            self.beams[b].emit = 2.1 + 0.2 * self.rng.random();
                        }
                        self.beams[b].n_bunches = next;
                        self.log.add(self.t, Severity::Info, "INJECTION", format!("B{} injected train: {} bunches", b + 1, next));
                    }
                    if self.beams.iter().all(|x| x.n_bunches >= want) {
                        self.set_mode(BeamMode::PrepareRamp);
                    }
                }
            }
            BeamMode::Ramp => {
                // 0.45 -> 4.7 TeV in about 12 minutes
                if self.sectors.iter().all(|s| matches!(s.state, SectorState::On | SectorState::Ramping)) {
                    self.energy = (self.energy + 6.0 * dt).min(E_TOP);
                }
                if self.energy >= E_TOP {
                    self.set_mode(BeamMode::FlatTop);
                }
            }
            BeamMode::Squeeze => {
                let t = self.beta_target;
                self.beta_star = (self.beta_star * (1.0 - dt / 120.0)).max(t);
                if (self.beta_star - t).abs() < 1e-6 {
                    self.set_mode(BeamMode::Adjust);
                }
            }
            BeamMode::Adjust => {
                self.separation = (self.separation - dt / 60.0).max(0.0);
            }
            BeamMode::BeamDump => {
                if self.mode_t > 30.0 {
                    if self.energy > E_INJ + 1.0 {
                        self.set_mode(BeamMode::RampDown);
                    } else {
                        self.set_mode(BeamMode::NoBeam);
                    }
                }
            }
            BeamMode::RampDown => {
                self.beta_star = (self.beta_star * (1.0 + dt / 200.0)).min(11.0);
                self.energy = (self.energy - 10.0 * dt).max(E_INJ);
                if self.energy <= E_INJ && self.beta_star >= 11.0 {
                    self.set_mode(BeamMode::NoBeam);
                }
            }
            BeamMode::Recovery | BeamMode::NoBeam | BeamMode::Setup => {
                if !self.sectors.iter().all(|s| matches!(s.state, SectorState::On | SectorState::Ramping)) {
                    self.energy = (self.energy - 10.0 * dt).max(E_INJ);
                }
            }
            _ => {}
        }
        if self.mode == BeamMode::Injection && !self.beam_present() && self.mode_t > 600.0 && !self.auto_fill {
            self.set_mode(BeamMode::NoBeam);
        }
    }

    // ----------------------------------------------------------- experiments
    pub(super) fn experiments(&mut self, dt: f64) {
        let stable = self.mode == BeamMode::StableBeams;
        let injecting = matches!(self.mode, BeamMode::Injection | BeamMode::Setup);
        let lumis: Vec<f64> = self.exps.iter().map(|x| self.luminosity(x)).collect();
        let sqrt_s = 2.0 * self.energy / 1000.0;
        let daq_fault = self.faults.contains(&ColMalfunction::DaqFault);
        let hv_trip = self.faults.contains(&ColMalfunction::DetectorHvTrip);
        let sol_q = self.faults.contains(&ColMalfunction::SolenoidQuench);
        let mut logs: Vec<(Severity, String)> = Vec::new();
        let feed = self.exp_feed;
        for (k, x) in self.exps.iter_mut().enumerate() {
            x.lumi = lumis[k];
            if !feed {
                if x.solenoid_on || x.hv != Hv::Off {
                    logs.push((Severity::Alarm, format!("{}: experiment hall power lost - HV and solenoid off", x.tag)));
                }
                x.solenoid_on = false;
                x.solenoid = (x.solenoid - dt / 300.0).max(0.0);
                x.hv = Hv::Off;
                x.daq = Daq::Stopped;
            }
            // solenoid
            if sol_q && k == 0 && x.solenoid_on && x.solenoid > 0.5 {
                x.solenoid_on = false;
                x.solenoid = 0.0;
                logs.push((Severity::Alarm, format!("{}: solenoid QUENCH - fast discharge", x.tag)));
            }
            let st = if x.solenoid_on && self.grid { 1.0 } else { 0.0 };
            x.solenoid += (st - x.solenoid).clamp(-dt / 1800.0, dt / 1800.0);
            // automatic shifter: handshakes and HV follow the beam mode
            if x.auto {
                x.inj_ready = x.hv != Hv::On && x.hv != Hv::Ramping;
                if stable && x.hv == Hv::Standby && self.mode_t > 30.0 {
                    x.hv = Hv::Ramping;
                    x.hv_timer = 60.0;
                }
                if !stable && matches!(x.hv, Hv::On | Hv::Ramping) {
                    x.hv = Hv::Standby;
                }
                if stable && x.daq == Daq::Stopped {
                    x.daq = Daq::Running;
                    x.run_no += 1;
                }
                if x.daq == Daq::Busy && self.mode_t % 120.0 < dt * 1.5 {
                    x.daq = Daq::Running;
                }
            }
            if x.hv == Hv::Ramping {
                x.hv_timer -= dt;
                if x.hv_timer <= 0.0 {
                    x.hv = Hv::On;
                }
            }
            if (hv_trip && k == 2 || !self.grid) && x.hv != Hv::Off {
                x.hv = Hv::Off;
                logs.push((Severity::Warn, format!("{}: detector high voltage tripped", x.tag)));
            }
            if (daq_fault && k == 0 || self.rng.random() < dt / 7200.0) && x.daq == Daq::Running {
                x.daq = Daq::Busy;
                logs.push((Severity::Warn, format!("{}: DAQ busy (backpressure) - dead time", x.tag)));
            }
            // luminosity accounting [pb^-1]
            let lpb = x.lumi * 1e34 * dt * 1e-36;
            if stable {
                x.delivered += lpb;
                let live = x.hv == Hv::On && x.daq == Daq::Running && (x.solenoid > 0.95 || x.ip == 8);
                if live {
                    let eff = 0.93 * (1.0 - x.damage * 0.8);
                    x.recorded += lpb * eff;
                    // cross sections at sqrt(s) [pb]: Z->ll, W->lnu, ttbar, H
                    let sig = [
                        1500.0 * (sqrt_s / 13.0).powf(0.8),
                        19000.0 * (sqrt_s / 13.0).powf(0.8),
                        830.0 * (sqrt_s / 13.0).powf(2.6),
                        55.0 * (sqrt_s / 13.0).powf(1.4),
                    ];
                    for (i, s) in sig.iter().enumerate() {
                        x.events[i] += s * lpb * eff;
                    }
                    if x.tag.starts_with("GPD") {
                        // online monitoring: diphoton (100-160 GeV) and dimuon (70-110 GeV)
                        let l_fb = lpb * eff / 1000.0;
                        let sig_h = sig[3] * 1000.0 * 0.00227 * 0.30;
                        for b in 0..N_GG {
                            let m = 100.0 + b as f64 + 0.5;
                            let bg = 45.0 * (-(m - 125.0) / 32.0).exp();
                            let s = sig_h * (-(m - 125.0).powi(2) / (2.0 * 1.7 * 1.7)).exp() / (1.7 * (2.0 * std::f64::consts::PI).sqrt());
                            x.h_gg[b] += poisson(&mut self.rng, (bg + s) * l_fb);
                        }
                        for b in 0..N_MM {
                            let m = 70.0 + b as f64 + 0.5;
                            let g = 2.5 / 2.0;
                            let bw = 1.0 / std::f64::consts::PI * g / ((m - 91.19).powi(2) + g * g);
                            x.h_mumu[b] += poisson(&mut self.rng, (sig[0] * 0.5 * 1000.0 * bw * 0.97 + 2000.0 * (-(m - 70.0) / 15.0).exp()) * l_fb);
                        }
                        // signal significance in 122-128 GeV
                        let (mut s, mut bsum) = (0.0, 0.0);
                        for b in 22..28 {
                            let m = 100.0 + b as f64 + 0.5;
                            let bg = 45.0 * (-(m - 125.0) / 32.0).exp() * x.recorded / 1000.0;
                            bsum += bg;
                            s += x.h_gg[b] - bg;
                        }
                        x.significance = if bsum > 0.0 { s.max(0.0) / bsum.sqrt() } else { 0.0 };
                    }
                }
            }
            let _ = injecting;
        }
        for (sev, m) in logs {
            self.log.add(self.t, sev, "EXPERIMENTS", m);
        }
        // discovery milestones
        for k in 0..4 {
            let (tag, z, ms) = (self.exps[k].tag.clone(), self.exps[k].significance, self.exps[k].milestones);
            if z > 3.0 && ms < 1 {
                self.exps[k].milestones = 1;
                self.log.add(self.t, Severity::Info, "PHYSICS", format!("{tag}: evidence (3 sigma) for a diphoton resonance near 125 GeV"));
            }
            if z > 5.0 && ms < 2 {
                self.exps[k].milestones = 2;
                self.log.add(self.t, Severity::Info, "PHYSICS", format!("{tag}: OBSERVATION (5 sigma) of a new boson near 125 GeV"));
                self.info.pa(
                    Priority::Low,
                    "Attention all personnel. The general purpose experiment reports a five sigma observation. Congratulations to all teams.",
                );
            }
        }
    }

    // ----------------------------------------------------------- reports
    pub(super) fn pending_reports(&mut self) {
        let t = self.t;
        let (due, keep): (Vec<PendingReport>, Vec<_>) = self.info.pending.drain(..).partition(|p| p.due <= t);
        self.info.pending = keep;
        for p in due {
            self.info.report_seq += 1;
            let year = self.clock(p.t0).get(..4).unwrap_or("2031").to_string();
            let mut r = EventReport {
                id: format!("HCR-{year}-{:03}", self.info.report_seq),
                t: p.t0,
                clock: self.clock(p.t0),
                title: p.title.clone(),
                initiating: p.initiating.clone(),
                plant_state: format!("fill {} | {} | {:.2} TeV | beta* {:.2} m", self.fill_no, self.mode.label(), self.energy / 1000.0, self.beta_star),
                ..Default::default()
            };
            for e in self.log.entries.iter().filter(|e| e.t >= p.t0 - 20.0 && e.severity >= Severity::Warn) {
                if r.sequence.len() < 80 {
                    r.sequence.push((e.t, e.source.clone(), e.text.clone()));
                }
            }
            r.causes.push(p.initiating.clone());
            r.causes.extend(p.causes.iter().cloned());
            for (t, c) in &self.info.cause_notes {
                if *t >= p.t0 - 120.0 && !r.causes.contains(c) {
                    r.causes.push(c.clone());
                }
            }
            for f in &self.faults {
                r.equipment.push(f.description().into());
            }
            for s in &self.sectors {
                if s.state == SectorState::Damaged {
                    r.equipment.push(format!("{}: damaged, repair {:.0} h", s.tag, s.repair_h));
                    r.actions.push(format!("{} repair: warm-up, magnet exchange, cool-down ({:.0} h)", s.tag, s.repair_h));
                } else if s.temp > 2.2 {
                    r.consequences.push(format!("{} at {:.1} K: cryogenic recovery required", s.tag, s.temp));
                }
                if s.o2 < 19.5 {
                    r.consequences.push(format!("{} tunnel oxygen {:.1} % (ODH)", s.tag, s.o2));
                }
            }
            if self.person_dose > 0.0 {
                r.consequences.push(format!("estimated dose to the person in the beam zone: {:.1} mSv", self.person_dose));
                r.actions.push("Radiation protection dose assessment; access system investigation".into());
            }
            for x in &self.exps {
                if x.damage > 0.0 {
                    r.consequences.push(format!("{}: {:.1} % of tracker channels damaged", x.tag, x.damage * 100.0));
                }
            }
            r.consequences.push(format!("beam dumps {} (asynchronous {}), uncontrolled losses {}", self.dumps, self.async_dumps, self.uncontrolled_losses));
            r.actions.push("Post-mortem analysis of beam loss and interlock data before the next fill".into());
            self.info.reports.push(r);
            self.log.add(self.t, Severity::Info, "EVENT REPORT", format!("HCR event report drafted: {}", p.title));
        }
    }
}
