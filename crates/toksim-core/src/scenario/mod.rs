//! Training exercises and scored challenge scenarios.
//!
//! A scenario is a prepared site (set up from a fresh plant by `setup`), an
//! optional sequence of guided steps, a list of scored objectives and a list of
//! failure conditions. The run state (`ScenarioRun`) lives in the `Site`, so it
//! is saved with the plant, mirrored to every multiplayer station and evaluated
//! once per simulated second by `Site::step`.
use serde::{Deserialize, Serialize};

use crate::collider::{BeamMode, ColCommand, ColMalfunction};
use crate::engine::info::Role;
use crate::engine::safety::{Malfunction, ProtFn};
use crate::engine::{Command, Engine, Phase};
use crate::plant::magnets::TfState;
use crate::site::{Desk, Operator, Site, SiteCommand};
use crate::smr::{ModeSwitch, RhrMode, Smr, SmrCommand, SmrMalfunction, TurbineState};

mod defs;
mod rr;
mod sbr;

/// Kind of training scenario.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// guided: steps with hints, scored lightly
    Training,
    /// unguided casualty, scored
    Challenge,
}

impl Kind {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Training => "TRAINING",
            Kind::Challenge => "CHALLENGE",
        }
    }
}

/// How an objective is weighted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjKind {
    /// met the first time the check is true (the check sees the elapsed time,
    /// so deadlines are part of the check)
    Achieve,
    /// lost the first time the check is true
    Avoid,
    /// judged once, when the run ends
    AtEnd,
}

/// A step of a scenario's expected response.
pub struct Step {
    /// Text.
    pub text: &'static str,
    /// Hint.
    pub hint: &'static str,
    /// When it was done, and by whom.
    pub done: fn(&Site) -> bool,
}

/// Something the trainee must achieve.
pub struct Objective {
    /// Text.
    pub text: &'static str,
    /// Points.
    pub points: u32,
    /// Kind.
    pub kind: ObjKind,
    /// Check.
    pub check: fn(&Site, f64) -> bool,
}

/// A condition that fails the scenario.
pub struct Failure {
    /// Text.
    pub text: &'static str,
    /// Cond.
    pub cond: fn(&Site) -> bool,
}

/// A scripted scenario event: (elapsed seconds, action).
pub type TimelineEvent = (f64, fn(&mut Site));

/// A training scenario: setup, expected steps, objectives and failure conditions.
pub struct ScenarioDef {
    /// Identifier.
    pub id: &'static str,
    /// Title.
    pub title: &'static str,
    /// Kind.
    pub kind: Kind,
    /// facility shown first and the desk recommended for single-player
    pub desk: Desk,
    /// 1 (easy) .. 5 (hard)
    pub difficulty: u8,
    /// Briefing for the trainee.
    pub brief: &'static str,
    /// seconds of plant time before the run ends on its own
    pub time_limit: f64,
    /// Sets the site up for the scenario.
    pub setup: fn(&mut Site),
    /// Steps.
    pub steps: &'static [Step],
    /// Objectives.
    pub objectives: &'static [Objective],
    /// Failure conditions.
    pub failures: &'static [Failure],
    /// scripted events: (elapsed seconds, action)
    pub timeline: &'static [TimelineEvent],
}

/// Progress on one objective.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ObjState {
    /// time (elapsed) the objective was met
    pub met: Option<f64>,
    /// time (elapsed) an Avoid objective was violated
    pub violated: Option<f64>,
}

/// A scenario in progress, with its events and score.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ScenarioRun {
    /// Identifier.
    pub id: String,
    /// site time when the run started
    pub t0: f64,
    /// index of the current guided step (== steps.len() once all are done)
    pub step: usize,
    /// Step times.
    pub step_times: Vec<f64>,
    /// Obj.
    pub obj: Vec<ObjState>,
    /// Whether it has failed.
    pub failed: Option<(f64, String)>,
    /// elapsed time at which the run ended
    pub finished: Option<f64>,
    /// progress messages (elapsed, text) for the instructor panel and the log
    pub events: Vec<(f64, String)>,
    /// Last eval.
    pub last_eval: f64,
    /// ended by the trainee before the time limit
    #[serde(default)]
    pub abandoned: bool,
    /// timeline events already fired
    #[serde(default)]
    pub fired: usize,
}

/// A scenario's score.
#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    /// Points.
    pub points: u32,
    /// Maximum.
    pub max: u32,
    /// Grade.
    pub grade: char,
}

impl ScenarioRun {
    /// Create a new scenario run.
    pub fn new(def: &ScenarioDef, t0: f64) -> Self {
        Self { id: def.id.into(), t0, obj: vec![ObjState::default(); def.objectives.len()], last_eval: -1.0, ..Default::default() }
    }

    /// Def.
    pub fn def(&self) -> Option<&'static ScenarioDef> {
        find(&self.id)
    }

    /// Elapsed.
    pub fn elapsed(&self, t: f64) -> f64 {
        self.finished.unwrap_or(t - self.t0)
    }

    /// Whether finished.
    pub fn is_finished(&self) -> bool {
        self.finished.is_some()
    }

    /// Evaluate steps, objectives and failures (called once per simulated second).
    pub fn update(&mut self, site: &Site) {
        let Some(def) = self.def() else { return };
        if self.finished.is_some() {
            return;
        }
        let e = site.t() - self.t0;
        self.last_eval = e;
        if self.obj.len() != def.objectives.len() {
            self.obj.resize(def.objectives.len(), ObjState::default());
        }
        // guided steps, in order (several may complete in the same second)
        while self.step < def.steps.len() && (def.steps[self.step].done)(site) {
            self.step_times.push(e);
            self.events.push((e, format!("step {} complete: {}", self.step + 1, def.steps[self.step].text)));
            self.step += 1;
        }
        for (o, st) in def.objectives.iter().zip(self.obj.iter_mut()) {
            match o.kind {
                ObjKind::Achieve if st.met.is_none() && (o.check)(site, e) => {
                    st.met = Some(e);
                    self.events.push((e, format!("objective met: {}", o.text)));
                }
                ObjKind::Avoid if st.violated.is_none() && (o.check)(site, e) => {
                    st.violated = Some(e);
                    self.events.push((e, format!("objective lost: {}", o.text)));
                }
                _ => {}
            }
        }
        for f in def.failures {
            if (f.cond)(site) {
                self.failed = Some((e, f.text.into()));
                self.events.push((e, format!("SCENARIO FAILED: {}", f.text)));
                self.finish(site, e);
                return;
            }
        }
        let steps_done = self.step >= def.steps.len();
        let achieved = def.objectives.iter().zip(&self.obj).all(|(o, st)| o.kind != ObjKind::Achieve || st.met.is_some());
        let has_end = def.objectives.iter().any(|o| o.kind == ObjKind::AtEnd);
        if e >= def.time_limit {
            self.events.push((e, "time limit reached".into()));
            self.finish(site, e);
        } else if steps_done && achieved && !has_end && !def.steps.is_empty() {
            self.events.push((e, "all steps and objectives complete".into()));
            self.finish(site, e);
        }
    }

    /// End the run now (time limit, completion or the trainee's request).
    pub fn finish(&mut self, site: &Site, e: f64) {
        if self.finished.is_some() {
            return;
        }
        if let Some(def) = self.def() {
            for (o, st) in def.objectives.iter().zip(self.obj.iter_mut()) {
                if o.kind == ObjKind::AtEnd && self.failed.is_none() && (o.check)(site, e) {
                    st.met = Some(e);
                }
            }
        }
        self.finished = Some(e);
        let s = self.score();
        self.events.push((e, format!("run ended: {} / {} points, grade {}", s.points, s.max, s.grade)));
    }

    /// Abandon.
    pub fn abandon(&mut self, site: &Site) {
        let e = site.t() - self.t0;
        self.abandoned = true;
        self.events.push((e, "run ended by the trainee".into()));
        self.finish(site, e);
    }

    /// Whether objective is healthy.
    pub fn objective_ok(&self, i: usize) -> Option<bool> {
        let def = self.def()?;
        let (o, st) = (def.objectives.get(i)?, self.obj.get(i)?);
        match o.kind {
            ObjKind::Achieve => Some(st.met.is_some()).filter(|m| *m || self.finished.is_some()),
            ObjKind::Avoid => {
                if st.violated.is_some() {
                    Some(false)
                } else if self.finished.is_some() {
                    Some(self.failed.is_none())
                } else {
                    None
                }
            }
            ObjKind::AtEnd => self.finished.map(|_| st.met.is_some()),
        }
    }

    /// Score.
    pub fn score(&self) -> Score {
        let Some(def) = self.def() else { return Score { points: 0, max: 0, grade: '-' } };
        let max: u32 = def.objectives.iter().map(|o| o.points).sum();
        let mut points = 0;
        for (i, o) in def.objectives.iter().enumerate() {
            let ok = match o.kind {
                ObjKind::Achieve | ObjKind::AtEnd => self.obj[i].met.is_some(),
                // an avoid objective is only earned by finishing without failing
                ObjKind::Avoid => self.obj[i].violated.is_none() && self.finished.is_some() && self.failed.is_none(),
            };
            if ok {
                points += o.points;
            }
        }
        let pct = if max > 0 { f64::from(points) / f64::from(max) } else { 0.0 };
        let grade = if self.failed.is_some() {
            'F'
        } else if pct >= 0.9 {
            'A'
        } else if pct >= 0.75 {
            'B'
        } else if pct >= 0.6 {
            'C'
        } else if pct >= 0.4 {
            'D'
        } else {
            'F'
        };
        Score { points, max, grade }
    }
}

static ALL: std::sync::LazyLock<Vec<&'static ScenarioDef>> = std::sync::LazyLock::new(|| {
    defs::SCENARIOS.iter().take(2).chain(sbr::SCENARIOS.iter()).chain(rr::SCENARIOS.iter()).chain(defs::SCENARIOS.iter().skip(2)).collect()
});

/// Every scenario, in menu order.
pub fn scenarios() -> &'static [&'static ScenarioDef] {
    &ALL
}

/// Look up a scenario by id.
pub fn find(id: &str) -> Option<&'static ScenarioDef> {
    ALL.iter().copied().find(|s| s.id == id)
}

/// The tokamak configuration scenario sites are built from.
pub const SCENARIO_TOKAMAK: &str = "large-sc-tokamak";

/// Build the prepared site for a scenario: a fresh plant, set up and stepped
/// to the start condition. Takes a second or two for the longer setups.
pub fn start(id: &str, seed: u64) -> Result<Site, crate::error::ScenarioError> {
    let def = find(id).ok_or_else(|| crate::error::ScenarioError::Unknown(id.to_string()))?;
    let cfg = crate::config::resolve(SCENARIO_TOKAMAK)?;
    let tok = Engine::new(cfg, seed, false);
    let mut site = Site::new(tok, seed);
    (def.setup)(&mut site);
    // the instructor actions used by the setup are not the trainee's
    site.tok.info.role = Role::Operator;
    site.scenario = Some(ScenarioRun::new(def, site.t()));
    site.tok.log.add(site.t(), crate::Severity::Info, "SCENARIO", format!("{} started: {}", def.kind.label(), def.title));
    Ok(site)
}

// ======================================================================== setup helpers

pub(super) fn instructor() -> Operator {
    Operator { name: "instructor".into(), role: Role::Instructor, desk: Desk::Instructor, team: String::new() }
}

pub(super) fn cmd(s: &mut Site, c: SiteCommand) {
    if let Err(e) = s.command(c.clone(), &instructor()) {
        s.tok.log.add(s.t(), crate::Severity::Warn, "SCENARIO", format!("setup: {} refused: {e}", c.describe()));
    }
}

/// Run the site until `cond` holds (or `max` seconds pass).
pub(super) fn run_until(s: &mut Site, max: f64, cond: impl Fn(&Site) -> bool) {
    let t0 = s.t();
    while s.t() - t0 < max && !cond(s) {
        s.advance(1.0);
    }
}

pub(super) fn col_mode_at_least(s: &Site, m: BeamMode) -> bool {
    use BeamMode::{Adjust, FlatTop, Injection, PrepareRamp, Ramp, Squeeze, StableBeams};
    let order = [Injection, PrepareRamp, Ramp, FlatTop, Squeeze, Adjust, StableBeams];
    let rank = |x: BeamMode| order.iter().position(|o| *o == x);
    match (rank(s.col.mode), rank(m)) {
        (Some(a), Some(b)) => a >= b,
        _ => false,
    }
}

/// Collider through a complete fill sequence to STABLE BEAMS.
pub(super) fn col_to_stable(s: &mut Site) {
    cmd(s, SiteCommand::Col(ColCommand::Inject));
    run_until(s, 900.0, |s| s.col.mode == BeamMode::PrepareRamp);
    cmd(s, SiteCommand::Col(ColCommand::StartRamp));
    run_until(s, 1200.0, |s| s.col.mode == BeamMode::FlatTop);
    cmd(s, SiteCommand::Col(ColCommand::StartSqueeze));
    run_until(s, 1200.0, |s| s.col.mode == BeamMode::Adjust);
    s.advance(70.0);
    cmd(s, SiteCommand::Col(ColCommand::DeclareStableBeams));
    s.advance(30.0);
}

/// Tokamak through TF energisation to a plasma at flat-top.
pub(super) fn tok_to_flattop(s: &mut Site) {
    cmd(s, SiteCommand::Tok(Command::TfEnergise));
    run_until(s, 300.0, |s| s.tok.mag.tf_state == TfState::AtField);
    cmd(s, SiteCommand::Tok(Command::StartPulse));
    run_until(s, 300.0, |s| s.tok.phase == Phase::FlatTop && s.tok.phase_t > 5.0);
}

pub(super) fn smr_hot_standby(s: &mut Site) {
    s.smr = Smr::hot_standby(0x5312 ^ s.tok.plant_time as u64);
    s.smr.plant_time = s.tok.plant_time;
    s.smr.t = s.tok.t;
}

pub(super) fn no_setup(_: &mut Site) {}

// ======================================================================== conditions

pub(super) fn tok_pulsed(s: &Site) -> bool {
    !s.tok.pulses.is_empty()
}

pub(super) fn tok_stopping(s: &Site) -> bool {
    matches!(s.tok.phase, Phase::RampDown | Phase::Termination | Phase::Dwell) || (tok_pulsed(s) && s.tok.phase == Phase::Idle)
}

pub(super) fn smr_level_band(s: &Site, lo: f64, hi: f64) -> bool {
    (lo..=hi).contains(&s.smr.level)
}

pub(super) fn tok_pulsed_or_running(s: &Site) -> bool {
    tok_pulsed(s) || s.tok.phase != Phase::Idle
}

/// A sample has been taken at a fence monitor that is (now) downwind of the tritium stack.
pub(super) fn downwind_sampled(s: &Site) -> bool {
    let k = s.u.env.downwind_monitor(crate::site::env::SourceId::TritiumStack);
    let near = |m: usize| m < 12 && ((m as i64 - k as i64).rem_euclid(12) <= 1 || (k as i64 - m as i64).rem_euclid(12) <= 1);
    s.u.env.samples.iter().any(|x| near(x.monitor) && s.t() - x.taken < 3600.0)
}

pub(super) fn smr_core_damaged(s: &Site) -> bool {
    s.smr.sa.core_damage > 0.05
}
