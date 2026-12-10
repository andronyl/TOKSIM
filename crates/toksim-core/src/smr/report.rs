//! Event reports drafted after plant events.
use super::{Severity, Smr, SmrMalfunction};
use crate::engine::info::{EventReport, PendingReport};

impl Smr {
    pub(super) fn pending_reports(&mut self) {
        let due: Vec<PendingReport> = {
            let t = self.t;
            let (d, keep): (Vec<_>, Vec<_>) = self.info.pending.drain(..).partition(|p| p.due <= t);
            self.info.pending = keep;
            d
        };
        for p in due {
            self.info.report_seq += 1;
            let year = self.clock(p.t0).get(..4).unwrap_or("2031").to_string();
            let mut r = EventReport {
                id: format!("SBR-{year}-{:03}", self.info.report_seq),
                t: p.t0,
                clock: self.clock(p.t0),
                title: p.title.clone(),
                initiating: p.initiating.clone(),
                plant_state: format!(
                    "{:.0} % APRM | mode {} | {} | RPV {:.2} MPa, level {:+.2} m",
                    self.aprm(),
                    self.mode.label(),
                    if self.tripped { "SCRAMMED" } else { "rods as positioned" },
                    self.p,
                    self.level
                ),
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
                r.equipment.push(f.description().to_string());
            }
            let sa = &self.sa;
            r.consequences.push(format!(
                "core: peak clad {:.0} C, rods failed {:.1} %, core damage {:.1} %, Zr oxidised {:.1} %",
                self.t_clad,
                sa.clad_failed * 100.0,
                sa.core_damage * 100.0,
                sa.ox * 100.0
            ));
            r.consequences.push(format!(
                "containment: drywell {:.3} MPa, pool {:.0} C, hydrogen burns {}{}",
                self.cont.p_dw,
                self.cont.pool_t,
                self.cont.burns,
                if self.cont.failed { ", FAILED" } else { "" }
            ));
            r.consequences.push(format!(
                "release: I-131 eq {:.2e} Bq, noble gas {:.2e} Bq; boundary dose {:.3} mSv; INES estimate {}",
                self.source.env[0],
                self.source.env[1],
                self.source.dose_msv,
                self.ines()
            ));
            r.dose_msv = self.source.dose_msv;
            if sa.clad_failed > 0.0 || sa.core_damage > 0.0 {
                r.actions.push("Core damage assessment (sample reactor water and containment atmosphere); notify the regulator and the prefecture".into());
            }
            if self.eccs.init {
                r.actions.push("Verify ECCS performance against the safety analysis; restore systems to standby".into());
            }
            if self.has(SmrMalfunction::AtwsElectrical) || self.has(SmrMalfunction::AtwsHydraulic) || self.counters.contains_key("atws") {
                r.actions.push("ATWS root cause investigation; scram discharge volume and RPS logic inspection".into());
            }
            if self.elec.edg_fts.iter().any(|f| *f) {
                r.actions.push("Diesel generator failure investigation; technical specification action for the inoperable division".into());
            }
            if self.oprm.count >= 10 {
                r.actions.push("Review operation in the exclusion region of the power-flow map; stability monitoring".into());
            }
            r.actions.push("Post-scram review before restart".into());
            self.info.reports.push(r);
            self.log.add(self.t, Severity::Info, "EVENT REPORT", format!("SBR-1 event report drafted: {}", p.title));
        }
    }
}
