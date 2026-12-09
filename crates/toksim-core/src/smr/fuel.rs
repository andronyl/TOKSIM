//! SMR-1 fuel cycle: burn-up, boron letdown and the refuelling outage.
use serde::{Deserialize, Serialize};

/// reactivity consumed by burn-up over a full cycle [pcm]
pub const BURN_PCM: f64 = 8400.0;
pub const CYCLE_EFPD: f64 = 540.0;
/// fuel assemblies moved in a reload (a third of the core)
pub const RELOAD_MOVES: u32 = 19;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutageStep {
    /// reactor shut down, turbine off line
    Shutdown,
    /// borate to the refuelling concentration (2000 ppm)
    Borate,
    /// cool down to RHR entry conditions (below 177 C and 3 MPa)
    Cooldown,
    /// residual heat removal in service, cool to below 60 C
    Rhr,
    /// depressurise, vent and remove the vessel head
    Vent,
    /// fuel moves
    Refuel,
    /// head on, fill and vent the RCS
    Reassemble,
    /// heat up with the RCPs to hot standby
    HeatUp,
}

impl OutageStep {
    pub const ALL: [OutageStep; 8] = [
        OutageStep::Shutdown,
        OutageStep::Borate,
        OutageStep::Cooldown,
        OutageStep::Rhr,
        OutageStep::Vent,
        OutageStep::Refuel,
        OutageStep::Reassemble,
        OutageStep::HeatUp,
    ];
    pub fn label(self) -> &'static str {
        match self {
            OutageStep::Shutdown => "Shut down the reactor and take the turbine off line",
            OutageStep::Borate => "Borate the RCS to 2000 ppm",
            OutageStep::Cooldown => "Cool down below 177 C and 3 MPa",
            OutageStep::Rhr => "Place RHR in service, cool below 60 C",
            OutageStep::Vent => "Depressurise, vent and remove the vessel head",
            OutageStep::Refuel => "Refuel: move 19 assemblies",
            OutageStep::Reassemble => "Head on, fill and vent the RCS",
            OutageStep::HeatUp => "Heat up to hot standby (291 C, 15.5 MPa)",
        }
    }
    pub fn next(self) -> Option<OutageStep> {
        let i = Self::ALL.iter().position(|s| *s == self)?;
        Self::ALL.get(i + 1).copied()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Outage {
    pub step: OutageStep,
    pub started: f64,
    pub step_started: f64,
    pub moves: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FuelCycle {
    pub cycle: u32,
    /// effective full-power days into the cycle
    pub burnup: f64,
    pub cycle_len: f64,
    /// automatic boron letdown (routine dilution) when rods are in AUTO
    pub boron_auto: bool,
    pub diluted_ppm: f64,
    pub outage: Option<Outage>,
    pub outages: u32,
}

impl Default for FuelCycle {
    fn default() -> Self {
        Self { cycle: 14, burnup: 120.0, cycle_len: CYCLE_EFPD, boron_auto: true, diluted_ppm: 0.0, outage: None, outages: 0 }
    }
}

impl FuelCycle {
    /// burn-up reactivity relative to the reference (start of the simulated plant)
    pub fn rho(&self) -> f64 {
        -BURN_PCM * self.burnup / self.cycle_len
    }
    pub fn left(&self) -> f64 {
        self.cycle_len - self.burnup
    }
}
