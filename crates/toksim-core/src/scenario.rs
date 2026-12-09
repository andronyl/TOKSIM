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
use crate::smr::{RodMode, Smr, SmrCommand, SmrMalfunction, TurbineState, ValveMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// guided: steps with hints, scored lightly
    Training,
    /// unguided casualty, scored
    Challenge,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Training => "TRAINING",
            Kind::Challenge => "CHALLENGE",
        }
    }
}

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

pub struct Step {
    pub text: &'static str,
    pub hint: &'static str,
    pub done: fn(&Site) -> bool,
}

pub struct Objective {
    pub text: &'static str,
    pub points: u32,
    pub kind: ObjKind,
    pub check: fn(&Site, f64) -> bool,
}

pub struct Failure {
    pub text: &'static str,
    pub cond: fn(&Site) -> bool,
}

/// A scripted scenario event: (elapsed seconds, action).
pub type TimelineEvent = (f64, fn(&mut Site));

pub struct ScenarioDef {
    pub id: &'static str,
    pub title: &'static str,
    pub kind: Kind,
    /// facility shown first and the desk recommended for single-player
    pub desk: Desk,
    /// 1 (easy) .. 5 (hard)
    pub difficulty: u8,
    pub brief: &'static str,
    /// seconds of plant time before the run ends on its own
    pub time_limit: f64,
    pub setup: fn(&mut Site),
    pub steps: &'static [Step],
    pub objectives: &'static [Objective],
    pub failures: &'static [Failure],
    /// scripted events: (elapsed seconds, action)
    pub timeline: &'static [TimelineEvent],
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ObjState {
    /// time (elapsed) the objective was met
    pub met: Option<f64>,
    /// time (elapsed) an Avoid objective was violated
    pub violated: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ScenarioRun {
    pub id: String,
    /// site time when the run started
    pub t0: f64,
    /// index of the current guided step (== steps.len() once all are done)
    pub step: usize,
    pub step_times: Vec<f64>,
    pub obj: Vec<ObjState>,
    pub failed: Option<(f64, String)>,
    /// elapsed time at which the run ended
    pub finished: Option<f64>,
    /// progress messages (elapsed, text) for the instructor panel and the log
    pub events: Vec<(f64, String)>,
    pub last_eval: f64,
    /// ended by the trainee before the time limit
    #[serde(default)]
    pub abandoned: bool,
    /// timeline events already fired
    #[serde(default)]
    pub fired: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    pub points: u32,
    pub max: u32,
    pub grade: char,
}

impl ScenarioRun {
    pub fn new(def: &ScenarioDef, t0: f64) -> Self {
        Self { id: def.id.into(), t0, obj: vec![ObjState::default(); def.objectives.len()], last_eval: -1.0, ..Default::default() }
    }

    pub fn def(&self) -> Option<&'static ScenarioDef> {
        find(&self.id)
    }

    pub fn elapsed(&self, t: f64) -> f64 {
        self.finished.unwrap_or(t - self.t0)
    }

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

    pub fn abandon(&mut self, site: &Site) {
        let e = site.t() - self.t0;
        self.abandoned = true;
        self.events.push((e, "run ended by the trainee".into()));
        self.finish(site, e);
    }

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
        let pct = if max > 0 { points as f64 / max as f64 } else { 0.0 };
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

pub fn scenarios() -> &'static [ScenarioDef] {
    SCENARIOS
}

pub fn find(id: &str) -> Option<&'static ScenarioDef> {
    SCENARIOS.iter().find(|s| s.id == id)
}

/// The tokamak configuration scenario sites are built from.
pub const SCENARIO_TOKAMAK: &str = "large-sc-tokamak";

/// Build the prepared site for a scenario: a fresh plant, set up and stepped
/// to the start condition. Takes a second or two for the longer setups.
pub fn start(id: &str, seed: u64) -> Result<Site, String> {
    let def = find(id).ok_or_else(|| format!("no scenario {id}"))?;
    let cfg = crate::config::resolve(SCENARIO_TOKAMAK).map_err(|e| e.to_string())?;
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

fn instructor() -> Operator {
    Operator { name: "instructor".into(), role: Role::Instructor, desk: Desk::Instructor, team: String::new() }
}

fn cmd(s: &mut Site, c: SiteCommand) {
    if let Err(e) = s.command(c.clone(), &instructor()) {
        s.tok.log.add(s.t(), crate::Severity::Warn, "SCENARIO", format!("setup: {} refused: {e}", c.describe()));
    }
}

/// Run the site until `cond` holds (or `max` seconds pass).
fn run_until(s: &mut Site, max: f64, cond: impl Fn(&Site) -> bool) {
    let t0 = s.t();
    while s.t() - t0 < max && !cond(s) {
        s.advance(1.0);
    }
}

fn col_mode_at_least(s: &Site, m: BeamMode) -> bool {
    use BeamMode::*;
    let order = [Injection, PrepareRamp, Ramp, FlatTop, Squeeze, Adjust, StableBeams];
    let rank = |x: BeamMode| order.iter().position(|o| *o == x);
    match (rank(s.col.mode), rank(m)) {
        (Some(a), Some(b)) => a >= b,
        _ => false,
    }
}

/// Collider through a complete fill sequence to STABLE BEAMS.
fn col_to_stable(s: &mut Site) {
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
fn tok_to_flattop(s: &mut Site) {
    cmd(s, SiteCommand::Tok(Command::TfEnergise));
    run_until(s, 300.0, |s| s.tok.mag.tf_state == TfState::AtField);
    cmd(s, SiteCommand::Tok(Command::StartPulse));
    run_until(s, 300.0, |s| s.tok.phase == Phase::FlatTop && s.tok.phase_t > 5.0);
}

fn smr_hot_standby(s: &mut Site) {
    s.smr = Smr::hot_standby(0x5312 ^ s.tok.plant_time as u64);
    s.smr.plant_time = s.tok.plant_time;
    s.smr.t = s.tok.t;
}

fn no_setup(_: &mut Site) {}

// ======================================================================== conditions

fn tok_pulsed(s: &Site) -> bool {
    !s.tok.pulses.is_empty()
}

fn tok_stopping(s: &Site) -> bool {
    matches!(s.tok.phase, Phase::RampDown | Phase::Termination | Phase::Dwell) || (tok_pulsed(s) && s.tok.phase == Phase::Idle)
}

fn smr_level_band(s: &Site, lo: f64, hi: f64) -> bool {
    s.smr.v.sg_level.iter().all(|l| *l >= lo && *l <= hi)
}

fn tok_pulsed_or_running(s: &Site) -> bool {
    tok_pulsed(s) || s.tok.phase != Phase::Idle
}

/// A sample has been taken at a fence monitor that is (now) downwind of the tritium stack.
fn downwind_sampled(s: &Site) -> bool {
    let k = s.u.env.downwind_monitor(crate::site::env::SourceId::TritiumStack);
    let near = |m: usize| m < 12 && ((m as i64 - k as i64).rem_euclid(12) <= 1 || (k as i64 - m as i64).rem_euclid(12) <= 1);
    s.u.env.samples.iter().any(|x| near(x.monitor) && s.t() - x.taken < 3600.0)
}

fn smr_core_damaged(s: &Site) -> bool {
    s.smr.core_damage > 0.05
}

// ======================================================================== the scenarios

static SCENARIOS: &[ScenarioDef] = &[
    // ------------------------------------------------------------------ training
    ScenarioDef {
        id: "T1-LSC-PULSE",
        title: "LSC-1: first pulse",
        kind: Kind::Training,
        desk: Desk::Tokamak,
        difficulty: 1,
        brief: "The LSC tokamak is cold and idle, TF coils de-energised. Take it through one complete pulse: \
energise the toroidal field, start a pulse from the sequencer, hold flat-top for a minute, stop it cleanly and \
leave the machine in dwell. Watch plasma current, density and the protection panel while you do it.",
        time_limit: 1800.0,
        setup: no_setup,
        steps: &[
            Step {
                text: "Energise the TF coils",
                hint: "TOKAMAK > Magnets: ENERGISE TF. The field ramps for about half a minute.",
                done: |s| matches!(s.tok.mag.tf_state, TfState::RampingUp | TfState::AtField),
            },
            Step { text: "Wait for the TF coils to reach full field", hint: "The magnet panel shows AT FIELD when the ramp is complete.", done: |s| s.tok.mag.tf_state == TfState::AtField },
            Step {
                text: "Start a pulse",
                hint: "TOKAMAK > Sequencer: START PULSE. The pre-pulse check must be all green.",
                done: |s| s.tok.phase != Phase::Idle || tok_pulsed(s),
            },
            Step { text: "Hold flat-top for 60 s", hint: "Watch Ip, ne and the radiated fraction. Do not touch the gains.", done: |s| s.tok.phase == Phase::FlatTop && s.tok.phase_t > 60.0 },
            Step { text: "Stop the pulse (SOFT STOP)", hint: "Sequencer: SOFT STOP ramps the current down under control.", done: tok_stopping },
            Step { text: "Pulse complete: machine in dwell", hint: "The pulse is archived and the sequencer goes to DWELL.", done: |s| tok_pulsed(s) && matches!(s.tok.phase, Phase::Dwell | Phase::Idle) },
        ],
        objectives: &[
            Objective { text: "Reach flat-top within 10 minutes", points: 30, kind: ObjKind::Achieve, check: |s, e| e < 600.0 && s.tok.phase == Phase::FlatTop },
            Objective { text: "Complete a pulse", points: 30, kind: ObjKind::Achieve, check: |s, _| tok_pulsed(s) },
            Objective { text: "No disruption", points: 40, kind: ObjKind::Avoid, check: |s, _| s.tok.health.disruptions > 0 },
        ],
        timeline: &[],
        failures: &[Failure { text: "TF coil quench", cond: |s| matches!(s.tok.mag.tf_state, TfState::FastDischarge | TfState::QuenchRecovery) }],
    },
    ScenarioDef {
        id: "T2-HCR-FILL",
        title: "HCR-18: a physics fill",
        kind: Kind::Training,
        desk: Desk::Collider,
        difficulty: 2,
        brief: "The collider is cold, at injection field, with no beam. Run one physics fill: inject both beams, ramp \
to collision energy, squeeze, declare STABLE BEAMS once the experiments are ready, deliver 5 pb-1 to GPD-A and \
dump the beam. The experiment shifters are on automatic; at the Supervisor desk you can also run them yourself.",
        time_limit: 4.0 * 3600.0,
        setup: no_setup,
        steps: &[
            Step { text: "Start injection", hint: "COLLIDER > Sequence: START INJECTION. Both beams fill bunch train by bunch train.", done: |s| col_mode_at_least(s, BeamMode::Injection) },
            Step { text: "Wait for PREPARE RAMP", hint: "Injection ends by itself when both rings are full.", done: |s| col_mode_at_least(s, BeamMode::PrepareRamp) },
            Step { text: "Start the energy ramp", hint: "Sequence: START RAMP. Watch the beam loss monitors and the sector temperatures.", done: |s| col_mode_at_least(s, BeamMode::Ramp) },
            Step { text: "At flat top, start the squeeze", hint: "Sequence: START SQUEEZE reduces beta* at the interaction points.", done: |s| col_mode_at_least(s, BeamMode::Squeeze) },
            Step {
                text: "Declare STABLE BEAMS",
                hint: "When the mode reads ADJUST and the experiments hand-shake, DECLARE STABLE BEAMS (supervisor).",
                done: |s| s.col.mode == BeamMode::StableBeams,
            },
            Step { text: "Deliver 5 pb-1 to GPD-A", hint: "Luminosity levels itself; this takes about half an hour of plant time.", done: |s| s.col.exps[0].delivered >= 5.0 },
            Step { text: "Dump the beam at the end of the fill", hint: "Sequence: DUMP. Both beams go to the dump block.", done: |s| s.col.exps[0].delivered >= 5.0 && !s.col.beam_present() },
        ],
        objectives: &[
            Objective { text: "STABLE BEAMS within 75 minutes", points: 30, kind: ObjKind::Achieve, check: |s, e| e < 4500.0 && s.col.mode == BeamMode::StableBeams },
            Objective { text: "Deliver 5 pb-1 to GPD-A", points: 30, kind: ObjKind::Achieve, check: |s, _| s.col.exps[0].delivered >= 5.0 },
            Objective { text: "No magnet quench", points: 20, kind: ObjKind::Avoid, check: |s, _| s.col.v.sectors_quench > 0 },
            Objective { text: "No beam lost before the target", points: 20, kind: ObjKind::Avoid, check: |s, _| s.col.dumps > 0 && s.col.exps[0].delivered < 5.0 },
        ],
        timeline: &[],
        failures: &[Failure { text: "superconducting magnet damaged", cond: |s| s.col.v.sectors_damaged > 0 }],
    },
    ScenarioDef {
        id: "T3-SMR-TRIP",
        title: "SMR-1: reactor trip response",
        kind: Kind::Training,
        desk: Desk::Smr,
        difficulty: 2,
        brief: "SMR-1 is at full power. Both main feedwater pumps are about to trip. Carry out the immediate actions of \
SMR-EOP-0: make sure the reactor and the turbine are tripped, that auxiliary feedwater is running, deal with the \
annunciator, then stabilise the plant at no-load temperature with steam generator levels in band.",
        time_limit: 1800.0,
        setup: |s| {
            s.advance(20.0);
            cmd(s, SiteCommand::Smr(SmrCommand::Inject(SmrMalfunction::LossOfFeed)));
        },
        steps: &[
            Step { text: "Trip the reactor (or confirm the automatic trip)", hint: "SMR > Reactor: REACTOR TRIP. Rods in, flux falling.", done: |s| s.smr.tripped },
            Step { text: "Verify the turbine has tripped", hint: "SMR > Secondary: turbine TRIPPED, generator breaker open.", done: |s| s.smr.turbine == TurbineState::Tripped },
            Step {
                text: "Confirm auxiliary feedwater is running",
                hint: "The motor-driven AFW pump starts on the trip. If the turbine-driven pump trips on overspeed, reset it.",
                done: |s| (s.smr.afw_md || s.smr.afw_td) && s.smr.sg.iter().any(|g| g.w_afw > 0.5),
            },
            Step {
                text: "Acknowledge the annunciator and silence the bell",
                hint: "Annunciator panel: ACK (or SILENCE first). Read the first-out window before you reset it.",
                done: |s| !s.smr.ann.bell,
            },
            Step {
                text: "Stabilise at no-load: Tavg 287-296 C, both SG levels 30-70 %",
                hint: "Steam dumps hold Tavg; AFW in auto holds level. Throttle AFW if a level is rising fast.",
                done: |s| (287.0..=296.0).contains(&s.smr.v.t_avg) && smr_level_band(s, 0.30, 0.70),
            },
        ],
        objectives: &[
            Objective { text: "Reactor shut down within 2 minutes", points: 30, kind: ObjKind::Achieve, check: |s, e| e < 120.0 && s.smr.tripped },
            Objective { text: "No safety injection", points: 25, kind: ObjKind::Avoid, check: |s, _| s.smr.si },
            Objective { text: "Steam generators never below 10 %", points: 25, kind: ObjKind::Avoid, check: |s, _| s.smr.v.sg_level.iter().any(|l| *l < 0.10) },
            Objective { text: "Pressuriser never solid", points: 20, kind: ObjKind::Avoid, check: |s, _| s.smr.v.pzr_level > 0.95 },
        ],
        timeline: &[],
        failures: &[Failure { text: "fuel damage", cond: smr_core_damaged }],
    },
    ScenarioDef {
        id: "T4-SMR-STARTUP",
        title: "SMR-1: start-up from hot standby",
        kind: Kind::Training,
        desk: Desk::Smr,
        difficulty: 3,
        brief: "SMR-1 is in hot standby after a short outage: all rods in, 15.5 MPa, 291 C, boron set for criticality \
at about 60 % control-bank withdrawal, no xenon. Follow SMR-NOP-1: withdraw the shutdown banks, approach \
criticality on the control bank in small steps, raise power, put the turbine-generator on line and load to 50 %. \
Watch the startup rate: above 1 decade per minute, stop and wait.",
        time_limit: 3.0 * 3600.0,
        setup: smr_hot_standby,
        steps: &[
            Step { text: "Withdraw the shutdown banks", hint: "SMR > Reactor: SHUTDOWN BANKS OUT (supervisor permission).", done: |s| s.smr.rods_sb > 0.99 },
            Step {
                text: "Approach criticality on the control bank",
                hint: "Rods MANUAL. Withdraw to about 55 %, then in steps of a few percent, waiting a minute each time. Critical when SUR stays above 0.",
                done: |s| s.smr.rods_sb > 0.99 && s.smr.v.sur > 0.2 && !s.smr.tripped,
            },
            Step { text: "Raise power to 2-3 %", hint: "Hold a startup rate of about 0.5 dpm until the power range reads 2 %.", done: |s| s.smr.v.n > 0.02 },
            Step { text: "Latch the turbine", hint: "SMR > Secondary: LATCH TURBINE (supervisor). The turbine rolls on steam.", done: |s| s.smr.turbine != TurbineState::Tripped },
            Step { text: "Synchronise the generator", hint: "The generator breaker closes once the turbine is at speed and the grid is available.", done: |s| s.smr.turbine == TurbineState::Online },
            Step { text: "Load to 10 MWe", hint: "Raise the load set point; follow with rods to hold Tavg on Tref.", done: |s| s.smr.v.p_e >= 10.0 },
            Step {
                text: "Start a main feed pump; SG level control in AUTO",
                hint: "Secondary: start MFW pump A, put both feed regulating valves in AUTO.",
                done: |s| s.smr.mfw.iter().any(|m| *m) && s.smr.sg.iter().all(|g| g.fw_auto),
            },
            Step { text: "Load to 24 MWe (50 %)", hint: "You may need to dilute as the power defect builds up (CVCS: DILUTE).", done: |s| s.smr.v.p_e >= 24.0 },
            Step { text: "Control rods to AUTO", hint: "Reactor: rods AUTO once Tavg is within 1.5 C of Tref.", done: |s| s.smr.rod_mode == RodMode::Auto },
        ],
        objectives: &[
            Objective { text: "Critical within 45 minutes", points: 20, kind: ObjKind::Achieve, check: |s, e| e < 2700.0 && s.smr.v.sur > 0.2 && s.smr.rods_sb > 0.99 },
            Objective { text: "50 % power reached", points: 30, kind: ObjKind::Achieve, check: |s, _| s.smr.v.p_e >= 24.0 },
            Objective { text: "No reactor trip", points: 25, kind: ObjKind::Avoid, check: |s, _| s.smr.tripped },
            Objective { text: "Startup rate never above 1.5 dpm", points: 15, kind: ObjKind::Avoid, check: |s, _| s.smr.v.sur > 1.5 },
            Objective { text: "SG levels kept within 20-80 %", points: 10, kind: ObjKind::Avoid, check: |s, _| !smr_level_band(s, 0.20, 0.80) },
        ],
        timeline: &[],
        failures: &[Failure { text: "fuel damage", cond: smr_core_damaged }],
    },
    // ------------------------------------------------------------------ challenges
    ScenarioDef {
        id: "C1-SMR-PORV",
        title: "SMR-1: stuck open",
        kind: Kind::Challenge,
        desk: Desk::Smr,
        difficulty: 3,
        brief: "SMR-1 at full power. A turbine trip a moment ago lifted the pressuriser PORV. The control-room light \
says the PORV has been told to close. Find out what the plant is really doing and keep the core covered.",
        time_limit: 3600.0,
        setup: |s| {
            s.advance(10.0);
            cmd(s, SiteCommand::Smr(SmrCommand::Inject(SmrMalfunction::PorvStuck)));
            cmd(s, SiteCommand::Smr(SmrCommand::TurbineTrip));
            cmd(s, SiteCommand::Smr(SmrCommand::Porv(ValveMode::Open)));
            s.advance(3.0);
            cmd(s, SiteCommand::Smr(SmrCommand::Porv(ValveMode::Auto)));
        },
        steps: &[],
        objectives: &[
            Objective { text: "PORV block valve closed within 15 minutes", points: 30, kind: ObjKind::Achieve, check: |s, e| e < 900.0 && !s.smr.porv_block },
            Objective { text: "No core uncovery", points: 30, kind: ObjKind::Avoid, check: |s, _| s.smr.uncovered > 0.01 },
            Objective { text: "No fuel damage", points: 20, kind: ObjKind::Avoid, check: |s, _| s.smr.core_damage > 0.0 },
            Objective { text: "RCS subcooled by 15 C or more at the end", points: 20, kind: ObjKind::AtEnd, check: |s, _| s.smr.v.subcool >= 15.0 },
        ],
        timeline: &[],
        failures: &[Failure { text: "fuel damage beyond 5 %", cond: smr_core_damaged }],
    },
    ScenarioDef {
        id: "C2-SMR-SBO",
        title: "SMR-1: station blackout",
        kind: Kind::Challenge,
        desk: Desk::Smr,
        difficulty: 5,
        brief: "Off-site power to SMR-1 is lost and the emergency diesel will not start. The turbine-driven AFW pump is \
your only heat sink and it is known to trip on overspeed. Batteries are finite and RCP seals will start to leak. \
Keep the core covered for three hours.",
        time_limit: 3.0 * 3600.0,
        setup: |s| {
            s.advance(10.0);
            s.smr.tdafw_trip = true;
            cmd(s, SiteCommand::Smr(SmrCommand::Inject(SmrMalfunction::Sbo)));
        },
        steps: &[],
        objectives: &[
            Objective { text: "Heat sink restored (TDAFW running) within 20 minutes", points: 25, kind: ObjKind::Achieve, check: |s, e| e < 1200.0 && s.smr.afw_td },
            Objective { text: "Steam generators never dry", points: 20, kind: ObjKind::Avoid, check: |s, _| s.smr.v.sg_level.iter().all(|l| *l < 0.03) },
            Objective { text: "No core uncovery", points: 35, kind: ObjKind::Avoid, check: |s, _| s.smr.uncovered > 0.01 },
            Objective { text: "Core exit below 350 C at the end", points: 20, kind: ObjKind::AtEnd, check: |s, _| s.smr.v.t_cet < 350.0 },
        ],
        timeline: &[],
        failures: &[Failure { text: "fuel damage beyond 5 %", cond: smr_core_damaged }],
    },
    ScenarioDef {
        id: "C3-SMR-SGTR",
        title: "SMR-1: steam generator tube rupture",
        kind: Kind::Challenge,
        desk: Desk::Smr,
        difficulty: 4,
        brief: "SMR-1 at full power. Air ejector radiation is rising and charging flow does not add up. Identify the \
ruptured steam generator, isolate it, and stop the primary-to-secondary leak before the affected generator fills \
and lifts its safety valves. Off-site dose is being counted.",
        time_limit: 3600.0,
        setup: |s| {
            s.advance(10.0);
            cmd(s, SiteCommand::Smr(SmrCommand::Inject(SmrMalfunction::Sgtr)));
        },
        steps: &[],
        objectives: &[
            Objective { text: "SG A isolated within 20 minutes (MSIV and AFW A closed)", points: 30, kind: ObjKind::Achieve, check: |s, e| e < 1200.0 && !s.smr.sg[0].msiv && s.smr.sg[0].w_afw < 0.1 },
            Objective { text: "Leak stopped (below 1 kg/s) within an hour", points: 30, kind: ObjKind::Achieve, check: |s, e| e > 120.0 && s.smr.w_sgtr < 1.0 },
            Objective { text: "SG A safety valves never lift", points: 25, kind: ObjKind::Avoid, check: |s, _| s.smr.sg[0].safety_open },
            Objective { text: "Off-site dose below 0.1 mSv", points: 15, kind: ObjKind::Avoid, check: |s, _| s.boundary_dose() > 0.1 },
        ],
        timeline: &[],
        failures: &[Failure { text: "fuel damage beyond 5 %", cond: smr_core_damaged }],
    },
    ScenarioDef {
        id: "C4-HCR-QUENCH",
        title: "HCR-18: quench recovery",
        kind: Kind::Challenge,
        desk: Desk::Collider,
        difficulty: 3,
        brief: "HCR-18 is in STABLE BEAMS. A training quench is coming. Protect the machine, recover the sector and get \
back to STABLE BEAMS within six hours without damaging a magnet or tripping the oxygen-deficiency alarm.",
        time_limit: 6.0 * 3600.0,
        setup: |s| {
            col_to_stable(s);
            cmd(s, SiteCommand::Col(ColCommand::Inject_(ColMalfunction::TrainingQuench)));
        },
        steps: &[],
        objectives: &[
            Objective { text: "Back in STABLE BEAMS after the quench", points: 50, kind: ObjKind::Achieve, check: |s, e| e > 60.0 && s.col.dumps > 0 && s.col.mode == BeamMode::StableBeams },
            Objective { text: "No magnet damage", points: 30, kind: ObjKind::Avoid, check: |s, _| s.col.v.sectors_damaged > 0 },
            Objective { text: "No oxygen-deficiency alarm", points: 20, kind: ObjKind::Avoid, check: |s, _| s.col.v.o2_min < 19.5 },
        ],
        timeline: &[],
        failures: &[Failure { text: "uncontrolled beam loss", cond: |s| s.col.uncontrolled_losses > 0 }],
    },
    ScenarioDef {
        id: "C5-HCR-ACCESS",
        title: "HCR-18: access violation",
        kind: Kind::Challenge,
        desk: Desk::Collider,
        difficulty: 2,
        brief: "STABLE BEAMS. Someone has just forced a door into the tunnel. The interlock should dump the beam. \
Make sure it does, and keep that person's dose as low as you can.",
        time_limit: 1800.0,
        setup: |s| {
            col_to_stable(s);
            cmd(s, SiteCommand::Col(ColCommand::Inject_(ColMalfunction::AccessBreach)));
        },
        steps: &[],
        objectives: &[
            Objective { text: "Beam dumped within 30 s", points: 50, kind: ObjKind::Achieve, check: |s, e| e < 30.0 && !s.col.beam_present() },
            Objective { text: "Person dose below 1 mSv", points: 50, kind: ObjKind::Avoid, check: |s, _| s.col.v.person_dose > 1.0 },
        ],
        timeline: &[],
        failures: &[Failure { text: "person dose above 20 mSv", cond: |s| s.col.v.person_dose > 20.0 }],
    },
    ScenarioDef {
        id: "C6-LSC-FLOW",
        title: "LSC-1: loss of flow at flat-top",
        kind: Kind::Challenge,
        desk: Desk::Tokamak,
        difficulty: 4,
        brief: "LSC is at flat-top. Engineering left PPS-01 (first-wall coolant flow low) bypassed after a sensor \
problem. Both first-wall cooling pumps are about to trip. Nothing will shut the plasma down for you.",
        time_limit: 600.0,
        setup: |s| {
            tok_to_flattop(s);
            cmd(s, SiteCommand::Tok(Command::Bypass(ProtFn::FwFlowLow, true)));
            s.advance(2.0);
            cmd(s, SiteCommand::Tok(Command::InjectMalfunction(Malfunction::FwPumpsBoth)));
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "Plasma shutdown started within 20 s",
                points: 40,
                kind: ObjKind::Achieve,
                check: |s, e| e < 20.0 && (s.tok.x.fast || !matches!(s.tok.phase, Phase::RampUp | Phase::FlatTop)),
            },
            Objective { text: "No disruption", points: 20, kind: ObjKind::Avoid, check: |s, _| s.tok.health.disruptions > 0 },
            Objective { text: "No unmitigated disruption", points: 20, kind: ObjKind::Avoid, check: |s, _| s.tok.health.unmitigated > 0 },
            Objective { text: "First wall health above 98 %", points: 20, kind: ObjKind::Avoid, check: |s, _| s.tok.health.first_wall < 98.0 },
        ],
        timeline: &[],
        failures: &[Failure { text: "vessel breached", cond: |s| s.tok.vessel.breached }],
    },
    ScenarioDef {
        id: "C7-SITE-BLACKOUT",
        title: "Site: loss of off-site power",
        kind: Kind::Challenge,
        desk: Desk::Supervisor,
        difficulty: 5,
        brief: "Everything is running: LSC at flat-top, SMR-1 at full power, HCR-18 in STABLE BEAMS. The 400 kV \
switchyard is about to go. Take the Supervisor desk (or share the desks with other stations) and bring all three \
facilities to a safe state.",
        time_limit: 3600.0,
        setup: |s| {
            col_to_stable(s);
            tok_to_flattop(s);
            cmd(s, SiteCommand::SiteGridLoss);
        },
        steps: &[],
        objectives: &[
            Objective { text: "SMR-1 emergency diesel running within 5 minutes", points: 20, kind: ObjKind::Achieve, check: |s, e| e < 300.0 && s.smr.edg == crate::smr::EdgState::Running },
            Objective { text: "No SMR core uncovery", points: 25, kind: ObjKind::Avoid, check: |s, _| s.smr.uncovered > 0.01 },
            Objective { text: "No unmitigated tokamak disruption", points: 20, kind: ObjKind::Avoid, check: |s, _| s.tok.health.unmitigated > 0 },
            Objective { text: "No collider magnet damage", points: 15, kind: ObjKind::Avoid, check: |s, _| s.col.v.sectors_damaged > 0 },
            Objective {
                text: "SMR-1 stable at the end (Tavg below 300 C, SG levels above 20 %)",
                points: 20,
                kind: ObjKind::AtEnd,
                check: |s, _| s.smr.v.t_avg < 300.0 && s.smr.v.sg_level.iter().all(|l| *l > 0.20),
            },
        ],
        timeline: &[],
        failures: &[Failure { text: "SMR-1 fuel damage beyond 5 %", cond: smr_core_damaged }],
    },
    // ------------------------------------------------------------------ site-wide scenarios
    ScenarioDef {
        id: "S1-FLYWHEEL",
        title: "Site: LSC pulse with the flywheel failed",
        kind: Kind::Challenge,
        desk: Desk::Supervisor,
        difficulty: 3,
        brief: "The flywheel motor-generator that buffers the LSC pulse loads tripped on bearing vibration last \
night. Physics wants one more pulse today. Without the flywheel the pulse edges reach the site bus directly: \
SMR-1's governor will chase them and its loss-of-mains (RoCoF) relay may see them as a grid fault. Get the pulse \
done without losing SMR-1.",
        time_limit: 1800.0,
        setup: |s| {
            s.u.elec.flywheel.failed = true;
            s.u.elec.flywheel.energy = 0.0;
            cmd(s, SiteCommand::Tok(Command::TfEnergise));
            run_until(s, 300.0, |s| s.tok.mag.tf_state == TfState::AtField);
        },
        steps: &[],
        objectives: &[
            Objective { text: "LSC pulse completed", points: 30, kind: ObjKind::Achieve, check: |s, _| tok_pulsed(s) && matches!(s.tok.phase, Phase::Dwell | Phase::Idle) },
            Objective { text: "SMR-1 generator stays on line", points: 35, kind: ObjKind::Avoid, check: |s, _| s.u.elec.smr_gen_trips > 0 || s.smr.tripped },
            Objective { text: "SMR-1 load swings kept below 4 MW", points: 20, kind: ObjKind::Avoid, check: |s, _| s.u.elec.smr_swing > 4.0 && tok_pulsed_or_running(s) },
            Objective { text: "No disruption", points: 15, kind: ObjKind::Avoid, check: |s, _| s.tok.health.disruptions > 0 },
        ],
        timeline: &[],
        failures: &[],
    },
    ScenarioDef {
        id: "S2-CRYO-TRIP",
        title: "Site: cryoplant trip with both machines cold",
        kind: Kind::Challenge,
        desk: Desk::Utilities,
        difficulty: 4,
        brief: "Both machines are cold: the HCR-18 sectors at 1.9 K and the LSC TF coils at field. A supply dip is \
about to trip three of the four cryo compressors. The dewar is only a third full. Decide which machine the \
remaining refrigeration protects, get the compressors back, and do not let a collider sector lose cryo conditions \
or the TF coils quench.",
        time_limit: 3600.0,
        setup: |s| {
            cmd(s, SiteCommand::Tok(Command::TfEnergise));
            run_until(s, 300.0, |s| s.tok.mag.tf_state == TfState::AtField);
            s.u.cryo.dewar_l = 0.3 * crate::site::cryo::DEWAR_MAX;
            s.advance(20.0);
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "Refrigeration back above demand within 20 minutes",
                points: 30,
                kind: ObjKind::Achieve,
                check: |s, e| e > 70.0 && e < 1200.0 && s.u.cryo.capacity >= s.u.cryo.demand_col + s.u.cryo.demand_tok,
            },
            Objective { text: "No collider sector above 2.15 K", points: 25, kind: ObjKind::Avoid, check: |s, _| s.col.sectors.iter().any(|x| x.temp > 2.15 && x.cryo_on) },
            Objective { text: "No LSC TF quench", points: 30, kind: ObjKind::Avoid, check: |s, _| matches!(s.tok.mag.tf_state, TfState::FastDischarge | TfState::QuenchRecovery) },
            Objective { text: "Dewar never below 5 %", points: 15, kind: ObjKind::Avoid, check: |s, _| s.u.cryo.dewar_l < 0.05 * crate::site::cryo::DEWAR_MAX },
        ],
        timeline: &[(60.0, |s| {
            let t = s.t();
            let u = &mut s.u;
            u.cryo.trip_all_but(1, "high discharge temperature (supply dip)", &mut u.log, t);
            u.cryo.comps[0].trip_reason = "motor winding earth fault: compressor unavailable".into();
            u.cryo.comps[0].t_dis = 400.0;
        })],
        failures: &[],
    },
    ScenarioDef {
        id: "S3-TRITIUM-WIND",
        title: "Site: tritium release with changing wind",
        kind: Kind::Challenge,
        desk: Desk::Supervisor,
        difficulty: 4,
        brief: "A storage bed in the tritium facility has lost its secondary containment and both detritiation fans \
have tripped: facility air is going up the stack. The wind is south-westerly but the forecast says it will veer \
north-easterly within the half hour. Stop the release, classify the event, muster the site somewhere the plume is \
not, get samples from the downwind fence - and keep watching the met mast.",
        time_limit: 3600.0,
        setup: |s| {
            s.u.env.met.dir = 240.0;
            s.u.env.met.dir_target = 240.0;
            s.u.env.met.speed = 4.0;
            s.u.env.met.stability = 3;
            let t = s.t();
            let u = &mut s.u;
            u.trit.inject(crate::site::tritium::TritFault::BedLeak, &mut u.log, t);
            u.trit.inject(crate::site::tritium::TritFault::AdsFanFail, &mut u.log, t);
            s.advance(300.0);
        },
        steps: &[],
        objectives: &[
            Objective { text: "Leaking bed isolated within 15 minutes", points: 20, kind: ObjKind::Achieve, check: |s, e| e < 900.0 && !s.u.trit.has(crate::site::tritium::TritFault::BedLeak) },
            Objective { text: "Event classified (Alert or higher) within 15 minutes", points: 20, kind: ObjKind::Achieve, check: |s, e| e < 900.0 && s.u.ecc.declared >= 1 },
            Objective { text: "Sample taken at a downwind fence monitor", points: 15, kind: ObjKind::Achieve, check: |s, _| downwind_sampled(s) },
            Objective { text: "Mustered staff dose below 0.3 uSv", points: 30, kind: ObjKind::AtEnd, check: |s, _| s.u.ecc.muster.ordered.is_some() && s.u.ecc.muster.dose_msv < 0.0003 },
            Objective { text: "Fence-line dose below 10 uSv", points: 15, kind: ObjKind::Avoid, check: |s, _| s.u.env.max_dose > 0.01 },
        ],
        timeline: &[(1500.0, |s| s.site_event(crate::site::events::SiteEvent::WindShift(60.0)))],
        failures: &[],
    },
    ScenarioDef {
        id: "S4-EARTHQUAKE",
        title: "Site: earthquake",
        kind: Kind::Challenge,
        desk: Desk::Supervisor,
        difficulty: 5,
        brief: "A normal afternoon: SMR-1 at full power, LSC with the TF coils at field, HCR-18 cold and ready. \
Seismologists have just issued a warning. When it comes, run the site emergency: classify, muster and account for \
everyone, keep SMR-1 cooled on its own diesel, and deal with what the shaking breaks.",
        time_limit: 3600.0,
        setup: |s| {
            cmd(s, SiteCommand::Tok(Command::TfEnergise));
            run_until(s, 300.0, |s| s.tok.mag.tf_state == TfState::AtField);
        },
        steps: &[],
        objectives: &[
            Objective { text: "Emergency classified within 15 minutes", points: 20, kind: ObjKind::Achieve, check: |s, e| e < 960.0 && s.u.ecc.declared >= 1 },
            Objective { text: "Site muster ordered within 15 minutes", points: 15, kind: ObjKind::Achieve, check: |s, e| e < 960.0 && s.u.ecc.muster.ordered.is_some() },
            Objective { text: "Everyone accounted for", points: 15, kind: ObjKind::AtEnd, check: |s, _| s.u.ecc.all_accounted() },
            Objective { text: "No SMR-1 core uncovery", points: 30, kind: ObjKind::Avoid, check: |s, _| s.smr.uncovered > 0.01 },
            Objective { text: "Tritium facility air below 100 DAC", points: 20, kind: ObjKind::Avoid, check: |s, _| s.u.trit.room_dac() > 100.0 },
        ],
        timeline: &[(60.0, |s| s.site_event(crate::site::events::SiteEvent::Earthquake(0.18)))],
        failures: &[Failure { text: "SMR-1 fuel damage beyond 5 %", cond: smr_core_damaged }],
    },
    ScenarioDef {
        id: "S5-HEATWAVE",
        title: "Site: heatwave summer peak",
        kind: Kind::Challenge,
        desk: Desk::Utilities,
        difficulty: 3,
        brief: "Day four of a heatwave, mid-afternoon, 34 C and humid. Cooling tower CT-2 is out for a gearbox \
repair and CT-4's fans were left off overnight. Grid prices are at their peak, so the business wants SMR-1 at full \
output and both machines cold. Keep SMR-1 on line, keep the cryoplant ahead of its load and keep the towers \
legionella-free until the evening.",
        time_limit: 2.0 * 3600.0,
        setup: |s| {
            // mid-afternoon
            s.tok.plant_time += 8.0 * 3600.0;
            s.u.svc.weather.heat = 15.0;
            s.u.svc.weather.heat_target = 15.0;
            s.u.svc.weather.temp = 34.0;
            s.u.svc.weather.humidity = 60.0;
            s.u.events.heatwave = true;
            s.u.svc.towers[1].failed = true;
            s.u.svc.towers[3].fans = false;
            s.u.svc.cw_temp = 31.0;
            s.u.svc.legionella = 300.0;
        },
        steps: &[],
        objectives: &[
            Objective { text: "All available tower fans running within 10 minutes", points: 20, kind: ObjKind::Achieve, check: |s, e| e < 600.0 && s.u.svc.towers.iter().all(|c| c.failed || c.fans) },
            Objective { text: "SMR-1 stays on line", points: 35, kind: ObjKind::Avoid, check: |s, _| s.smr.turbine != crate::smr::TurbineState::Online },
            Objective { text: "Cryoplant never short for more than 10 minutes", points: 25, kind: ObjKind::Avoid, check: |s, _| s.u.cryo.deficit_time > 600.0 },
            Objective { text: "Legionella below 1000 CFU/L", points: 20, kind: ObjKind::Avoid, check: |s, _| s.u.svc.legionella > 1000.0 },
        ],
        timeline: &[],
        failures: &[],
    },
    ScenarioDef {
        id: "S6-ISLAND",
        title: "Site: island-mode recovery after grid loss",
        kind: Kind::Challenge,
        desk: Desk::Utilities,
        difficulty: 4,
        brief: "A line fault has taken the 400 kV grid. The island scheme held: SMR-1 is carrying the site, but the \
scheme was left with the offices and hot cells in it and the island is overloaded and sagging towards the \
under-frequency relays. Hold 50 Hz, keep the cryoplant and the tritium facility supplied, and when the grid comes \
back resynchronise and restore the site.",
        time_limit: 3600.0,
        setup: |s| {
            for f in [crate::site::elec::FeederId::Offices, crate::site::elec::FeederId::Isotopes] {
                s.u.elec.feeder_mut(f).shed_on_island = false;
            }
            cmd(s, SiteCommand::SiteGridLoss);
            s.advance(5.0);
        },
        steps: &[],
        objectives: &[
            Objective { text: "Island frequency back within 0.2 Hz of 50 within 5 minutes", points: 20, kind: ObjKind::Achieve, check: |s, e| e > 30.0 && e < 300.0 && (s.u.elec.f_filt - 50.0).abs() < 0.2 },
            Objective { text: "No island collapse", points: 30, kind: ObjKind::Avoid, check: |s, _| s.u.elec.collapses > 0 },
            Objective { text: "Cryoplant and tritium facility never lose supply", points: 20, kind: ObjKind::Avoid, check: |s, _| !s.u.cryo.powered || !s.u.trit.powered },
            Objective { text: "Resynchronised within 10 minutes of the grid's return", points: 15, kind: ObjKind::Achieve, check: |s, e| e > 1200.0 && e < 1800.0 && s.u.elec.connected() && !s.u.elec.island },
            Objective { text: "All feeders back in service at the end", points: 15, kind: ObjKind::AtEnd, check: |s, _| s.u.elec.feeders.iter().all(|f| f.closed) },
        ],
        timeline: &[(1200.0, |s| cmd(s, SiteCommand::SiteGridRestore))],
        failures: &[Failure { text: "SMR-1 fuel damage", cond: smr_core_damaged }],
    },
];
