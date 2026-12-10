//! Technical specifications: limiting conditions for operation (LCOs) with
//! applicability by operating mode, required actions and completion times.
use serde::{Deserialize, Serialize};

use super::Engine;
use crate::Severity;
use crate::plant::confinement::TrainState;
use crate::plant::cooling::PumpState;
use crate::plant::electrical::DieselState;
use crate::plant::reliability::Comp;

/// A limiting condition for operation from the technical specifications.
pub struct LcoDef {
    /// Identifier.
    pub id: &'static str,
    /// Title.
    pub title: &'static str,
    /// Modes.
    pub modes: &'static [u8],
    /// Requirement.
    pub requirement: &'static str,
    /// Action.
    pub action: &'static str,
    /// Hours.
    pub hours: f64,
}

/// The tokamak's limiting conditions for operation.
pub const LCOS: &[LcoDef] = &[
    LcoDef {
        id: "3.1",
        title: "Vacuum vessel pressure suppression system",
        modes: &[1, 2],
        requirement: "VVPSS rupture disks intact and suppression tank available.",
        action: "Restore VVPSS within 72 h or place the plant in MODE 3.",
        hours: 72.0,
    },
    LcoDef {
        id: "3.2",
        title: "Detritiation system",
        modes: &[1, 2, 3],
        requirement: "Two detritiation trains operable.",
        action: "One train inoperable: restore within 168 h. Both: suspend plasma operation within 1 h.",
        hours: 168.0,
    },
    LcoDef {
        id: "3.3",
        title: "Emergency diesel generators",
        modes: &[1, 2, 3, 4],
        requirement: "Two emergency diesel generators operable.",
        action: "Restore within 72 h or suspend plasma operation.",
        hours: 72.0,
    },
    LcoDef {
        id: "3.4",
        title: "In-vessel tritium inventory",
        modes: &[1],
        requirement: "In-vessel tritium inventory within the administrative limit.",
        action: "Suspend D-T operation within 24 h; perform wall detritiation.",
        hours: 24.0,
    },
    LcoDef {
        id: "3.5",
        title: "Decay heat removal",
        modes: &[1, 2, 3],
        requirement: "First wall loop inventory > 92 % and essential-train pump operable.",
        action: "Restore within 1 h; suspend plasma operation.",
        hours: 1.0,
    },
    LcoDef {
        id: "3.6",
        title: "Cryostat vacuum",
        modes: &[1, 2],
        requirement: "Cryostat pressure below 1e-2 Pa.",
        action: "Restore within 8 h or de-energise the magnets.",
        hours: 8.0,
    },
    LcoDef {
        id: "3.7",
        title: "Station batteries",
        modes: &[1, 2, 3, 4],
        requirement: "Station battery charge at least 80 %.",
        action: "Restore within 24 h.",
        hours: 24.0,
    },
    LcoDef {
        id: "3.8",
        title: "Tokamak vault confinement",
        modes: &[1, 2, 3],
        requirement: "Vault held at negative pressure.",
        action: "Restore within 4 h; suspend plasma operation.",
        hours: 4.0,
    },
    LcoDef {
        id: "3.9",
        title: "Plasma protection functions",
        modes: &[1],
        requirement: "No protection function bypassed.",
        action: "Remove the bypass within 1 h or terminate plasma operation.",
        hours: 1.0,
    },
    LcoDef {
        id: "3.10",
        title: "TF quench detection",
        modes: &[1, 2],
        requirement: "Quench detection operable (verified by surveillance).",
        action: "De-energise the TF coils within 24 h.",
        hours: 24.0,
    },
];

/// Whether an LCO is entered, and since when.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LcoStatus {
    /// Entered, if any.
    pub entered: Option<f64>,
    /// Whether overdue.
    pub overdue: bool,
    /// Whether it is applicable.
    pub applicable: bool,
    /// Whether meteorology.
    pub met: bool,
}

/// Technical specification compliance: LCOs, surveillances and the safe state.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TechSpecs {
    /// Status.
    pub status: Vec<LcoStatus>,
    /// latent failures revealed by surveillance tests
    pub qds_known_bad: bool,
    /// Surveillance.
    pub surveillance: Vec<(f64, String, bool)>,
}

impl TechSpecs {
    /// Create a new tech specs.
    pub fn new() -> Self {
        Self { status: LCOS.iter().map(|_| LcoStatus { met: true, ..Default::default() }).collect(), qds_known_bad: false, surveillance: Vec::new() }
    }
    /// Entered count.
    pub fn entered_count(&self) -> usize {
        self.status.iter().filter(|s| s.entered.is_some() && s.applicable).count()
    }
    /// Overdue count.
    pub fn overdue_count(&self) -> usize {
        self.status.iter().filter(|s| s.overdue && s.applicable).count()
    }
    /// Safe state required.
    pub fn safe_state_required(&self) -> bool {
        self.overdue_count() > 0
    }
}

impl Default for TechSpecs {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// Evaluate each LCO (called at 1 Hz).
    pub(crate) fn techspec_step(&mut self) {
        let mode = self.op_mode().number();
        let fw_ess = self.fw.pumps.iter().any(|p| p.essential && !matches!(p.state, PumpState::Failed | PumpState::TaggedOut));
        let met = [
            self.vessel.vvpss_operable && !self.vessel.rupture_disk_open,
            self.conf.ds_trains.iter().all(|t| !matches!(t, TrainState::Failed | TrainState::TaggedOut)),
            self.elec.diesels.iter().all(|d| !matches!(d.state, DieselState::Failed | DieselState::TaggedOut)),
            self.trit.in_vessel <= self.cfg.site.t_invessel_limit,
            self.fw.inventory / self.fw.inventory_design.max(1e-9) > 0.92 && fw_ess,
            self.cryostat.vacuum_ok(),
            self.elec.battery >= 0.8,
            self.conf.zones[0].dp < 0.0,
            self.protection.bypass_count() == 0,
            !self.techspec.qds_known_bad,
        ];
        let both_ds = self.conf.ds_operable() == 0;
        let t = self.t;
        for (i, lco) in LCOS.iter().enumerate() {
            let applicable = lco.modes.contains(&mode);
            let st = &mut self.techspec.status[i];
            st.applicable = applicable;
            st.met = met[i];
            if !met[i] && applicable {
                if st.entered.is_none() {
                    st.entered = Some(t);
                    self.log.add(t, Severity::Warn, "TECH SPECS", format!("LCO {} entered: {} - {}", lco.id, lco.title, lco.action));
                    self.info.shift_auto(t, format!("LCO {} entered ({})", lco.id, lco.title));
                }
                let limit = if i == 1 && both_ds { 1.0 } else { lco.hours };
                let entered = st.entered.unwrap_or(t);
                if !st.overdue && t - entered > limit * 3600.0 {
                    st.overdue = true;
                    self.log.add(t, Severity::Alarm, "TECH SPECS", format!("LCO {} completion time exceeded - plant must be placed in a safe state", lco.id));
                }
            } else if st.entered.is_some() && (met[i] || !applicable) {
                st.entered = None;
                st.overdue = false;
                self.log.add(t, Severity::Info, "TECH SPECS", format!("LCO {} exited: {}", lco.id, lco.title));
            }
        }
        // a revealed QDS failure clears once the channel is repaired
        if self.techspec.qds_known_bad && !self.rel.is_failed(Comp::QuenchDetection) {
            self.techspec.qds_known_bad = false;
        }
    }
}
