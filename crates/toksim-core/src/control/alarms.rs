//! Alarm management (ISA-18.2 life cycle, EEMUA 191 rate monitoring) with a
//! rationalised alarm database: every alarm carries its cause, consequence,
//! operator response and the procedure to follow.
use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use super::eventlog::EventLog;
use crate::Severity;
use crate::config::Config;
use crate::engine::snapshot::Snapshot;

/// Alarm priority, from emergency down to low.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// Emerg.
    Emergency = 0,
    /// High.
    High = 1,
    /// MED.
    Medium = 2,
    /// LOW.
    Low = 3,
}

impl Priority {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Priority::Emergency => "EMERG",
            Priority::High => "HIGH",
            Priority::Medium => "MED",
            Priority::Low => "LOW",
        }
    }
}

type Cond<S> = Box<dyn Fn(&S) -> bool + Send + Sync>;

/// One rationalised alarm, evaluated against a facility snapshot `S`.
pub struct AlarmDef<S = Snapshot> {
    /// Tag.
    pub tag: &'static str,
    /// Priority.
    pub priority: Priority,
    /// Group.
    pub group: &'static str,
    /// Text.
    pub text: &'static str,
    /// Delay.
    pub delay: f64,
    /// Cond.
    pub cond: Cond<S>,
    /// Cause.
    pub cause: &'static str,
    /// Consequence.
    pub consequence: &'static str,
    /// Response.
    pub response: &'static str,
    /// Procedure.
    pub procedure: &'static str,
    /// plant announcer call when raised (None = no PA call)
    pub pa: Option<&'static str>,
}

/// Where an alarm is in its life cycle.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum AlarmState {
    /// Active/unack.
    ActiveUnack,
    /// Active/ack.
    ActiveAck,
    /// Rtn/unack.
    RtnUnack,
    /// Shelved.
    Shelved,
}

impl AlarmState {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            AlarmState::ActiveUnack => "ACTIVE/UNACK",
            AlarmState::ActiveAck => "ACTIVE/ACK",
            AlarmState::RtnUnack => "RTN/UNACK",
            AlarmState::Shelved => "SHELVED",
        }
    }
}

/// The live state of one alarm.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Alarm {
    /// Tag.
    pub tag: String,
    /// Time it was raised \[s\].
    pub t_raised: f64,
    /// Whether it is active.
    pub active: bool,
    /// Whether the operator has acknowledged it.
    pub acked: bool,
    /// Whether it is shelved.
    pub shelved: bool,
    /// Shelve until.
    pub shelve_until: f64,
    /// Shelve reason.
    pub shelve_reason: String,
    /// Time it was cleared \[s\], if any.
    pub t_cleared: Option<f64>,
    /// Count.
    pub count: u32,
}

impl Alarm {
    /// Current state.
    pub fn state(&self) -> AlarmState {
        if self.shelved {
            AlarmState::Shelved
        } else if self.active {
            if self.acked { AlarmState::ActiveAck } else { AlarmState::ActiveUnack }
        } else {
            AlarmState::RtnUnack
        }
    }
}

/// Evaluates alarm definitions against a plant view and keeps their state.
#[derive(Serialize, Deserialize)]
#[serde(bound = "")]
pub struct AlarmManager<S = Snapshot> {
    /// Defs.
    #[serde(skip)]
    pub defs: Vec<AlarmDef<S>>,
    /// Alarm manager.
    pub alarms: BTreeMap<String, Alarm>,
    pending: BTreeMap<String, f64>,
    /// Serial number.
    pub serial: u64,
    /// raise times within the last 10 minutes (for flood detection)
    recent: VecDeque<f64>,
    /// Whether flood.
    pub flood: bool,
    /// Raised total.
    pub raised_total: u64,
    /// tags newly raised since last drained (for the announcer)
    #[serde(skip)]
    pub new_raised: Vec<&'static str>,
    /// Suppressed.
    pub suppressed: BTreeMap<String, bool>,
}

impl<S> Default for AlarmManager<S> {
    fn default() -> Self {
        Self {
            defs: Vec::new(),
            alarms: BTreeMap::new(),
            pending: BTreeMap::new(),
            serial: 0,
            recent: VecDeque::new(),
            flood: false,
            raised_total: 0,
            new_raised: Vec::new(),
            suppressed: BTreeMap::new(),
        }
    }
}

impl<S> Clone for AlarmManager<S> {
    fn clone(&self) -> Self {
        Self {
            defs: Vec::new(),
            alarms: self.alarms.clone(),
            pending: self.pending.clone(),
            serial: self.serial,
            recent: self.recent.clone(),
            flood: self.flood,
            raised_total: self.raised_total,
            new_raised: Vec::new(),
            suppressed: self.suppressed.clone(),
        }
    }
}

impl<S> std::fmt::Debug for AlarmManager<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AlarmManager").field("defs", &self.defs.len()).field("alarms", &self.alarms.len()).finish_non_exhaustive()
    }
}

impl AlarmManager<Snapshot> {
    /// Create a new alarm manager.
    pub fn new(cfg: &Config) -> Self {
        Self { defs: default_alarms(cfg), ..Default::default() }
    }

    /// Rebuild defs.
    pub fn rebuild_defs(&mut self, cfg: &Config) {
        self.defs = default_alarms(cfg);
    }
}

impl<S> AlarmManager<S> {
    /// With defs.
    pub fn with_defs(defs: Vec<AlarmDef<S>>) -> Self {
        Self { defs, ..Default::default() }
    }

    /// Def.
    pub fn def(&self, tag: &str) -> Option<&AlarmDef<S>> {
        self.defs.iter().find(|d| d.tag == tag)
    }

    /// Evaluate.
    pub fn evaluate(&mut self, t: f64, s: &S, dt: f64, log: &mut EventLog) {
        for d in &self.defs {
            if self.suppressed.get(d.tag).copied().unwrap_or(false) {
                continue;
            }
            let on = (d.cond)(s);
            let tag = d.tag;
            if on {
                if let Some(a) = self.alarms.get(tag)
                    && a.active
                {
                    continue;
                }
                let p = self.pending.entry(tag.to_string()).or_insert(0.0);
                *p += dt;
                if *p >= d.delay {
                    self.pending.remove(tag);
                    if let Some(a) = self.alarms.get_mut(tag) {
                        a.active = true;
                        a.count += 1;
                        if a.shelved {
                            continue;
                        }
                        a.acked = false;
                        a.t_raised = t;
                    } else {
                        self.alarms.insert(
                            tag.to_string(),
                            Alarm {
                                tag: tag.to_string(),
                                t_raised: t,
                                active: true,
                                acked: false,
                                shelved: false,
                                shelve_until: 0.0,
                                shelve_reason: String::new(),
                                t_cleared: None,
                                count: 1,
                            },
                        );
                    }
                    self.serial += 1;
                    self.raised_total += 1;
                    self.recent.push_back(t);
                    self.new_raised.push(tag);
                    let sev = if d.priority <= Priority::High { Severity::Alarm } else { Severity::Warn };
                    log.add(t, sev, d.group, format!("[{tag}] {}", d.text));
                }
            } else {
                self.pending.remove(tag);
                if let Some(a) = self.alarms.get_mut(tag)
                    && a.active
                {
                    a.active = false;
                    a.t_cleared = Some(t);
                    self.serial += 1;
                    log.add(t, Severity::Info, d.group, format!("[{tag}] returned to normal"));
                    if a.acked || a.shelved {
                        self.alarms.remove(tag);
                    }
                }
            }
        }
        // shelving expiry
        let mut unshelve = Vec::new();
        for (tag, a) in &self.alarms {
            if a.shelved && a.shelve_until > 0.0 && t >= a.shelve_until {
                unshelve.push(tag.clone());
            }
        }
        for tag in unshelve {
            self.shelve(&tag, false, 0.0, "", t, log);
        }
        while self.recent.front().is_some_and(|&x| t - x > 600.0) {
            self.recent.pop_front();
        }
        let flood = self.recent.len() > 10;
        if flood != self.flood {
            self.flood = flood;
            log.add(t, Severity::Warn, "ALARMS", if flood { "alarm flood: more than 10 alarms in 10 minutes" } else { "alarm flood condition cleared" });
        }
    }

    /// Acknowledged.
    pub fn ack(&mut self, tag: &str) {
        if let Some(a) = self.alarms.get_mut(tag) {
            a.acked = true;
            self.serial += 1;
            if !a.active {
                self.alarms.remove(tag);
            }
        }
    }

    /// Is the alarm with this tag active now?
    pub fn is_active(&self, tag: &str) -> bool {
        self.alarms.get(tag).is_some_and(|a| a.active)
    }

    /// Acknowledge every alarm.
    pub fn ack_all(&mut self) {
        let tags: Vec<String> = self.alarms.keys().cloned().collect();
        for t in tags {
            self.ack(&t);
        }
    }

    /// Shelve.
    pub fn shelve(&mut self, tag: &str, on: bool, until: f64, reason: &str, t: f64, log: &mut EventLog) {
        if let Some(a) = self.alarms.get_mut(tag) {
            a.shelved = on;
            a.acked = true;
            a.shelve_until = if on { until } else { 0.0 };
            a.shelve_reason = reason.to_string();
            self.serial += 1;
            if on {
                log.add(t, Severity::Info, "ALARMS", format!("[{tag}] shelved: {reason}"));
            } else {
                log.add(t, Severity::Info, "ALARMS", format!("[{tag}] unshelved"));
                if !a.active {
                    self.alarms.remove(tag);
                }
            }
        }
    }

    /// Sorted.
    pub fn sorted(&self) -> Vec<(&AlarmDef<S>, &Alarm)> {
        let mut v: Vec<_> = self.alarms.values().filter_map(|a| self.def(&a.tag).map(|d| (d, a))).collect();
        v.sort_by(|x, y| x.0.priority.cmp(&y.0.priority).then(y.1.t_raised.partial_cmp(&x.1.t_raised).unwrap_or(std::cmp::Ordering::Equal)));
        v
    }

    /// (total, unacknowledged, active high-or-above)
    pub fn counts(&self) -> (usize, usize, usize) {
        let unack = self.alarms.values().filter(|a| !a.acked && !a.shelved).count();
        let hi = self.alarms.values().filter(|a| a.active && !a.shelved && self.def(&a.tag).is_some_and(|d| d.priority <= Priority::High)).count();
        (self.alarms.len(), unack, hi)
    }

    /// Highest priority among active, unacknowledged, unshelved alarms.
    pub fn top_unacked(&self) -> Option<Priority> {
        self.alarms.values().filter(|a| a.active && !a.acked && !a.shelved).filter_map(|a| self.def(&a.tag).map(|d| d.priority)).min()
    }

    /// Rate 10min.
    pub fn rate_10min(&self) -> usize {
        self.recent.len()
    }
}

macro_rules! alarm {
    ($tag:literal, $prio:ident, $group:literal, $text:literal, $delay:expr, $cond:expr,
     cause: $cause:literal, cons: $cons:literal, resp: $resp:literal, proc: $proc:literal $(, pa: $pa:literal)?) => {
        AlarmDef {
            tag: $tag,
            priority: Priority::$prio,
            group: $group,
            text: $text,
            delay: $delay,
            cond: Box::new($cond),
            cause: $cause,
            consequence: $cons,
            response: $resp,
            procedure: $proc,
            pa: alarm!(@pa $($pa)?),
        }
    };
    (@pa) => { None };
    (@pa $pa:literal) => { Some($pa) };
}

pub(crate) use alarm;

/// The tokamak's alarm definitions for a configuration.
pub fn default_alarms(cfg: &Config) -> Vec<AlarmDef> {
    let bn_lim = cfg.machine.beta_n_limit;
    let q_lim = cfg.blanket.divertor_q_limit;
    let t_lim = cfg.site.t_invessel_limit;
    vec![
        alarm!("PL-Q95-LO", High, "PLASMA", "q95 below 2.5 - kink stability margin low", 0.2, |s: &Snapshot| s.plasma && s.q95 < 2.5,
            cause: "Plasma current too high for the toroidal field, or field reduced.",
            cons: "External kink and disruption below q95 = 2.",
            resp: "Reduce plasma current reference or verify TF field; prepare fast shutdown.", proc: "ARP-PL-01"),
        alarm!("PL-FGW-HI", Medium, "PLASMA", "Greenwald fraction above 0.95", 0.5, |s: &Snapshot| s.plasma && s.fg > 0.95,
            cause: "Density above programme or fuelling valve/interferometer fault.",
            cons: "Confinement degradation; density-limit disruption above 1.1.",
            resp: "Check NE loop and fuelling; reduce density reference; check interferometer.", proc: "ARP-PL-02"),
        alarm!("PL-FGW-HIHI", High, "PLASMA", "Greenwald fraction above 1.05 - density limit", 0.2, |s: &Snapshot| s.plasma && s.fg > 1.05,
            cause: "Uncontrolled density rise (stuck valve, pellet over-fuelling, MARFE).",
            cons: "Radiative collapse and disruption within seconds.",
            resp: "Close gas valves, stop pellets, increase pumping; fast shutdown if not recovering.", proc: "ARP-PL-02",
            pa: "Attention control room. Density limit."),
        alarm!("PL-BETAN-HI", High, "PLASMA", "beta_N above 90% of stability limit", 0.2, move |s: &Snapshot| s.plasma && s.beta_n > 0.9 * bn_lim,
            cause: "Excess fusion or auxiliary power for the plasma current.",
            cons: "Ideal MHD disruption at the beta limit.",
            resp: "Reduce auxiliary heating; enable fusion power control.", proc: "ARP-PL-03"),
        alarm!("PL-NTM", Medium, "MHD", "neoclassical tearing mode active", 0.3, |s: &Snapshot| s.plasma && s.ntm.is_some(),
            cause: "Sawtooth-seeded magnetic island at high beta_N.",
            cons: "Confinement loss; a 2/1 mode can lock and disrupt.",
            resp: "Verify ECCD steering to the rational surface; reduce beta if growing.", proc: "ARP-MHD-01"),
        alarm!("PL-LOCKED", High, "MHD", "locked mode detected", 0.0, |s: &Snapshot| s.plasma && s.locked,
            cause: "2/1 island grew beyond the rotation-locking width.",
            cons: "Disruption within about one second.",
            resp: "Fire DMS if not fired automatically; fast shutdown.", proc: "EOP-04",
            pa: "Attention control room. Locked mode."),
        alarm!("PL-VS", High, "MHD", "vertical stability margin exhausted", 0.0, |s: &Snapshot| s.plasma && s.vs_margin < 0.0,
            cause: "Internal inductance too high for the elongation.",
            cons: "Vertical displacement event with halo currents into the vessel.",
            resp: "Reduce li (current ramp), fast shutdown, DMS.", proc: "EOP-04"),
        alarm!("PL-DISR-RISK", High, "MHD", "disruption predictor above alarm threshold", 0.1, |s: &Snapshot| s.plasma && s.risk > 0.5,
            cause: "Plasma approaching an operational limit.",
            cons: "Disruption; unmitigated disruption damages plasma-facing components.",
            resp: "Identify limit on STABILITY display; act or fire DMS.", proc: "EOP-04"),
        alarm!("PL-PRAD-HI", Medium, "PLASMA", "core radiated fraction above 70%", 1.0, |s: &Snapshot| s.plasma && s.p_heat > 5.0 && s.p_rad > 0.7 * s.p_heat,
            cause: "Impurity accumulation (W, seed) or over-seeding.",
            cons: "H-L back transition and radiative collapse.",
            resp: "Reduce seeding; check W source; increase heating.", proc: "ARP-PL-04"),
        alarm!("PL-ZEFF-HI", Low, "PLASMA", "Z_eff above 2.2", 2.0, |s: &Snapshot| s.plasma && s.zeff > 2.2,
            cause: "Impurity content high.", cons: "Fuel dilution; reduced fusion power.",
            resp: "Check seeding and wall conditions.", proc: "ARP-PL-04"),
        alarm!("PL-W-ACC", Medium, "PLASMA", "tungsten concentration above 3e-5 (accumulation)", 1.0, |s: &Snapshot| s.plasma && s.c_w > 3e-5,
            cause: "Divertor W sputtering with long ELM-free phases.", cons: "Central radiation, collapse.",
            resp: "Increase seeding to cool target; pace ELMs with pellets.", proc: "ARP-PL-04"),
        alarm!("PL-HE-HI", Low, "PLASMA", "helium ash fraction above 6%", 2.0, |s: &Snapshot| s.plasma && s.c_he > 0.06,
            cause: "Insufficient helium pumping.", cons: "Fuel dilution.",
            resp: "Verify cryopump availability.", proc: "ARP-PL-04"),
        alarm!("PL-HL-RISK", Low, "PLASMA", "P_sep within 10% of L-H threshold in H-mode", 2.0, |s: &Snapshot| s.plasma && s.mode == "H" && s.p_sep < 1.1 * s.p_lh,
            cause: "Heating reduced or radiation increased.", cons: "H-L back transition.",
            resp: "Increase auxiliary heating or reduce seeding.", proc: "ARP-PL-05"),
        alarm!("PL-O-INFLUX", High, "PLASMA", "oxygen impurity influx detected", 0.2, |s: &Snapshot| s.plasma && s.c_o > 0.005,
            cause: "Water or air entering the vacuum vessel.", cons: "Disruption; indicates in-vessel leak.",
            resp: "Fast shutdown; check vessel pressure and cooling loop inventories.", proc: "EOP-02",
            pa: "Attention control room. Impurity influx."),
        alarm!("DIV-Q-HI", Medium, "DIVERTOR", "divertor peak heat flux above 80% of limit", 1.0, move |s: &Snapshot| s.q_div > 0.8 * q_lim,
            cause: "Insufficient detachment.", cons: "Target overheating.",
            resp: "Increase seeding (QDIV setpoint); reduce heating.", proc: "ARP-DIV-01"),
        alarm!("DIV-Q-HIHI", High, "DIVERTOR", "divertor peak heat flux above design limit", 0.5, move |s: &Snapshot| s.q_div > q_lim,
            cause: "Attached divertor at high power.", cons: "Recrystallisation and melting of W monoblocks.",
            resp: "Increase seeding; reduce heating; soft stop if not recovering.", proc: "ARP-DIV-01"),
        alarm!("DIV-TSURF", High, "DIVERTOR", "W target surface above recrystallisation (1300 C)", 0.5, |s: &Snapshot| s.t_surf > 1300.0,
            cause: "Sustained heat flux above design.", cons: "Embrittlement; cracking under ELMs.",
            resp: "Reduce heat flux immediately.", proc: "ARP-DIV-01"),
        alarm!("DIV-ELM", Medium, "DIVERTOR", "ELM transient heat impact above W melt threshold", 0.0, |s: &Snapshot| s.elm_hif > 40.0,
            cause: "Large unmitigated type-I ELMs.", cons: "W surface melting.",
            resp: "Enable RMP or pellet pacing.", proc: "ARP-DIV-02"),
        alarm!("HCD-NBI-TRIP", Medium, "H&CD", "NBI tripped", 0.0, |s: &Snapshot| s.nbi_state == "TRIPPED",
            cause: "Interlock or HV breakdown.", cons: "Loss of heating and torque.",
            resp: "Check trip reason; system auto-resets.", proc: "ARP-HCD-01"),
        alarm!("HCD-ECRH-TRIP", Medium, "H&CD", "ECRH tripped", 0.0, |s: &Snapshot| s.ecrh_state == "TRIPPED",
            cause: "Stray radiation interlock or supply loss.", cons: "Loss of heating and NTM control.",
            resp: "Check absorption (density cut-off, field).", proc: "ARP-HCD-01"),
        alarm!("HCD-ICRH-TRIP", Low, "H&CD", "ICRH tripped", 0.0, |s: &Snapshot| s.icrh_state == "TRIPPED",
            cause: "Antenna arc.", cons: "Temporary loss of ICRF power.",
            resp: "None; auto-reset.", proc: "ARP-HCD-01"),
        alarm!("HCD-GYRO-OOS", Low, "H&CD", "gyrotron(s) out of service", 0.0, |s: &Snapshot| s.ecrh_units_ok < s.ecrh_units,
            cause: "Gyrotron failure.", cons: "Reduced ECRH capacity.",
            resp: "Raise work order.", proc: "ARP-HCD-02"),
        alarm!("HCD-NBI-OOS", Low, "H&CD", "NBI injector out of service", 0.0, |s: &Snapshot| s.nbi_units_ok < s.nbi_units,
            cause: "Ion source failure.", cons: "Reduced NBI capacity.",
            resp: "Raise work order.", proc: "ARP-HCD-02"),
        alarm!("MAG-TF-MARGIN", Medium, "MAGNETS", "TF temperature margin below 0.8 K", 0.5, |s: &Snapshot| s.tf_on && s.tf_margin < 0.8,
            cause: "Cryoplant capacity reduced or nuclear heating high.", cons: "Quench.",
            resp: "Reduce fusion power; restore cryoplant.", proc: "ARP-MAG-01"),
        alarm!("MAG-TF-QUENCH", High, "MAGNETS", "TF coil quench / fast discharge", 0.0, |s: &Snapshot| s.tf_fast_discharge,
            cause: "Conductor above current-sharing temperature, or protection demand.", cons: "Loss of field; plasma terminated.",
            resp: "Follow quench recovery; verify helium recovery.", proc: "EOP-06",
            pa: "Attention. Toroidal field fast discharge."),
        alarm!("MAG-TF-ARC", Emergency, "MAGNETS", "TF coil arc - winding pack damaged", 0.0, |s: &Snapshot| s.tf_arc,
            cause: "Quench not detected; normal zone heated until insulation failed.", cons: "Coil damaged; helium release; long outage.",
            resp: "Confirm discharge complete; isolate magnet; enter EOP-06.", proc: "EOP-06"),
        alarm!("MAG-CS-FLUX", Medium, "MAGNETS", "CS flux below 10% of swing", 0.5, |s: &Snapshot| s.pulse_active && s.cs_frac < 0.10,
            cause: "Inductive flux consumed.", cons: "Automatic soft stop at 6%.",
            resp: "Prepare ramp-down.", proc: "NOP-03"),
        alarm!("MAG-VS-PS", High, "MAGNETS", "vertical stability power supply fault", 0.0, |s: &Snapshot| !s.vs_ok,
            cause: "VS3 converter fault.", cons: "VDE within 150 ms if plasma present.",
            resp: "Fire DMS if plasma; raise work order.", proc: "EOP-04"),
        alarm!("CRYO-LOAD", Medium, "CRYO", "cryoplant load above 90% of available capacity", 1.0, |s: &Snapshot| s.cryo_load > 0.9 * s.cryo_cap,
            cause: "High nuclear heating or reduced capacity.", cons: "TF temperature rise.",
            resp: "Reduce power.", proc: "ARP-CRY-01"),
        alarm!("CRYO-COMP", High, "CRYO", "cryoplant compressor trip - capacity reduced", 0.0, |s: &Snapshot| s.cryo_avail < 1.0,
            cause: "Compressor fault or loss of supply.", cons: "TF quench if load exceeds capacity.",
            resp: "Soft stop; start standby compressor.", proc: "ARP-CRY-01"),
        alarm!("CRYO-CRYOSTAT", High, "CRYO", "cryostat vacuum degraded", 1.0, |s: &Snapshot| s.cryostat_pressure > 1.0e-2,
            cause: "Helium or air leak into the cryostat.", cons: "Thermal shield load; magnets cannot stay cold.",
            resp: "De-energise TF; locate leak.", proc: "EOP-06"),
        alarm!("CRYO-BURST", Emergency, "CRYO", "cryostat burst disk open - helium release", 0.0, |s: &Snapshot| s.cryostat_burst,
            cause: "Cryostat overpressure from helium.", cons: "Oxygen-deficiency hazard in the tokamak building.",
            resp: "Evacuate tokamak building; confirm ventilation.", proc: "EOP-07"),
        alarm!("FUEL-VALVE", High, "FUELLING", "gas valve GV-D2 failed open", 0.0, |s: &Snapshot| s.valve_stuck,
            cause: "Valve actuator failure.", cons: "Uncontrolled density rise.",
            resp: "Close isolation valve; soft stop.", proc: "ARP-FUE-01"),
        alarm!("FUEL-PELLET", Medium, "FUELLING", "pellet injector jammed", 0.0, |s: &Snapshot| s.pellet_jam,
            cause: "Extruder blockage.", cons: "Core fuelling switches to gas.",
            resp: "Raise work order.", proc: "ARP-FUE-02"),
        alarm!("DIAG-INTERF", Medium, "DIAGNOSTICS", "interferometer fringe-jump detected (density signal suspect)", 0.0, |s: &Snapshot| s.fringe_jump,
            cause: "Fringe counting error.", cons: "NE loop driven by wrong measurement.",
            resp: "Put NE loop in MAN; reset counter.", proc: "ARP-DIA-01"),
        alarm!("PHT-TOUT", High, "PRIMARY HTS", "primary coolant outlet temperature high", 0.0, |s: &Snapshot| s.t_out_hi,
            cause: "Loss of flow or heat sink.", cons: "Blanket overtemperature.",
            resp: "Reduce power; restore flow.", proc: "EOP-03"),
        alarm!("PHT-PUMP", High, "PRIMARY HTS", "first wall coolant pump trip - flow reduced", 0.0, |s: &Snapshot| s.fw_pumps < 2,
            cause: "Pump trip or failure.", cons: "Reduced first wall cooling.",
            resp: "Fast shutdown if both pumps lost.", proc: "EOP-03"),
        alarm!("FW-FLOW-LO", Emergency, "COOLING", "first wall coolant flow below 60%", 0.2, |s: &Snapshot| s.fw_flow < 0.6,
            cause: "Pump trips, loss of inventory, or isolation.", cons: "First wall overheating if plasma present.",
            resp: "Protection trips the plasma; establish decay-heat removal.", proc: "EOP-03",
            pa: "Attention control room. First wall coolant flow low."),
        alarm!("FW-TEMP-HI", High, "COOLING", "first wall temperature high", 0.5, |s: &Snapshot| s.fw_temp > 450.0,
            cause: "Heat load exceeds removal.", cons: "Structural damage and leaks above ~600 C.",
            resp: "Terminate plasma; restore cooling.", proc: "EOP-03"),
        alarm!("FW-PRESS-LO", High, "COOLING", "first wall cooling loop pressure low", 1.0, |s: &Snapshot| s.fw_pressure < 0.85 * s.fw_pressure_design,
            cause: "Coolant leak or pressuriser fault.", cons: "Loss of coolant accident.",
            resp: "Identify leak location; isolate loop if ex-vessel.", proc: "EOP-02"),
        alarm!("FW-LOCA-IN", Emergency, "COOLING", "IN-VESSEL LOSS OF COOLANT", 0.5, |s: &Snapshot| s.loca_in,
            cause: "In-vessel cooling channel failure.", cons: "Vessel pressurisation, hydrogen generation, tritium mobilisation.",
            resp: "Confirm plasma terminated; confirm VVPSS; isolate loop; enter EOP-02.", proc: "EOP-02",
            pa: "Attention all personnel. Loss of coolant inside the vacuum vessel. Stand by for instructions."),
        alarm!("FW-LOCA-EX", Emergency, "COOLING", "EX-VESSEL LOSS OF COOLANT", 0.5, |s: &Snapshot| s.loca_ex,
            cause: "Cooling pipe rupture outside the vessel.", cons: "Vault pressurisation and tritiated steam release.",
            resp: "Isolate the affected loop; confirm detritiation; evacuate vault area.", proc: "EOP-02",
            pa: "Attention all personnel. Coolant leak in the tokamak vault. Evacuate the vault area."),
        alarm!("DIV-FLOW-LO", High, "COOLING", "divertor coolant flow below 60%", 0.3, |s: &Snapshot| s.div_flow < 0.6,
            cause: "Pump trips or leak.", cons: "Target overheating with plasma.",
            resp: "Terminate plasma.", proc: "EOP-03"),
        alarm!("VV-PRESS-HI", Emergency, "VACUUM", "vacuum vessel pressure high - loss of vacuum", 0.2, |s: &Snapshot| s.vv_pressure > 1.0 && !s.vv_vented,
            cause: "Air or water ingress.", cons: "Plasma operation impossible; tritium and dust mobilisation.",
            resp: "Confirm plasma terminated; identify ingress; enter EOP-01 or EOP-02.", proc: "EOP-01",
            pa: "Attention control room. Loss of vacuum in the vacuum vessel."),
        alarm!("VV-VAC-DEGR", Medium, "VACUUM", "vacuum vessel pressure above operating limit", 1.0, |s: &Snapshot| s.vv_pressure > 1.0e-3 && s.vv_pressure <= 1.0 && !s.vv_vented,
            cause: "Small leak or cryopump unavailable.", cons: "Breakdown and pulse permissive lost.",
            resp: "Check cryopumps; leak search.", proc: "ARP-VAC-01"),
        alarm!("VV-RUPTURE", Emergency, "VACUUM", "VVPSS rupture disk open", 0.0, |s: &Snapshot| s.vv_rupture_disk,
            cause: "Vessel pressure above 150 kPa.", cons: "Vessel relieving to suppression tank.",
            resp: "Monitor tank and vessel pressure; enter EOP-02.", proc: "EOP-02"),
        alarm!("VV-H2-HI", Emergency, "VACUUM", "hydrogen in vacuum vessel above 2%", 0.5, |s: &Snapshot| s.vv_h2_frac > 0.02 && s.vv_pressure > 100.0,
            cause: "Steam reacting with hot first wall.", cons: "Deflagration risk if air enters.",
            resp: "Prevent air ingress; keep vessel isolated; inert if possible.", proc: "EOP-02",
            pa: "Attention control room. Hydrogen in the vacuum vessel."),
        alarm!("VV-BREACH", Emergency, "VACUUM", "VACUUM VESSEL CONFINEMENT BOUNDARY FAILED", 0.0, |s: &Snapshot| s.vv_breached,
            cause: "Overpressure or deflagration.", cons: "Release path for tritium and dust to the vault.",
            resp: "Confirm detritiation running; evacuate; notify emergency organisation.", proc: "EOP-05",
            pa: "Attention all personnel. Vacuum vessel confinement lost. Evacuate the tokamak building."),
        alarm!("ELEC-GRID", High, "ELECTRICAL", "loss of off-site power", 0.0, |s: &Snapshot| s.grid_lost,
            cause: "Grid fault or main transformer loss.", cons: "Load shedding; magnets discharged; plasma terminated.",
            resp: "Verify diesels running; enter EOP-08.", proc: "EOP-08",
            pa: "Attention control room. Loss of off-site power."),
        alarm!("ELEC-BUS-A", High, "ELECTRICAL", "essential bus train A de-energised", 1.0, |s: &Snapshot| !s.class3a,
            cause: "Off-site power and diesel A lost.", cons: "Train A safety loads unavailable.",
            resp: "Restore diesel A or off-site power.", proc: "EOP-08"),
        alarm!("ELEC-BUS-B", High, "ELECTRICAL", "essential bus train B de-energised", 1.0, |s: &Snapshot| !s.class3b,
            cause: "Off-site power and diesel B lost.", cons: "Train B safety loads unavailable.",
            resp: "Restore diesel B or off-site power.", proc: "EOP-08"),
        alarm!("ELEC-SBO", Emergency, "ELECTRICAL", "STATION BLACKOUT", 0.0, |s: &Snapshot| s.sbo,
            cause: "Loss of off-site power and both diesels.", cons: "Only battery-backed I&C; no forced cooling.",
            resp: "Enter EOP-08; restore any AC source; conserve batteries.", proc: "EOP-08",
            pa: "Attention all personnel. Station blackout."),
        alarm!("ELEC-BATT-LO", High, "ELECTRICAL", "station battery below 25%", 0.0, |s: &Snapshot| s.battery < 0.25,
            cause: "Prolonged station blackout.", cons: "Loss of I&C and monitoring.",
            resp: "Shed non-essential DC loads; restore AC.", proc: "EOP-08"),
        alarm!("TRIT-STORE", Medium, "TRITIUM", "tritium storage inventory below 100 g", 1.0, |s: &Snapshot| s.t_storage < 100.0,
            cause: "Fuel consumption.", cons: "D-T operation limited.",
            resp: "Plan D-D operation or delivery.", proc: "ARP-TRI-01"),
        alarm!("TRIT-INVES", Medium, "TRITIUM", "in-vessel tritium inventory above administrative limit", 0.0, move |s: &Snapshot| s.t_invessel > t_lim,
            cause: "Retention in co-deposits.", cons: "Licence limit: D-T operation suspended.",
            resp: "Schedule wall conditioning / detritiation.", proc: "TS-3.4"),
        alarm!("TRIT-PROC", Medium, "TRITIUM", "exhaust processing unavailable", 0.0, |s: &Snapshot| !s.t_proc_ok,
            cause: "Isotope separation fault.", cons: "Exhaust accumulates; fuel not recovered.",
            resp: "Limit fuelling; raise work order.", proc: "ARP-TRI-02"),
        alarm!("TRIT-VAULT", Emergency, "CONFINEMENT", "airborne tritium in tokamak vault above 10 DAC", 0.5, |s: &Snapshot| s.vault_dac > 10.0,
            cause: "Tritium released from vessel or coolant.", cons: "Personnel exposure; potential release.",
            resp: "Evacuate vault area; confirm detritiation; confirm ventilation isolated.", proc: "EOP-05",
            pa: "Attention all personnel. Tritium release in the tokamak vault. Evacuate the tokamak vault."),
        alarm!("TRIT-HALL", Emergency, "CONFINEMENT", "airborne tritium in tokamak building above 10 DAC", 0.5, |s: &Snapshot| s.hall_dac > 10.0,
            cause: "Release from the vault or vessel.", cons: "Personnel exposure.",
            resp: "Evacuate tokamak building; confirm detritiation.", proc: "EOP-05",
            pa: "Attention all personnel. Tritium release in the tokamak building. Evacuate the tokamak building."),
        alarm!("TRIT-TBLD", Emergency, "CONFINEMENT", "airborne tritium in tritium building above 10 DAC", 0.5, |s: &Snapshot| s.tbuild_dac > 10.0,
            cause: "Tritium plant leak.", cons: "Personnel exposure.",
            resp: "Evacuate tritium building; isolate the process.", proc: "EOP-05",
            pa: "Attention all personnel. Tritium release in the tritium building. Evacuate the tritium building."),
        alarm!("CONF-DS-UNAV", High, "CONFINEMENT", "detritiation system: fewer than two trains operable", 1.0, |s: &Snapshot| s.ds_operable < 2,
            cause: "Train failure or loss of supply.", cons: "Reduced confinement capability.",
            resp: "Restore train; see TS 3.2.", proc: "TS-3.2"),
        alarm!("CONF-STACK", High, "CONFINEMENT", "stack tritium release above daily limit", 0.0, |s: &Snapshot| s.stack_release > 0.1,
            cause: "Release through ventilation.", cons: "Regulatory reporting; off-site dose.",
            resp: "Notify emergency organisation; minimise release.", proc: "EOP-05"),
        alarm!("CONF-ODH", Emergency, "CONFINEMENT", "oxygen deficiency in tokamak building", 0.0, |s: &Snapshot| s.hall_o2 < 19.5,
            cause: "Helium release from cryostat.", cons: "Asphyxiation hazard.",
            resp: "Evacuate tokamak building; increase ventilation.", proc: "EOP-07",
            pa: "Attention all personnel. Oxygen deficiency in the tokamak building. Evacuate the tokamak building immediately."),
        alarm!("CONF-VAULT-DP", High, "CONFINEMENT", "tokamak vault depression lost", 2.0, |s: &Snapshot| s.vault_dp > 0.0,
            cause: "Ventilation loss or steam ingress.", cons: "Outward leakage path.",
            resp: "Confirm detritiation fans running.", proc: "EOP-05"),
        alarm!("FIRE", Emergency, "FIRE", "fire detected", 0.0, |s: &Snapshot| s.fire_active,
            cause: "Fire in a monitored zone.", cons: "Loss of equipment; possible loss of power trains.",
            resp: "Confirm suppression; call fire brigade; check affected systems.", proc: "EOP-09"),
        alarm!("PFC-HEALTH", Medium, "PFC", "plasma-facing component condition below 50%", 0.0, |s: &Snapshot| s.h_fw.min(s.h_div) < 50.0,
            cause: "Accumulated disruptions and melting.", cons: "Increased leak probability.",
            resp: "Schedule maintenance.", proc: "ARP-PFC-01"),
        alarm!("PROT-TRIP", High, "PROTECTION", "plasma protection system trip", 0.0, |s: &Snapshot| s.protection_trip,
            cause: "Protection function demanded a plasma termination.", cons: "Plasma terminated.",
            resp: "Review first-out on the protection display.", proc: "ARP-PRO-01"),
        alarm!("PROT-BYPASS", Low, "PROTECTION", "protection function bypassed", 0.0, |s: &Snapshot| s.bypasses > 0,
            cause: "Engineer bypass in force.", cons: "Reduced protection.",
            resp: "Remove bypass when no longer required.", proc: "TS-3.9"),
        alarm!("TS-LCO", Medium, "TECH SPECS", "limiting condition for operation entered", 0.0, |s: &Snapshot| s.lco_entered > 0,
            cause: "Safety-relevant equipment inoperable.", cons: "Required actions with completion times.",
            resp: "See TECH SPECS display.", proc: "TS"),
        alarm!("TS-LCO-OVER", High, "TECH SPECS", "LCO completion time exceeded - safe state required", 0.0, |s: &Snapshot| s.lco_overdue > 0,
            cause: "Required action not completed in time.", cons: "Plasma operation not permitted.",
            resp: "Place plant in safe state.", proc: "TS"),
    ]
}

/// The tag of an alarm (`"FW-FLOW-LO"`, `"HCR-POWER"`), as carried by operator
/// commands. Serialised as a plain string, so saves and the protocol are unchanged.
///
/// It dereferences to `str` so the alarm manager's lookups take it directly.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AlarmTag(String);

impl AlarmTag {
    /// The tag text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::ops::Deref for AlarmTag {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for AlarmTag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for AlarmTag {
    fn from(s: &str) -> Self {
        AlarmTag(s.to_string())
    }
}

impl From<String> for AlarmTag {
    fn from(s: String) -> Self {
        AlarmTag(s)
    }
}
