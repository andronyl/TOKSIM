//! The site utilities: everything shared by the three machines, and the glue
//! that makes the research site one facility.
use serde::{Deserialize, Serialize};

use super::cryo::{CompState, CryoFault, CryoPriority, Cryoplant};
use super::ecc::{ASSEMBLY, Ecc};
use super::elec::{Dispatch, FeederId, GovMode, SiteGrid};
use super::env::{Environment, Release, SampleKind, SourceId};
use super::events::{SiteEvent, SiteEvents};
use super::isotopes::{IsoFault, IsotopeLab, Position, Product};
use super::ops::{JobCond, JobEffect, Operations};
use super::services::{Area, BrigadeState, ServiceEffects, Services, SiteFireLoc};
use super::sns::{Sns, SnsFault};
use super::tritium::{TritFault, TritiumFacility};
use super::uview::{UTIL_CHANNELS, UtilView, snapshot_row, util_alarms};
use super::{Desk, Operator, Site};
use crate::Severity;
use crate::collider::{BeamMode, Collider};
use crate::control::alarms::AlarmManager;
use crate::control::eventlog::EventLog;
use crate::engine::Engine;
use crate::engine::info::Role;
use crate::engine::trend::Trend;
use crate::plant::fire::FireState;
use crate::plant::maintenance::{WoState, WorkCondition, WorkTarget};
use crate::rng::Rng;
use crate::smr::{Smr, SmrMalfunction, TurbineState};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum UtilCommand {
    // ---- electrical
    Feeder(FeederId, bool),
    ShedOnIsland(FeederId, bool),
    UflsStage(FeederId, u8),
    CloseGrid,
    OpenGrid,
    IslandArm(bool),
    Dispatch(Dispatch),
    ImportSetpoint(f64),
    Governor(GovMode),
    RocofSetting(f64),
    FlywheelService(bool),
    // ---- cryoplant
    CompStart(usize),
    CompStop(usize),
    CompReset(usize),
    CryoPriority(CryoPriority),
    DewarSupport(bool),
    SwitchPurifier,
    RegenerateColdBox,
    OrderHelium,
    // ---- tritium and waste
    TritSupply(bool),
    Iss(bool),
    Ads(usize, bool),
    IsolateBed(usize),
    ShipWaste,
    TritBalance,
    // ---- isotopes
    IsoAuto(bool),
    IsoLoad(usize, Product),
    IsoUnload(usize),
    // ---- services
    TowerFans(usize, bool),
    Makeup(bool),
    Biocide(bool),
    CallBrigade,
    SumpPumps(Area, bool),
    FloodBarrier(Area, bool),
    // ---- HSN-1 spallation source
    SnsBeam(bool),
    SnsPower(f64),
    SnsHall(bool),
    SnsShutter(usize, bool),
    SnsTargetExchange,
    // ---- environment
    TakeSample(SampleKind, usize),
    // ---- emergency control centre
    Declare(u8),
    Check(crate::site::ecc::EccTask),
    Muster(usize),
    // ---- operations
    PlanJob(usize),
    ReleaseJob(u32),
    HoldJob(u32),
    CancelJob(u32),
    Handover(String),
    /// KY (danger prediction) check for a job: hazards named, countermeasure
    Ky(u32, Vec<super::practice::Hazard>, String),
    /// open the shift handover meeting
    HandoverStart,
    /// confirm one handover item
    HandoverAck(usize),
    /// close the meeting: the incoming shift takes the watch
    HandoverComplete,
    // ---- alarms and log
    AckAlarm(crate::control::alarms::AlarmTag),
    AckAll,
    Note(String),
    // ---- engineer
    ScadaRestore(Desk),
    // ---- instructor
    Event(SiteEvent),
    CryoFault(CryoFault),
    TritFault(TritFault),
    IsoFault(IsoFault),
    FlywheelFail,
    TowerFail(usize),
    PumpFail(Area),
    MonitorFail(usize),
    SiteFire(SiteFireLoc),
    SnsFault(SnsFault),
    ClearSiteFaults,
}

impl UtilCommand {
    pub fn required_role(&self) -> Role {
        use UtilCommand::{
            CancelJob, ClearSiteFaults, CloseGrid, CryoFault, CryoPriority, Declare, Dispatch, Event, FlywheelFail, FlywheelService, Governor, IslandArm,
            IsoFault, MonitorFail, Muster, OpenGrid, OrderHelium, PlanJob, PumpFail, RegenerateColdBox, ReleaseJob, RocofSetting, ScadaRestore, ShedOnIsland,
            ShipWaste, SiteFire, SnsFault, SnsHall, SnsTargetExchange, TowerFail, TritFault, UflsStage,
        };
        match self {
            Event(_) | CryoFault(_) | TritFault(_) | IsoFault(_) | SnsFault(_) | FlywheelFail | TowerFail(_) | PumpFail(_) | MonitorFail(_) | SiteFire(_)
            | ClearSiteFaults => Role::Instructor,
            RocofSetting(_) | Governor(_) | ScadaRestore(_) | UflsStage(..) => Role::Engineer,
            Declare(_) | IslandArm(_) | CloseGrid | OpenGrid | Dispatch(_) | ShedOnIsland(..) | CryoPriority(_) | FlywheelService(_) | ShipWaste
            | PlanJob(_) | ReleaseJob(_) | CancelJob(_) | Muster(_) | OrderHelium | RegenerateColdBox | SnsHall(true) | SnsTargetExchange => Role::Supervisor,
            _ => Role::Operator,
        }
    }

    /// Which desks may issue it (Supervisor and Instructor may issue anything).
    pub fn desk_ok(&self, desk: Desk) -> bool {
        use UtilCommand::{
            AckAlarm, AckAll, Check, Declare, Handover, HandoverAck, HandoverComplete, HandoverStart, IsoAuto, IsoLoad, IsoUnload, Ky, Muster, Note,
            ScadaRestore, SnsBeam, SnsHall, SnsPower, SnsShutter, SnsTargetExchange,
        };
        if matches!(desk, Desk::Supervisor | Desk::Instructor) {
            return true;
        }
        match self {
            Declare(_) | Check(_) | Muster(_) => false,
            IsoAuto(_) | IsoLoad(..) | IsoUnload(_) => matches!(desk, Desk::Smr | Desk::Utilities),
            Handover(_) | Note(_) | HandoverStart | HandoverAck(_) | HandoverComplete => true,
            Ky(..) => matches!(desk, Desk::Utilities | Desk::Smr | Desk::Tokamak | Desk::Collider | Desk::ResearchReactor),
            SnsBeam(_) | SnsPower(_) | SnsHall(_) | SnsTargetExchange => matches!(desk, Desk::Collider | Desk::Utilities),
            SnsShutter(..) => matches!(desk, Desk::Collider | Desk::Experiments | Desk::Utilities),
            AckAlarm(_) | AckAll => matches!(desk, Desk::Utilities),
            ScadaRestore(d) => desk == *d || desk == Desk::Utilities,
            _ => desk == Desk::Utilities,
        }
    }

    pub fn needs_confirm(&self) -> bool {
        use UtilCommand::{Ads, CompStop, Declare, Feeder, FlywheelService, IslandArm, OpenGrid, TritSupply};
        matches!(self, Feeder(_, false) | OpenGrid | IslandArm(false) | CompStop(_) | Declare(_) | FlywheelService(false) | TritSupply(false) | Ads(_, false))
    }

    pub fn describe(&self) -> String {
        use UtilCommand::{
            CloseGrid, CompReset, CompStart, CompStop, CryoPriority, Declare, DewarSupport, Dispatch, Event, Feeder, FlywheelService, Governor, ImportSetpoint,
            IslandArm, OpenGrid, RocofSetting, ShedOnIsland, UflsStage,
        };
        match self {
            Feeder(f, c) => format!("{} {} {}", if *c { "CLOSE" } else { "OPEN" }, f.tag(), f.label()),
            ShedOnIsland(f, s) => format!("{} {} {} island scheme", f.tag(), if *s { "INTO" } else { "OUT OF" }, ""),
            UflsStage(f, s) => format!("{} UFLS stage {s}", f.tag()),
            CloseGrid => "CLOSE 154 kV INCOMER".into(),
            OpenGrid => "OPEN 154 kV INCOMER".into(),
            IslandArm(a) => format!("ISLAND SCHEME {}", if *a { "ARMED" } else { "DISARMED" }),
            Dispatch(d) => format!("SBR-1 dispatch {d:?}"),
            ImportSetpoint(x) => format!("contracted import {x:.0} MW"),
            Governor(g) => format!("SBR-1 governor {g:?}"),
            RocofSetting(x) => format!("RoCoF relay {x:.2} Hz/s"),
            FlywheelService(s) => format!("FLYWHEEL MG {}", if *s { "TO SERVICE" } else { "OUT OF SERVICE" }),
            CompStart(i) => format!("START CC-{}", i + 1),
            CompStop(i) => format!("STOP CC-{}", i + 1),
            CompReset(i) => format!("RESET CC-{}", i + 1),
            CryoPriority(p) => format!("cryo allocation {}", p.label()),
            DewarSupport(d) => format!("dewar support {}", if *d { "ON" } else { "OFF" }),
            Declare(c) => format!("DECLARE {}", super::ecc::CLASSES[(*c).min(3) as usize]),
            Event(e) => format!("SITE EVENT: {}", e.label()),
            other => format!("{other:?}"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Utilities {
    pub elec: SiteGrid,
    pub cryo: Cryoplant,
    pub trit: TritiumFacility,
    pub iso: IsotopeLab,
    pub svc: Services,
    pub env: Environment,
    pub ecc: Ecc,
    pub events: SiteEvents,
    pub ops: Operations,
    #[serde(default)]
    pub sns: Sns,
    /// operating practice: KY, handover meetings, point-and-call
    #[serde(default)]
    pub practice: super::practice::Practice,
    pub log: EventLog,
    pub alarms: AlarmManager<UtilView>,
    pub v: UtilView,
    #[serde(skip)]
    pub trend: Option<Trend>,
    pub last_slow: f64,
    pub effects_smr_cw: f64,
    pub flood_hits: Vec<String>,
    smr_env_last: [f64; 3],
    pub rng: Rng,
}

impl Default for Utilities {
    fn default() -> Self {
        Self {
            elec: SiteGrid::default(),
            cryo: Cryoplant::default(),
            trit: TritiumFacility::default(),
            iso: IsotopeLab::default(),
            svc: Services::default(),
            env: Environment::default(),
            ecc: Ecc::default(),
            events: SiteEvents::default(),
            ops: Operations::default(),
            sns: Sns::default(),
            practice: crate::site::practice::Practice::default(),
            log: EventLog::default(),
            alarms: AlarmManager::with_defs(util_alarms()),
            v: UtilView::default(),
            trend: None,
            last_slow: f64::NEG_INFINITY,
            effects_smr_cw: 1.0,
            flood_hits: Vec::new(),
            smr_env_last: [0.0; 3],
            rng: Rng::new(0x5173, 19),
        }
    }
}

/// Hour of the day on the plant clock.
pub fn hour_of(plant_time: f64) -> f64 {
    crate::clock::hour(plant_time)
}

impl Utilities {
    pub fn post_load(&mut self) {
        self.alarms.defs = util_alarms();
        self.elec.ensure_feeders();
        if self.trend.is_none() {
            self.trend = Some(Trend::with_channels(48_000, UTIL_CHANNELS.len()));
        }
    }

    /// Before the plants step: supplies, governor, cryo shares.
    pub fn pre_step(&mut self, tok: &mut Engine, col: &mut Collider, smr: &mut Smr) -> (bool, bool) {
        let dt = crate::engine::DT;
        let t = tok.t;
        self.elec.pre_step(tok, smr, dt, &mut self.log, t);
        let sup = self.elec.supplies();
        tok.elec.site_feed = Some(sup.tok);
        tok.elec.pulse_feed = sup.tok_pulse;
        col.exp_feed = sup.col_exp;
        smr.cw_factor = self.effects_smr_cw;
        smr.seawater = self.events.intake;
        smr.eccs.fire_main_bar = self.svc.fire_main_bar;
        self.cryo.powered = sup.cryo;
        self.trit.powered = sup.tritium;
        self.svc.powered = sup.services;
        self.iso.powered = sup.isotopes;
        self.sns.powered = sup.sns;
        (sup.col, sup.smr)
    }

    /// After the plants stepped.
    pub fn post_step(&mut self, tok: &mut Engine, col: &mut Collider, smr: &mut Smr) {
        let dt = crate::engine::DT;
        let t = tok.t;
        let hour = hour_of(tok.plant_time);
        // ---- cryoplant: demand from both machines, allocation back to them
        let temps: Vec<f64> = col.sectors.iter().map(|s| s.temp).collect();
        let on: Vec<bool> = col.sectors.iter().map(|s| s.cryo_on && !s.cryo_tripped).collect();
        let d_col = Cryoplant::collider_demand(&temps, &on);
        let d_tok = if tok.mag.tf_frac > 0.01 || tok.mag.tf_temp < 40.0 { tok.mag.cryo_load * 1.08 + 2.0 } else { 0.0 };
        let supply = self.cryo.step(dt, t, d_col, d_tok, self.sns.cryo_demand, &mut self.log);
        self.sns.cryo_supply = if self.cryo.powered { supply.sns } else { 0.0 };
        col.cryo_supply = if self.cryo.powered { supply.col } else { 0.0 };
        tok.mag.site_cap = Some(supply.tok_kw);
        // ---- electrical network
        let other = [self.cryo.p_elec, self.trit.p_elec, self.svc.p_elec, self.iso.p_elec, self.sns.p_elec];
        self.elec.post_step(tok, col, smr, other, dt, &mut self.log, t, hour);

        // ---- slow (1 Hz) systems
        if t - self.last_slow >= 1.0 {
            let sdt = if self.last_slow.is_finite() { (t - self.last_slow).min(5.0) } else { 1.0 };
            self.last_slow = t;
            self.slow(tok, col, smr, sdt, t, hour);
        }
    }

    fn slow(&mut self, tok: &mut Engine, col: &mut Collider, smr: &mut Smr, dt: f64, t: f64, hour: f64) {
        let doy = crate::clock::day_of_year(tok.plant_time);
        // ---- HSN-1 shares the collider's injector
        let injecting = matches!(col.mode, BeamMode::Injection | BeamMode::Setup);
        let inj_fault = col.faults.contains(&crate::collider::ColMalfunction::InjectorFault);
        self.sns.step(dt, t, injecting, inj_fault, &mut self.log);
        // ---- tritium and isotopes
        self.trit.step(dt, t, tok, smr, &mut self.log);
        self.iso.step(dt, t, smr.kin.n, &mut self.log);
        // ---- services: heat to the towers
        // condenser heat: steam to the turbine and bypass less the electrical output
        let smr_heat = ((smr.w_steam.turbine + smr.w_steam.bypass) * 2.3 - smr.p_e).max(0.0);
        // the LSC has its own heat sink; its auxiliaries reject to the site towers
        let tok_heat = 8.0 + (0.1 * (tok.v.p_th - tok.v.p_gross)).clamp(0.0, 50.0);
        let heat = [smr_heat, tok_heat, self.cryo.p_elec, col.power_mw * 0.6];
        let tok_fire = tok
            .fire
            .zones
            .iter()
            .find(|f| matches!(f.state, FireState::Incipient | FireState::Developing) && f.detected)
            .map(|f| format!("LSC {}", f.zone.label()));
        self.svc.weather.doy = doy;
        self.svc.weather.wind = (self.env.met.speed, self.env.met.dir);
        let fx = self.svc.step(dt, t, hour, heat, tok_fire, &mut self.log);
        self.apply_service_effects(fx, tok, col, smr, t);
        // the brigade on scene puts out tokamak fires that the fixed systems could not
        if self.svc.brigade == BrigadeState::OnScene && self.svc.brigade_target.starts_with("LSC") {
            for f in tok.fire.zones.iter_mut().filter(|f| f.state == FireState::Developing) {
                if f.timer > 120.0 {
                    f.state = FireState::Suppressed;
                    self.log.add(t, Severity::Info, "FIRE", format!("site fire brigade extinguished the fire in LSC {}", f.zone.label()));
                }
            }
        }
        // ---- releases to the environment
        let (trit_fac, trit_lsc, trit_smr) = self.trit.releases_bq_s(tok);
        let env_now = smr.source.env;
        let mut smr_rel = [0.0; 3];
        for k in 0..3 {
            smr_rel[k] = ((env_now[k] - self.smr_env_last[k]) / dt).max(0.0);
        }
        self.smr_env_last = env_now;
        self.env.set_release(SourceId::SmrStack, Release { noble: smr_rel[0], iodine: smr_rel[1] + smr_rel[2], tritium: trit_smr });
        self.env.set_release(SourceId::LscStack, Release { noble: 0.0, iodine: 0.0, tritium: trit_lsc });
        self.env.set_release(SourceId::TritiumStack, Release { noble: 0.0, iodine: 0.0, tritium: trit_fac });
        self.env.set_release(SourceId::HotCellStack, Release { noble: self.iso.release_bq_s * 0.5, iodine: self.iso.release_bq_s, tritium: 0.0 });
        self.env.set_release(SourceId::SnsStack, Release { noble: self.sns.release_bq_s * 0.3, iodine: 0.0, tritium: self.sns.release_bq_s * 0.7 });
        self.env.step(t, hour, doy, self.svc.weather.temp, self.svc.weather.precip(), &mut self.log);
        // ---- emergency control centre
        let ap = ASSEMBLY[self.ecc.muster.point];
        let ap_rate = self.env.dose_rate_at(ap.1, ap.2);
        self.ecc.step(dt, t, hour, ap_rate, &mut self.log);
        // ---- events
        self.tick_events(tok, col, smr, t, dt);
        // ---- operations: budget
        if !self.ops.initialised {
            self.ops.initialised = true;
            self.ops.budget.started = t;
            self.ops.last_handover = t;
            self.ops.default_schedule(t);
        }
        let b = &mut self.ops.budget;
        b.staff += b.staff_rate * dt / 3600.0;
        let jobs_active = self.ops.jobs.iter().filter(|j| j.state == WoState::InProgress).count() as f64;
        b.maintenance += jobs_active * 6.0 * b.maintenance_rate * dt / 3600.0;
        self.ops.update_blocks(
            t,
            [tok.pulses.len() as f64, col.exps[0].delivered, self.elec.energy_export_mwh + smr_mwh(self), self.iso.delivered_gbq, self.sns.delivered_mwh],
        );
    }

    fn apply_service_effects(&mut self, fx: ServiceEffects, tok: &mut Engine, col: &mut Collider, smr: &mut Smr, t: f64) {
        self.effects_smr_cw = fx.smr_cw * self.events.intake.max(0.05);
        self.cryo.cooling = fx.cryo_cooling;
        let _ = tok;
        let hit = |key: &str, log: &mut EventLog, text: &str, hits: &mut Vec<String>| -> bool {
            if hits.iter().any(|h| h == key) {
                return false;
            }
            hits.push(key.into());
            log.add(t, Severity::Alarm, "FLOOD", text.to_string());
            true
        };
        if fx.smr_basement > 0.5 && hit("smr_hpcf", &mut self.log, "water in the SBR-1 HPCF pump room: HPCF lost", &mut self.flood_hits) {
            smr.faults.insert(SmrMalfunction::HpcfFail);
        }
        if fx.smr_basement > 0.9 && hit("smr_edg", &mut self.log, "SBR-1 diesel generator room flooded: EDG-A unavailable", &mut self.flood_hits) {
            smr.inject(SmrMalfunction::EdgAFail);
        }
        if fx.collider_shaft > 0.6
            && hit("col_shaft", &mut self.log, "HCR-18 shaft PX-4 flooded: sector 4 cryogenics tripped", &mut self.flood_hits)
            && let Some(s) = col.sectors.get_mut(3)
        {
            s.cryo_tripped = true;
        }
        if fx.cryo_hall > 0.5 && hit("cryo_hall", &mut self.log, "cryoplant hall flooded: compressors tripped on motor earth fault", &mut self.flood_hits) {
            self.cryo.trip_all("motor earth fault (flooding)", &mut self.log, t);
        }
        // flags reset once the water has gone
        if fx.smr_basement < 0.1 && fx.collider_shaft < 0.1 && fx.cryo_hall < 0.1 {
            self.flood_hits.clear();
        }
    }

    fn tick_events(&mut self, tok: &mut Engine, col: &mut Collider, smr: &mut Smr, t: f64, dt: f64) {
        let ev = &mut self.events;
        if ev.storm > 0.0 {
            ev.storm -= dt;
            if t >= ev.next_strike {
                ev.next_strike = t + 40.0 + ev.rng.random() * 140.0;
                self.lightning(tok, t);
            }
            if self.events.storm <= 0.0 {
                self.env.met.storm = false;
                self.svc.weather.rain = 0.0;
                self.events.history.push((t, "storm passed".into()));
                self.log.add(t, Severity::Info, "SITE", "thunderstorm has passed");
            }
        }
        if let Some(at) = self.events.reclose_at
            && t >= at
        {
            self.events.reclose_at = None;
            if self.events.repair_at.is_none() {
                tok.elec.grid = true;
                self.log.add(t, Severity::Info, "SITE ELEC", "154 kV line auto-reclosed");
            }
        }
        if let Some(at) = self.events.repair_at
            && t >= at
        {
            self.events.repair_at = None;
            tok.elec.grid = true;
            self.log.add(t, Severity::Info, "SITE ELEC", "154 kV switchyard repaired and re-energised");
        }
        if let Some((t0, _)) = self.events.seismic
            && t - t0 > 120.0
        {
            self.events.seismic_alarm = false;
        }
        // ---- heavy snow: winter lightning now and then
        if self.events.snowstorm > 0.0 {
            self.events.snowstorm -= dt;
            if t >= self.events.next_strike {
                self.events.next_strike = t + 900.0 + self.events.rng.random() * 2400.0;
                self.lightning(tok, t);
            }
            if self.events.snowstorm <= 0.0 {
                self.svc.weather.snow_event = 0.0;
                self.env.met.gale = 0.0;
                self.events.history.push((t, "heavy snow has eased".into()));
                self.log.add(t, Severity::Info, "SITE", "heavy snow has eased");
            }
        }
        // ---- typhoon
        if self.events.typhoon > 0.0 {
            self.events.typhoon -= dt;
            if self.events.typhoon <= 0.0 {
                self.env.met.gale = 0.0;
                self.env.met.storm = false;
                self.svc.weather.rain = 0.0;
                self.events.flood = false;
                for f in &mut self.svc.floods {
                    f.inflow = 0.0;
                }
                self.events.history.push((t, "typhoon has passed".into()));
                self.log.add(t, Severity::Info, "SITE", "typhoon has passed");
            }
        }
        // ---- salt spray on the 154 kV insulators (winter monsoon)
        let w = &self.svc.weather;
        if tok.elec.grid && w.salt > 0.55 && w.humidity > 85.0 && self.events.repair_at.is_none() {
            let rate = (w.salt - 0.55) * 3.0 / 3600.0;
            if self.events.rng.chance(rate, dt) {
                tok.elec.grid = false;
                self.events.flashovers += 1;
                self.events.repair_at = Some(t + 5400.0);
                self.svc.weather.salt *= 0.3;
                self.elec.disturb(0.4);
                self.log.add(
                    t,
                    Severity::Alarm,
                    "SITE ELEC",
                    "salt-contamination flashover on the 154 kV insulators: line tripped, live-line washing about 90 min",
                );
            }
        }
        // ---- tsunami
        if let Some(mut ts) = self.events.tsunami {
            if !ts.arrived && t >= ts.arrive_at {
                ts.arrived = true;
                self.tsunami_arrives(tok, smr, ts.height, t);
            }
            if ts.arrived && t >= ts.until && self.events.flood && self.events.typhoon <= 0.0 {
                self.events.flood = false;
                for f in &mut self.svc.floods {
                    f.inflow = 0.0;
                }
            }
            if t >= ts.until + 3600.0 {
                self.events.history.push((t, "tsunami warning lifted".into()));
                self.log.add(t, Severity::Info, "SITE", "tsunami warning lifted");
                self.events.tsunami = None;
            } else {
                self.events.tsunami = Some(ts);
            }
        }
        if self.events.intake < 1.0 && t >= self.events.intake_clear_at {
            self.events.intake = 1.0;
            self.log.add(t, Severity::Info, "SITE", "seawater intake screens cleared of tsunami debris");
        }
        let _ = col;
    }

    fn tsunami_arrives(&mut self, tok: &mut Engine, smr: &mut Smr, h: f64, t: f64) {
        use crate::geo::{SEAWALL, SITE_GRADE};
        self.events.history.push((t, format!("tsunami arrived: {h:.1} m run-up")));
        if h > SEAWALL {
            self.log.add(
                t,
                Severity::Alarm,
                "TSUNAMI",
                format!("tsunami overtops the {SEAWALL:.0} m seawall: {:.1} m of water over the site grade", h - SITE_GRADE),
            );
            self.events.flood = true;
            for f in &mut self.svc.floods {
                f.inflow = 4.0;
            }
            smr.inject(SmrMalfunction::EdgAFail);
            smr.inject(SmrMalfunction::EdgBFail);
            smr.faults.insert(SmrMalfunction::HpcfFail);
            tok.elec.grid = false;
            self.events.repair_at = Some(t + 10.0 * 3600.0);
            self.events.intake = 0.0;
            self.events.intake_clear_at = t + 12.0 * 3600.0;
            for c in self.svc.towers.iter_mut().take(2) {
                c.failed = true;
            }
            self.log.add(t, Severity::Alarm, "TSUNAMI", "switchyard, SBR-1 diesel rooms and seawater pump house flooded");
        } else if h > 3.0 {
            self.events.intake = 0.4;
            self.events.intake_clear_at = t + 3.0 * 3600.0;
            self.log.add(t, Severity::Alarm, "TSUNAMI", format!("tsunami {h:.1} m held by the seawall; debris on the seawater intake screens"));
        } else {
            self.log.add(t, Severity::Warn, "TSUNAMI", format!("tsunami {h:.1} m at the site; no damage"));
        }
    }

    fn lightning(&mut self, tok: &mut Engine, t: f64) {
        let r = self.events.rng.random();
        self.events.strikes += 1;
        if r < 0.6 {
            self.elec.disturb(0.35);
            self.log.add(t, Severity::Warn, "SITE ELEC", "lightning: 154 kV voltage dip");
        } else if r < 0.88 {
            tok.elec.grid = false;
            self.events.reclose_at = Some(t + 12.0);
            self.log.add(t, Severity::Alarm, "SITE ELEC", "lightning: 154 kV line tripped, auto-reclose in 12 s");
        } else {
            tok.elec.grid = false;
            self.events.repair_at = Some(t + 3.0 * 3600.0);
            self.svc.ignite(SiteFireLoc::Transformer, t, &mut self.log);
            self.log.add(t, Severity::Alarm, "SITE ELEC", "lightning: grid transformer SGT-1 flashover - 154 kV lost");
        }
    }

    pub fn snapshot(&mut self, tok: &Engine, smr: &Smr, t: f64) {
        let e = &self.elec;
        let c = &self.cryo;
        let v = &mut self.v;
        v.t = t;
        v.freq = e.f_filt;
        v.rocof = e.rocof;
        v.island = e.island;
        v.dead = e.dead;
        v.grid_avail = e.grid_avail;
        v.grid_cb = e.grid_cb;
        v.ufls = e.ufls_done;
        v.feeders_tripped = e.feeders.iter().filter(|f| !f.closed && f.tripped_by.is_some()).count();
        v.p_load = e.p_load;
        v.p_import = e.p_import;
        v.p_smr = e.p_smr;
        v.p_pulse = e.p_pulse;
        v.p_unbuffered = e.p_unbuffered;
        v.fw_avail = e.flywheel.available();
        v.fw_energy = e.flywheel.energy / e.flywheel.e_max;
        v.smr_swing = e.smr_swing;
        v.island_armed = e.island_armed;
        v.island_margin = if smr.turbine == TurbineState::Online { 50.0 - e.island_load_estimate() } else { 0.0 };
        v.cryo_cap = c.capacity + c.dewar_kw;
        v.cryo_demand = c.demand_col + c.demand_tok + c.demand_sns;
        v.cryo_deficit_t = c.deficit_time;
        v.comps_running = c.running();
        v.comps_tripped = c.comps.iter().filter(|x| x.state == CompState::Tripped).count();
        v.contamination = c.contamination;
        v.purifier_sat = c.purifier[c.purifier_online];
        v.dewar_frac = c.dewar_l / super::cryo::DEWAR_MAX;
        v.circuit_frac = c.circuit_kg / super::cryo::CIRCUIT_NOM;
        v.he_storage = c.storage_kg;
        v.hall_o2 = c.hall_o2;
        v.col_supply = if c.demand_col > 0.0 { c.alloc_col / c.demand_col } else { 1.0 };
        let tr = &self.trit;
        v.muf = tr.muf_g;
        v.room_dac = tr.room_dac();
        v.trit_stack = tr.stack_g_s * super::tritium::BQ_PER_G;
        v.bed_leak = tr.beds.iter().any(|b| b.state == super::tritium::BedState::Leaking);
        v.iss_ok = tr.iss_on && !tr.has(TritFault::IssUpset) && tr.powered;
        v.ads_running = if tr.has(TritFault::AdsFanFail) || !tr.powered { 0 } else { tr.ads_on.iter().filter(|a| **a).count() };
        v.tok_t_storage = tok.trit.storage;
        v.waste_fill = tr.waste.fill();
        v.iso_failed = self.iso.targets.iter().any(|x| x.pos == Position::Failed && t - x.moved < 6.0 * 3600.0);
        v.hotcell_decon = self.iso.hotcell_decon > 0.0;
        v.hotcell_dose = self.iso.hotcell_dose_usv_h;
        let s = &self.svc;
        v.ambient = s.weather.temp;
        v.cw_temp = s.cw_temp;
        v.tower_load = s.heat_load;
        v.tower_cap = s.capacity;
        v.basin = s.basin;
        v.legionella = s.legionella;
        v.conductivity = s.conductivity;
        v.fires = s.active_fires() + tok.fire.zones.iter().filter(|f| matches!(f.state, FireState::Incipient | FireState::Developing) && f.detected).count();
        v.brigade_out = s.brigade != BrigadeState::Station;
        v.fire_main = s.fire_main_bar;
        v.flood_max = s.floods.iter().map(|f| f.level).fold(0.0, f64::max);
        v.flood_smr = s.flood(Area::SmrBasement).level;
        let en = &self.env;
        v.max_gamma = en.max_gamma;
        v.max_dose = en.max_dose;
        v.wind_dir = en.met.dir;
        v.wind_speed = en.met.speed;
        v.stability = en.met.stability;
        v.sample_flags = en.samples.iter().filter(|x| x.value.is_some_and(|val| val > x.kind.action_level()) && t - x.ready < 86400.0).count();
        v.monitors_failed = en.monitors.iter().filter(|m| m.failed).count();
        v.recommended = self.ecc.recommended;
        v.declared = self.ecc.declared;
        v.overdue = self.ecc.overdue(t);
        v.muster_missing = self.ecc.muster.missing;
        v.muster_dose = self.ecc.muster.dose_msv;
        v.seismic = self.events.seismic_alarm;
        v.storm = self.events.storm > 0.0;
        v.heatwave = self.events.heatwave;
        v.flood = self.events.flood;
        v.scada_out = self.events.scada_out.len();
        v.handover_due = t - self.ops.last_handover > self.ops.shift_len;
        v.smr_cycle_left = smr.fuel.cycle_len - smr.fuel.burnup;
        let n = &self.sns;
        v.sns_tripped = !n.beam_on && !n.trip_reason.is_empty();
        v.sns_power = n.p_beam;
        v.sns_target_t = n.target_t;
        v.sns_moderator_t = n.moderator_t;
        v.sns_hall_dose = n.hall_dose;
        v.sns_water = n.water_gbq;
        v.sns_target_life = n.target_mwh / super::sns::TARGET_LIFE_MWH;
    }
}

fn smr_mwh(u: &Utilities) -> f64 {
    // SBR-1 generation is counted through the export/import balance; this keeps the block counter monotonic
    u.elec.energy_import_mwh * 0.0
}

// ============================================================================ Site integration

impl Site {
    /// Utilities' part of the site step, around the three plants.
    pub(super) fn util_step(&mut self, plants: impl FnOnce(&mut Engine, &mut Collider, &mut Smr, bool, bool)) {
        let (col_grid, smr_grid) = self.u.pre_step(&mut self.tok, &mut self.col, &mut self.smr);
        plants(&mut self.tok, &mut self.col, &mut self.smr, col_grid, smr_grid);
        self.u.post_step(&mut self.tok, &mut self.col, &mut self.smr);
        let t = self.tok.t;
        // alarms, historian and classification at 2 Hz
        if ((t * 100.0).round() as u64).is_multiple_of(50) {
            self.ops_tick(0.5);
            let base = self.emergency_base().1;
            self.u.ecc.recommended = base.max(self.util_class());
            self.u.snapshot(&self.tok, &self.smr, t);
            let v = self.u.v.clone();
            self.u.alarms.evaluate(t, &v, 0.5, &mut self.u.log);
            if let Some(tr) = self.u.trend.as_mut() {
                tr.append_row(t, &snapshot_row(&v));
            }
        }
    }

    /// Emergency conditions from the site utilities and the environment.
    fn util_class(&self) -> u8 {
        let u = &self.u;
        let mut c = 0;
        if u.env.max_gamma > 100.0 || u.env.max_dose > 10.0 {
            c = 3;
        } else if u.env.max_gamma > 10.0 || u.env.max_dose > 1.0 || u.trit.room_dac() > 1000.0 {
            c = c.max(2);
        } else if u.env.max_gamma > 1.0
            || u.trit.room_dac() > 50.0
            || u.events.seismic.is_some_and(|(t0, g)| g >= 0.08 && self.tok.t - t0 < 3600.0)
            || u.events.recent_intensity(self.tok.t, 3600.0).is_some_and(|i| i >= 5.5)
            || u.events.tsunami.is_some_and(|ts| super::events::tsunami_class(ts.height) >= 3)
            || u.svc.fires.iter().any(|f| !f.out && f.size > 0.3)
            || u.svc.flood(Area::SmrBasement).level > 0.5
            || u.cryo.hall_o2 < 18.0
            || u.iso.hotcell_dose_usv_h > 100.0
        {
            c = c.max(1);
        }
        c
    }

    /// Apply a site event (instructor or scenario).
    pub fn site_event(&mut self, ev: SiteEvent) {
        let t = self.t();
        self.u.events.history.push((t, ev.label()));
        self.u.log.add(t, Severity::Alarm, "SITE EVENT", ev.label());
        match ev {
            SiteEvent::Storm(min) => {
                self.u.events.storm = min * 60.0;
                self.u.events.next_strike = t + 20.0;
                self.u.env.met.storm = true;
                self.u.svc.weather.rain = 8.0;
            }
            SiteEvent::Lightning => self.u.lightning(&mut self.tok, t),
            SiteEvent::Earthquake(g) => self.earthquake(g),
            SiteEvent::Heatwave(on) => {
                self.u.events.heatwave = on;
                self.u.svc.weather.heat_target = if on { 13.0 } else { 0.0 };
            }
            SiteEvent::Flood(on) => {
                self.u.events.flood = on;
                for f in &mut self.u.svc.floods {
                    f.inflow = if on {
                        match f.area {
                            Area::ColliderShaft => 1.1,
                            Area::SmrBasement => 1.0,
                            Area::CryoHall => 0.9,
                            Area::WasteStore => 0.6,
                        }
                    } else {
                        0.0
                    };
                }
                self.u.svc.weather.rain = if on { 25.0 } else { 0.0 };
            }
            SiteEvent::Cyber(d) => {
                if !self.u.events.scada_lost(d) {
                    self.u.events.scada_out.push((d, t));
                }
            }
            SiteEvent::CyberRestore(d) => self.u.events.scada_out.retain(|(x, _)| *x != d),
            SiteEvent::WindShift(dir) => self.u.env.met.dir_target = dir.rem_euclid(360.0),
            SiteEvent::SnowStorm(h) => {
                self.u.events.snowstorm = h * 3600.0;
                self.u.svc.weather.snow_event = 3.5;
                self.u.env.met.gale = 17.0;
                self.u.env.met.dir_target = 315.0;
                self.u.events.next_strike = t + 600.0;
            }
            SiteEvent::Typhoon(h) => {
                self.u.events.typhoon = h * 3600.0;
                self.u.events.storm = h * 3600.0;
                self.u.events.next_strike = t + 60.0;
                self.u.env.met.storm = true;
                self.u.env.met.gale = 32.0;
                self.u.env.met.dir_target = 160.0;
                self.u.svc.weather.rain = 35.0;
                self.u.events.flood = true;
                for f in &mut self.u.svc.floods {
                    f.inflow = 0.6;
                }
            }
            SiteEvent::Tsunami(height, arrive_min) => {
                self.u.events.tsunami = Some(super::events::Tsunami {
                    height,
                    warned_at: t,
                    arrive_at: t + arrive_min * 60.0,
                    until: t + arrive_min * 60.0 + 1800.0,
                    arrived: false,
                });
            }
        }
    }

    fn earthquake(&mut self, g: f64) {
        let t = self.t();
        self.u.events.seismic = Some((t, g));
        self.u.events.seismic_alarm = true;
        let u = &mut self.u;
        if g >= 0.05 && self.col.beam_present() {
            self.col.dump(false, "seismic event: orbit excursion");
        }
        if g >= 0.08 {
            self.rr.scram("seismic trip (80 gal)");
            if !self.smr.tripped {
                self.smr.reactor_trip("seismic trip (80 gal)", true);
            }
            if self.tok.plasma_alive() {
                let _ = self.tok.fast_shutdown("seismic event");
            }
            u.cryo.trip_all("vibration trip (seismic)", &mut u.log, t);
            for c in &mut u.svc.towers {
                c.fans = false;
            }
            u.log.add(t, Severity::Alarm, "SITE", "seismic: cryo compressors and cooling tower fans tripped on vibration");
        }
        if g >= 0.15 {
            self.tok.elec.grid = false;
            u.events.repair_at = Some(t + 2.0 * 3600.0);
            u.log.add(t, Severity::Alarm, "SITE ELEC", "seismic: 154 kV switchyard insulators damaged - grid lost for about 2 h");
            if u.rng.random() < 0.6 {
                u.trit.inject(TritFault::BedLeak, &mut u.log, t);
            }
            if u.rng.random() < 0.4 {
                u.svc.ignite(SiteFireLoc::CryoHall, t, &mut u.log);
            }
            for s in self.col.sectors.iter_mut().filter(|s| s.current > 0.2) {
                s.cryo_tripped = u.rng.random() < 0.3;
            }
            u.ecc.muster.missing += 3;
            u.ecc.muster.injured += 1;
            u.svc.flood_mut(Area::WasteStore).inflow = 0.3;
        }
        if g >= 0.25 && u.rng.random() < 0.5 {
            self.smr.inject(SmrMalfunction::SmallLoca);
        }
    }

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
            self.u.practice.meeting = Some(super::practice::HandoverMeeting { started: t, outgoing: who.clone(), incoming: None, items, completed: None });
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
                    u.trit.faults.retain(|f| *f != super::tritium::TritFault::IssUpset);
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
                u.sns.p_set = p.clamp(0.0, super::sns::P_MAX_MW);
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
                if j.facility == super::ops::JobFacility::Lsc && j.tok_wo.is_none() {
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
                let real = super::practice::job_hazards(j.template, snow);
                let missed: Vec<_> = real.iter().copied().filter(|h| !named.contains(h)).collect();
                let title = j.title.clone();
                j.ky = Some(super::practice::KyRecord {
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
                u.ops.handovers.push(super::ops::Handover { t, clock, author: op.name.clone(), team: op.team.clone(), text });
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

    /// Planned jobs: progress when released and their plant condition holds.
    fn ops_tick(&mut self, dt: f64) {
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
    pub fn handover_items(&self) -> Vec<super::practice::HandoverItem> {
        use super::practice::{HandoverItem, Topic};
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
                super::ecc::CLASSES[u.ecc.declared as usize],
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

    pub fn handover_report(&self, author: &str, team: &str, note: &str) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        let u = &self.u;
        let _ = writeln!(s, "SHIFT HANDOVER  {}  by {author}{}", self.clock(), if team.is_empty() { String::new() } else { format!(" (team {team})") });
        let _ =
            writeln!(s, "Emergency class: {} (conditions: {})", super::ecc::CLASSES[u.ecc.declared as usize], super::ecc::CLASSES[u.ecc.recommended as usize]);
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
            u.cryo.dewar_l / super::cryo::DEWAR_MAX * 100.0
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
            super::env::STAB[u.env.met.stability]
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
