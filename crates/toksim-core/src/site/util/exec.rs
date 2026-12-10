//! Executing utilities desk commands on the site.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl Site {
    /// Execute a utilities desk command. Ok(message) on success, Err(reason) when refused.
    pub fn util_command(&mut self, cmd: UtilCommand, op: &Operator) -> Result<String, crate::error::Refused> {
        use UtilCommand::{
            AckAlarm, AckAll, Ads, Biocide, CallBrigade, CancelJob, Check, ClearSiteFaults, CloseGrid, CompReset, CompStart, CompStop, CryoFault, CryoPriority,
            Declare, DewarSupport, Dispatch, Event, Feeder, FloodBarrier, FlywheelFail, FlywheelService, Governor, Handover, HandoverAck, HandoverComplete,
            HandoverStart, HoldJob, ImportSetpoint, IslandArm, IsoAuto, IsoFault, IsoLoad, IsoUnload, IsolateBed, Iss, Ky, Makeup, MonitorFail, Muster, Note,
            OpenGrid, OrderHelium, PlanJob, PumpFail, RegenerateColdBox, ReleaseJob, RocofSetting, ScadaRestore, ShedOnIsland, ShipWaste, SiteFire, SnsBeam,
            SnsFault, SnsHall, SnsPower, SnsShutter, SnsTargetExchange, SumpPumps, SwitchPurifier, TakeSample, TowerFail, TowerFans, TritBalance, TritFault,
            TritSupply, UflsStage,
        };
        let need = cmd.required_role();
        if op.role.rank() < need.rank() {
            return Err(format!("{} refused: requires {}", cmd.describe(), need.label()).into());
        }
        if !cmd.desk_ok(op.desk) {
            return Err(format!("{} is not available at the {}", cmd.describe(), op.desk.label()).into());
        }
        if self.u.events.scada_lost(op.desk)
            && !matches!(cmd, ScadaRestore(_) | Handover(_) | HandoverStart | HandoverAck(_) | HandoverComplete | Ky(..))
            && op.role != Role::Instructor
        {
            return Err("SCADA link lost at this desk: no remote control".into());
        }
        let t = self.t();
        let who = op.name.clone();
        if matches!(cmd, HandoverStart) {
            if self.u.practice.meeting.is_some() {
                return Err("a handover meeting is already open".into());
            }
            let items = self.handover_items();
            self.u.practice.meeting =
                Some(super::super::practice::HandoverMeeting { started: t, outgoing: who.clone(), incoming: None, items, completed: None });
            self.u.log.add(t, Severity::Info, "HANDOVER", format!("handover meeting opened by {who}"));
            return Ok("handover meeting opened".into());
        }
        let u = &mut self.u;
        let log = &mut u.log;
        let audit = |log: &mut EventLog, s: &str| log.add(t, Severity::Info, "SITE OPS", format!("{who}: {s}"));
        let r: Result<String, crate::error::Refused> = match cmd.clone() {
            Feeder(f, c) => u.elec.set_feeder(f, c, log, t),
            ShedOnIsland(f, s) => {
                u.elec.feeder_mut(f).shed_on_island = s;
                Ok(String::new())
            }
            UflsStage(f, s) => {
                u.elec.feeder_mut(f).ufls_stage = s.min(3);
                Ok(String::new())
            }
            CloseGrid => u.elec.close_grid(&mut self.smr, log, t),
            OpenGrid => {
                if !u.elec.grid_cb {
                    Err("already open".into())
                } else if self.smr.turbine == TurbineState::Online && u.elec.island_armed {
                    // deliberate islanding
                    u.elec.grid_cb = false;
                    u.elec.island = true;
                    self.smr.island = true;
                    self.smr.load_sp = self.smr.p_e;
                    Ok("154 kV incomer opened: site islanded on SBR-1".into())
                } else {
                    u.elec.grid_cb = false;
                    u.elec.dead = true;
                    Ok("154 kV incomer opened: site bus dead".into())
                }
            }
            IslandArm(a) => {
                u.elec.island_armed = a;
                Ok(String::new())
            }
            Dispatch(d) => {
                u.elec.dispatch = d;
                Ok(String::new())
            }
            ImportSetpoint(x) => {
                u.elec.import_sp = x.clamp(-40.0, 300.0);
                Ok(String::new())
            }
            Governor(g) => {
                u.elec.gov = g;
                Ok(String::new())
            }
            RocofSetting(x) => {
                u.elec.rocof_set = x.clamp(0.2, 2.0);
                Ok(String::new())
            }
            FlywheelService(s) => {
                u.elec.flywheel.in_service = s;
                Ok(String::new())
            }
            CompStart(i) => u.cryo.start(i),
            CompStop(i) => u.cryo.stop(i),
            CompReset(i) => u.cryo.reset(i),
            CryoPriority(p) => {
                u.cryo.priority = p;
                Ok(String::new())
            }
            DewarSupport(d) => {
                u.cryo.dewar_support = d;
                Ok(String::new())
            }
            SwitchPurifier => Ok(u.cryo.switch_purifier()),
            RegenerateColdBox => u.cryo.regenerate(),
            OrderHelium => Ok(u.cryo.order_helium(t, 1500.0)),
            TritSupply(s) => {
                u.trit.supply_on = s;
                Ok(String::new())
            }
            Iss(s) => {
                u.trit.iss_on = s;
                if s {
                    u.trit.faults.retain(|f| *f != super::super::tritium::TritFault::IssUpset);
                }
                Ok(String::new())
            }
            Ads(i, s) => {
                if let Some(a) = u.trit.ads_on.get_mut(i) {
                    *a = s;
                    Ok(String::new())
                } else {
                    Err("no such ADS train".into())
                }
            }
            IsolateBed(i) => u.trit.isolate_bed(i),
            ShipWaste => u.trit.waste.ship(t),
            TritBalance => {
                u.trit.last_balance = t - u.trit.balance_period;
                Ok("special inventory balance requested".into())
            }
            IsoAuto(a) => {
                u.iso.auto = a;
                Ok(String::new())
            }
            IsoLoad(slot, p) => u.iso.load(slot, p, t, self.smr.kin.n),
            IsoUnload(slot) => u.iso.unload(slot, t),
            TowerFans(i, on) => match u.svc.towers.get_mut(i) {
                Some(c) => {
                    c.fans = on;
                    Ok(String::new())
                }
                None => Err("no such cell".into()),
            },
            Makeup(on) => {
                u.svc.makeup_on = on;
                Ok(String::new())
            }
            Biocide(on) => {
                u.svc.biocide = on;
                Ok(String::new())
            }
            CallBrigade => u.svc.call_brigade("operator request", t, log),
            SumpPumps(a, on) => {
                u.svc.flood_mut(a).pumps_on = on;
                Ok(String::new())
            }
            FloodBarrier(a, on) => {
                u.svc.flood_mut(a).barrier = on;
                Ok(String::new())
            }
            TakeSample(k, m) => u.env.take_sample(k, m, t),
            SnsBeam(on) => u.sns.beam(on),
            SnsPower(p) => {
                u.sns.p_set = p.clamp(0.0, super::super::sns::P_MAX_MW);
                Ok(format!("HSN-1 beam power set {:.2} MW", u.sns.p_set))
            }
            SnsHall(open) => u.sns.set_hall(open),
            SnsShutter(i, open) => u.sns.shutter(i, open),
            SnsTargetExchange => u.sns.exchange_target(log, t),
            SnsFault(f) => {
                u.sns.inject(f, log, t);
                Ok(f.label().into())
            }
            Declare(c) => u.ecc.declare(c, &who, t, log),
            Check(k) => u.ecc.check(k, &who, t, log),
            Muster(p) => u.ecc.order_muster(p, t, log),
            PlanJob(k) => u.ops.plan_job(k, t),
            ReleaseJob(id) => {
                let j = u.ops.job_mut(id)?;
                if !matches!(j.state, WoState::Open) {
                    return Err("job not open".into());
                }
                if j.ky.is_none() {
                    return Err(format!("PJ-{id:04}: hold the KY (danger prediction) check before release").into());
                }
                j.state = WoState::Released;
                if j.facility == super::super::ops::JobFacility::Lsc && j.tok_wo.is_none() {
                    let wo = self.tok.work.create(t, j.title.clone(), WorkTarget::Vessel, WorkCondition::TfOff, j.hours, 2);
                    if let Some(w) = self.tok.work.get_mut(wo) {
                        w.state = WoState::Released;
                    }
                    j.tok_wo = Some(wo);
                }
                Ok(format!("PJ-{id:04} released"))
            }
            HoldJob(id) => {
                let j = u.ops.job_mut(id)?;
                j.state = WoState::Open;
                Ok(String::new())
            }
            CancelJob(id) => {
                let j = u.ops.job_mut(id)?;
                j.state = WoState::Cancelled;
                Ok(String::new())
            }
            Ky(id, named, counter) => {
                let snow = u.svc.weather.snow_cm;
                let j = u.ops.job_mut(id)?;
                if !matches!(j.state, WoState::Open) {
                    return Err("KY is held before the job is released".into());
                }
                if named.is_empty() || counter.trim().is_empty() {
                    return Err("name at least one hazard and the countermeasure".into());
                }
                let real = super::super::practice::job_hazards(j.template, snow);
                let missed: Vec<_> = real.iter().copied().filter(|h| !named.contains(h)).collect();
                let title = j.title.clone();
                j.ky = Some(super::super::practice::KyRecord {
                    t,
                    leader: who.clone(),
                    named: named.clone(),
                    countermeasure: counter.trim().into(),
                    missed: missed.clone(),
                });
                u.practice.ky_held += 1;
                u.practice.ky_missed += missed.len() as u32;
                log.add(
                    t,
                    Severity::Info,
                    "KY",
                    format!("PJ-{id:04} {title}: KY held by {who}: {} hazards named; \"{}, yoshi!\"", named.len(), counter.trim()),
                );
                Ok(if missed.is_empty() { "KY complete: all hazards identified".into() } else { format!("KY recorded ({} hazard(s) not named)", missed.len()) })
            }
            HandoverStart => Ok(String::new()),
            HandoverAck(i) => {
                let m = u.practice.meeting.as_mut().ok_or("no handover meeting open")?;
                let item = m.items.get_mut(i).ok_or("no such item")?;
                item.ack = Some(who.clone());
                Ok(format!("{} confirmed", item.topic.label()))
            }
            HandoverComplete => {
                let m = u.practice.meeting.as_ref().ok_or("no handover meeting open")?;
                if !m.all_acked() {
                    return Err("confirm every item first".into());
                }
                if m.outgoing == who && op.role != Role::Instructor {
                    return Err("the incoming supervisor completes the handover".into());
                }
                let mut m = u.practice.meeting.take().ok_or("no handover meeting open")?;
                m.incoming = Some(who.clone());
                m.completed = Some(t);
                u.practice.meetings.push(m);
                if u.practice.meetings.len() > 30 {
                    u.practice.meetings.remove(0);
                }
                u.practice.last_handover = t;
                u.ops.last_handover = t;
                log.add(t, Severity::Info, "HANDOVER", format!("handover complete: {who} has the watch"));
                Ok("handover complete".into())
            }
            Handover(note) => {
                let text = self.handover_report(&op.name, &op.team, &note);
                let clock = self.clock();
                let u = &mut self.u;
                u.ops.handovers.push(super::super::ops::Handover { t, clock, author: op.name.clone(), team: op.team.clone(), text });
                u.ops.last_handover = t;
                if u.ops.handovers.len() > 60 {
                    u.ops.handovers.remove(0);
                }
                Ok("shift handover report filed".into())
            }
            AckAlarm(tag) => {
                u.alarms.ack(&tag);
                Ok(String::new())
            }
            AckAll => {
                u.alarms.ack_all();
                Ok(String::new())
            }
            Note(text) => {
                if text.trim().is_empty() {
                    Err("empty log entry".into())
                } else {
                    log.add(t, Severity::Info, "SHIFT LOG", format!("{who}: {}", text.trim()));
                    Ok(String::new())
                }
            }
            ScadaRestore(d) => {
                let since = u.events.scada_out.iter().find(|(x, _)| *x == d).map(|x| x.1).ok_or("SCADA not lost at that desk")?;
                if t - since < 600.0 && op.role != Role::Instructor {
                    Err(format!("network forensics still running ({:.0} min left)", (600.0 - (t - since)) / 60.0).into())
                } else {
                    u.events.scada_out.retain(|(x, _)| *x != d);
                    Ok(format!("SCADA restored at the {} desk", d.label()))
                }
            }
            Event(e) => {
                self.site_event(e);
                Ok(e.label())
            }
            CryoFault(f) => {
                u.cryo.inject(f, log, t);
                Ok(f.label().into())
            }
            TritFault(f) => {
                u.trit.inject(f, log, t);
                Ok(f.label().into())
            }
            IsoFault(f) => {
                let act = u.iso.inject(f, log, t);
                self.smr.ext_activity += act;
                Ok(f.label().into())
            }
            FlywheelFail => {
                u.elec.flywheel.failed = true;
                log.add(t, Severity::Alarm, "SITE ELEC", "FLYWHEEL MG TRIPPED: bearing vibration high");
                Ok("flywheel failed".into())
            }
            TowerFail(i) => match u.svc.towers.get_mut(i) {
                Some(c) => {
                    c.failed = true;
                    Ok(format!("{} failed", c.tag))
                }
                None => Err("no such cell".into()),
            },
            PumpFail(a) => {
                u.svc.flood_mut(a).pump_failed = true;
                Ok(format!("sump pumps failed: {}", a.label()))
            }
            MonitorFail(i) => match u.env.monitors.get_mut(i) {
                Some(m) => {
                    m.failed = true;
                    Ok(format!("{} failed", m.tag))
                }
                None => Err("no such monitor".into()),
            },
            SiteFire(l) => {
                u.svc.ignite(l, t, log);
                Ok(l.label().into())
            }
            ClearSiteFaults => {
                u.cryo.clear_faults();
                u.trit.clear_faults();
                u.sns.clear_faults();
                u.elec.flywheel.failed = false;
                for c in &mut u.svc.towers {
                    c.failed = false;
                }
                for f in &mut u.svc.floods {
                    f.pump_failed = false;
                }
                for m in &mut u.env.monitors {
                    m.failed = false;
                }
                Ok("site malfunctions cleared".into())
            }
        };
        if let (Ok(msg), false) = (&r, matches!(cmd, AckAlarm(_) | AckAll | Note(_))) {
            let desc = cmd.describe();
            audit(&mut self.u.log, &if msg.is_empty() { desc } else { format!("{desc}: {msg}") });
        }
        r
    }
}
