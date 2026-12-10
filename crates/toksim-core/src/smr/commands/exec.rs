//! Executing SBR-1 commands.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl Smr {
    pub(super) fn exec(&mut self, cmd: SmrCommand, engineer: bool) -> Result<String, crate::error::Refused> {
        use SmrCommand::{
            AdsInhibit, AdvanceFuel, AnnAck, AnnReset, AnnSilence, AnnTest, Ari, Bypass, ClearMalfunctions, Cooldown, CoreSpray, CrdMax, CrdPump, Deploy,
            DwCoolers, EccsReset, EdgStart, EdgStop, Fcvs, FcvsLine, FcvsManual, FlowAuto, FlowDemand, FpCrosstie, FwAuto, FwManual, FwPump, FwReset,
            FwThreeElement, GeneratorSync, HeadVent, Hpcf, HpcfAuto, Inject, IrmRange, LevelSetpoint, LoadShed, ManualScram, Mode, Msiv, OprmBypass,
            OutageAdvance, OutageSkip, OutageStart, PressureSetpoint, ProcedureStep, RbVent, Rcic, RcicAuto, RcicReset, RecircPump, RecircReset, RecircSpeed,
            RhrLineup, RhrPump, RodDriveIn, RodInsert, RodSelect, RodWithdraw, Rwcu, RwcuReject, RwmBypass, ScramReset, ShiftNote, Slc, SrmInsert, Srv,
            TurbineLatch, TurbineLoad, TurbineTrip,
        };
        let t = self.t;
        match cmd {
            ManualScram => {
                self.reactor_trip("manual scram", false);
                Ok(String::new())
            }
            ScramReset => self.scram_reset(engineer),
            Mode(m) => self.mode_switch(m),
            RodSelect(g) => {
                if g >= N_GROUPS {
                    return Err("no such group".into());
                }
                self.rods.selected = g;
                Ok(format!("group {} selected", g + 1))
            }
            RodWithdraw => {
                let blocks = self.rod_blocks();
                if !blocks.is_empty() {
                    return Err(format!("ROD BLOCK: {}", blocks.join(", ")).into());
                }
                let g = self.rods.selected;
                let new = (self.rods.pos[g] + 2.0).min(NOTCH_MAX);
                if self.mode == ModeSwitch::Refuel && self.rods.pos.iter().enumerate().any(|(h, p)| h != g && *p > 0.0) {
                    return Err("refuel interlock: one rod out".into());
                }
                self.rwm_check(g, new)?;
                self.rods.pos[g] = new;
                Ok(format!("group {} at {:02.0}", g + 1, new))
            }
            RodInsert => {
                let g = self.rods.selected;
                if !self.rods.crd_pump {
                    return Err("CRD drive water pump off".into());
                }
                self.rods.pos[g] = ((self.rods.pos[g] / 2.0).ceil() * 2.0 - 2.0).max(0.0);
                Ok(format!("group {} at {:02.0}", g + 1, self.rods.pos[g]))
            }
            RodDriveIn(g) => {
                if g >= N_GROUPS {
                    return Err("no such group".into());
                }
                if !self.rods.driving_in.contains(&g) {
                    self.rods.driving_in.push(g);
                }
                Ok(format!("group {} driving in", g + 1))
            }
            RwmBypass(on) => {
                self.rods.rwm_bypass = on;
                Ok(String::new())
            }
            Ari => {
                self.rods.ari = true;
                self.log.add(t, Severity::Alarm, "ARI", "alternate rod insertion: manual initiation");
                Ok(String::new())
            }
            SrmInsert(on) => {
                self.nms.srm_inserted = on;
                Ok(String::new())
            }
            IrmRange(ch, r) => {
                if ch > 1 || !(1..=10).contains(&r) {
                    return Err("IRM channel 0-1, range 1-10".into());
                }
                self.nms.irm_range[ch] = r;
                Ok(String::new())
            }
            OprmBypass(on) => {
                self.oprm.bypassed = on;
                Ok(String::new())
            }
            RecircPump(i, on) => {
                let p = self.recirc.get_mut(i).ok_or("no such pump")?;
                if on {
                    if p.tripped {
                        return Err("pump tripped: reset first".into());
                    }
                    if !self.elec.bus_n {
                        return Err("no power to the drive".into());
                    }
                    p.running = true;
                    p.demand = p.demand.max(0.25);
                } else {
                    p.running = false;
                }
                Ok(String::new())
            }
            RecircReset(i) => {
                if self.p > 7.58 || self.level < L2 {
                    return Err("ATWS trip signal still present".into());
                }
                self.recirc.get_mut(i).ok_or("no such pump")?.tripped = false;
                Ok(String::new())
            }
            RecircSpeed(i, s) => {
                self.flow_auto = false;
                self.recirc.get_mut(i).ok_or("no such pump")?.demand = s.clamp(0.25, 1.0);
                Ok(String::new())
            }
            FlowAuto(on) => {
                if on && self.turbine != TurbineState::Online {
                    return Err("automatic flow control needs the generator on line".into());
                }
                self.flow_auto = on;
                self.flow_demand = self.recirc.iter().map(|r| r.demand).sum::<f64>() / 2.0;
                Ok(String::new())
            }
            FlowDemand(d) => {
                self.flow_demand = d.clamp(0.3, 1.0);
                Ok(String::new())
            }
            FwPump(i, on) => {
                let f = self.fw.get_mut(i).ok_or("no such pump")?;
                if on && f.tripped {
                    return Err("pump tripped: reset first".into());
                }
                if on && !self.elec.bus_n {
                    return Err("no power".into());
                }
                f.running = on;
                Ok(String::new())
            }
            FwReset(i) => {
                if self.level > L8 {
                    return Err("level still above L8".into());
                }
                self.fw.get_mut(i).ok_or("no such pump")?.tripped = false;
                self.faults.remove(&SmrMalfunction::FeedwaterLoss);
                Ok(String::new())
            }
            FwAuto(on) => {
                self.fwc.auto = on;
                self.fwc.manual = self.w_fw;
                self.fwc.integral = 0.0;
                Ok(String::new())
            }
            FwThreeElement(on) => {
                self.fwc.three_element = on;
                Ok(String::new())
            }
            FwManual(w) => {
                self.fwc.auto = false;
                self.fwc.manual = w.clamp(0.0, 150.0);
                Ok(String::new())
            }
            LevelSetpoint(l) => {
                self.fwc.level_sp = l.clamp(3.8, 5.0);
                Ok(String::new())
            }
            CrdPump(on) => {
                if on && !self.elec.bus_n {
                    return Err("no power".into());
                }
                self.rods.crd_pump = on;
                Ok(String::new())
            }
            CrdMax(on) => {
                if on {
                    self.counters.insert("crd_max".into(), 1);
                } else {
                    self.counters.remove("crd_max");
                }
                Ok(String::new())
            }
            Rwcu(on) => {
                if on && (self.level < L2 || self.eccs.slc.iter().any(|s| *s)) {
                    return Err("RWCU isolation signal present".into());
                }
                self.eccs.rwcu = on;
                Ok(String::new())
            }
            RwcuReject(w) => {
                self.eccs.rwcu_reject = w.clamp(0.0, 8.0);
                Ok(String::new())
            }
            HeadVent(on) => {
                if on && self.p > 0.15 {
                    return Err("head vent only below 0.15 MPa".into());
                }
                self.head_vent = on;
                Ok(String::new())
            }
            Msiv(i, on) => {
                if i > 1 {
                    return Err("lines A and B".into());
                }
                if on && (self.level < L1_5 || (self.mode == ModeSwitch::Run && self.p < 5.9)) {
                    return Err("isolation signal present".into());
                }
                if on && !self.elec.dc {
                    return Err("no DC to the solenoids".into());
                }
                self.msiv_cmd[i] = on;
                Ok(String::new())
            }
            PressureSetpoint(p) => {
                self.p_sp = p.clamp(0.2, 7.2);
                self.cooldown_target = None;
                Ok(format!("pressure set point {:.2} MPa", self.p_sp))
            }
            Cooldown(rate) => {
                if rate.is_some() && !self.tripped && self.aprm() > 1.0 {
                    return Err("cooldown only with the reactor shut down".into());
                }
                self.cooldown_target = rate.map(|r| r.clamp(5.0, 80.0));
                if rate.is_some() {
                    self.p_sp = self.p_sp.min(self.p);
                }
                Ok(String::new())
            }
            Srv(i, m) => {
                let s = self.srv.get_mut(i).ok_or("no such valve")?;
                if m == ValveMode::Open && !self.elec.dc && self.elec.truck_kva <= 0.0 {
                    return Err("no DC to the SRV solenoid (bring a power supply truck or portable batteries)".into());
                }
                s.mode = m;
                Ok(String::new())
            }
            AdsInhibit(on) => {
                self.ads.inhibit = on;
                if on {
                    self.ads.timer = None;
                }
                Ok(String::new())
            }
            TurbineLatch => {
                if self.turbine != TurbineState::Tripped {
                    return Err("turbine already latched".into());
                }
                if self.p < 5.0 || self.msiv[0].min(self.msiv[1]) < 0.9 || !self.cond_avail {
                    return Err("needs main steam above 5 MPa, MSIVs open and condenser vacuum".into());
                }
                if self.level > L8 {
                    return Err("level high (L8) trip present".into());
                }
                self.turbine = TurbineState::Latched;
                Ok("turbine rolling to 1500 rpm".into())
            }
            GeneratorSync => {
                if self.turbine != TurbineState::Latched || (self.turb_speed - 1500.0).abs() > 10.0 {
                    return Err("turbine not at synchronous speed".into());
                }
                if !self.elec.grid {
                    return Err("no grid voltage at the generator breaker".into());
                }
                self.turbine = TurbineState::Online;
                self.was_online = true;
                self.load_sp = self.load_sp.max(3.0);
                self.log.add(t, Severity::Info, "TURBINE", "generator synchronised");
                Ok(String::new())
            }
            TurbineTrip => {
                self.turbine_trip("manual");
                Ok(String::new())
            }
            TurbineLoad(mw) => {
                self.load_sp = mw.clamp(0.0, PE_RATED * 1.05);
                Ok(format!("load set point {:.1} MWe", self.load_sp))
            }
            Rcic(on) => {
                let r = &mut self.eccs.rcic;
                if on {
                    if r.tripped {
                        return Err("RCIC tripped: reset the trip throttle valve".into());
                    }
                    if !self.elec.dc || self.p < 0.45 {
                        return Err("RCIC needs DC and steam above 0.45 MPa".into());
                    }
                }
                r.running = on;
                Ok(String::new())
            }
            RcicReset => {
                self.eccs.rcic.tripped = false;
                self.faults.remove(&SmrMalfunction::RcicTrip);
                Ok("trip throttle valve reset".into())
            }
            RcicAuto(on) => {
                self.eccs.rcic.auto = on;
                Ok(String::new())
            }
            Hpcf(on) => {
                if on && !self.div_powered(1) {
                    return Err("no power on division II".into());
                }
                self.eccs.hpcf.running = on;
                self.eccs.hpcf.inject = on;
                Ok(String::new())
            }
            HpcfAuto(on) => {
                self.eccs.hpcf.auto = on;
                Ok(String::new())
            }
            CoreSpray(on) => {
                if on && !self.div_powered(0) {
                    return Err("no power on division I".into());
                }
                self.eccs.cs.running = on;
                self.eccs.cs.auto = on;
                Ok(String::new())
            }
            RhrPump(i, on) => {
                let div = self.eccs.rhr.get(i).ok_or("no such train")?.div;
                if on && !self.div_powered(div) {
                    return Err("no power to the pump".into());
                }
                self.eccs.rhr[i].running = on;
                Ok(String::new())
            }
            RhrLineup(i, m) => {
                if i > 2 {
                    return Err("no such train".into());
                }
                if m == RhrMode::Sdc && (self.p > 0.9 || self.t_w > 180.0) {
                    return Err(format!("shutdown cooling permissive: {:.2} MPa, {:.0} C (need < 0.9 MPa, < 180 C)", self.p, self.t_w).into());
                }
                if m == RhrMode::DwSpray && self.cont.p_dw < 0.11 && !self.sa.samg {
                    return Err("drywell spray permissive: drywell pressure above 0.11 MPa".into());
                }
                self.eccs.rhr[i].mode = m;
                Ok(String::new())
            }
            Slc(i, on) => {
                if i > 1 {
                    return Err("pumps A and B".into());
                }
                if on && !self.div_powered(i) {
                    return Err("no power to the pump".into());
                }
                self.eccs.slc[i] = on;
                if on {
                    self.log.add(t, Severity::Alarm, "SLC", "STANDBY LIQUID CONTROL INJECTING");
                }
                Ok(String::new())
            }
            FpCrosstie(on) => {
                self.eccs.fp_crosstie = on;
                Ok(String::new())
            }
            EccsReset => {
                if self.level < L1 || self.cont.p_dw > DW_HI_P {
                    return Err("initiation signal still present".into());
                }
                self.eccs.init = false;
                Ok(String::new())
            }
            DwCoolers(on) => {
                self.cont.dw_coolers = on;
                Ok(String::new())
            }
            Fcvs(on) => {
                if on && !self.elec.dc {
                    return Err("no DC to the motor-operated valves: open by hand".into());
                }
                self.cont.fcvs_open = on;
                if !on {
                    self.cont.fcvs_manual_at = None;
                }
                if on {
                    self.log.add(t, Severity::Alarm, "CONTAINMENT", "FILTERED CONTAINMENT VENT OPEN");
                }
                Ok(String::new())
            }
            FcvsLine(dw) => {
                self.cont.fcvs_dw = dw;
                Ok(String::new())
            }
            FcvsManual => {
                self.cont.fcvs_open = true;
                self.cont.fcvs_manual_at = Some(t + 1800.0);
                Ok("field team to the shielded vent valve room: about 30 min".into())
            }
            RbVent(on) => {
                self.cont.rb_vent = on;
                Ok(String::new())
            }
            EdgStart(i) => {
                if i > 1 {
                    return Err("EDG A or B".into());
                }
                if self.elec.edg[i] == EdgState::Standby || self.elec.edg[i] == EdgState::Failed {
                    if !self.elec.dc {
                        return Err("no DC for field flashing".into());
                    }
                    self.elec.edg[i] = EdgState::Starting;
                    self.elec.edg_timer[i] = 0.0;
                }
                Ok(String::new())
            }
            EdgStop(i) => {
                if i > 1 {
                    return Err("EDG A or B".into());
                }
                self.elec.edg[i] = EdgState::Standby;
                Ok(String::new())
            }
            LoadShed(on) => {
                self.elec.load_shed = on;
                Ok(String::new())
            }
            Deploy(k, target) => self.deploy(k, target, "on-site emergency equipment yard (high ground)", 900.0),
            Bypass(k, on) => {
                if on {
                    self.bypass.insert(k.clone());
                } else {
                    self.bypass.remove(&k);
                }
                self.log.add(t, Severity::Warn, "RPS", format!("{k} {}", if on { "BYPASSED" } else { "returned to service" }));
                Ok(String::new())
            }
            AnnSilence => {
                self.ann.silence();
                Ok(String::new())
            }
            AnnAck => {
                self.ann.acknowledge();
                Ok(String::new())
            }
            AnnReset => {
                let v = self.v.clone();
                self.ann.reset(&v);
                Ok(String::new())
            }
            AnnTest => {
                self.ann.test();
                Ok(String::new())
            }
            ShiftNote(s) => {
                self.info.shift_note(t, s);
                Ok(String::new())
            }
            ProcedureStep(id, step, done) => {
                let p = self.info.procedures.entry(id.clone()).or_insert_with(|| crate::engine::info::ProcedureProgress { started: t, ..Default::default() });
                if done {
                    p.done.insert(step);
                } else {
                    p.done.remove(&step);
                }
                self.info.shift_auto(t, format!("{id} step {} {}", step + 1, if done { "signed off" } else { "sign-off withdrawn" }));
                Ok(String::new())
            }
            Inject(m) => {
                self.inject(m);
                Ok(format!("malfunction inserted: {}", m.description()))
            }
            ClearMalfunctions => {
                self.faults.clear();
                self.elec.edg_fts = [false, false];
                for s in &mut self.srv {
                    s.stuck = false;
                }
                Ok("malfunctions cleared (breaks and damage remain)".into())
            }
            OutageStart => {
                if self.fuel.outage.is_some() {
                    return Err("outage already in progress".into());
                }
                if self.aprm() > 5.0 && !self.tripped {
                    return Err("shut the reactor down first".into());
                }
                self.fuel.outage = Some(fuel::Outage { step: fuel::OutageStep::Shutdown, started: t, step_started: t, moves: 0 });
                self.log.add(t, Severity::Info, "OUTAGE", format!("REFUELLING OUTAGE {} started at {:.0} EFPD", self.fuel.cycle, self.fuel.burnup));
                Ok("refuelling outage started".into())
            }
            OutageAdvance => {
                let (ok, why) = self.outage_condition();
                let step = self.fuel.outage.as_ref().map(|o| o.step).ok_or("no outage in progress")?;
                if !ok {
                    return Err(format!("{}: condition not met ({why})", step.label()).into());
                }
                match step.next() {
                    Some(n) => {
                        if let Some(o) = self.fuel.outage.as_mut() {
                            o.step = n;
                            o.step_started = t;
                        }
                        if n == fuel::OutageStep::Vent {
                            self.head_vent = true;
                        }
                        self.log.add(t, Severity::Info, "OUTAGE", format!("step complete: {} -> {}", step.label(), n.label()));
                        Ok(n.label().into())
                    }
                    None => Ok("outage steps complete".into()),
                }
            }
            OutageSkip => {
                let step = self.fuel.outage.as_ref().map(|o| o.step).ok_or("no outage in progress")?;
                use fuel::OutageStep::{Cooldown, Reassemble, Refuel, Rhr, Shutdown, Vent};
                match step {
                    Shutdown => {
                        self.reactor_trip("manual (outage)", false);
                        self.mode = ModeSwitch::Shutdown;
                        self.turbine_trip("outage");
                    }
                    Cooldown => {
                        self.t_w = 140.0;
                        self.m_s = props::rho_g(0.36) * V_DOME;
                        self.p = 0.36;
                    }
                    Rhr => {
                        self.eccs.rhr[0].running = true;
                        self.eccs.rhr[0].mode = RhrMode::Sdc;
                        self.t_w = 55.0;
                        self.p = 0.101;
                        self.m_s = props::rho_g(0.101) * V_DOME;
                    }
                    Vent | Reassemble | Refuel => {
                        if let Some(o) = self.fuel.outage.as_mut() {
                            o.step_started -= 24.0 * 3600.0;
                        }
                    }
                }
                Ok("outage step fast-forwarded".into())
            }
            AdvanceFuel(efpd) => {
                let efpd = efpd.clamp(0.0, self.fuel.left().max(0.0));
                let before = self.fuel.rho();
                self.fuel.burnup += efpd;
                // the rod pattern adjustments that would have been made to stay critical
                self.bias_pcm -= self.fuel.rho() - before;
                Ok(format!("fuel cycle advanced {efpd:.0} EFPD: {:.0} EFPD", self.fuel.burnup))
            }
        }
    }

    pub(super) fn mode_switch(&mut self, m: ModeSwitch) -> Result<String, crate::error::Refused> {
        if m == self.mode {
            return Ok(String::new());
        }
        match m {
            ModeSwitch::Run => {
                if self.aprm() < 5.0 {
                    return Err("APRM downscale: power below 5 %".into());
                }
                if self.p < 5.9 {
                    return Err("main steam pressure below 5.9 MPa: MSIV isolation would follow".into());
                }
            }
            ModeSwitch::Refuel => {
                if self.aprm() > 1.0 {
                    return Err("reactor not shut down".into());
                }
            }
            ModeSwitch::Shutdown => {
                self.rps.mode_sd = true;
                self.reactor_trip("mode switch to SHUTDOWN", false);
            }
            ModeSwitch::Startup => {}
        }
        self.mode = m;
        self.log.add(self.t, Severity::Warn, "RPS", format!("reactor mode switch to {}", m.label()));
        Ok(m.label().into())
    }
}
