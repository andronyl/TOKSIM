//! Which commands need confirmation, and how they are described.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

pub(super) fn tok_needs_confirm(c: &Command) -> bool {
    use Command::{
        Bypass, DieselStop, DmsFire, DsTrainStop, FastShutdown, LoopIsolate, PumpDownVessel, PumpStop, StartPulse, TfDeenergise, VentVessel, WorkCancel,
    };
    matches!(
        c,
        StartPulse
            | FastShutdown
            | DmsFire
            | TfDeenergise
            | VentVessel
            | PumpDownVessel
            | LoopIsolate(_, true)
            | PumpStop(..)
            | DieselStop(_)
            | Bypass(_, true)
            | WorkCancel(_)
            | DsTrainStop(_)
    )
}

pub(super) fn needs_confirm(c: &SiteCommand) -> bool {
    match c {
        SiteCommand::Tok(c) => tok_needs_confirm(c),
        SiteCommand::Col(c) => c.needs_confirm(),
        SiteCommand::Smr(c) => c.needs_confirm(),
        SiteCommand::Util(c) => c.needs_confirm(),
        SiteCommand::SiteGridLoss => true,
        _ => false,
    }
}

pub fn describe_tok(c: &Command) -> String {
    use Command::{
        Bypass, DieselStop, DmsFire, DsTrainStop, FastShutdown, LoopIsolate, PumpDownVessel, PumpStop, StartPulse, TfDeenergise, VentVessel, WorkCancel,
    };
    match c {
        StartPulse => "START PULSE".into(),
        FastShutdown => "FAST SHUTDOWN".into(),
        DmsFire => "FIRE DISRUPTION MITIGATION SYSTEM".into(),
        TfDeenergise => "DE-ENERGISE TF COILS".into(),
        VentVessel => "VENT VACUUM VESSEL TO ATMOSPHERE".into(),
        PumpDownVessel => "START VACUUM VESSEL PUMP-DOWN".into(),
        LoopIsolate(l, _) => format!("ISOLATE {} COOLING LOOP", if *l == 0 { "FIRST WALL" } else { "DIVERTOR" }),
        PumpStop(l, i) => format!("STOP {}-P-{}", if *l == 0 { "FW" } else { "DIV" }, if *i == 0 { "A" } else { "B" }),
        DieselStop(i) => format!("STOP EDG-{}", if *i == 0 { "A" } else { "B" }),
        DsTrainStop(i) => format!("STOP DETRITIATION TRAIN {}", if *i == 0 { "A" } else { "B" }),
        Bypass(f, _) => format!("BYPASS {}", f.tag()),
        WorkCancel(id) => format!("CANCEL WO-{id:06}"),
        other => format!("{other:?}"),
    }
}

pub(super) fn describe(c: &SiteCommand) -> String {
    match c {
        SiteCommand::Tok(c) => format!("TOKAMAK: {}", describe_tok(c)),
        SiteCommand::Col(c) => format!("COLLIDER: {}", c.describe()),
        SiteCommand::Smr(c) => format!("SBR-1: {}", c.describe()),
        SiteCommand::Util(c) => format!("SITE: {}", c.describe()),
        SiteCommand::Rr(c) => format!("SRR-1: {}", c.describe()),
        other => other.describe(),
    }
}
