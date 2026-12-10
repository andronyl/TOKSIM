//! SBR-1 fuel cycle: burn-up and the refuelling outage.
use serde::{Deserialize, Serialize};

/// Reactivity consumed by burn-up over a full cycle \[pcm\].
pub const BURN_PCM: f64 = 8400.0;
/// Cycle length \[effective full-power days\].
pub const CYCLE_EFPD: f64 = 400.0;
/// Fuel bundles moved in a reload.
pub const RELOAD_MOVES: u32 = 24;

/// Steps of the refuelling outage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutageStep {
    /// reactor shut down (mode switch SHUTDOWN), turbine off line
    Shutdown,
    /// cool down through the bypass to shutdown cooling entry
    Cooldown,
    /// shutdown cooling, below 60 C
    Rhr,
    /// head off, reactor well flooded
    Vent,
    /// fuel moves
    Refuel,
    /// head on, vessel filled: ends in cold shutdown
    Reassemble,
}

impl OutageStep {
    /// Steps in order.
    pub const ALL: [OutageStep; 6] =
        [OutageStep::Shutdown, OutageStep::Cooldown, OutageStep::Rhr, OutageStep::Vent, OutageStep::Refuel, OutageStep::Reassemble];
    /// Description.
    pub fn label(self) -> &'static str {
        match self {
            OutageStep::Shutdown => "Shut down the reactor (mode switch SHUTDOWN) and take the turbine off line",
            OutageStep::Cooldown => "Cool down below 150 C and 0.9 MPa",
            OutageStep::Rhr => "Place RHR shutdown cooling in service, cool below 60 C",
            OutageStep::Vent => "Remove the vessel head and flood the reactor well",
            OutageStep::Refuel => "Refuel: move 24 bundles",
            OutageStep::Reassemble => "Head on, fill the vessel: cold shutdown",
        }
    }
    /// Following step.
    pub fn next(self) -> Option<OutageStep> {
        let i = Self::ALL.iter().position(|s| *s == self)?;
        Self::ALL.get(i + 1).copied()
    }
}

/// An outage in progress.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Outage {
    /// current step
    pub step: OutageStep,
    /// outage start \[s\]
    pub started: f64,
    /// step start \[s\]
    pub step_started: f64,
    /// fuel moves done
    pub moves: u32,
}

/// Fuel cycle state.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FuelCycle {
    /// cycle number
    pub cycle: u32,
    /// effective full-power days into the cycle
    pub burnup: f64,
    /// cycle length \[EFPD\]
    pub cycle_len: f64,
    /// outage in progress
    pub outage: Option<Outage>,
    /// outages completed in the simulation
    pub outages: u32,
}

impl Default for FuelCycle {
    fn default() -> Self {
        Self { cycle: 9, burnup: 120.0, cycle_len: CYCLE_EFPD, outage: None, outages: 0 }
    }
}

impl FuelCycle {
    /// Burn-up reactivity \[pcm\].
    pub fn rho(&self) -> f64 {
        -BURN_PCM * self.burnup / self.cycle_len
    }
    /// EFPD left in the cycle.
    pub fn left(&self) -> f64 {
        self.cycle_len - self.burnup
    }
}
