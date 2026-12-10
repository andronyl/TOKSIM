//! Collider process values, historian channels and the rationalised alarm list
//! (the collider control system uses modern ISA-18.2 alarm management).
use serde::{Deserialize, Serialize};

use super::{BeamMode, ColMalfunction, Collider, Daq, F_REV, Hv, Priority, SIGMA_INEL, SectorState};
use crate::control::alarms::{AlarmDef, alarm};

/// The collider values that displays, alarms and the historian read.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ColView {
    /// Time \[s\].
    pub t: f64,
    /// Operating mode.
    pub mode: String,
    /// Whether beam.
    pub beam: bool,
    /// Energy.
    pub energy: f64,
    /// Beta star.
    pub beta_star: f64,
    /// B1 current.
    pub i_b1: f64,
    /// B2 current.
    pub i_b2: f64,
    /// Bunches.
    pub bunches: u32,
    /// Emit.
    pub emit: f64,
    /// Stored \[MJ\].
    pub stored_mj: f64,
    /// Luminosity.
    pub lumi: [f64; 4],
    /// Luminosity total.
    pub lumi_total: f64,
    /// Pileup.
    pub pileup: f64,
    /// Loss.
    pub loss: f64,
    /// Loss peak.
    pub loss_peak: f64,
    /// Beam loss monitor factor.
    pub blm_factor: f64,
    /// Orbit.
    pub orbit: f64,
    /// Tune.
    pub tune: f64,
    /// Whether permit.
    pub permit: bool,
    /// Masked.
    pub masked: usize,
    /// Whether RF.
    pub rf: bool,
    /// Whether beam dump.
    pub lbds: bool,
    /// Dump block temperature.
    pub tde_temp: f64,
    /// Whether dump pending.
    pub dump_pending: bool,
    /// Sector temperature maximum.
    pub sector_temp_max: f64,
    /// Sector temperature.
    pub sector_temp: [f64; 8],
    /// Sector on.
    pub sector_on: [bool; 8],
    /// Sectors quench.
    pub sectors_quench: usize,
    /// Sectors damaged.
    pub sectors_damaged: usize,
    /// Sectors cryogenic lost.
    pub sectors_cryo_lost: usize,
    /// Oxygen minimum.
    pub o2_min: f64,
    /// Whether helium release.
    pub he_release: bool,
    /// Whether it is precycled.
    pub precycled: bool,
    /// Whether access.
    pub access: bool,
    /// Whether patrol is healthy.
    pub patrol_ok: bool,
    /// Whether breach.
    pub breach: bool,
    /// Person dose.
    pub person_dose: f64,
    /// Whether injector is healthy.
    pub injector_ok: bool,
    /// Whether orbit feedback.
    pub orbit_fb: bool,
    /// Whether tune feedback.
    pub tune_fb: bool,
    /// Whether collimator is healthy.
    pub coll_ok: bool,
    /// Whether experiment high voltage on injection.
    pub exp_hv_on_injection: bool,
    /// Experiment not ready.
    pub exp_not_ready: usize,
    /// Experiment busy.
    pub exp_busy: usize,
    /// Experiment damage.
    pub exp_damage: f64,
    /// Whether solenoid low.
    pub solenoid_low: bool,
    /// Delivered.
    pub delivered: f64,
    /// Recorded.
    pub recorded: f64,
    /// Significance.
    pub significance: f64,
    /// Power \[MW\].
    pub power_mw: f64,
    /// Whether grid.
    pub grid: bool,
}

impl Collider {
    /// Update the view.
    pub fn update_view(&mut self) {
        let v = &mut self.v;
        v.t = self.t;
        v.mode = self.mode.label().into();
        v.beam = self.beams.iter().any(super::Beam::present);
        v.energy = self.energy;
        v.beta_star = self.beta_star;
        v.i_b1 = self.beams[0].protons() / 1e14;
        v.i_b2 = self.beams[1].protons() / 1e14;
        v.bunches = self.beams[0].n_bunches.max(self.beams[1].n_bunches);
        v.emit = 0.5 * (self.beams[0].emit + self.beams[1].emit);
        v.stored_mj = self.stored_mj;
        for k in 0..4 {
            v.lumi[k] = self.exps[k].lumi;
        }
        v.lumi_total = v.lumi.iter().sum();
        let nb = f64::from(v.bunches.max(1));
        v.pileup = v.lumi[0] * 1e34 * SIGMA_INEL / (nb * F_REV);
        v.loss = self.loss;
        v.loss_peak = self.loss_peak;
        v.blm_factor = self.blm_factor;
        v.orbit = self.orbit_rms;
        v.tune = self.tune_dev;
        v.permit = self.permit;
        v.masked = self.masked.len();
        v.rf = self.rf_ok && self.rf_on;
        v.lbds = self.lbds_armed;
        v.tde_temp = self.tde_temp;
        v.dump_pending = self.dump_pending.is_some();
        for i in 0..8 {
            v.sector_temp[i] = self.sectors[i].temp;
            v.sector_on[i] = matches!(self.sectors[i].state, SectorState::On | SectorState::Ramping);
        }
        v.sector_temp_max = v.sector_temp.iter().copied().fold(0.0, f64::max);
        v.sectors_quench = self.sectors.iter().filter(|s| s.state == SectorState::Quench).count();
        v.sectors_damaged = self.sectors.iter().filter(|s| s.state == SectorState::Damaged).count();
        v.sectors_cryo_lost = self.sectors.iter().filter(|s| s.cryo_tripped || !s.cryo_on || s.temp > 2.15).count();
        v.o2_min = self.sectors.iter().map(|s| s.o2).fold(21.0, f64::min);
        v.he_release = self.sectors.iter().any(|s| s.he_released > 100.0);
        v.precycled = self.precycled;
        v.access = self.access_mode;
        v.patrol_ok = self.patrol_ok;
        v.breach = self.breach;
        v.person_dose = self.person_dose;
        v.injector_ok = self.injector_ok && !self.faults.contains(&ColMalfunction::InjectorFault);
        v.orbit_fb = self.orbit_fb;
        v.tune_fb = self.tune_fb;
        v.coll_ok = self.coll_ok && !self.faults.contains(&ColMalfunction::CollimatorFault);
        let injecting = matches!(self.mode, BeamMode::Injection | BeamMode::Setup);
        v.exp_hv_on_injection = injecting && self.exps.iter().any(|x| x.hv == Hv::On);
        v.exp_not_ready = self.exps.iter().filter(|x| !x.inj_ready).count();
        v.exp_busy = self.exps.iter().filter(|x| x.daq == Daq::Busy).count();
        v.exp_damage = self.exps.iter().map(|x| x.damage).fold(0.0, f64::max);
        v.solenoid_low = self.exps.iter().any(|x| x.solenoid_on && x.solenoid < 0.9 && x.ip != 8) || self.exps.iter().any(|x| !x.solenoid_on && x.ip != 8);
        v.delivered = self.exps[0].delivered;
        v.recorded = self.exps[0].recorded;
        v.significance = self.exps[0].significance.max(self.exps[2].significance);
        v.power_mw = self.power_mw;
        v.grid = self.grid;
    }
}

/// Reads one historian channel from a collider view.
pub type ColChannelFn = fn(&ColView) -> f64;

macro_rules! ch {
    ($name:literal, $unit:literal, $e:expr) => {
        ($name, $unit, $e as ColChannelFn)
    };
}

/// Collider historian channels: (name, unit, reader).
pub const COL_CHANNELS: &[(&str, &str, ColChannelFn)] = &[
    ch!("energy", "GeV", |v| v.energy),
    ch!("i_b1", "1e14 p", |v| v.i_b1),
    ch!("i_b2", "1e14 p", |v| v.i_b2),
    ch!("beta_star", "m", |v| v.beta_star),
    ch!("lumi_gpda", "1e34", |v| v.lumi[0]),
    ch!("lumi_hix", "1e34", |v| v.lumi[1]),
    ch!("lumi_gpdb", "1e34", |v| v.lumi[2]),
    ch!("lumi_fwd", "1e34", |v| v.lumi[3]),
    ch!("loss", "x thr", |v| v.loss),
    ch!("orbit", "um", |v| v.orbit),
    ch!("emit", "um", |v| v.emit),
    ch!("stored", "MJ", |v| v.stored_mj),
    ch!("temp_max", "K", |v| v.sector_temp_max),
    ch!("o2_min", "%", |v| v.o2_min),
    ch!("pileup", "-", |v| v.pileup),
    ch!("delivered", "pb-1", |v| v.delivered),
    ch!("recorded", "pb-1", |v| v.recorded),
    ch!("power", "MW", |v| v.power_mw),
    ch!("tde", "C", |v| v.tde_temp),
];

/// Index of a collider historian channel by name.
pub fn col_channel(name: &str) -> Option<usize> {
    COL_CHANNELS.iter().position(|c| c.0 == name)
}

/// The collider's alarm definitions.
pub fn col_alarms() -> Vec<AlarmDef<ColView>> {
    vec![
        alarm!("HCR-BLM-HI", High, "BEAM LOSS", "beam losses above 50 % of the dump threshold", 0.5, |v: &ColView| v.beam && v.loss > 0.5 * v.blm_factor,
            cause: "Orbit or tune excursion, collimator setting, UFO activity or RF problem.",
            cons: "Beam dump by the BLM system; quench if the thresholds are raised.",
            resp: "Check orbit and tune feedbacks and collimator status; prepare to dump.", proc: "HCR-OP-04"),
        alarm!("HCR-BLM-THR", High, "BEAM LOSS", "BLM thresholds raised above nominal", 2.0, |v: &ColView| v.blm_factor > 1.05,
            cause: "Engineer changed the BLM threshold factor.",
            cons: "Losses can quench magnets before the beam is dumped.",
            resp: "Restore nominal thresholds unless covered by an approved MD procedure.", proc: "HCR-MP-02"),
        alarm!("HCR-BIS-MASK", Medium, "MACHINE PROTECTION", "beam interlock inputs masked", 1.0, |v: &ColView| v.masked > 0,
            cause: "Interlock inputs masked by an engineer.",
            cons: "A masked failure will not dump the beam.",
            resp: "Unmask before injecting above safe-beam intensity.", proc: "HCR-MP-01"),
        alarm!("HCR-PERMIT", High, "MACHINE PROTECTION", "beam permit FALSE", 0.0, |v: &ColView| !v.permit && v.mode != "NO BEAM" && v.mode != "RECOVERY" && v.mode != "BEAM DUMP",
            cause: "One or more interlock inputs not OK.",
            cons: "No injection; circulating beam is dumped.",
            resp: "Read the BIS display for the failing input.", proc: "HCR-MP-01"),
        alarm!("HCR-DUMP-FAIL", Emergency, "MACHINE PROTECTION", "BEAM DUMP REQUEST NOT EXECUTED", 0.0, |v: &ColView| v.dump_pending,
            cause: "Beam dump kickers did not fire on either trigger channel.",
            cons: "Uncontrolled loss of the circulating beam within seconds: magnet and vacuum destruction.",
            resp: "Manual dump from both LBDS consoles; abort ramp; no further action possible.", proc: "HCR-MP-05",
            pa: "Attention collider control room. Beam dump failure."),
        alarm!("HCR-QUENCH", High, "QPS", "magnet quench in progress", 0.0, |v: &ColView| v.sectors_quench > 0,
            cause: "Training quench, beam-induced quench or cryogenic disturbance.",
            cons: "Beam dumped; energy extraction; cryo recovery of several hours.",
            resp: "Follow quench recovery; check QPS post-mortem; precycle before the next fill.", proc: "HCR-OP-07"),
        alarm!("HCR-SECTOR-DMG", Emergency, "QPS", "sector damaged - magnets out of service", 0.0, |v: &ColView| v.sectors_damaged > 0,
            cause: "Splice burn-through, undetected quench or uncontrolled beam loss.",
            cons: "Months of repair; no beam.",
            resp: "Secure the sector; ODH evacuation; open repair work.", proc: "HCR-EM-01",
            pa: "Attention all personnel. Major incident in the collider tunnel."),
        alarm!("HCR-CRYO", High, "CRYO", "sector above 2.15 K - cryo conditions lost", 2.0, |v: &ColView| v.sectors_cryo_lost > 0,
            cause: "Cryoplant trip, loss of power or quench.",
            cons: "Powering interlock: circuits discharge; no beam until recovered.",
            resp: "Restart the cryoplant; recovery from 4.5 K takes hours.", proc: "HCR-OP-08"),
        alarm!("HCR-ODH", Emergency, "SAFETY", "oxygen deficiency in the tunnel", 1.0, |v: &ColView| v.o2_min < 19.5,
            cause: "Helium release into the tunnel.",
            cons: "Asphyxiation hazard for anyone in the tunnel.",
            resp: "Evacuate the tunnel; no access until oxygen above 19.5 %.", proc: "HCR-EM-02",
            pa: "Attention all personnel. Oxygen deficiency in the collider tunnel. Evacuate the tunnel immediately."),
        alarm!("HCR-ACCESS", Emergency, "SAFETY", "access violation: person in the beam zone", 0.0, |v: &ColView| v.breach,
            cause: "Access door forced or interlock fault.",
            cons: "Radiation exposure if beam is present.",
            resp: "Dump the beam; send radiation protection; search the zone.", proc: "HCR-EM-03",
            pa: "Attention all personnel. Access violation in the collider tunnel."),
        alarm!("HCR-ORBIT", Medium, "BEAM", "orbit RMS above 100 um", 2.0, |v: &ColView| v.beam && v.orbit > 100.0,
            cause: "Orbit feedback off or failed; magnet drift.",
            cons: "Losses rise; software interlock at 300 um at high energy.",
            resp: "Re-enable orbit feedback; correct the orbit.", proc: "HCR-OP-03"),
        alarm!("HCR-FB-OFF", Low, "BEAM", "orbit or tune feedback off", 5.0, |v: &ColView| v.beam && (!v.orbit_fb || !v.tune_fb),
            cause: "Feedback switched off.",
            cons: "Orbit and tune drift during the ramp and squeeze.",
            resp: "Re-enable feedbacks before ramp.", proc: "HCR-OP-03"),
        alarm!("HCR-RF", High, "RF", "RF off or tripped with beam", 0.0, |v: &ColView| v.beam && !v.rf,
            cause: "Cavity trip or klystron fault.",
            cons: "Debunching and losses; dump.",
            resp: "Reset the RF; dump the beam if losses rise.", proc: "HCR-OP-05"),
        alarm!("HCR-LBDS", High, "MACHINE PROTECTION", "beam dump system not armed", 1.0, |v: &ColView| !v.lbds,
            cause: "LBDS disarmed.",
            cons: "No injection permitted.",
            resp: "Arm the beam dump system.", proc: "HCR-MP-05"),
        alarm!("HCR-TDE", Medium, "MACHINE PROTECTION", "dump block temperature high", 5.0, |v: &ColView| v.tde_temp > 400.0,
            cause: "Repeated high-energy dumps.",
            cons: "Dump block damage above 800 C.",
            resp: "Wait for the dump block to cool before refilling.", proc: "HCR-MP-05"),
        alarm!("HCR-HV-INJ", High, "EXPERIMENTS", "detector high voltage ON during injection", 1.0, |v: &ColView| v.exp_hv_on_injection,
            cause: "Experiment did not put its detector in a safe state.",
            cons: "Injection losses can damage silicon trackers.",
            resp: "Experiment shifter: HV to STANDBY before injection.", proc: "HCR-EX-01"),
        alarm!("HCR-EXP-READY", Low, "EXPERIMENTS", "experiment not ready for injection", 10.0, |v: &ColView| v.exp_not_ready > 0 && (v.mode == "INJECTION PHYSICS BEAM" || v.mode == "SETUP"),
            cause: "Handshake not answered by an experiment.",
            cons: "Injection inhibited (BIS EXPERIMENTS input).",
            resp: "Call the experiment control room.", proc: "HCR-EX-01"),
        alarm!("HCR-EXP-DAQ", Low, "EXPERIMENTS", "experiment DAQ busy (dead time)", 30.0, |v: &ColView| v.exp_busy > 0,
            cause: "Backpressure in an experiment's data acquisition.",
            cons: "Luminosity not recorded.",
            resp: "Experiment shifter: resync the DAQ.", proc: "HCR-EX-02"),
        alarm!("HCR-EXP-DMG", High, "EXPERIMENTS", "detector damage recorded", 0.0, |v: &ColView| v.exp_damage > 0.01,
            cause: "Beam losses with detector high voltage on.",
            cons: "Permanent loss of detector channels.",
            resp: "Review handshake procedure.", proc: "HCR-EX-01"),
        alarm!("HCR-PRECYCLE", Low, "POWERING", "precycle required before injection", 5.0, |v: &ColView| !v.precycled && v.mode == "NO BEAM",
            cause: "Magnets were discharged since the last precycle.",
            cons: "Field reproducibility lost: losses during the ramp.",
            resp: "Run the precycle.", proc: "HCR-OP-02"),
        alarm!("HCR-POWER", Emergency, "ELECTRICAL", "collider supply lost", 0.5, |v: &ColView| !v.grid,
            cause: "Site 154 kV grid lost.",
            cons: "Fast power abort; cryo stops; sectors warm up.",
            resp: "Wait for supply; restart cryoplants first.", proc: "HCR-EM-04"),
    ]
}
