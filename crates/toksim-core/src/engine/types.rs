//! Engine data types: pulse phases, references, the pulse programme, measurements and pulse records.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

/// The pulse sequencer's phase.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Phase {
    /// Idle.
    #[default]
    Idle,
    /// Pre-pulse checks.
    PrePulseCheck,
    /// Gas prefill.
    GasPrefill,
    /// Breakdown.
    Breakdown,
    /// Current ramp-up.
    RampUp,
    /// Flat-top.
    FlatTop,
    /// Current ramp-down.
    RampDown,
    /// Termination.
    Termination,
    /// Recovering after a disruption.
    PostDisruption,
    /// Dwell / cs recharge.
    Dwell,
}

impl Phase {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Phase::Idle => "IDLE",
            Phase::PrePulseCheck => "PRE-PULSE CHECK",
            Phase::GasPrefill => "GAS PREFILL",
            Phase::Breakdown => "BREAKDOWN",
            Phase::RampUp => "CURRENT RAMP-UP",
            Phase::FlatTop => "FLAT-TOP",
            Phase::RampDown => "CURRENT RAMP-DOWN",
            Phase::Termination => "TERMINATION",
            Phase::PostDisruption => "POST-DISRUPTION",
            Phase::Dwell => "DWELL / CS RECHARGE",
        }
    }
    /// In pulse.
    pub fn in_pulse(self) -> bool {
        matches!(self, Phase::PrePulseCheck | Phase::GasPrefill | Phase::Breakdown | Phase::RampUp | Phase::FlatTop | Phase::RampDown | Phase::Termination)
    }
}

/// Waveform references the sequencer is following.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Refs {
    /// Plasma current \[MA\].
    pub ip: f64,
    /// Ip rate.
    pub ip_rate: f64,
    /// Electron density profile \[1e20 m^-3\].
    pub ne: f64,
    /// Fusion power.
    pub pfus: f64,
    /// Divertor heat flux.
    pub q_div: f64,
    /// Tritium fraction.
    pub ft: f64,
}

/// The pulse programme: what the next pulse should do.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Prog {
    /// NBI.
    pub nbi: f64,
    /// ECRH.
    pub ecrh: f64,
    /// ICRH.
    pub icrh: f64,
}

/// Measured values, as the control system sees them (with sensor noise and faults).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Meas {
    /// Plasma current \[MA\].
    pub ip: f64,
    /// Line-averaged density \[1e20 m^-3\].
    pub nbar: f64,
    /// Central electron temperature \[keV\].
    pub te0: f64,
    /// Central ion temperature \[keV\].
    pub ti0: f64,
    /// Radiated power \[MW\].
    pub p_rad: f64,
    /// Fusion power \[MW\].
    pub p_fus: f64,
    /// Stored thermal energy \[MJ\].
    pub w_th: f64,
    /// Loop voltage.
    pub v_loop: f64,
    /// Time fraction.
    pub f_t: f64,
    /// Effective charge.
    pub zeff: f64,
    /// Edge safety factor q95.
    pub q95: f64,
    /// Normalised beta.
    pub beta_n: f64,
    /// Risk.
    pub risk: f64,
    /// Divertor heat flux.
    pub q_div: f64,
    /// Time of surface \[s\].
    pub t_surf: f64,
    /// Whether fringe jump.
    pub fringe_jump: bool,
}

/// The record of one pulse, archived when it ends.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PulseRecord {
    /// Pulse number.
    pub pulse: u32,
    /// Time of start \[s\].
    pub t_start: f64,
    /// Scenario.
    pub scenario: String,
    /// Maximum ip.
    pub max_ip: f64,
    /// Maximum fusion power.
    pub max_pfus: f64,
    /// Maximum heat flux.
    pub max_q: f64,
    /// Maximum energy.
    pub max_w: f64,
    /// Fusion energy.
    pub e_fus: f64,
    /// Auxiliary energy.
    pub e_aux: f64,
    /// Time of flattop \[s\].
    pub t_flattop: f64,
    /// Elms.
    pub elms: u64,
    /// Disruption.
    pub disruption: String,
    /// Reason.
    pub reason: String,
    /// Mode time height.
    pub h_mode_time: f64,
    /// Burn time.
    pub burn_t: f64,
    /// Time of end \[s\].
    #[serde(default)]
    pub t_end: f64,
    /// Duration.
    #[serde(default)]
    pub duration: f64,
    /// Gross energy \[MWh\].
    #[serde(default)]
    pub e_gross_mwh: f64,
    /// Archive.
    #[serde(default)]
    pub archive: String,
}

/// Counters and memories the engine keeps between steps (sounds, last disruption, ...).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Internals {
    /// Trend accumulator.
    pub trend_acc: f64,
    /// H-alpha peak.
    pub halpha_peak: f64,
    /// Fusion power scale.
    pub pfus_scale: f64,
    /// Last disr, if any.
    pub last_disr: Option<DisruptionInfo>,
    /// Seed command.
    pub seed_cmd: f64,
    /// Whether fast.
    pub fast: bool,
    /// Greenwald fraction command.
    pub fg_cmd: f64,
    /// ELM high-intensity last.
    pub elm_hif_last: f64,
    /// Average heat flux.
    pub q_avg: f64,
    /// Time of vessel atm \[s\].
    pub t_vessel_atm: f64,
    /// Relative accumulator.
    pub rel_acc: f64,
    /// Ts accumulator.
    pub ts_acc: f64,
    /// Grid restore.
    pub grid_restore: f64,
    /// ELM sound.
    pub elm_sound: u32,
    /// Sawtooth sound.
    pub saw_sound: u32,
    /// Disruption sound.
    pub disruption_sound: u32,
    /// Pellet count.
    pub pellet_count: u64,
    /// Autosave accumulator.
    pub autosave_acc: f64,
}
