#![allow(clippy::needless_range_loop, clippy::too_many_arguments, clippy::collapsible_match)]
//! TOKSIM simulation core: tokamak plasma, plant systems, control, protection and
//! plant information functions.  Deterministic for a given seed and command
//! sequence; no UI or audio dependencies.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
pub enum Severity {
    #[default]
    Info,
    Warn,
    Alarm,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Info => "INFO",
            Severity::Warn => "WARN",
            Severity::Alarm => "ALARM",
        }
    }
}

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
