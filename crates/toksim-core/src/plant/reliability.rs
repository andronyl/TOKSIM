//! Component reliability: random failures at realistic rates, wear-out, latent
//! (hidden) failures revealed on demand, and failure history.
use serde::{Deserialize, Serialize};

use crate::rng::Rng;

/// A plant component that can fail.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Comp {
    /// NBI source.
    NbiSource,
    /// NBI accelerator.
    NbiAccelerator,
    /// Gyrotron.
    Gyrotron,
    /// ICRH matching.
    IcrhMatching,
    /// VS power supply.
    VsPowerSupply,
    /// First wall pump A.
    FwPumpA,
    /// First wall pump B.
    FwPumpB,
    /// Div pump A.
    DivPumpA,
    /// Div pump B.
    DivPumpB,
    /// D 2 valve.
    D2Valve,
    /// Pellet injector.
    PelletInjector,
    /// Cryo compressor.
    CryoCompressor,
    /// Torus cryopump.
    TorusCryopump,
    /// Quench detection.
    QuenchDetection,
    /// Interferometer.
    Interferometer,
    /// Diesel A.
    DieselA,
    /// Diesel B.
    DieselB,
    /// Detritiation A.
    DetritiationA,
    /// Detritiation B.
    DetritiationB,
    /// Main transformer.
    MainTransformer,
    /// Offsite grid.
    OffsiteGrid,
    /// First wall pipe.
    FirstWallPipe,
    /// Divertor cassette.
    DivertorCassette,
    /// Port window.
    PortWindow,
    /// Cable train A.
    CableTrainA,
    /// Cable train B.
    CableTrainB,
    /// Tritium processing.
    TritiumProcessing,
    /// Turbine.
    Turbine,
    /// Quench line relief.
    QuenchLineRelief,
    /// H&CD power supply.
    HcdPowerSupply,
    /// Pressuriser.
    Pressuriser,
    /// Cryostat seal.
    CryostatSeal,
}

impl Comp {
    /// Every variant, in display order.
    pub const ALL: [Comp; 32] = [
        Comp::NbiSource,
        Comp::NbiAccelerator,
        Comp::Gyrotron,
        Comp::IcrhMatching,
        Comp::VsPowerSupply,
        Comp::FwPumpA,
        Comp::FwPumpB,
        Comp::DivPumpA,
        Comp::DivPumpB,
        Comp::D2Valve,
        Comp::PelletInjector,
        Comp::CryoCompressor,
        Comp::TorusCryopump,
        Comp::QuenchDetection,
        Comp::Interferometer,
        Comp::DieselA,
        Comp::DieselB,
        Comp::DetritiationA,
        Comp::DetritiationB,
        Comp::MainTransformer,
        Comp::OffsiteGrid,
        Comp::FirstWallPipe,
        Comp::DivertorCassette,
        Comp::PortWindow,
        Comp::CableTrainA,
        Comp::CableTrainB,
        Comp::TritiumProcessing,
        Comp::Turbine,
        Comp::QuenchLineRelief,
        Comp::HcdPowerSupply,
        Comp::Pressuriser,
        Comp::CryostatSeal,
    ];

    /// (tag, description, system, base failure rate \[1/h in service\], repair time \[h\], latent)
    pub fn data(self) -> (&'static str, &'static str, &'static str, f64, f64, bool) {
        match self {
            Comp::NbiSource => ("HNB-SRC-1", "NBI negative-ion source", "H&CD", 1.0 / 400.0, 72.0, false),
            Comp::NbiAccelerator => ("HNB-ACC-1", "NBI accelerator grid (HV holding)", "H&CD", 1.0 / 1500.0, 240.0, false),
            Comp::Gyrotron => ("EC-GYR", "gyrotron (any unit)", "H&CD", 1.0 / 150.0, 48.0, false),
            Comp::IcrhMatching => ("IC-MTS-1", "ICRH matching network / vacuum transmission line", "H&CD", 1.0 / 3000.0, 96.0, false),
            Comp::VsPowerSupply => ("PF-VS3-PS", "vertical stability power converter VS3", "MAGNETS", 1.0 / 20000.0, 24.0, false),
            Comp::FwPumpA => ("FW-P-A", "first wall/blanket main coolant pump A", "COOLING", 1.0 / 10000.0, 48.0, false),
            Comp::FwPumpB => ("FW-P-B", "first wall/blanket main coolant pump B", "COOLING", 1.0 / 10000.0, 48.0, false),
            Comp::DivPumpA => ("DIV-P-A", "divertor main coolant pump A", "COOLING", 1.0 / 10000.0, 48.0, false),
            Comp::DivPumpB => ("DIV-P-B", "divertor main coolant pump B", "COOLING", 1.0 / 10000.0, 48.0, false),
            Comp::D2Valve => ("GV-D2", "D2 gas injection valve", "FUELLING", 1.0 / 60000.0, 8.0, false),
            Comp::PelletInjector => ("PI-1", "pellet injector extruder", "FUELLING", 1.0 / 300.0, 6.0, false),
            Comp::CryoCompressor => ("CRY-C-1", "cryoplant main compressor", "CRYO", 1.0 / 6000.0, 36.0, false),
            Comp::TorusCryopump => ("VV-CP-3", "torus cryopump 3", "VACUUM", 1.0 / 15000.0, 72.0, false),
            Comp::QuenchDetection => ("QDS-TF", "TF quench detection channel", "MAGNETS", 1.0 / 60000.0, 12.0, true),
            Comp::Interferometer => ("DIA-INT", "density interferometer", "DIAGNOSTICS", 1.0 / 150.0, 1.0, false),
            Comp::DieselA => ("EDG-A", "emergency diesel generator A", "ELECTRICAL", 1.0 / 30000.0, 24.0, true),
            Comp::DieselB => ("EDG-B", "emergency diesel generator B", "ELECTRICAL", 1.0 / 30000.0, 24.0, true),
            Comp::DetritiationA => ("DS-F-A", "detritiation system train A fan", "CONFINEMENT", 1.0 / 40000.0, 24.0, true),
            Comp::DetritiationB => ("DS-F-B", "detritiation system train B fan", "CONFINEMENT", 1.0 / 40000.0, 24.0, true),
            Comp::MainTransformer => ("MT-1", "main step-down transformer 1", "ELECTRICAL", 1.0 / 150000.0, 720.0, false),
            Comp::OffsiteGrid => ("GRID", "154 kV off-site grid connection", "ELECTRICAL", 1.0 / 8000.0, 0.5, false),
            Comp::FirstWallPipe => ("FW-PIPE", "first wall cooling channel weld", "IN-VESSEL", 1.0 / 2.0e6, 2880.0, false),
            Comp::DivertorCassette => ("DIV-CAS", "divertor cassette cooling pipe", "IN-VESSEL", 1.0 / 4.0e5, 720.0, false),
            Comp::PortWindow => ("VV-PORT", "vacuum boundary (port window / bellows)", "VACUUM", 1.0 / 1.0e6, 480.0, false),
            Comp::CableTrainA => ("CBL-A", "cable route essential train A", "ELECTRICAL", 1.0 / 2.0e6, 336.0, false),
            Comp::CableTrainB => ("CBL-B", "cable route essential train B", "ELECTRICAL", 1.0 / 2.0e6, 336.0, false),
            Comp::TritiumProcessing => ("TP-ISS", "tritium plant isotope separation column", "TRITIUM", 1.0 / 2.0e5, 168.0, false),
            Comp::Turbine => ("TG-1", "turbine-generator", "BOP", 1.0 / 4000.0, 24.0, false),
            Comp::QuenchLineRelief => ("QL-RV", "magnet quench line relief valve", "CRYO", 1.0 / 2.0e5, 48.0, true),
            Comp::HcdPowerSupply => ("HV-PS", "H&CD high-voltage power supply", "H&CD", 1.0 / 20000.0, 72.0, false),
            Comp::Pressuriser => ("FW-PZR", "first wall loop pressuriser heaters", "COOLING", 1.0 / 30000.0, 24.0, false),
            Comp::CryostatSeal => ("CR-SEAL", "cryostat vacuum seal", "CRYO", 1.0 / 2.0e5, 240.0, false),
        }
    }
    /// Tag.
    pub fn tag(self) -> &'static str {
        self.data().0
    }
    /// Description shown to the instructor.
    pub fn description(self) -> &'static str {
        self.data().1
    }
    /// System.
    pub fn system(self) -> &'static str {
        self.data().2
    }
    /// Repair hours.
    pub fn repair_hours(self) -> f64 {
        self.data().4
    }
    /// Latent.
    pub fn latent(self) -> bool {
        self.data().5
    }
}

/// Reliability record of one component.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CompRecord {
    /// Comp.
    pub comp: Comp,
    /// Whether it has failed.
    pub failed: bool,
    /// Whether latent failed.
    pub latent_failed: bool,
    /// Failure conditions.
    pub failures: u32,
    /// Service hours.
    pub service_hours: f64,
    /// Wear.
    pub wear: f64,
    /// Last failure, if any.
    pub last_failure: Option<f64>,
}

/// Random component failures and their records.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reliability {
    /// Records.
    #[serde(deserialize_with = "de_records")]
    pub records: Vec<CompRecord>,
    /// Multiplier.
    pub multiplier: f64,
    /// Whether it is enabled.
    pub enabled: bool,
    acc: f64,
}

impl CompRecord {
    /// A new, healthy component record.
    pub fn new(comp: Comp) -> Self {
        CompRecord { comp, failed: false, latent_failed: false, failures: 0, service_hours: 0.0, wear: 0.0, last_failure: None }
    }
}

fn de_records<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<CompRecord>, D::Error> {
    let v = <Vec<CompRecord> as serde::Deserialize>::deserialize(d)?;
    Ok(crate::keyed::complete(v, &Comp::ALL, |r| r.comp, CompRecord::new))
}

impl Default for Reliability {
    fn default() -> Self {
        Self { records: Comp::ALL.iter().map(|&c| CompRecord::new(c)).collect(), multiplier: 1.0, enabled: true, acc: 0.0 }
    }
}

impl Reliability {
    /// Rec.
    pub fn rec(&self, c: Comp) -> &CompRecord {
        &self.records[crate::keyed::slot(&Comp::ALL, c)]
    }
    /// Mutable access to the rec.
    pub fn rec_mut(&mut self, c: Comp) -> &mut CompRecord {
        &mut self.records[crate::keyed::slot(&Comp::ALL, c)]
    }
    /// Whether whether it has failed.
    pub fn is_failed(&self, c: Comp) -> bool {
        let r = self.rec(c);
        r.failed || r.latent_failed
    }

    /// Evaluate random failures once per simulated second.
    /// `in_service(c)` gives a stress factor (0 = not in service), including wear terms.
    pub fn step(&mut self, dt: f64, t: f64, rng: &mut Rng, stress: impl Fn(Comp) -> f64) -> Vec<Comp> {
        self.acc += dt;
        let mut out = Vec::new();
        if self.acc < 1.0 {
            return out;
        }
        let h = self.acc / 3600.0;
        self.acc = 0.0;
        for r in &mut self.records {
            let s = stress(r.comp);
            if s <= 0.0 {
                continue;
            }
            r.service_hours += h;
            if !self.enabled || r.failed || r.latent_failed {
                continue;
            }
            let rate = r.comp.data().3 * self.multiplier * s * (1.0 + r.wear);
            if rng.chance(rate, h) {
                if r.comp.latent() {
                    r.latent_failed = true;
                } else {
                    r.failed = true;
                }
                r.failures += 1;
                r.last_failure = Some(t);
                out.push(r.comp);
            }
        }
        out
    }

    /// Force a failure (instructor malfunction or consequential damage).
    pub fn fail(&mut self, c: Comp, t: f64) -> bool {
        let r = self.rec_mut(c);
        if r.failed {
            return false;
        }
        if c.latent() {
            r.latent_failed = true;
        } else {
            r.failed = true;
        }
        r.failures += 1;
        r.last_failure = Some(t);
        true
    }

    /// Restore.
    pub fn restore(&mut self, c: Comp) {
        let r = self.rec_mut(c);
        r.failed = false;
        r.latent_failed = false;
        r.wear *= 0.2;
    }
}
