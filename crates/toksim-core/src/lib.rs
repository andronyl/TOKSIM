#![allow(clippy::needless_range_loop, clippy::too_many_arguments, clippy::collapsible_match)]
//! TOKSIM simulation core: tokamak plasma, plant systems, control, protection and
//! plant information functions.  Deterministic for a given seed and command
//! sequence; no UI or audio dependencies.
#![deny(missing_docs)]

pub mod aar;
pub mod broadcast;
pub mod clock;
pub mod collider;
pub mod config;
pub mod control;
pub mod engine;
pub mod error;
pub mod geo;
mod keyed;
pub mod offsite;
pub mod physics;
pub mod plant;
pub mod rng;
pub mod rr;
pub mod scenario;
pub mod site;
pub mod smr;

use serde::{Deserialize, Serialize};

/// How serious a logged event is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
pub enum Severity {
    /// Info.
    #[default]
    Info,
    /// Warn.
    Warn,
    /// An alarm: needs operator action.
    Alarm,
}

impl Severity {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Severity::Info => "INFO",
            Severity::Warn => "WARN",
            Severity::Alarm => "ALARM",
        }
    }
}

/// The TOKSIM version, from the crate manifest.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
