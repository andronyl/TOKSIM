//! Site utilities snapshot, alarm definitions and historian channels.
use serde::{Deserialize, Serialize};

use crate::control::alarms::{AlarmDef, Priority, alarm};

/// The utility values that displays, alarms and the historian read.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct UtilView {
    /// Time \[s\].
    pub t: f64,
    // electrical
    /// Freq.
    pub freq: f64,
    /// Rate of change of frequency.
    pub rocof: f64,
    /// Whether island.
    pub island: bool,
    /// Whether dead.
    pub dead: bool,
    /// Whether grid available.
    pub grid_avail: bool,
    /// Whether grid circuit breaker.
    pub grid_cb: bool,
    /// Under-frequency load shedding.
    pub ufls: u8,
    /// Feeders tripped.
    pub feeders_tripped: usize,
    /// Load power.
    pub p_load: f64,
    /// Import power.
    pub p_import: f64,
    /// SBR-1 power.
    pub p_smr: f64,
    /// Pulse power.
    pub p_pulse: f64,
    /// Unbuffered power.
    pub p_unbuffered: f64,
    /// Whether first wall available.
    pub fw_avail: bool,
    /// First wall energy.
    pub fw_energy: f64,
    /// SBR-1 swing.
    pub smr_swing: f64,
    /// Whether island armed.
    pub island_armed: bool,
    /// Island margin.
    pub island_margin: f64,
    // cryo
    /// Cryogenic cap.
    pub cryo_cap: f64,
    /// Cryogenic demand.
    pub cryo_demand: f64,
    /// Cryogenic deficit time.
    pub cryo_deficit_t: f64,
    /// Components running.
    pub comps_running: usize,
    /// Components tripped.
    pub comps_tripped: usize,
    /// Contamination.
    pub contamination: f64,
    /// Purifier sat.
    pub purifier_sat: f64,
    /// Dewar fraction.
    pub dewar_frac: f64,
    /// Circuit fraction.
    pub circuit_frac: f64,
    /// Helium storage.
    pub he_storage: f64,
    /// Hall oxygen.
    pub hall_o2: f64,
    /// Collider supply.
    pub col_supply: f64,
    // tritium
    /// Muf.
    pub muf: f64,
    /// Room DAC.
    pub room_dac: f64,
    /// Tritium stack.
    pub trit_stack: f64,
    /// Whether bed leak.
    pub bed_leak: bool,
    /// Whether iss is healthy.
    pub iss_ok: bool,
    /// ADS running.
    pub ads_running: usize,
    /// Tokamak time storage.
    pub tok_t_storage: f64,
    /// Waste fill.
    pub waste_fill: f64,
    // isotopes
    /// Whether isotope laboratory failed.
    pub iso_failed: bool,
    /// Whether hotcell decon.
    pub hotcell_decon: bool,
    /// Hotcell dose.
    pub hotcell_dose: f64,
    // services
    /// Ambient.
    pub ambient: f64,
    /// Cw temperature.
    pub cw_temp: f64,
    /// Tower load.
    pub tower_load: f64,
    /// Tower cap.
    pub tower_cap: f64,
    /// Basin.
    pub basin: f64,
    /// Legionella.
    pub legionella: f64,
    /// Conductivity.
    pub conductivity: f64,
    /// Fires.
    pub fires: usize,
    /// Whether brigade output.
    pub brigade_out: bool,
    /// Fire main.
    pub fire_main: f64,
    /// Flood maximum.
    pub flood_max: f64,
    /// Flood SBR-1.
    pub flood_smr: f64,
    // environment
    /// Maximum gamma.
    pub max_gamma: f64,
    /// Maximum dose.
    pub max_dose: f64,
    /// Wind dir.
    pub wind_dir: f64,
    /// Wind speed.
    pub wind_speed: f64,
    /// Stability.
    pub stability: usize,
    /// Sample flags.
    pub sample_flags: usize,
    /// Monitors failed.
    pub monitors_failed: usize,
    // emergency
    /// Recommended.
    pub recommended: u8,
    /// Declared.
    pub declared: u8,
    /// Overdue.
    pub overdue: usize,
    /// Muster missing.
    pub muster_missing: u32,
    /// Muster dose.
    pub muster_dose: f64,
    // events
    /// Whether seismic.
    pub seismic: bool,
    /// Whether storm.
    pub storm: bool,
    /// Whether heatwave.
    pub heatwave: bool,
    /// Whether flood.
    pub flood: bool,
    /// Scada output.
    pub scada_out: usize,
    // operations
    /// Whether handover due.
    pub handover_due: bool,
    /// SBR-1 cycle left.
    pub smr_cycle_left: f64,
    // HSN-1
    /// Whether spallation source tripped.
    pub sns_tripped: bool,
    /// Spallation source power.
    pub sns_power: f64,
    /// Spallation source target time.
    pub sns_target_t: f64,
    /// Spallation source moderator time.
    pub sns_moderator_t: f64,
    /// Spallation source hall dose.
    pub sns_hall_dose: f64,
    /// Spallation source water.
    pub sns_water: f64,
    /// Spallation source target life.
    pub sns_target_life: f64,
}

/// The utilities' alarm definitions.
pub fn util_alarms() -> Vec<AlarmDef<UtilView>> {
    vec![
        alarm!("SITE-GRID", High, "SITE ELECTRICAL", "154 kV supply lost", 0.0, |v: &UtilView| !v.grid_avail,
            cause: "Line fault, lightning, switchyard or grid transformer failure.",
            cons: "Site islanded on SBR-1 if armed and on line, otherwise site bus dead.",
            resp: "Check island frequency and load; shed load to hold 50 Hz; prepare to resynchronise.", proc: "SITE-EL-02"),
        alarm!("SITE-DEAD", Emergency, "SITE ELECTRICAL", "SITE 33 kV BUS DEAD", 0.0, |v: &UtilView| v.dead,
            cause: "Grid lost with no island, or island collapsed.",
            cons: "All facilities on emergency diesels and batteries.",
            resp: "Confirm facility diesels; restore from the grid as soon as it is back.", proc: "SITE-EL-03",
            pa: "Attention all personnel. Site electrical supply lost."),
        alarm!("SITE-ISLAND", High, "SITE ELECTRICAL", "site operating as an island on SBR-1", 0.0, |v: &UtilView| v.island,
            cause: "154 kV lost with the island scheme armed.",
            cons: "SBR-1 carries all site load; little reserve.",
            resp: "Keep load below SBR-1 capability; watch frequency; resynchronise when the grid returns.", proc: "SITE-EL-02"),
        alarm!("SITE-FREQ-LO", High, "SITE ELECTRICAL", "site frequency low", 0.5, |v: &UtilView| !v.dead && v.freq > 1.0 && v.freq < 49.5,
            cause: "Load exceeds generation in an island, or a large unbuffered load step.",
            cons: "Under-frequency load shedding at 49.0 Hz; generator trip at 47.5 Hz.",
            resp: "Shed load now; check governor response.", proc: "SITE-EL-02"),
        alarm!("SITE-FREQ-HI", Medium, "SITE ELECTRICAL", "site frequency high", 0.5, |v: &UtilView| !v.dead && v.freq > 50.5,
            cause: "Generation exceeds load (load rejection in an island).",
            cons: "Over-frequency generator trip at 51.5 Hz.",
            resp: "Reduce SBR-1 load set point; reconnect load.", proc: "SITE-EL-02"),
        alarm!("SITE-UFLS", High, "SITE ELECTRICAL", "under-frequency load shedding operated", 0.0, |v: &UtilView| v.ufls > 0,
            cause: "Site frequency fell through a UFLS stage.",
            cons: "Feeders opened automatically.",
            resp: "Stabilise frequency before reclosing any feeder.", proc: "SITE-EL-02"),
        alarm!("SITE-FEEDER", Low, "SITE ELECTRICAL", "feeder breaker open (tripped or shed)", 2.0, |v: &UtilView| v.feeders_tripped > 0,
            cause: "Island scheme, UFLS or operator action.",
            cons: "The facility on that feeder is on its own emergency supplies.",
            resp: "Reclose when capacity allows.", proc: "SITE-EL-01"),
        alarm!("SITE-FW-OOS", Medium, "SITE ELECTRICAL", "flywheel MG unavailable: pulses unbuffered", 1.0, |v: &UtilView| !v.fw_avail,
            cause: "Flywheel motor-generator out of service or failed.",
            cons: "LSC pulse loads appear on the bus as frequency transients; SBR-1 governor swings.",
            resp: "Block the SBR-1 governor or limit pulse power; restore the flywheel.", proc: "SITE-EL-05"),
        alarm!("SITE-SMR-SWING", Medium, "SITE ELECTRICAL", "SBR-1 turbine load swings above 3 MW", 1.0, |v: &UtilView| v.smr_swing > 3.0,
            cause: "Governor responding to unbuffered pulse loads.",
            cons: "Steam generator level and pressure transients, risk of a turbine trip.",
            resp: "Put the SBR-1 governor on load limit; check the flywheel.", proc: "SITE-EL-05"),
        alarm!("SITE-ISL-MARGIN", Low, "SITE ELECTRICAL", "island scheme: retained load exceeds SBR-1 capability", 10.0, |v: &UtilView| v.island_armed && !v.island && v.island_margin < 0.0,
            cause: "Feeders not selected for shedding carry more than SBR-1 can supply.",
            cons: "An island on grid loss will collapse unless UFLS saves it.",
            resp: "Select more feeders for island shedding or stop cryo compressors.", proc: "SITE-EL-02"),
        alarm!("CRYO-DEFICIT", High, "CRYOPLANT", "refrigeration below combined demand", 5.0, |v: &UtilView| v.cryo_demand > v.cryo_cap + 1.0,
            cause: "Compressor trip, cold box fouling, helium inventory loss or high cooling water temperature.",
            cons: "The unprotected machine warms up: collider slow aborts, tokamak TF margin falls.",
            resp: "Choose the protected machine; start a standby compressor; use the dewar.", proc: "CRYO-OP-03"),
        alarm!("CRYO-COMP-TRIP", High, "CRYOPLANT", "cryo compressor tripped", 0.0, |v: &UtilView| v.comps_tripped > 0,
            cause: "Discharge temperature, oil pressure or supply voltage.",
            cons: "Refrigeration capacity reduced by a quarter.",
            resp: "Investigate, reset and restart; check cooling water.", proc: "CRYO-OP-02"),
        alarm!("CRYO-CONTAM", Medium, "CRYOPLANT", "cold box impurity high", 30.0, |v: &UtilView| v.contamination > 0.3,
            cause: "Air ingress or a saturated purifier.",
            cons: "Heat exchangers foul; capacity falls.",
            resp: "Switch purifier beds; plan a cold box regeneration.", proc: "CRYO-OP-05"),
        alarm!("CRYO-PURIFIER", Medium, "CRYOPLANT", "purifier bed saturated or blocked", 5.0, |v: &UtilView| v.purifier_sat > 0.9,
            cause: "Adsorber loaded with impurities.",
            cons: "Impurities pass to the cold box.",
            resp: "Switch to the regenerated bed.", proc: "CRYO-OP-05"),
        alarm!("CRYO-HE-LOW", High, "CRYOPLANT", "helium circuit inventory low", 10.0, |v: &UtilView| v.circuit_frac < 0.95,
            cause: "Helium leak with the gas storage exhausted.",
            cons: "Refrigeration capacity falls with inventory.",
            resp: "Find the leak; order a helium tanker.", proc: "CRYO-OP-06"),
        alarm!("CRYO-STORAGE", Low, "CRYOPLANT", "helium gas storage below 500 kg", 10.0, |v: &UtilView| v.he_storage < 500.0,
            cause: "Make-up for losses.",
            cons: "No reserve for leaks.",
            resp: "Order helium.", proc: "CRYO-OP-06"),
        alarm!("CRYO-ODH", Emergency, "CRYOPLANT", "OXYGEN DEFICIENCY in the cryo hall", 0.0, |v: &UtilView| v.hall_o2 < 19.5,
            cause: "Helium release into the compressor hall.",
            cons: "Asphyxiation hazard.",
            resp: "Evacuate the hall; no entry without breathing apparatus.", proc: "CRYO-SAF-01",
            pa: "Attention. Oxygen deficiency in the cryoplant hall. Evacuate the hall."),
        alarm!("CRYO-DEWAR", Low, "CRYOPLANT", "liquid helium dewar below 20 %", 10.0, |v: &UtilView| v.dewar_frac < 0.2,
            cause: "Dewar supporting a refrigeration deficit.",
            cons: "No buffer left for the next transient.",
            resp: "Restore capacity so the dewar can refill.", proc: "CRYO-OP-03"),
        alarm!("TRIT-MUF", High, "TRITIUM", "tritium inventory discrepancy (MUF above 5 g)", 0.0, |v: &UtilView| v.muf.abs() > 5.0,
            cause: "Unmeasured loss (leak, permeation) or instrument drift.",
            cons: "Reportable to the regulator above 20 g.",
            resp: "Repeat the balance; check bed calorimetry; inspect gloveboxes.", proc: "TRIT-ACC-02"),
        alarm!("TRIT-ROOM", High, "TRITIUM", "tritium in facility air above 1 DAC", 5.0, |v: &UtilView| v.room_dac > 1.0,
            cause: "Containment leak from a bed or a process line.",
            cons: "Workers need respirators; stack release if the ADS is not running.",
            resp: "Start both ADS trains; isolate the leaking bed.", proc: "TRIT-EM-01"),
        alarm!("TRIT-STACK", High, "TRITIUM", "tritium facility stack release high", 5.0, |v: &UtilView| v.trit_stack > 1.0e9,
            cause: "Room air vented without detritiation.",
            cons: "Off-site dose.",
            resp: "Restore the ADS; isolate the source.", proc: "TRIT-EM-01"),
        alarm!("TRIT-ADS", Medium, "TRITIUM", "no detritiation train running", 5.0, |v: &UtilView| v.ads_running == 0,
            cause: "Fans tripped or trains stopped.",
            cons: "A leak would go to the stack.",
            resp: "Start an ADS train.", proc: "TRIT-OP-03"),
        alarm!("TRIT-ISS", Medium, "TRITIUM", "isotope separation not available", 10.0, |v: &UtilView| !v.iss_ok,
            cause: "Column upset or ISS stopped.",
            cons: "LSC exhaust accumulates.",
            resp: "Restore the ISS.", proc: "TRIT-OP-02"),
        alarm!("TRIT-LSC-LOW", Low, "TRITIUM", "LSC fuel storage below 500 g", 30.0, |v: &UtilView| v.tok_t_storage < 500.0,
            cause: "Fuel supply line closed or beds empty.",
            cons: "DT pulses cannot be fuelled.",
            resp: "Open the supply line.", proc: "TRIT-OP-01"),
        alarm!("WASTE-FULL", Medium, "WASTE", "waste store above 90 % full", 60.0, |v: &UtilView| v.waste_fill > 0.9,
            cause: "Arisings exceed shipments.",
            cons: "Operations must stop when the store is full.",
            resp: "Ship a consignment.", proc: "WASTE-01"),
        alarm!("ISO-TARGET", High, "ISOTOPES", "irradiation target failure", 0.0, |v: &UtilView| v.iso_failed,
            cause: "Cladding breach on a target in SBR-1 or in the hot cell.",
            cons: "Coolant activity rises or the hot cell is contaminated.",
            resp: "Check SBR-1 coolant activity; follow ISO-EM-01.", proc: "ISO-EM-01"),
        alarm!("ISO-HOTCELL", Medium, "ISOTOPES", "hot cell contaminated: processing stopped", 0.0, |v: &UtilView| v.hotcell_decon,
            cause: "Handling incident.",
            cons: "Deliveries delayed; local dose rates high.",
            resp: "Decontaminate before re-entry.", proc: "ISO-EM-02"),
        alarm!("CT-CAPACITY", High, "COOLING WATER", "cooling towers at their limit", 30.0, |v: &UtilView| v.tower_load > v.tower_cap,
            cause: "Heatwave, fan failure or high heat load.",
            cons: "Cooling water warm: SBR-1 output and cryoplant capacity fall.",
            resp: "Start all fans; reduce heat load.", proc: "SVC-CW-02"),
        alarm!("CT-TEMP", Medium, "COOLING WATER", "cold water above 28 C", 30.0, |v: &UtilView| v.cw_temp > 28.0,
            cause: "High wet bulb or tower overload.",
            cons: "Condenser back-pressure rises.",
            resp: "Start all fans; consider load reduction.", proc: "SVC-CW-02"),
        alarm!("CT-BASIN", High, "COOLING WATER", "cooling tower basin low", 10.0, |v: &UtilView| v.basin < 0.3,
            cause: "Make-up lost.",
            cons: "Circulating pumps will cavitate.",
            resp: "Restore make-up water.", proc: "SVC-CW-03"),
        alarm!("CT-LEGIONELLA", High, "COOLING WATER", "legionella above 1000 CFU/L", 0.0, |v: &UtilView| v.legionella > 1000.0,
            cause: "Warm water without biocide.",
            cons: "Towers must be shut down (public health).",
            resp: "Shock-dose biocide; towers out of service until clear.", proc: "SVC-CW-05"),
        alarm!("FIRE-SITE", High, "FIRE", "fire on site", 0.0, |v: &UtilView| v.fires > 0,
            cause: "See the fire panel.",
            cons: "Equipment damage; possible release.",
            resp: "Confirm the brigade is turned out; isolate the area.", proc: "FIRE-01"),
        alarm!("FIRE-MAIN", High, "FIRE", "fire main pressure low", 5.0, |v: &UtilView| v.fire_main < 3.0,
            cause: "Fire water tank empty or pumps failed.",
            cons: "No water for fire fighting.",
            resp: "Request county fire service tankers.", proc: "FIRE-02"),
        alarm!("FLOOD", High, "SITE", "water in a low area above 0.3 m", 5.0, |v: &UtilView| v.flood_max > 0.3,
            cause: "Flash flood, heavy rain or sump pump failure.",
            cons: "Equipment in the area at risk.",
            resp: "Check sump pumps; install flood barriers.", proc: "SITE-FL-01"),
        alarm!("ENV-GAMMA", High, "ENVIRONMENT", "fence-line gamma above 1 uSv/h", 0.0, |v: &UtilView| v.max_gamma > 1.0,
            cause: "Airborne release crossing the fence.",
            cons: "Public exposure.",
            resp: "Identify the source; consider emergency classification.", proc: "ENV-01"),
        alarm!("ENV-SAMPLE", Medium, "ENVIRONMENT", "environmental sample above action level", 0.0, |v: &UtilView| v.sample_flags > 0,
            cause: "Deposition or effluent.",
            cons: "Food-chain restrictions may be needed.",
            resp: "Resample; inform the regulator.", proc: "ENV-03"),
        alarm!("ENV-MONITOR", Low, "ENVIRONMENT", "fence-line monitor failed", 10.0, |v: &UtilView| v.monitors_failed > 0,
            cause: "Power or detector failure.",
            cons: "Gap in the monitoring ring.",
            resp: "Send a technician; use mobile monitoring.", proc: "ENV-02"),
        alarm!("ECC-CLASS", High, "EMERGENCY", "conditions meet a higher emergency class than declared", 30.0, |v: &UtilView| v.recommended > v.declared,
            cause: "Plant or environmental conditions.",
            cons: "Late classification is a regulatory finding.",
            resp: "Shift supervisor: classify the event now.", proc: "EP-01"),
        alarm!("ECC-OVERDUE", Medium, "EMERGENCY", "emergency checklist item overdue", 0.0, |v: &UtilView| v.overdue > 0,
            cause: "Notification not made in time.",
            cons: "Regulatory finding.",
            resp: "Complete the checklist.", proc: "EP-02"),
        alarm!("SEISMIC", Emergency, "SITE", "SEISMIC EVENT", 0.0, |v: &UtilView| v.seismic,
            cause: "Ground motion detected by the site seismometers.",
            cons: "Reactor trip above 0.08 g; walk-downs required.",
            resp: "Confirm trips; walk down all facilities before restart.", proc: "SITE-SE-01",
            pa: "Attention all personnel. Seismic event. Stand clear of overhead loads."),
        alarm!("SCADA", High, "SITE", "SCADA link lost at a desk", 0.0, |v: &UtilView| v.scada_out > 0,
            cause: "Network outage or cyber incident.",
            cons: "Operators at that desk are blind except for hard-wired panels.",
            resp: "Use hard-wired indications; isolate the network; restore.", proc: "SITE-IT-01"),
        alarm!("SHIFT-HANDOVER", Low, "OPERATIONS", "shift handover report due", 0.0, |v: &UtilView| v.handover_due,
            cause: "End of shift.",
            cons: "Incoming shift without a written handover.",
            resp: "Write the handover report.", proc: "OPS-03"),
        alarm!("SNS-TRIP", Medium, "HSN-1", "spallation source beam tripped", 0.0, |v: &UtilView| v.sns_tripped,
            cause: "Machine protection: target, moderator, cooling, hall access or injector.",
            cons: "No neutrons for the instruments.",
            resp: "Read the trip reason; clear the cause; beam on again.", proc: "HSN-OP-02"),
        alarm!("SNS-TARGET", High, "HSN-1", "target temperature high", 5.0, |v: &UtilView| v.sns_target_t > 140.0,
            cause: "Target cooling flow low.",
            cons: "Beam trip at 160 C; target damage if it persists.",
            resp: "Check the target cooling pumps; reduce beam power.", proc: "HSN-OP-04"),
        alarm!("SNS-MOD", High, "HSN-1", "cold moderator above 24 K", 5.0, |v: &UtilView| v.sns_moderator_t > 24.0,
            cause: "Moderator refrigeration short (cryoplant or circulator).",
            cons: "Hydrogen boil-off; beam trip at 26 K.",
            resp: "Restore refrigeration; reduce beam power.", proc: "HSN-OP-05"),
        alarm!("SNS-HALL", Emergency, "HSN-1", "INSTRUMENT HALL DOSE RATE HIGH", 0.0, |v: &UtilView| v.sns_hall_dose > 25.0,
            cause: "Hall opened with beam or a shutter open.",
            cons: "Radiation exposure of people in the hall.",
            resp: "Beam off; evacuate the hall; close all shutters.", proc: "HSN-RP-01",
            pa: "Attention. Radiation alarm in the neutron instrument hall. Leave the hall now."),
        alarm!("SNS-WATER", Medium, "HSN-1", "target cooling water activity high", 30.0, |v: &UtilView| v.sns_water > 500.0,
            cause: "Target cladding breach.",
            cons: "Spallation products vented to the stack.",
            resp: "Reduce power; plan a target exchange.", proc: "HSN-OP-07"),
        alarm!("SNS-LIFE", Low, "HSN-1", "target beyond its design life", 60.0, |v: &UtilView| v.sns_target_life > 1.0,
            cause: "Integrated beam on target.",
            cons: "Rising risk of a cladding breach.",
            resp: "Schedule a target exchange.", proc: "HSN-OP-07"),
        alarm!("SMR-EOC", Low, "OPERATIONS", "SBR-1 within 30 EFPD of end of cycle", 60.0, |v: &UtilView| v.smr_cycle_left < 30.0,
            cause: "Fuel burn-up.",
            cons: "Boron nearly gone: coast-down, then a refuelling outage.",
            resp: "Plan the refuelling outage.", proc: "SMR-NOP-5"),
    ]
}

macro_rules! uch {
    ($name:literal, $unit:literal, $f:expr) => {
        ($name, $unit, $f as fn(&UtilView) -> f64)
    };
}

/// Historian channel: (name, unit, value)
pub type UtilChannel = (&'static str, &'static str, fn(&UtilView) -> f64);

/// Utility historian channels.
pub static UTIL_CHANNELS: &[UtilChannel] = &[
    uch!("freq", "Hz", |v: &UtilView| v.freq),
    uch!("p_load", "MW", |v: &UtilView| v.p_load),
    uch!("p_import", "MW", |v: &UtilView| v.p_import),
    uch!("p_smr", "MWe", |v: &UtilView| v.p_smr),
    uch!("p_pulse", "MW", |v: &UtilView| v.p_pulse),
    uch!("p_unbuf", "MW", |v: &UtilView| v.p_unbuffered),
    uch!("fw_energy", "%", |v: &UtilView| v.fw_energy * 100.0),
    uch!("cryo_cap", "kW", |v: &UtilView| v.cryo_cap),
    uch!("cryo_dem", "kW", |v: &UtilView| v.cryo_demand),
    uch!("dewar", "%", |v: &UtilView| v.dewar_frac * 100.0),
    uch!("muf", "g", |v: &UtilView| v.muf),
    uch!("room_dac", "DAC", |v: &UtilView| v.room_dac),
    uch!("cw_temp", "C", |v: &UtilView| v.cw_temp),
    uch!("ambient", "C", |v: &UtilView| v.ambient),
    uch!("gamma_max", "uSv/h", |v: &UtilView| v.max_gamma),
    uch!("wind_dir", "deg", |v: &UtilView| v.wind_dir),
    uch!("wind_speed", "m/s", |v: &UtilView| v.wind_speed),
    uch!("sns_power", "MW", |v: &UtilView| v.sns_power),
    uch!("sns_mod_t", "K", |v: &UtilView| v.sns_moderator_t),
];

/// Index of a utility historian channel by name.
pub fn util_channel(name: &str) -> Option<usize> {
    UTIL_CHANNELS.iter().position(|c| c.0 == name)
}

/// One historian row from a utilities view.
pub fn snapshot_row(v: &UtilView) -> Vec<f64> {
    UTIL_CHANNELS.iter().map(|c| (c.2)(v)).collect()
}
