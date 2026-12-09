//! Plant information functions: user roles, audit trail, shift log, PA
//! announcements, sequence-of-events recorder and event reports.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::control::alarms::Priority;
use crate::control::eventlog::EventLog;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Role {
    #[default]
    Operator,
    Supervisor,
    Engineer,
    Instructor,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Operator, Role::Supervisor, Role::Engineer, Role::Instructor];
    pub fn label(self) -> &'static str {
        match self {
            Role::Operator => "OPERATOR",
            Role::Supervisor => "SHIFT SUPERVISOR",
            Role::Engineer => "ENGINEER",
            Role::Instructor => "INSTRUCTOR",
        }
    }
    pub fn default_user(self) -> &'static str {
        match self {
            Role::Operator => "op1",
            Role::Supervisor => "ss1",
            Role::Engineer => "eng1",
            Role::Instructor => "inst",
        }
    }
    pub fn rank(self) -> u8 {
        match self {
            Role::Operator => 0,
            Role::Supervisor => 1,
            Role::Engineer => 2,
            Role::Instructor => 3,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuditEntry {
    pub t: f64,
    pub user: String,
    pub role: Role,
    pub action: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShiftEntry {
    pub t: f64,
    pub author: String,
    pub text: String,
    pub auto: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaCall {
    pub id: u64,
    pub t: f64,
    pub priority: Priority,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SoeEntry {
    pub t: f64,
    pub tag: String,
    pub text: String,
    pub first_out: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EventReport {
    pub id: String,
    pub t: f64,
    pub clock: String,
    pub title: String,
    pub initiating: String,
    pub plant_state: String,
    pub sequence: Vec<(f64, String, String)>,
    pub causes: Vec<String>,
    pub equipment: Vec<String>,
    pub consequences: Vec<String>,
    pub actions: Vec<String>,
    pub release_g: f64,
    pub dose_msv: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingReport {
    pub due: f64,
    pub t0: f64,
    pub title: String,
    pub initiating: String,
    pub causes: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProcedureProgress {
    pub started: f64,
    pub done: BTreeSet<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlantInfo {
    pub user: String,
    pub role: Role,
    pub audit: Vec<AuditEntry>,
    pub shift_log: Vec<ShiftEntry>,
    pub shift_start: f64,
    pub pa_queue: VecDeque<PaCall>,
    pub pa_serial: u64,
    pa_last: BTreeMap<String, f64>,
    pub soe: Vec<SoeEntry>,
    pub first_out_pending: bool,
    pub reports: Vec<EventReport>,
    pub pending: Vec<PendingReport>,
    pub report_seq: u32,
    pub procedures: BTreeMap<String, ProcedureProgress>,
    pub cause_notes: Vec<(f64, String)>,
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
    pub fn audit(&mut self, t: f64, action: impl Into<String>) {
        self.audit.push(AuditEntry { t, user: self.user.clone(), role: self.role, action: action.into() });
        if self.audit.len() > 5000 {
            self.audit.drain(..1000);
        }
    }

    pub fn shift_note(&mut self, t: f64, text: impl Into<String>) {
        self.shift_log.push(ShiftEntry { t, author: self.user.clone(), text: text.into(), auto: false });
    }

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

    pub fn reset_first_out(&mut self) {
        self.first_out_pending = true;
    }

    pub fn note_cause(&mut self, t: f64, text: impl Into<String>) {
        self.cause_notes.push((t, text.into()));
        if self.cause_notes.len() > 500 {
            self.cause_notes.drain(..100);
        }
    }

    pub fn queue_report(&mut self, t: f64, title: &str, initiating: &str) {
        if self.pending.iter().any(|p| t - p.t0 < 30.0) {
            if let Some(p) = self.pending.last_mut() {
                p.causes.push(format!("{title}: {initiating}"));
            }
            return;
        }
        self.pending.push(PendingReport { due: t + 45.0, t0: t, title: title.into(), initiating: initiating.into(), causes: Vec::new() });
    }

    pub fn step(&mut self, t: f64, _log: &EventLog) {
        self.pa_now = t;
    }

    pub fn set_clock(&mut self, t: f64) {
        self.pa_now = t;
    }
}
