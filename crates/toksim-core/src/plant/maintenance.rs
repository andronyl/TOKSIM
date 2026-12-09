//! Work management: corrective work orders, isolations (tag-out), outages.
use serde::{Deserialize, Serialize};

use super::reliability::Comp;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum WoState {
    Open,
    Released,
    InProgress,
    Completed,
    Cancelled,
}

impl WoState {
    pub fn label(self) -> &'static str {
        match self {
            WoState::Open => "OPEN",
            WoState::Released => "RELEASED",
            WoState::InProgress => "IN PROGRESS",
            WoState::Completed => "COMPLETE",
            WoState::Cancelled => "CANCELLED",
        }
    }
}

/// Plant condition required for the work to proceed.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum WorkCondition {
    Any,
    NoPlasma,
    TfOff,
    VesselVented,
    MagnetsWarm,
}

impl WorkCondition {
    pub fn label(self) -> &'static str {
        match self {
            WorkCondition::Any => "none",
            WorkCondition::NoPlasma => "no plasma operation",
            WorkCondition::TfOff => "TF de-energised",
            WorkCondition::VesselVented => "TF off, vessel vented",
            WorkCondition::MagnetsWarm => "magnets warmed up",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum WorkTarget {
    Component(Comp),
    Vessel,
    FirstWall,
    Divertor,
    TfCoils,
    Cryostat,
    Fire(super::fire::FireZone),
    Decontamination,
    PumpDown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkOrder {
    pub id: u32,
    pub title: String,
    pub target: WorkTarget,
    pub state: WoState,
    pub condition: WorkCondition,
    pub hours: f64,
    pub done_hours: f64,
    pub created: f64,
    pub completed: Option<f64>,
    pub isolation: bool,
    pub priority: u8,
}

impl WorkOrder {
    pub fn tag(&self) -> String {
        format!("WO-{:06}", self.id)
    }
    pub fn progress(&self) -> f64 {
        (self.done_hours / self.hours.max(1e-9)).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WorkManagement {
    pub orders: Vec<WorkOrder>,
    pub next_id: u32,
}

impl WorkManagement {
    pub fn create(&mut self, t: f64, title: String, target: WorkTarget, cond: WorkCondition, hours: f64, priority: u8) -> u32 {
        if let Some(o) = self.orders.iter().find(|o| o.target == target && !matches!(o.state, WoState::Completed | WoState::Cancelled)) {
            return o.id;
        }
        self.next_id += 1;
        let id = 100000 + self.next_id;
        self.orders.push(WorkOrder {
            id,
            title,
            target,
            state: WoState::Open,
            condition: cond,
            hours,
            done_hours: 0.0,
            created: t,
            completed: None,
            isolation: false,
            priority,
        });
        id
    }

    pub fn open(&self) -> impl Iterator<Item = &WorkOrder> {
        self.orders.iter().filter(|o| !matches!(o.state, WoState::Completed | WoState::Cancelled))
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut WorkOrder> {
        self.orders.iter_mut().find(|o| o.id == id)
    }

    /// Progress released work; returns orders completed this step.
    pub fn step(&mut self, dt: f64, t: f64, cond_met: impl Fn(WorkCondition) -> bool) -> Vec<WorkOrder> {
        let mut done = Vec::new();
        for o in self.orders.iter_mut() {
            match o.state {
                WoState::Released | WoState::InProgress => {
                    if cond_met(o.condition) {
                        o.state = WoState::InProgress;
                        o.done_hours += dt / 3600.0;
                        if o.done_hours >= o.hours {
                            o.state = WoState::Completed;
                            o.completed = Some(t);
                            o.isolation = false;
                            done.push(o.clone());
                        }
                    } else {
                        o.state = WoState::Released;
                    }
                }
                _ => {}
            }
        }
        if self.orders.len() > 400 {
            let keep: Vec<_> = self.orders.iter().filter(|o| !matches!(o.state, WoState::Completed | WoState::Cancelled)).cloned().collect();
            let mut closed: Vec<_> = self.orders.iter().filter(|o| matches!(o.state, WoState::Completed | WoState::Cancelled)).cloned().collect();
            let n = closed.len();
            closed.drain(..n.saturating_sub(200));
            self.orders = closed.into_iter().chain(keep).collect();
        }
        done
    }
}
