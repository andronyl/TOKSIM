//! Protection functions, accident progression, equipment failure effects,
//! instructor malfunctions and corrective work.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Engine;
use super::info::EventReport;
use crate::Severity;
use crate::control::alarms::Priority;
use crate::physics::plasma::DisruptionInfo;
use crate::plant::confinement::{TrainState, ZoneId};
use crate::plant::cooling::PumpState;
use crate::plant::electrical::DieselState;
use crate::plant::fire::{FireState, FireZone};
use crate::plant::health::DisruptionDamage;
use crate::plant::heating::HcdState;
use crate::plant::magnets::TfState;
use crate::plant::maintenance::{WorkCondition, WorkOrder, WorkTarget};
use crate::plant::pht::TurbineState;
use crate::plant::reliability::Comp;
mod faults;
#[allow(unused_imports)]
pub use faults::*;
mod reliability;
mod work;

impl Engine {
    // ================================================================= main safety step
    pub(crate) fn safety_step(&mut self, dt: f64) {
        if !self.elec.class4 && self.v_cs > 0.0 {
            self.v_cs = 0.0;
        }
        // off-site grid restoration after a grid event
        if !self.elec.grid && self.x.grid_restore > 0.0 && !self.faults.contains(&Malfunction::Grid) && !self.faults.contains(&Malfunction::Sbo) {
            self.x.grid_restore -= dt;
            if self.x.grid_restore <= 0.0 {
                self.elec.grid = true;
                self.rel.restore(Comp::OffsiteGrid);
                self.log.add(self.t, Severity::Info, "ELECTRICAL", "off-site grid restored by the transmission operator");
            }
        }
        self.protection_step(dt);

        self.x.rel_acc += dt;
        if self.x.rel_acc >= 1.0 {
            self.x.rel_acc = 0.0;
            self.reliability_step();
            self.progression_checks();
            self.techspec_step();
        }
        // work management
        let tf_off = self.mag.tf_state == TfState::DeEnergised && self.mag.tf_frac <= 0.0;
        let no_plasma = !self.phase.in_pulse() && !self.plasma_alive();
        let vented = self.vessel.vented;
        let warm = tf_off && (self.mag.tf_temp > 250.0 || !self.mag.coil_ok);
        let done = self.work.step(dt, self.t, |c| match c {
            WorkCondition::Any => true,
            WorkCondition::NoPlasma => no_plasma,
            WorkCondition::TfOff => no_plasma && tf_off,
            WorkCondition::VesselVented => no_plasma && tf_off && vented,
            WorkCondition::MagnetsWarm => warm,
        });
        for wo in done {
            self.complete_work(&wo);
        }
        // event reports
        let due: Vec<usize> = self.info.pending.iter().enumerate().filter(|(_, p)| self.t >= p.due).map(|(i, _)| i).collect();
        for i in due.into_iter().rev() {
            let p = self.info.pending.remove(i);
            self.finalize_report(p);
        }
    }

    fn prot_demand(&mut self, f: ProtFn, cond: bool, delay: f64, dt: f64) -> bool {
        let tm = self.protection.timers.entry(f).or_insert(0.0);
        if cond {
            *tm += dt;
        } else {
            *tm = 0.0;
        }
        let active = cond && *tm >= delay;
        let was = self.protection.demand.get(&f).copied().unwrap_or(false);
        self.protection.demand.insert(f, active);
        if active && !was {
            let (tag, what, action, _) = f.data();
            if self.protection.is_bypassed(f) {
                self.log.add(self.t, Severity::Alarm, "PROTECTION", format!("{tag} demand while BYPASSED: {what}"));
                self.protection.history.push((self.t, f, false));
                return false;
            }
            self.log.add(self.t, Severity::Alarm, "PROTECTION", format!("{tag} TRIP: {what} -> {action}"));
            self.info.soe(self.t, tag, what, true);
            self.protection.trip_latched = true;
            if self.protection.first_out.is_none() {
                self.protection.first_out = Some((self.t, format!("{tag} {what}")));
            }
            self.protection.history.push((self.t, f, true));
            return true;
        }
        false
    }

    fn protection_step(&mut self, dt: f64) {
        let on = self.plasma_on();
        let fwf = self.fw.flow;
        let dvf = self.divc.flow;
        let vvp = self.vessel.pressure();
        let c4 = self.elec.class4;
        let thi = self.pht.t_out > self.pht.t_max();
        let marg = self.mag.tf_margin() < 0.6 && self.mag.cryo_avail < 1.0;
        let crp = self.mag.tf_frac > 0.05 && self.cryostat.pressure > 1.0 && self.mag.tf_state != TfState::FastDischarge;
        let vault = self.conf.zones[0].dp > 2000.0;
        let loca = vvp > 5.0e3 && (self.fw.break_in > 0.0 || self.divc.break_in > 0.0);
        let hcd_fire = self.fire.zones.iter().any(|f| f.zone == FireZone::HcdPowerSupplies && matches!(f.state, FireState::Developing));
        if self.prot_demand(ProtFn::FwFlowLow, on && fwf < 0.6, 0.2, dt) {
            self.pcs.dms_fired = true;
            let _ = self.fast_shutdown("PPS-01 first wall coolant flow low");
            self.info.queue_report(self.t, "Plasma protection trip", "first wall coolant flow low");
        }
        if self.prot_demand(ProtFn::DivFlowLow, on && dvf < 0.6, 0.3, dt) {
            if dvf < 0.3 {
                self.pcs.dms_fired = true;
            }
            let _ = self.fast_shutdown("PPS-02 divertor coolant flow low");
            self.info.queue_report(self.t, "Plasma protection trip", "divertor coolant flow low");
        }
        if self.prot_demand(ProtFn::VesselPressure, on && vvp > 1.0e-2, 0.05, dt) {
            self.pcs.dms_fired = true;
            self.info.queue_report(self.t, "Plasma protection trip", "vacuum vessel pressure high");
        }
        if self.prot_demand(ProtFn::LossOfPower, on && !c4, 0.0, dt) {
            let _ = self.fast_shutdown("loss of off-site power");
            self.info.queue_report(self.t, "Loss of off-site power", "class IV buses de-energised during plasma operation");
        }
        if self.prot_demand(ProtFn::CoolantTemp, on && thi, 0.5, dt) {
            let _ = self.fast_shutdown("primary coolant temperature high");
        }
        if self.prot_demand(ProtFn::TfMargin, on && marg, 0.5, dt) {
            let _ = self.soft_stop("TF temperature margin low");
        }
        if self.prot_demand(ProtFn::CryostatVacuum, crp, 1.0, dt) {
            self.mag.fast_discharge("SIC-01 cryostat vacuum lost");
            self.info.queue_report(self.t, "Magnet fast discharge", "cryostat vacuum lost");
        }
        if self.prot_demand(ProtFn::VaultPressure, vault, 1.0, dt) {
            for i in 0..2 {
                let lp = self.loop_mut(i);
                if lp.break_ex > 0.0 && !lp.isolated {
                    lp.isolated = true;
                    let name = lp.name.clone();
                    self.log.add(self.t, Severity::Alarm, "PROTECTION", format!("SIC-02 isolation valves closed: {name}"));
                }
            }
        }
        if self.prot_demand(ProtFn::LocaIsolation, loca, 2.0, dt) {
            for i in 0..2 {
                let lp = self.loop_mut(i);
                if lp.break_in > 0.0 && !lp.isolated {
                    lp.isolated = true;
                    let name = lp.name.clone();
                    self.log.add(self.t, Severity::Alarm, "PROTECTION", format!("SIC-03 in-vessel break isolation: {name} isolated and draining"));
                }
            }
        }
        if self.prot_demand(ProtFn::FireHcd, on && hcd_fire, 0.0, dt) {
            let _ = self.fast_shutdown("fire in H&CD power supply hall");
        }
        if !self.phase.in_pulse() && !self.plasma_alive() && self.protection.trip_latched && self.phase == super::Phase::Idle {
            // latched until reset by the operator (Command::ResetProtection)
        }
    }

    // ================================================================= event reports
    fn finalize_report(&mut self, p: super::info::PendingReport) {
        self.info.report_seq += 1;
        let year = self.plant_clock(p.t0).get(..4).unwrap_or("2031").to_string();
        let id = format!("ER-{year}-{:04}", self.info.report_seq);
        let mut r = EventReport {
            id: id.clone(),
            t: p.t0,
            clock: self.plant_clock(p.t0),
            title: p.title.clone(),
            initiating: p.initiating.clone(),
            plant_state: format!("{} | pulse {} | {}", self.op_mode().label(), self.pulse_no, self.phase.label()),
            ..Default::default()
        };
        for e in self.log.entries.iter().filter(|e| e.t >= p.t0 - 20.0 && e.t <= self.t && e.severity >= Severity::Warn) {
            if r.sequence.len() < 80 {
                r.sequence.push((e.t, e.source.clone(), e.text.clone()));
            }
        }
        r.causes.push(p.initiating.clone());
        r.causes.extend(p.causes.iter().cloned());
        for (t, c) in self.info.cause_notes.iter().filter(|(t, _)| *t >= p.t0 - 60.0 && *t <= self.t) {
            let _ = t;
            if !r.causes.contains(c) {
                r.causes.push(c.clone());
            }
        }
        for rec in &self.rel.records {
            if rec.last_failure.is_some_and(|t| t >= p.t0 - 60.0) && (rec.failed || rec.latent_failed) {
                r.equipment.push(format!("{} {}", rec.comp.tag(), rec.comp.description()));
            }
        }
        if self.fw.break_in > 0.0 {
            r.equipment.push(format!("first wall cooling loop: in-vessel break {:.1} kg/s", self.fw.break_in));
        }
        if self.divc.break_in > 0.0 {
            r.equipment.push(format!("divertor cooling loop: in-vessel break {:.1} kg/s", self.divc.break_in));
        }
        if self.fw.break_ex + self.divc.break_ex > 0.0 {
            r.equipment.push("cooling loop: ex-vessel break".into());
        }
        if !self.mag.coil_ok {
            r.equipment.push("TF coil winding pack (arc damage)".into());
        }
        let h = &self.health;
        r.consequences.push(format!(
            "component condition: first wall {:.0} %, divertor {:.0} %, vessel {:.0} %, TF {:.0} %",
            h.first_wall, h.divertor, h.vessel, h.tf_coils
        ));
        if let Some(cp) = self.pulses.last().filter(|cp| cp.t_end >= p.t0 - 1.0) {
            r.consequences.push(format!("pulse {} terminated: {}", cp.pulse, cp.reason));
        }
        if self.vessel.pressure() > 1.0 {
            r.consequences.push(format!("vacuum vessel pressure {:.1} kPa", self.vessel.pressure() / 1e3));
        }
        if self.vessel.rupture_disk_open {
            r.consequences.push(format!("VVPSS actuated; {:.0} kg condensed in suppression tank", self.vessel.tank_mass));
        }
        if self.vessel.deflagrations > 0 {
            r.consequences.push(format!("{} hydrogen deflagration(s) in the vacuum vessel", self.vessel.deflagrations));
        }
        r.release_g = self.conf.stack_release;
        r.dose_msv = self.conf.offsite_dose;
        if r.release_g > 1e-6 {
            r.consequences.push(format!("cumulative stack tritium release {:.3} g (estimated off-site dose {:.4} mSv)", r.release_g, r.dose_msv));
        }
        for wo in self.work.orders.iter().filter(|w| w.created >= p.t0 - 60.0) {
            r.actions.push(format!("{} {} ({:.0} h, requires {})", wo.tag(), wo.title, wo.hours, wo.condition.label()));
        }
        if let Some((t, fo)) = self.protection.first_out.as_ref().filter(|(t, _)| *t >= p.t0 - 20.0) {
            r.sequence.insert(0, (*t, "FIRST OUT".into(), fo.clone()));
        }
        self.log.add(self.t, Severity::Info, "EVENT REPORT", format!("{id} drafted: {}", r.title));
        self.info.shift_auto(self.t, format!("Event report {id} drafted: {}", r.title));
        self.info.reports.push(r);
        let _ = HcdState::Off;
        let _ = ZoneId::Vault;
    }

    // ================================================================= surveillance tests
    /// Run a surveillance test. Returns (test name, passed).
    pub fn surveillance(&mut self, which: SurvTest) -> Result<(String, bool), crate::error::Refused> {
        let t = self.t;
        let (name, ok) = match which {
            SurvTest::EdgA | SurvTest::EdgB => {
                let i = usize::from(which != SurvTest::EdgA);
                if !self.elec.class4 {
                    return Err("diesel surveillance not permitted with class IV de-energised".into());
                }
                let ok = !self.elec.diesels[i].fail_to_start;
                if !ok {
                    self.elec.diesels[i].state = DieselState::Failed;
                    let c = if i == 0 { Comp::DieselA } else { Comp::DieselB };
                    self.apply_failure(c, Some("revealed by surveillance test"));
                }
                (format!("EDG-{} monthly start test", if i == 0 { "A" } else { "B" }), ok)
            }
            SurvTest::Qds => {
                let ok = self.mag.qds_ok;
                if !ok {
                    self.techspec.qds_known_bad = true;
                    self.apply_failure(Comp::QuenchDetection, Some("revealed by surveillance test"));
                }
                ("TF quench detection channel test".to_string(), ok)
            }
            SurvTest::DsA | SurvTest::DsB => {
                let i = usize::from(which != SurvTest::DsA);
                let ok = !self.conf.ds_fail_to_start[i];
                if !ok {
                    self.conf.ds_trains[i] = TrainState::Failed;
                    let c = if i == 0 { Comp::DetritiationA } else { Comp::DetritiationB };
                    self.apply_failure(c, Some("revealed by surveillance test"));
                }
                (format!("detritiation train {} start test", if i == 0 { "A" } else { "B" }), ok)
            }
            SurvTest::QuenchLine => {
                let ok = self.cryostat.quench_line_ok;
                if !ok {
                    self.apply_failure(Comp::QuenchLineRelief, Some("revealed by surveillance test"));
                }
                ("quench line relief valve stroke test".to_string(), ok)
            }
        };
        self.techspec.surveillance.push((t, name.clone(), ok));
        self.log.add(t, if ok { Severity::Info } else { Severity::Alarm }, "SURVEILLANCE", format!("{name}: {}", if ok { "SATISFACTORY" } else { "FAILED" }));
        Ok((name, ok))
    }
}

/// A periodic surveillance test of a standby safety system. Serialised as its
/// short key (`"edg_a"`, `"qds"`, ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurvTest {
    /// Emergency diesel generator A monthly start.
    EdgA,
    /// Emergency diesel generator B monthly start.
    EdgB,
    /// TF quench detection channel test.
    Qds,
    /// Detritiation train A start.
    DsA,
    /// Detritiation train B start.
    DsB,
    /// Quench line relief valve stroke.
    QuenchLine,
}

impl SurvTest {
    /// Every test, in the order the surveillance display lists them.
    pub const ALL: [SurvTest; 6] = [SurvTest::EdgA, SurvTest::EdgB, SurvTest::Qds, SurvTest::DsA, SurvTest::DsB, SurvTest::QuenchLine];

    /// Short label for buttons.
    pub fn label(self) -> &'static str {
        match self {
            SurvTest::EdgA => "EDG-A start",
            SurvTest::EdgB => "EDG-B start",
            SurvTest::Qds => "TF quench detection",
            SurvTest::DsA => "DS-A start",
            SurvTest::DsB => "DS-B start",
            SurvTest::QuenchLine => "quench line relief",
        }
    }
}
