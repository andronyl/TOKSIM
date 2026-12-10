//! Error types of the simulation core.
//!
//! * [`Refused`]: an operator command the plant, its interlocks or the procedures
//!   turned down. Its text is the operator-facing reason; the workstation
//!   translates it like any other plant message.
//! * [`LoadError`]: a saved plant state or historian file could not be read.
//! * [`ScenarioError`]: a training scenario could not be started.
//!
//! Configuration errors live with the configuration, as [`crate::config::ConfigError`];
//! after-action recording errors as [`crate::aar::AarError`].

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A command refused by the plant, with the operator-facing reason.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[error("{0}")]
pub struct Refused(pub String);

impl Refused {
    /// The reason, as shown to the operator.
    pub fn reason(&self) -> &str {
        &self.0
    }
}

impl From<String> for Refused {
    fn from(s: String) -> Self {
        Refused(s)
    }
}

impl From<&str> for Refused {
    fn from(s: &str) -> Self {
        Refused(s.to_string())
    }
}

impl From<Refused> for String {
    fn from(r: Refused) -> Self {
        r.0
    }
}

/// Result of an operator command: a confirmation message, or why it was refused.
pub type CmdResult<T = String> = Result<T, Refused>;

/// Reading a saved plant state or historian file failed.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// The file could not be opened or read.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// What the operating system reported.
        #[source]
        source: std::io::Error,
    },
    /// The file was read but is not in the expected format.
    #[error("{path}: {reason}")]
    Format {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        reason: String,
    },
}

/// Starting a training scenario failed.
#[derive(Debug, thiserror::Error)]
pub enum ScenarioError {
    /// No scenario has this id.
    #[error("no scenario {0}")]
    Unknown(String),
    /// The scenario's plant configuration did not load.
    #[error(transparent)]
    Config(#[from] crate::config::ConfigError),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refused_converts_both_ways() {
        let r: Refused = "valve locked out".into();
        assert_eq!(r.to_string(), "valve locked out");
        let s: String = r.clone().into();
        assert_eq!(s, r.reason());
    }
}
