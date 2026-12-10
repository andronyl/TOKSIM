//! The research site: the LSC tokamak, the HCR-18 collider and the SBR-1
//! reactor on one 154 kV switchyard, one clock and one emergency organisation.
//! Commands carry the identity of the operator who issued them (name, role,
//! desk) so several workstations can share the site.
//!
//! The shared plant that makes the three machines one facility (site
//! electrical network, cryoplant, tritium facility, isotope production,
//! cooling water and fire services, environmental monitoring, the emergency
//! control centre and operations) lives in `Utilities`.
pub mod climate;
pub mod cryo;
pub mod ecc;
pub mod elec;
pub mod env;
pub mod events;
pub mod isotopes;
pub mod ops;
pub mod practice;
pub mod services;
pub mod sns;
pub mod tritium;
pub mod util;
pub mod uview;

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::collider::{ColCommand, Collider};
use crate::control::alarms::Priority;
use crate::engine::info::{PaCall, Role};
use crate::engine::{Command, Engine};
use crate::offsite::{OffCommand, OffsiteResponse};
use crate::rr::{ResearchReactor, RrCommand};
use crate::scenario::ScenarioRun;
use crate::smr::{Smr, SmrCommand};
pub use util::{UtilCommand, Utilities};

/// A workstation position in the site control centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
pub enum Desk {
    /// shift supervisor: every facility
    #[default]
    Supervisor,
    /// The tokamak desk.
    Tokamak,
    /// The collider desk.
    Collider,
    /// The experiments desk.
    Experiments,
    /// The SBR-1 reactor desk.
    Smr,
    /// The instructor station.
    Instructor,
    /// site utilities: electrical network, cryoplant, tritium, water, environment
    Utilities,
    /// SRR-1 research reactor
    ResearchReactor,
}

impl Desk {
    /// Every variant, in display order.
    pub const ALL: [Desk; 8] =
        [Desk::Supervisor, Desk::Tokamak, Desk::Collider, Desk::Experiments, Desk::Smr, Desk::ResearchReactor, Desk::Utilities, Desk::Instructor];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Desk::Supervisor => "SHIFT SUPERVISOR",
            Desk::Tokamak => "TOKAMAK DESK",
            Desk::Collider => "COLLIDER CONTROL",
            Desk::Experiments => "EXPERIMENTS",
            Desk::Smr => "SBR-1 CONTROL",
            Desk::Instructor => "INSTRUCTOR",
            Desk::Utilities => "SITE UTILITIES",
            Desk::ResearchReactor => "SRR-1 RESEARCH REACTOR",
        }
    }
    /// Short label.
    pub fn short(self) -> &'static str {
        match self {
            Desk::Supervisor => "SS",
            Desk::Tokamak => "TOK",
            Desk::Collider => "HCR",
            Desk::Experiments => "EXP",
            Desk::Smr => "SMR",
            Desk::Instructor => "INST",
            Desk::Utilities => "UTIL",
            Desk::ResearchReactor => "SRR",
        }
    }
    /// Parse.
    pub fn parse(s: &str) -> Option<Desk> {
        let s = s.to_ascii_lowercase();
        Some(match s.as_str() {
            "supervisor" | "ss" | "site" => Desk::Supervisor,
            "tokamak" | "tok" => Desk::Tokamak,
            "collider" | "hcr" | "ccc" => Desk::Collider,
            "experiments" | "experiment" | "exp" => Desk::Experiments,
            "smr" | "sbr" | "bwr" | "reactor" => Desk::Smr,
            "instructor" | "inst" => Desk::Instructor,
            "utilities" | "util" | "utility" | "elec" | "cryo" => Desk::Utilities,
            "rr" | "srr" | "research" | "pool" => Desk::ResearchReactor,
            _ => return None,
        })
    }
}

/// A person at a desk: name, role, desk and team.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Operator {
    /// Name.
    pub name: String,
    /// Role.
    pub role: Role,
    /// Desk.
    pub desk: Desk,
    /// crew / team the operator belongs to (multiplayer)
    #[serde(default)]
    pub team: String,
}

impl Operator {
    /// Local.
    pub fn local() -> Self {
        Self { name: "op1".into(), role: Role::Operator, desk: Desk::Supervisor, team: String::new() }
    }
}

/// A command to any part of the site, routed to the plant it addresses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SiteCommand {
    /// A tokamak command.
    Tok(Command),
    /// A collider command.
    Col(ColCommand),
    /// An SBR-1 command.
    Smr(SmrCommand),
    /// site utilities, emergency control centre and operations
    Util(UtilCommand),
    /// research reactor
    Rr(RrCommand),
    /// off-site emergency response (calls, recommendations, INES)
    Off(OffCommand),
    /// intercom message; `to` = None for all desks; `team` restricts it to one team
    Chat {
        /// To, if any.
        to: Option<Desk>,
        /// Text.
        text: String,
        /// Team, if any.
        #[serde(default)]
        team: Option<String>,
    },
    /// typed announcement read by the site PA (supervisor)
    Announce(String),
    /// point-and-call confirmation (shisa kanko) before an important operation
    PointCall(String),
    /// site-wide loss of off-site power (instructor)
    SiteGridLoss,
    /// Restore off-site power.
    SiteGridRestore,
}

impl SiteCommand {
    /// Human-readable description.
    pub fn describe(&self) -> String {
        match self {
            SiteCommand::Tok(c) => format!("{c:?}"),
            SiteCommand::Col(c) => c.describe(),
            SiteCommand::Smr(c) => c.describe(),
            SiteCommand::Util(c) => c.describe(),
            SiteCommand::Rr(c) => c.describe(),
            SiteCommand::Off(c) => c.describe(),
            SiteCommand::PointCall(p) => format!("point and call: {p}"),
            SiteCommand::Chat { .. } => "intercom".into(),
            SiteCommand::Announce(t) => format!("PA: {t}"),
            SiteCommand::SiteGridLoss => "SITE LOSS OF OFF-SITE POWER".into(),
            SiteCommand::SiteGridRestore => "RESTORE OFF-SITE POWER".into(),
        }
    }
}

/// A message in the site chat.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMsg {
    /// Identifier.
    pub id: u64,
    /// Time \[s\].
    pub t: f64,
    /// Sender.
    pub from: String,
    /// Desk.
    pub desk: Desk,
    /// To, if any.
    pub to: Option<Desk>,
    /// Text.
    pub text: String,
    /// Team, if any.
    #[serde(default)]
    pub team: Option<String>,
    /// From team.
    #[serde(default)]
    pub from_team: String,
}

/// Site communications: chat and intercom.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Comms {
    /// Chat.
    pub chat: VecDeque<ChatMsg>,
    /// Chat serial.
    pub chat_serial: u64,
    /// PA.
    pub pa: VecDeque<PaCall>,
    /// PA serial.
    pub pa_serial: u64,
}

/// The whole research site: tokamak, collider, SBR-1, SRR-1, utilities and the off-site response.
#[derive(Serialize, Deserialize)]
pub struct Site {
    /// Tokamak.
    pub tok: Engine,
    /// Collider.
    pub col: Collider,
    /// SBR-1.
    pub smr: Smr,
    /// Comms.
    pub comms: Comms,
    /// training exercise or scored scenario in progress
    #[serde(default)]
    pub scenario: Option<ScenarioRun>,
    /// shared site plant and organisation
    #[serde(default)]
    pub u: Utilities,
    /// SRR-1 research reactor
    #[serde(default)]
    pub rr: ResearchReactor,
    /// off-site emergency response
    #[serde(default)]
    pub off: OffsiteResponse,
    /// emergency broadcast bar
    #[serde(default)]
    pub bc: crate::broadcast::Broadcast,
}

/// The parts of the site saved in `site.toksim` (the tokamak keeps its own
/// per-scenario plant file).
#[derive(Serialize, Deserialize)]
pub struct SiteRest {
    /// Collider.
    pub col: Collider,
    /// SBR-1.
    pub smr: Smr,
    /// Comms.
    pub comms: Comms,
    /// Scenario, if any.
    #[serde(default)]
    pub scenario: Option<ScenarioRun>,
    /// U.
    #[serde(default)]
    pub u: Utilities,
    /// SRR-1.
    #[serde(default)]
    pub rr: ResearchReactor,
    /// Off.
    #[serde(default)]
    pub off: OffsiteResponse,
    /// Bc.
    #[serde(default)]
    pub bc: crate::broadcast::Broadcast,
}

impl SiteRest {
    /// The parts of a saved site, by serialised key and display name.
    pub const PARTS: &'static [(&'static str, &'static str)] = &[
        ("col", "HCR-18 collider"),
        ("smr", "SBR-1"),
        ("comms", "site comms"),
        ("scenario", "training scenario"),
        ("u", "site utilities"),
        ("rr", "SRR-1"),
        ("off", "off-site response"),
        ("bc", "emergency broadcast"),
    ];

    /// A fresh rest of a site.
    pub fn fresh(seed: u64) -> SiteRest {
        Site::fresh_rest(seed)
    }

    /// Whether a saved part can be read as its type.
    pub fn part_ok(key: &str, v: &serde_json::Value) -> bool {
        use serde_json::from_value as de;
        let v = v.clone();
        match key {
            "col" => de::<Collider>(v).is_ok(),
            "smr" => de::<Smr>(v).is_ok(),
            "comms" => de::<Comms>(v).is_ok(),
            "scenario" => de::<Option<ScenarioRun>>(v).is_ok(),
            "u" => de::<Utilities>(v).is_ok(),
            "rr" => de::<ResearchReactor>(v).is_ok(),
            "off" => de::<OffsiteResponse>(v).is_ok(),
            "bc" => de::<crate::broadcast::Broadcast>(v).is_ok(),
            _ => true,
        }
    }
}

impl Site {
    /// Create a new site.
    pub fn new(tok: Engine, seed: u64) -> Self {
        let mut s = Site::from_parts(tok, Site::fresh_rest(seed));
        s.col.plant_time = s.tok.plant_time;
        s.smr.plant_time = s.tok.plant_time;
        s
    }

    /// The rest of a site split off a new site.
    pub fn fresh_rest(seed: u64) -> SiteRest {
        let mut u = Utilities::default();
        u.post_load();
        SiteRest {
            col: Collider::new(seed ^ 0xC011),
            smr: Smr::new(seed ^ 0x5312),
            comms: Comms::default(),
            scenario: None,
            u,
            rr: ResearchReactor::new(seed ^ 0x7712),
            off: OffsiteResponse::new(),
            bc: crate::broadcast::Broadcast::default(),
        }
    }

    /// From parts.
    pub fn from_parts(tok: Engine, rest: SiteRest) -> Self {
        let mut s = Self { tok, col: rest.col, smr: rest.smr, comms: rest.comms, scenario: rest.scenario, u: rest.u, rr: rest.rr, off: rest.off, bc: rest.bc };
        s.rr.post_load();
        s.u.post_load();
        s.col.post_load();
        s.smr.post_load();
        s
    }

    /// Split.
    pub fn split(self) -> (Engine, SiteRest) {
        (self.tok, SiteRest { col: self.col, smr: self.smr, comms: self.comms, scenario: self.scenario, u: self.u, rr: self.rr, off: self.off, bc: self.bc })
    }

    /// Time \[s\].
    pub fn t(&self) -> f64 {
        self.tok.t
    }

    /// Plant clock text for time `t`.
    pub fn clock(&self) -> String {
        self.tok.plant_clock(self.tok.t)
    }

    /// After deserialising (saved plant or multiplayer mirror): rebuild the
    /// parts that are not serialised.
    pub fn post_load(&mut self) {
        self.col.post_load();
        self.smr.post_load();
        self.rr.post_load();
        self.u.post_load();
    }

    /// Advance the model by one time step.
    pub fn step(&mut self) {
        self.util_step(|tok, col, smr, col_grid, smr_grid| {
            tok.step();
            col.plant_time = tok.plant_time;
            smr.plant_time = tok.plant_time;
            col.step(col_grid);
            smr.step(smr_grid);
        });
        self.rr_step();
        if ((self.tok.t * 100.0).round() as u64).is_multiple_of(100) {
            self.off_step();
        }
        // scenario evaluation once per simulated second
        if let Some(mut run) = self.scenario.take_if(|r| r.finished.is_none() && self.tok.t - r.t0 - r.last_eval >= 1.0) {
            let before = run.events.len();
            run.update(self);
            for (_, text) in &run.events[before..] {
                self.tok.log.add(self.tok.t, Severity::Info, "SCENARIO", text.clone());
            }
            // scripted timeline events
            let mut due = Vec::new();
            if let Some(def) = run.def()
                && run.finished.is_none()
            {
                let e = self.tok.t - run.t0;
                while run.fired < def.timeline.len() && e >= def.timeline[run.fired].0 {
                    due.push(def.timeline[run.fired].1);
                    run.fired += 1;
                }
            }
            self.scenario = Some(run);
            for f in due {
                f(self);
            }
        }
    }

    /// Advance.
    pub fn advance(&mut self, secs: f64) {
        let n = (secs / crate::engine::DT).round() as u64;
        for _ in 0..n {
            self.step();
        }
    }

    /// Total off-site (site boundary) dose from all facilities \[mSv\].
    pub fn boundary_dose(&self) -> f64 {
        self.tok.v.offsite_dose + self.smr.source.dose_msv
    }

    /// Site emergency classification: the plants' conditions combined with the
    /// site utilities and the environmental monitoring.
    pub fn emergency(&self) -> (&'static str, u8) {
        let (_, b) = self.emergency_base();
        let c = b.max(self.u.ecc.recommended);
        (["NORMAL", "ALERT", "SITE AREA EMERGENCY", "GENERAL EMERGENCY"][c as usize], c)
    }

    /// Step the research reactor with its site supplies.
    fn rr_step(&mut self) {
        let f = self.u.elec.feeder(elec::FeederId::Isotopes);
        self.rr.powered = f.closed && !self.u.elec.dead;
        self.rr.cw_temp = self.u.svc.cw_temp;
        self.rr.step();
        for (prod, gbq) in std::mem::take(&mut self.rr.to_lab) {
            let id = self.u.iso.receive(prod, gbq, self.tok.t);
            self.u.log.add(self.tok.t, Severity::Info, "ISOTOPES", format!("T{id:04} {} from SRR-1 received ({gbq:.0} GBq)", prod.label()));
        }
        if ((self.tok.t * 100.0).round() as u64).is_multiple_of(100) {
            let fp = if self.rr.has(crate::rr::RrMalfunction::FuelFailure) { self.rr.kin.n * 2.0e4 } else { 0.0 };
            self.u.env.set_release(env::SourceId::RrStack, env::Release { noble: self.rr.ar41_bq_s, iodine: fp, tritium: 0.0 });
        }
    }

    /// Provisional INES rating from the plants alone.
    pub fn ines_plants(&self) -> u8 {
        let rr = if self.rr.has(crate::rr::RrMalfunction::FuelFailure) { 2 } else { u8::from(self.rr.level < 6.0) };
        let tok = if self.tok.v.offsite_dose > 1.0 {
            4
        } else if self.tok.v.offsite_dose > 0.1 || self.tok.vessel.breached {
            2
        } else {
            0
        };
        self.smr.ines().max(rr).max(tok)
    }

    /// Gather the inputs of the off-site response and step it.
    fn off_step(&mut self) {
        use crate::offsite::{Inputs, VehicleKind};
        use crate::smr::PortableKind;
        let t = self.tok.t;
        let ecc = &self.u.ecc;
        let done = |k: ecc::EccTask| ecc.checklist.iter().find(|i| i.key == k).and_then(|i| i.done.as_ref().map(|d| d.0));
        let ev = &self.u.events;
        let inp = Inputs {
            t,
            hour: crate::clock::hour(self.tok.plant_time),
            recommended: self.emergency().1,
            declared: ecc.declared,
            told: [Some(0.0), done(ecc::EccTask::Regulator), done(ecc::EccTask::Art10), done(ecc::EccTask::Art15)],
            snow_cm: self.u.svc.weather.snow_cm,
            wave_m: self.u.svc.weather.wave_m,
            typhoon: ev.typhoon > 0.0,
            quake: ev.seismic.filter(|(t0, _)| t >= *t0 && t - t0 < 1.0).map(|(_, g)| climate::jma_intensity(g)),
            tsunami: ev.tsunami.map(|ts| (ts.height, ts.arrived)),
            ines_plants: self.ines_plants(),
            responders: self
                .smr
                .portable
                .iter()
                .map(|p| (if p.kind == PortableKind::FireEngine { VehicleKind::FireEngine } else { VehicleKind::PowerTruck }, p.from.clone()))
                .collect(),
            injured: ecc.muster.injured,
        };
        self.off.step(&inp, &self.u.env);
        let mut bc = std::mem::take(&mut self.bc);
        bc.step(self);
        self.bc = bc;
    }

    /// Emergency classification from the three plants alone.
    pub fn emergency_base(&self) -> (&'static str, u8) {
        let s = &self.smr;
        if s.sa.vessel_failed || s.cont.failed || s.sa.core_damage > 0.05 || self.boundary_dose() > 10.0 {
            ("GENERAL EMERGENCY", 3)
        } else if s.sa.core_damage > 0.01
            || (!s.elec.bus_1e[0] && !s.elec.bus_1e[1])
            || s.sa.uncovered > 0.01
            || self.boundary_dose() > 1.0
            || self.tok.v.offsite_dose > 0.5
        {
            ("SITE AREA EMERGENCY", 2)
        } else if self.rr.level < 6.0
            || self.rr.pool_activity > 500.0
            || s.eccs.init
            || s.sa.clad_failed > 0.0
            || s.counters.contains_key("atws")
            || s.cont.p_dw > crate::smr::DW_HI_P
            || self.col.v.o2_min < 19.5
            || self.col.v.breach
            || self.tok.v.vault_dac > 10.0
            || self.tok.vessel.breached
        {
            ("ALERT", 1)
        } else {
            ("NORMAL", 0)
        }
    }

    /// May this operator issue this command?
    pub fn permitted(op: &Operator, cmd: &SiteCommand) -> Result<(), crate::error::Refused> {
        let all = matches!(op.desk, Desk::Supervisor | Desk::Instructor);
        let ok = match cmd {
            SiteCommand::Tok(_) => all || op.desk == Desk::Tokamak,
            SiteCommand::Col(c) => all || op.desk == Desk::Collider || (op.desk == Desk::Experiments && c.is_experiment()),
            SiteCommand::Smr(_) => all || op.desk == Desk::Smr,
            SiteCommand::Util(c) => c.desk_ok(op.desk),
            SiteCommand::Rr(_) => all || op.desk == Desk::ResearchReactor,
            SiteCommand::Off(c) => {
                if matches!(c, OffCommand::FailPost(_)) {
                    op.role == Role::Instructor
                } else {
                    all || op.desk == Desk::Utilities
                }
            }
            SiteCommand::Chat { .. } | SiteCommand::PointCall(_) => true,
            SiteCommand::Announce(_) => op.desk == Desk::Supervisor || op.desk == Desk::Instructor || op.role.rank() >= Role::Supervisor.rank(),
            SiteCommand::SiteGridLoss | SiteCommand::SiteGridRestore => op.role == Role::Instructor,
        };
        if ok { Ok(()) } else { Err(format!("{} is not available at the {}", cmd.describe(), op.desk.label()).into()) }
    }

    /// Execute an operator command. Ok(message) on success, Err(reason) when refused.
    pub fn command(&mut self, cmd: SiteCommand, op: &Operator) -> Result<String, crate::error::Refused> {
        Self::permitted(op, &cmd)?;
        let t = self.t();
        match cmd {
            SiteCommand::Tok(c) => {
                self.tok.info.user.clone_from(&op.name);
                if !matches!(c, Command::Login(_)) {
                    self.tok.info.role = op.role;
                }
                self.tok.command(c)
            }
            SiteCommand::Col(c) => self.col.command(c, &op.name, op.role),
            SiteCommand::Smr(c) => {
                if let Some(p) = c.point_and_call() {
                    self.u.practice.consume(t, &op.name, &p);
                }
                self.smr.command(c, &op.name, op.role)
            }
            SiteCommand::PointCall(p) => {
                let p = p.trim().chars().take(120).collect::<String>();
                self.u.practice.point_call(t, &op.name, op.desk, &p);
                self.u.log.add(t, Severity::Info, "SHISA KANKO", format!("{} ({}): \"{p}, yoshi!\"", op.name, op.desk.short()));
                Ok(String::new())
            }
            SiteCommand::Util(c) => self.util_command(c, op),
            SiteCommand::Rr(c) => {
                if let Some(p) = c.point_and_call() {
                    self.u.practice.consume(t, &op.name, &p);
                }
                self.rr.command(c, &op.name, op.role)
            }
            SiteCommand::Off(c) => {
                if let OffCommand::Call(_, crate::offsite::CallKind::Notify(k)) = c
                    && k > self.u.ecc.declared
                {
                    return Err(format!("{} has not been declared", ecc::CLASSES[(k as usize).min(3)]).into());
                }
                let ines = self.off.ines_suggested(self.ines_plants(), &self.u.env);
                self.off.command(c, &op.name, t, ines)
            }
            SiteCommand::Chat { to, text, team } => {
                let text = text.trim().chars().take(400).collect::<String>();
                if text.is_empty() {
                    return Err("empty message".into());
                }
                self.comms.chat_serial += 1;
                self.comms.chat.push_back(ChatMsg {
                    id: self.comms.chat_serial,
                    t,
                    from: op.name.clone(),
                    desk: op.desk,
                    to,
                    text,
                    team,
                    from_team: op.team.clone(),
                });
                while self.comms.chat.len() > 500 {
                    self.comms.chat.pop_front();
                }
                Ok(String::new())
            }
            SiteCommand::Announce(text) => {
                let text = text.trim().chars().take(240).collect::<String>();
                if text.is_empty() {
                    return Err("empty announcement".into());
                }
                self.comms.pa_serial += 1;
                self.comms.pa.push_back(PaCall { id: self.comms.pa_serial, t, priority: Priority::High, text: text.clone() });
                while self.comms.pa.len() > 64 {
                    self.comms.pa.pop_front();
                }
                self.tok.log.add(t, Severity::Info, "SITE PA", format!("{} ({}): {text}", op.name, op.desk.short()));
                Ok("announcement queued".into())
            }
            SiteCommand::SiteGridLoss => {
                self.tok.inject_malfunction(crate::engine::safety::Malfunction::Grid);
                Ok("site 154 kV grid disconnected".into())
            }
            SiteCommand::SiteGridRestore => {
                self.tok.faults.remove(&crate::engine::safety::Malfunction::Grid);
                self.tok.elec.grid = true;
                Ok("site 154 kV grid restored".into())
            }
        }
    }
}
