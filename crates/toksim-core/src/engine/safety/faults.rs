//! Protection functions and instructor malfunctions.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

// ===================================================================== protection
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProtFn {
    FwFlowLow,
    DivFlowLow,
    VesselPressure,
    LossOfPower,
    CoolantTemp,
    TfMargin,
    CryostatVacuum,
    VaultPressure,
    LocaIsolation,
    FireHcd,
}

impl ProtFn {
    pub const ALL: [ProtFn; 10] = [
        ProtFn::FwFlowLow,
        ProtFn::DivFlowLow,
        ProtFn::VesselPressure,
        ProtFn::LossOfPower,
        ProtFn::CoolantTemp,
        ProtFn::TfMargin,
        ProtFn::CryostatVacuum,
        ProtFn::VaultPressure,
        ProtFn::LocaIsolation,
        ProtFn::FireHcd,
    ];
    /// (tag, condition, action, bypassable)
    pub fn data(self) -> (&'static str, &'static str, &'static str, bool) {
        match self {
            ProtFn::FwFlowLow => ("PPS-01", "first wall coolant flow < 60 % with plasma", "fire DMS, fast shutdown", true),
            ProtFn::DivFlowLow => ("PPS-02", "divertor coolant flow < 60 % with plasma", "fast shutdown (DMS below 30 %)", true),
            ProtFn::VesselPressure => ("PPS-03", "vessel pressure > 1e-2 Pa with plasma", "fire DMS", false),
            ProtFn::LossOfPower => ("PPS-04", "class IV power lost with plasma", "fast shutdown", false),
            ProtFn::CoolantTemp => ("PPS-05", "primary outlet temperature above limit", "fast shutdown", true),
            ProtFn::TfMargin => ("PPS-06", "TF margin < 0.6 K with cryo capacity reduced", "soft stop", true),
            ProtFn::CryostatVacuum => ("SIC-01", "cryostat pressure > 1 Pa with TF energised", "TF fast discharge", false),
            ProtFn::VaultPressure => ("SIC-02", "vault pressure > 2 kPa (ex-vessel break)", "isolate cooling loops", false),
            ProtFn::LocaIsolation => ("SIC-03", "vessel pressure > 5 kPa with in-vessel break", "isolate affected loop", false),
            ProtFn::FireHcd => ("PPS-07", "fire in H&CD power supply hall with plasma", "fast shutdown", true),
        }
    }
    pub fn tag(self) -> &'static str {
        self.data().0
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Protection {
    pub bypass: BTreeMap<ProtFn, bool>,
    pub demand: BTreeMap<ProtFn, bool>,
    pub(super) timers: BTreeMap<ProtFn, f64>,
    pub trip_latched: bool,
    pub first_out: Option<(f64, String)>,
    pub history: Vec<(f64, ProtFn, bool)>,
}

impl Protection {
    pub fn bypass_count(&self) -> usize {
        self.bypass.values().filter(|b| **b).count()
    }
    pub fn is_bypassed(&self, f: ProtFn) -> bool {
        self.bypass.get(&f).copied().unwrap_or(false)
    }
}

// ===================================================================== malfunctions
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Malfunction {
    NbiSource,
    NbiTrip,
    Gyrotrons,
    IcrhArc,
    VsPs,
    Fringe,
    ValveOpen,
    PelletJam,
    CryoCompressor,
    FwPumpTrip,
    FwPumpsBoth,
    TfQuench,
    TfQuenchUndetected,
    Grid,
    Sbo,
    DieselFailStart,
    TritProc,
    TritLeak,
    WFlake,
    LocaInSmall,
    LocaInLarge,
    LocaEx,
    AirIngress,
    DivCassetteLeak,
    CryostatHe,
    DsFail,
    FireTransformer,
    FireCableA,
    FireHcd,
    HeatSinkLoss,
    TurbineTrip,
    RunawayDisruption,
    Pressuriser,
}

impl Malfunction {
    pub const ALL: [Malfunction; 33] = [
        Malfunction::NbiSource,
        Malfunction::NbiTrip,
        Malfunction::Gyrotrons,
        Malfunction::IcrhArc,
        Malfunction::VsPs,
        Malfunction::Fringe,
        Malfunction::ValveOpen,
        Malfunction::PelletJam,
        Malfunction::CryoCompressor,
        Malfunction::FwPumpTrip,
        Malfunction::FwPumpsBoth,
        Malfunction::TfQuench,
        Malfunction::TfQuenchUndetected,
        Malfunction::Grid,
        Malfunction::Sbo,
        Malfunction::DieselFailStart,
        Malfunction::TritProc,
        Malfunction::TritLeak,
        Malfunction::WFlake,
        Malfunction::LocaInSmall,
        Malfunction::LocaInLarge,
        Malfunction::LocaEx,
        Malfunction::AirIngress,
        Malfunction::DivCassetteLeak,
        Malfunction::CryostatHe,
        Malfunction::DsFail,
        Malfunction::FireTransformer,
        Malfunction::FireCableA,
        Malfunction::FireHcd,
        Malfunction::HeatSinkLoss,
        Malfunction::TurbineTrip,
        Malfunction::RunawayDisruption,
        Malfunction::Pressuriser,
    ];
    /// (key, category, description)
    pub fn data(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Malfunction::NbiSource => ("nbi_source", "H&CD", "NBI: ion source failure (one injector out of service)"),
            Malfunction::NbiTrip => ("nbi_trip", "H&CD", "NBI: high-voltage breakdown trip"),
            Malfunction::Gyrotrons => ("gyrotron", "H&CD", "ECRH: four gyrotrons fail"),
            Malfunction::IcrhArc => ("icrh_arc", "H&CD", "ICRH: antenna arc trip"),
            Malfunction::VsPs => ("vs_ps", "MAGNETS", "PF: vertical stability converter fault"),
            Malfunction::Fringe => ("fringe", "DIAGNOSTICS", "interferometer fringe jump"),
            Malfunction::ValveOpen => ("valve", "FUELLING", "D2 gas valve fails open"),
            Malfunction::PelletJam => ("pellet", "FUELLING", "pellet injector jam"),
            Malfunction::CryoCompressor => ("cryo", "CRYO", "cryoplant main compressor trip (capacity 30 %)"),
            Malfunction::FwPumpTrip => ("pump", "COOLING", "first wall coolant pump B trip"),
            Malfunction::FwPumpsBoth => ("pumps_both", "COOLING", "both first wall coolant pumps trip (loss of flow)"),
            Malfunction::TfQuench => ("quench", "MAGNETS", "TF coil quench"),
            Malfunction::TfQuenchUndetected => ("quench_qds", "MAGNETS", "TF quench with quench detection failed (arc)"),
            Malfunction::Grid => ("grid", "ELECTRICAL", "loss of off-site power"),
            Malfunction::Sbo => ("sbo", "ELECTRICAL", "station blackout: grid loss + both diesels fail to start"),
            Malfunction::DieselFailStart => ("edg_fts", "ELECTRICAL", "diesel A latent fail-to-start"),
            Malfunction::TritProc => ("trit_proc", "TRITIUM", "exhaust processing unavailable"),
            Malfunction::TritLeak => ("trit_leak", "TRITIUM", "tritium plant process leak into tritium building"),
            Malfunction::WFlake => ("w_flake", "PFC", "tungsten flake falls into plasma"),
            Malfunction::LocaInSmall => ("loca_in_s", "IN-VESSEL", "in-vessel coolant leak, small (first wall)"),
            Malfunction::LocaInLarge => ("loca_in_l", "IN-VESSEL", "in-vessel coolant leak, large break (first wall)"),
            Malfunction::LocaEx => ("loca_ex", "COOLING", "ex-vessel coolant pipe break in the vault"),
            Malfunction::AirIngress => ("air", "VACUUM", "air ingress through a cracked port window"),
            Malfunction::DivCassetteLeak => ("div_leak", "IN-VESSEL", "divertor cassette cooling pipe leak"),
            Malfunction::CryostatHe => ("cryostat_he", "CRYO", "TF quench with quench-line relief failed (He into cryostat)"),
            Malfunction::DsFail => ("ds_fail", "CONFINEMENT", "both detritiation trains latent fail-to-start"),
            Malfunction::FireTransformer => ("fire_mt", "FIRE", "fire: main transformer"),
            Malfunction::FireCableA => ("fire_cable", "FIRE", "fire: cable gallery train A"),
            Malfunction::FireHcd => ("fire_hcd", "FIRE", "fire: H&CD power supply hall"),
            Malfunction::HeatSinkLoss => ("heat_sink", "BOP", "loss of ultimate heat sink (cooling towers)"),
            Malfunction::TurbineTrip => ("turbine", "BOP", "turbine-generator trip"),
            Malfunction::RunawayDisruption => ("re_disr", "PLASMA", "unmitigated disruption with runaway beam"),
            Malfunction::Pressuriser => ("pzr", "COOLING", "first wall loop pressuriser heater failure"),
        }
    }
    pub fn key(self) -> &'static str {
        self.data().0
    }
    pub fn category(self) -> &'static str {
        self.data().1
    }
    pub fn description(self) -> &'static str {
        self.data().2
    }
    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.key() == k)
    }
}
