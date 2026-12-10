//! Maintenance work, job conditions and the shift handover.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl Site {
    /// Planned jobs: progress when released and their plant condition holds.
    pub(super) fn ops_tick(&mut self, dt: f64) {
        let t = self.t();
        let conds: Vec<(usize, bool)> = self.u.ops.jobs.iter().enumerate().map(|(i, j)| (i, self.job_cond(j.cond))).collect();
        let mut done = Vec::new();
        let mut hits = Vec::new();
        for (i, ok) in conds {
            let j = &mut self.u.ops.jobs[i];
            match j.state {
                WoState::Released if ok => j.state = WoState::InProgress,
                WoState::InProgress if !ok => j.state = WoState::Released,
                WoState::InProgress => {
                    if let Some(wo) = j.tok_wo {
                        if let Some(w) = self.tok.work.get_mut(wo) {
                            j.done_h = w.done_hours;
                            if w.state == WoState::Completed {
                                j.done_h = j.hours;
                            }
                        }
                    } else {
                        // work is accelerated by the planning factor: crews work in parallel
                        j.done_h += dt / 3600.0 * 6.0;
                    }
                    // hazards nobody named in the KY bite
                    let missed = j.ky.as_ref().map_or(0, |k| k.missed.len());
                    if missed > 0 && self.u.rng.chance(0.15 * missed as f64 / 3600.0, dt) {
                        let injury = self.u.rng.random() < 0.2;
                        if injury {
                            self.u.practice.injuries += 1;
                        } else {
                            self.u.practice.near_misses += 1;
                        }
                        hits.push((j.id, j.title.clone(), injury));
                    }
                    if j.done_h >= j.hours {
                        j.state = WoState::Completed;
                        j.completed = Some(t);
                        done.push((j.effect, j.title.clone(), j.id));
                    }
                }
                _ => {}
            }
        }
        for (id, title, injury) in hits {
            if injury {
                self.u.log.add(t, Severity::Alarm, "SAFETY", format!("PJ-{id:04} {title}: worker injured (lost-time accident)"));
            } else {
                self.u.log.add(t, Severity::Warn, "SAFETY", format!("PJ-{id:04} {title}: near miss (hiyari-hatto) reported"));
            }
        }
        for (eff, title, id) in done {
            self.u.log.add(t, Severity::Info, "MAINTENANCE", format!("PJ-{id:04} complete: {title}"));
            match eff {
                JobEffect::FlywheelOverhaul => self.u.elec.flywheel.failed = false,
                JobEffect::CompressorOverhaul(i) => {
                    if let Some(c) = self.u.cryo.comps.get_mut(i) {
                        c.hours = 0.0;
                    }
                }
                JobEffect::TowerOverhaul(i) => {
                    if let Some(c) = self.u.svc.towers.get_mut(i) {
                        c.failed = false;
                    }
                }
                JobEffect::PurifierService => self.u.cryo.purifier = [0.0, 0.0],
                JobEffect::ColdBoxRegen => self.u.cryo.contamination = 0.0,
                JobEffect::LscInspection | JobEffect::HcrQpsTest | JobEffect::SmrSgInspection | JobEffect::None => {}
            }
            self.u.trit.waste.add(1.5, 0.1, 0.0, 0.5);
        }
    }

    /// Job cond.
    pub fn job_cond(&self, c: JobCond) -> bool {
        use crate::plant::magnets::TfState;
        match c {
            JobCond::Any => true,
            JobCond::LscNoPlasma => !self.tok.plasma_alive(),
            JobCond::LscTfOff => self.tok.mag.tf_state == TfState::DeEnergised,
            JobCond::HcrNoBeam => !self.col.beam_present() && matches!(self.col.mode, BeamMode::NoBeam | BeamMode::Setup | BeamMode::Recovery),
            JobCond::SmrShutdown => self.smr.tripped || self.smr.kin.n < 1e-4,
            JobCond::SmrOutage => self.smr.fuel.outage.is_some(),
            JobCond::CompressorStopped(i) => self.u.cryo.comps.get(i).is_some_and(|x| x.state != CompState::Running),
            JobCond::FlywheelOut => !self.u.elec.flywheel.in_service,
            JobCond::TowerCellOff(i) => self.u.svc.towers.get(i).is_some_and(|x| !x.fans),
            JobCond::AdsStandby => !self.u.trit.ads_on[1],
        }
    }

    /// The written shift handover.
    /// The items of a handover meeting, from the present plant state.
    pub fn handover_items(&self) -> Vec<super::super::practice::HandoverItem> {
        use super::super::practice::{HandoverItem, Topic};
        let u = &self.u;
        let item = |topic, text: String| HandoverItem { topic, text, ack: None };
        let active = |n: usize| if n == 0 { "none".to_string() } else { n.to_string() };
        let mut v = Vec::new();
        v.push(item(
            Topic::PlantStatus,
            format!(
                "LSC {}; HCR-18 {}; SBR-1 {} {:.1} % APRM {:.1} MWe mode {}; SRR-1 {} {:.0} kW; site {:.2} Hz{}",
                self.tok.phase.label(),
                self.col.mode.label(),
                if self.smr.tripped { "SCRAMMED" } else { "on line" },
                self.smr.aprm(),
                self.smr.p_e,
                self.smr.mode.label(),
                self.rr.mode.label(),
                self.rr.indicated_kw(),
                u.elec.f_filt,
                if u.elec.island { ", ISLANDED" } else { "" }
            ),
        ));
        let mut abn: Vec<String> = Vec::new();
        abn.extend(self.smr.faults.iter().map(|f| format!("SBR-1: {}", f.description())));
        abn.extend(self.rr.faults.iter().map(|f| format!("SRR-1: {}", f.description())));
        abn.extend(self.tok.faults.iter().map(|f| format!("LSC: {f:?}")));
        if u.elec.dead {
            abn.push("site bus dead".into());
        }
        v.push(item(Topic::Abnormal, if abn.is_empty() { "no abnormal conditions".into() } else { abn.join("; ") }));
        v.push(item(
            Topic::Limits,
            format!(
                "SBR-1 MFLCPR {:.2}, pool {:.1} C, drywell {:.1} kPa; SRR-1 pool {:.2} m {:.1} C",
                self.smr.v.mflcpr, self.smr.cont.pool_t, self.smr.cont.p_dw, self.rr.level, self.rr.t_pool
            ),
        ));
        let work: Vec<String> = u
            .ops
            .jobs
            .iter()
            .filter(|j| matches!(j.state, WoState::Released | WoState::InProgress))
            .map(|j| format!("PJ-{:04} {} {:.0} %", j.id, j.title, j.progress() * 100.0))
            .collect();
        v.push(item(Topic::Work, if work.is_empty() { "no work in progress".into() } else { work.join("; ") }));
        let n_util = u.alarms.alarms.values().filter(|a| a.active).count();
        let n_rr = self.rr.alarms.alarms.values().filter(|a| a.active).count();
        let n_col = self.col.alarms.alarms.values().filter(|a| a.active).count();
        let n_tok = self.tok.alarms.alarms.values().filter(|a| a.active).count();
        let n_smr = self.smr.ann.state.iter().filter(|w| !matches!(w, crate::smr::annunciator::WinState::Normal)).count();
        v.push(item(
            Topic::Alarms,
            format!("utilities {}, LSC {}, HCR {}, SBR-1 annunciator {}, SRR-1 {}", active(n_util), active(n_tok), active(n_col), active(n_smr), active(n_rr)),
        ));
        let blocks: Vec<String> = u.ops.blocks.iter().filter(|b| !b.closed && b.start <= self.t() && b.end > self.t()).map(|b| b.title.clone()).collect();
        v.push(item(Topic::Schedule, if blocks.is_empty() { "nothing scheduled".into() } else { blocks.join("; ") }));
        let w = &u.svc.weather;
        v.push(item(
            Topic::Safety,
            format!(
                "emergency class {}; snow {:.0} cm, waves {:.1} m{}; near misses {}, injuries {}; KY held {}",
                super::super::ecc::CLASSES[u.ecc.declared as usize],
                w.snow_cm,
                w.wave_m,
                if u.events.typhoon > 0.0 { ", TYPHOON" } else { "" },
                u.practice.near_misses,
                u.practice.injuries,
                u.practice.ky_held
            ),
        ));
        v
    }

    /// Handover report.
    pub fn handover_report(&self, author: &str, team: &str, note: &str) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        let u = &self.u;
        let _ = writeln!(s, "SHIFT HANDOVER  {}  by {author}{}", self.clock(), if team.is_empty() { String::new() } else { format!(" (team {team})") });
        let _ = writeln!(
            s,
            "Emergency class: {} (conditions: {})",
            super::super::ecc::CLASSES[u.ecc.declared as usize],
            super::super::ecc::CLASSES[u.ecc.recommended as usize]
        );
        let _ = writeln!(
            s,
            "\nELECTRICAL: {:.2} Hz, load {:.1} MW, SBR-1 {:.1} MWe, import {:.1} MW{}{}",
            u.elec.f_filt,
            u.elec.p_load,
            u.elec.p_smr,
            u.elec.p_import,
            if u.elec.island { ", ISLANDED" } else { "" },
            if u.elec.dead { ", BUS DEAD" } else { "" }
        );
        let open: Vec<&str> = u.elec.feeders.iter().filter(|f| !f.closed).map(|f| f.id.tag()).collect();
        if !open.is_empty() {
            let _ = writeln!(s, "  feeders open: {}", open.join(" "));
        }
        let _ = writeln!(s, "  flywheel MG: {}", if u.elec.flywheel.available() { "available" } else { "UNAVAILABLE" });
        let _ = writeln!(
            s,
            "LSC: {}, TF {}, pulses {}, open work orders {}",
            self.tok.phase.label(),
            self.tok.mag.tf_state.label(),
            self.tok.pulses.len(),
            self.tok.work.open().count()
        );
        let _ = writeln!(
            s,
            "HCR-18: {}, {:.1} pb-1 delivered to GPD-A, quenched sectors {}",
            self.col.mode.label(),
            self.col.exps[0].delivered,
            self.col.v.sectors_quench
        );
        let _ = writeln!(
            s,
            "SBR-1: {} at {:.1} % APRM, {:.1} MWe, mode {}, cycle {} at {:.0} EFPD",
            if self.smr.tripped { "SCRAMMED" } else { "on line" },
            self.smr.aprm(),
            self.smr.p_e,
            self.smr.mode.label(),
            self.smr.fuel.cycle,
            self.smr.fuel.burnup
        );
        let _ = writeln!(
            s,
            "CRYOPLANT: {}/4 compressors, {:.0}/{:.0} kW, allocation {}, dewar {:.0} %",
            u.cryo.running(),
            u.cryo.capacity,
            u.cryo.demand_col + u.cryo.demand_tok,
            u.cryo.priority.label(),
            u.cryo.dewar_l / super::super::cryo::DEWAR_MAX * 100.0
        );
        let _ = writeln!(
            s,
            "TRITIUM: beds {:.0} g, MUF {:+.2} g, room {:.2} DAC; waste store {:.0} % full",
            u.trit.bed_total(),
            u.trit.muf_g,
            u.trit.room_dac(),
            u.trit.waste.fill() * 100.0
        );
        let _ = writeln!(s, "ISOTOPES: {} targets in core, {:.0} GBq delivered", (0..4).filter(|k| u.iso.in_core(*k).is_some()).count(), u.iso.delivered_gbq);
        let _ = writeln!(s, "SERVICES: ambient {:.1} C, cold water {:.1} C, fires {}", u.svc.weather.temp, u.svc.cw_temp, u.svc.active_fires());
        let _ = writeln!(
            s,
            "ENVIRONMENT: fence-line max {:.2} uSv/h, wind {:.0} deg {:.1} m/s class {}",
            u.env.max_gamma,
            u.env.met.dir,
            u.env.met.speed,
            super::super::env::STAB[u.env.met.stability]
        );
        let alarms: Vec<String> = u.alarms.sorted().iter().take(8).map(|(d, _)| format!("{} {}", d.tag, d.text)).collect();
        if !alarms.is_empty() {
            let _ = writeln!(s, "\nSTANDING SITE ALARMS:\n  {}", alarms.join("\n  "));
        }
        let jobs: Vec<String> = u
            .ops
            .jobs
            .iter()
            .filter(|j| matches!(j.state, WoState::Released | WoState::InProgress))
            .map(|j| format!("PJ-{:04} {} {:.0} %", j.id, j.title, j.progress() * 100.0))
            .collect();
        if !jobs.is_empty() {
            let _ = writeln!(s, "\nWORK IN PROGRESS:\n  {}", jobs.join("\n  "));
        }
        if !note.trim().is_empty() {
            let _ = writeln!(s, "\nNOTES: {}", note.trim());
        }
        s
    }
}
