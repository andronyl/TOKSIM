//! Plant information functions: user roles, audit trail, shift log, PA
//! announcements, sequence-of-events recorder and event reports.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::control::alarms::Priority;
use crate::control::eventlog::EventLog;

/// An operator's role, which decides the commands they may give.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Role {
    /// An operator.
    #[default]
    Operator,
    /// The shift supervisor.
    Supervisor,
    /// An engineer.
    Engineer,
    /// The instructor: may do anything, including faults.
    Instructor,
}

impl Role {
    /// Every variant, in display order.
    pub const ALL: [Role; 4] = [Role::Operator, Role::Supervisor, Role::Engineer, Role::Instructor];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Role::Operator => "OPERATOR",
            Role::Supervisor => "SHIFT SUPERVISOR",
            Role::Engineer => "ENGINEER",
            Role::Instructor => "INSTRUCTOR",
        }
    }
    /// Default user.
    pub fn default_user(self) -> &'static str {
        match self {
            Role::Operator => "op1",
            Role::Supervisor => "ss1",
            Role::Engineer => "eng1",
            Role::Instructor => "inst",
        }
    }
    /// Rank.
    pub fn rank(self) -> u8 {
        match self {
            Role::Operator => 0,
            Role::Supervisor => 1,
            Role::Engineer => 2,
            Role::Instructor => 3,
        }
    }
}

/// One command in the audit trail.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuditEntry {
    /// Time \[s\].
    pub t: f64,
    /// User.
    pub user: String,
    /// Role.
    pub role: Role,
    /// Action.
    pub action: String,
}

/// One note in the shift log.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShiftEntry {
    /// Time \[s\].
    pub t: f64,
    /// Author.
    pub author: String,
    /// Text.
    pub text: String,
    /// Whether it is in automatic.
    pub auto: bool,
}

/// A public address announcement.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaCall {
    /// Identifier.
    pub id: u64,
    /// Time \[s\].
    pub t: f64,
    /// Priority.
    pub priority: Priority,
    /// Text.
    pub text: String,
}

/// One sequence-of-events entry.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SoeEntry {
    /// Time \[s\].
    pub t: f64,
    /// Tag.
    pub tag: String,
    /// Text.
    pub text: String,
    /// Whether first output.
    pub first_out: bool,
}

/// A post-event report raised after a trip or significant event.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EventReport {
    /// Identifier.
    pub id: String,
    /// Time \[s\].
    pub t: f64,
    /// Clock.
    pub clock: String,
    /// Title.
    pub title: String,
    /// Initiating.
    pub initiating: String,
    /// Plant state.
    pub plant_state: String,
    /// Sequence.
    pub sequence: Vec<(f64, String, String)>,
    /// Causes.
    pub causes: Vec<String>,
    /// Equipment.
    pub equipment: Vec<String>,
    /// Consequences.
    pub consequences: Vec<String>,
    /// Actions.
    pub actions: Vec<String>,
    /// Release acceleration.
    pub release_g: f64,
    /// Dose \[mSv\].
    pub dose_msv: f64,
}

/// An event report waiting for its observation window to close.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingReport {
    /// Due.
    pub due: f64,
    /// Start time \[s\].
    pub t0: f64,
    /// Title.
    pub title: String,
    /// Initiating.
    pub initiating: String,
    /// Causes.
    pub causes: Vec<String>,
}

/// Progress through an operating procedure.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProcedureProgress {
    /// Start time \[s\].
    pub started: f64,
    /// When it was done, and by whom.
    pub done: BTreeSet<usize>,
}

/// Plant information functions: audit, shift log, PA, sequence of events and reports.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlantInfo {
    /// User.
    pub user: String,
    /// Role.
    pub role: Role,
    /// Audit.
    pub audit: Vec<AuditEntry>,
    /// Shift log.
    pub shift_log: Vec<ShiftEntry>,
    /// Shift start.
    pub shift_start: f64,
    /// PA queue.
    pub pa_queue: VecDeque<PaCall>,
    /// PA serial.
    pub pa_serial: u64,
    pa_last: BTreeMap<String, f64>,
    /// Soe.
    pub soe: Vec<SoeEntry>,
    /// Whether first output pending.
    pub first_out_pending: bool,
    /// Reports.
    pub reports: Vec<EventReport>,
    /// Pending.
    pub pending: Vec<PendingReport>,
    /// Report sequence.
    pub report_seq: u32,
    /// Procedures.
    pub procedures: BTreeMap<String, ProcedureProgress>,
    /// Cause notes.
    pub cause_notes: Vec<(f64, String)>,
    /// PA now.
    #[serde(default)]
    pub pa_now: f64,
}

impl Default for PlantInfo {
    fn default() -> Self {
        Self {
            user: "op1".into(),
            role: Role::Operator,
            audit: Vec::new(),
            shift_log: Vec::new(),
            shift_start: 0.0,
            pa_queue: VecDeque::new(),
            pa_serial: 0,
            pa_last: BTreeMap::new(),
            soe: Vec::new(),
            first_out_pending: true,
            reports: Vec::new(),
            pending: Vec::new(),
            report_seq: 0,
            procedures: BTreeMap::new(),
            cause_notes: Vec::new(),
            pa_now: 0.0,
        }
    }
}

impl PlantInfo {
    /// Audit.
    pub fn audit(&mut self, t: f64, action: impl Into<String>) {
        self.audit.push(AuditEntry { t, user: self.user.clone(), role: self.role, action: action.into() });
        if self.audit.len() > 5000 {
            self.audit.drain(..1000);
        }
    }

    /// Shift note.
    pub fn shift_note(&mut self, t: f64, text: impl Into<String>) {
        self.shift_log.push(ShiftEntry { t, author: self.user.clone(), text: text.into(), auto: false });
    }

    /// Shift auto.
    pub fn shift_auto(&mut self, t: f64, text: impl Into<String>) {
        self.shift_log.push(ShiftEntry { t, author: "SYSTEM".into(), text: text.into(), auto: true });
        if self.shift_log.len() > 5000 {
            self.shift_log.drain(..1000);
        }
    }

    /// Queue a PA call; identical calls are not repeated within 45 s.
    pub fn pa(&mut self, priority: Priority, text: &str) {
        let t = self.pa_last.get(text).copied();
        let now = self.pa_now;
        if let Some(last) = t
            && now - last < 45.0
        {
            return;
        }
        self.pa_last.insert(text.to_string(), now);
        self.pa_serial += 1;
        self.pa_queue.push_back(PaCall { id: self.pa_serial, t: now, priority, text: text.to_string() });
        while self.pa_queue.len() > 64 {
            self.pa_queue.pop_front();
        }
    }

    /// Soe.
    pub fn soe(&mut self, t: f64, tag: &str, text: &str, trip: bool) {
        let first = trip && self.first_out_pending;
        if first {
            self.first_out_pending = false;
        }
        self.soe.push(SoeEntry { t, tag: tag.into(), text: text.into(), first_out: first });
        if self.soe.len() > 2000 {
            self.soe.drain(..500);
        }
    }

    /// Reset the first output.
    pub fn reset_first_out(&mut self) {
        self.first_out_pending = true;
    }

    /// Note cause.
    pub fn note_cause(&mut self, t: f64, text: impl Into<String>) {
        self.cause_notes.push((t, text.into()));
        if self.cause_notes.len() > 500 {
            self.cause_notes.drain(..100);
        }
    }

    /// Queue report.
    pub fn queue_report(&mut self, t: f64, title: &str, initiating: &str) {
        if self.pending.iter().any(|p| t - p.t0 < 30.0) {
            if let Some(p) = self.pending.last_mut() {
                p.causes.push(format!("{title}: {initiating}"));
            }
            return;
        }
        self.pending.push(PendingReport { due: t + 45.0, t0: t, title: title.into(), initiating: initiating.into(), causes: Vec::new() });
    }

    /// Advance the model by one time step.
    pub fn step(&mut self, t: f64, _log: &EventLog) {
        self.pa_now = t;
    }

    /// Set the clock.
    pub fn set_clock(&mut self, t: f64) {
        self.pa_now = t;
    }
}
