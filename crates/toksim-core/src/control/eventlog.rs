//! Plant event log (chronological, capped).
use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::Severity;

/// One entry of the event log.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    /// Time \[s\].
    pub t: f64,
    /// Severity.
    pub severity: Severity,
    /// Source.
    pub source: String,
    /// Text.
    pub text: String,
}

/// The plant event log, newest last, bounded in length.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EventLog {
    /// Entries.
    pub entries: VecDeque<LogEntry>,
    /// Serial number.
    pub serial: u64,
    /// Maxlen.
    pub maxlen: usize,
}

impl Default for EventLog {
    fn default() -> Self {
        Self { entries: VecDeque::new(), serial: 0, maxlen: 20000 }
    }
}

impl EventLog {
    /// Add an entry.
    pub fn add(&mut self, t: f64, severity: Severity, source: &str, text: impl Into<String>) {
        self.entries.push_back(LogEntry { t, severity, source: source.to_string(), text: text.into() });
        self.serial += 1;
        while self.entries.len() > self.maxlen {
            self.entries.pop_front();
        }
    }
    /// Entries added since serial `since` (bounded by what is still retained).
    pub fn since(&self, since: u64) -> impl Iterator<Item = &LogEntry> {
        let n_new = (self.serial.saturating_sub(since) as usize).min(self.entries.len());
        self.entries.iter().skip(self.entries.len() - n_new)
    }
}
