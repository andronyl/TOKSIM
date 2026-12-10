//! Site electrical network.
//!
//! One 33 kV site bus fed from the 154 kV grid (through the incomer breaker)
//! and from the SBR-1 generator. Every facility hangs off a feeder breaker.
//! The tokamak's pulsed loads (heating systems and coil supplies) are taken
//! through a flywheel motor-generator that smooths them; without it the pulse
//! edges appear on the bus as frequency transients that the SMR governor and
//! its generator protection see.
//!
//! When the 154 kV supply is lost the site can form an island on SBR-1 if the
//! island scheme is armed: the pre-selected feeders are shed, the SMR governor
//! goes isochronous and under-frequency load shedding (UFLS) backs it up. If
//! the frequency collapses the generator protection trips and the site is
//! dead until the grid returns.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::collider::Collider;
use crate::control::eventlog::EventLog;
use crate::engine::Engine;
use crate::smr::{Smr, TurbineState};

/// Nominal grid frequency \[Hz\].
pub const F_NOM: f64 = 50.0;
/// stored energy of the SBR-1 turbine-generator at rated speed \[MJ\]
pub const H_SMR_MJ: f64 = 240.0;
/// grid stiffness seen at the site connection \[Hz per MW of fast imbalance\]
pub const K_GRID: f64 = 0.004;
/// SMR governor droop response \[MW per Hz\]
pub const K_DROOP: f64 = 48.0 / (0.04 * F_NOM);

/// A feeder of the site distribution network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FeederId {
    /// Tokamak pulsed loads (via the flywheel).
    TokPulse,
    /// Tokamak auxiliaries.
    TokAux,
    /// Collider magnets.
    ColMagnets,
    /// Collider experiments.
    ColExp,
    /// F-01.
    Cryo,
    /// F-01.
    Tritium,
    /// F-01.
    Services,
    /// F-01.
    Isotopes,
    /// F-01.
    Offices,
    /// Spallation source.
    Sns,
}

impl FeederId {
    /// Every variant, in display order.
    pub const ALL: [FeederId; 10] = [
        FeederId::TokPulse,
        FeederId::TokAux,
        FeederId::ColMagnets,
        FeederId::ColExp,
        FeederId::Cryo,
        FeederId::Tritium,
        FeederId::Services,
        FeederId::Isotopes,
        FeederId::Offices,
        FeederId::Sns,
    ];

    /// Tag.
    pub fn tag(self) -> &'static str {
        match self {
            FeederId::TokPulse => "F-01",
            FeederId::TokAux => "F-02",
            FeederId::ColMagnets => "F-03",
            FeederId::ColExp => "F-04",
            FeederId::Cryo => "F-05",
            FeederId::Tritium => "F-06",
            FeederId::Services => "F-07",
            FeederId::Isotopes => "F-08",
            FeederId::Offices => "F-09",
            FeederId::Sns => "F-10",
        }
    }

    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            FeederId::TokPulse => "LSC pulsed power (via flywheel MG)",
            FeederId::TokAux => "LSC auxiliaries and cooling pumps",
            FeederId::ColMagnets => "HCR-18 powering and RF",
            FeederId::ColExp => "HCR-18 experiment halls",
            FeederId::Cryo => "Central helium cryoplant",
            FeederId::Tritium => "Tritium facility and detritiation",
            FeederId::Services => "Cooling towers, water, fire pumps",
            FeederId::Isotopes => "Isotope hot cells",
            FeederId::Offices => "Offices, labs, workshops",
            FeederId::Sns => "HSN-1 spallation source",
        }
    }

    /// default island scheme: shed on islanding / UFLS stage (0 = never)
    fn defaults(self) -> (bool, u8) {
        match self {
            FeederId::TokPulse => (true, 1),
            FeederId::TokAux => (true, 1),
            FeederId::ColMagnets => (true, 1),
            FeederId::ColExp => (true, 1),
            FeederId::Cryo => (false, 2),
            FeederId::Tritium => (false, 0),
            FeederId::Services => (false, 0),
            FeederId::Isotopes => (true, 2),
            FeederId::Offices => (true, 2),
            FeederId::Sns => (true, 1),
        }
    }
}

/// A feeder: breaker, load and load-shedding settings.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Feeder {
    /// Identifier.
    pub id: FeederId,
    /// Whether it is closed.
    pub closed: bool,
    /// opened automatically when the site islands
    pub shed_on_island: bool,
    /// under-frequency load-shedding stage (1: 49.0 Hz, 2: 48.7 Hz, 3: 48.4 Hz)
    pub ufls_stage: u8,
    /// Load.
    pub load: f64,
    /// why it last opened automatically
    pub tripped_by: Option<String>,
}

/// Who sets the SBR-1 generator load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dispatch {
    /// the SMR load set point is the operator's
    Manual,
    /// the SMR follows site demand minus the contracted import
    LoadFollow,
}

/// Governor mode of the SBR-1 generator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GovMode {
    /// frequency-sensitive (4 % droop)
    Droop,
    /// governor response blocked (load limiter)
    Blocked,
}

/// The flywheel motor-generator that feeds pulsed loads.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Flywheel {
    /// Whether in service.
    pub in_service: bool,
    /// Whether it has failed.
    pub failed: bool,
    /// stored energy \[MJ\]
    pub energy: f64,
    /// Maximum energy.
    pub e_max: f64,
    /// Maximum power.
    pub p_max: f64,
    /// power delivered to the bus (+) or absorbed (-) \[MW\]
    pub p_out: f64,
    /// Charging.
    pub charging: f64,
}

impl Default for Flywheel {
    fn default() -> Self {
        Self { in_service: true, failed: false, energy: 3200.0, e_max: 3200.0, p_max: 220.0, p_out: 0.0, charging: 0.0 }
    }
}

impl Flywheel {
    /// Available power.
    pub fn available(&self) -> bool {
        self.in_service && !self.failed
    }
    /// speed as a fraction of rated (energy goes with speed squared)
    pub fn speed(&self) -> f64 {
        (self.energy / self.e_max).max(0.0).sqrt()
    }
}

/// The site electrical network: incomer, feeders, flywheel and island operation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SiteGrid {
    /// Feeders.
    #[serde(deserialize_with = "de_feeders")]
    pub feeders: Vec<Feeder>,
    /// 154 kV incomer breaker
    pub grid_cb: bool,
    /// 154 kV supply present at the switchyard
    pub grid_avail: bool,
    /// Whether island.
    pub island: bool,
    /// Whether island armed.
    pub island_armed: bool,
    /// site bus de-energised
    pub dead: bool,
    /// Freq.
    pub freq: f64,
    /// Filt fraction.
    pub f_filt: f64,
    /// Rate of change of frequency.
    pub rocof: f64,
    /// Dispatch.
    pub dispatch: Dispatch,
    /// Import set point.
    pub import_sp: f64,
    /// Lf target.
    pub lf_target: f64,
    /// Governor.
    pub gov: GovMode,
    /// SMR generator RoCoF (loss-of-mains) relay setting \[Hz/s\]
    pub rocof_set: f64,
    /// Flywheel.
    pub flywheel: Flywheel,
    /// Load power.
    pub p_load: f64,
    /// SBR-1 power.
    pub p_smr: f64,
    /// Tokgen power.
    pub p_tokgen: f64,
    /// Import power.
    pub p_import: f64,
    /// Pulse power.
    pub p_pulse: f64,
    /// Pulse slow power.
    pub p_pulse_slow: f64,
    /// pulsed power reaching the bus without the flywheel's smoothing
    pub p_unbuffered: f64,
    p_unbuf_lp: f64,
    /// Under-frequency load shedding done.
    pub ufls_done: u8,
    uf_timer: f64,
    rocof_timer: f64,
    of_timer: f64,
    ufls_timer: [f64; 3],
    /// Energy import \[MWh\].
    pub energy_import_mwh: f64,
    /// Energy export \[MWh\].
    pub energy_export_mwh: f64,
    /// Cost eur.
    pub cost_eur: f64,
    /// Price.
    pub price: f64,
    /// SBR-1 gen trips.
    pub smr_gen_trips: u32,
    /// Under-frequency load shedding events.
    pub ufls_events: u32,
    /// Islandings.
    pub islandings: u32,
    /// Collapses.
    pub collapses: u32,
    /// frequency disturbance injected by weather \[Hz\], decays
    pub disturbance_hz: f64,
    /// SMR turbine load swing seen in the last minute \[MW\] (for alarms)
    pub smr_swing: f64,
    smr_p_lp: f64,
    /// Dead time.
    pub dead_time: f64,
    /// island load controller integral trim \[MW\]
    #[serde(default)]
    pub isoc_int: f64,
}

impl Feeder {
    /// A closed feeder with its default shedding settings.
    pub fn new(id: FeederId) -> Self {
        let (shed, stage) = id.defaults();
        Feeder { id, closed: true, shed_on_island: shed, ufls_stage: stage, load: 0.0, tripped_by: None }
    }
}

fn de_feeders<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Feeder>, D::Error> {
    let v = <Vec<Feeder> as serde::Deserialize>::deserialize(d)?;
    Ok(crate::keyed::complete(v, &FeederId::ALL, |f| f.id, Feeder::new))
}

impl Default for SiteGrid {
    fn default() -> Self {
        Self {
            feeders: FeederId::ALL.iter().map(|&id| Feeder::new(id)).collect(),
            grid_cb: true,
            grid_avail: true,
            island: false,
            island_armed: true,
            dead: false,
            freq: F_NOM,
            f_filt: F_NOM,
            rocof: 0.0,
            dispatch: Dispatch::Manual,
            import_sp: 60.0,
            lf_target: 48.0,
            gov: GovMode::Droop,
            rocof_set: 0.5,
            flywheel: Flywheel::default(),
            p_load: 0.0,
            p_smr: 0.0,
            p_tokgen: 0.0,
            p_import: 0.0,
            p_pulse: 0.0,
            p_pulse_slow: 0.0,
            p_unbuffered: 0.0,
            p_unbuf_lp: 0.0,
            ufls_done: 0,
            uf_timer: 0.0,
            rocof_timer: 0.0,
            of_timer: 0.0,
            ufls_timer: [0.0; 3],
            energy_import_mwh: 0.0,
            energy_export_mwh: 0.0,
            cost_eur: 0.0,
            price: 70.0,
            smr_gen_trips: 0,
            ufls_events: 0,
            islandings: 0,
            collapses: 0,
            disturbance_hz: 0.0,
            smr_swing: 0.0,
            smr_p_lp: 0.0,
            dead_time: 0.0,
            isoc_int: 0.0,
        }
    }
}

/// Electrical supply state handed to the facilities before they step.
#[derive(Clone, Copy, Debug)]
pub struct Supplies {
    /// Whether tokamak.
    pub tok: bool,
    /// Whether tokamak pulse.
    pub tok_pulse: bool,
    /// Whether collider.
    pub col: bool,
    /// Whether collider experiment.
    pub col_exp: bool,
    /// Whether SBR-1.
    pub smr: bool,
    /// Whether cryogenic.
    pub cryo: bool,
    /// Whether tritium.
    pub tritium: bool,
    /// Whether services.
    pub services: bool,
    /// Whether isotopes.
    pub isotopes: bool,
    /// Whether spallation source.
    pub sns: bool,
}

impl SiteGrid {
    /// Saves from older versions lack feeders added since: add them closed.
    pub fn ensure_feeders(&mut self) {
        for id in FeederId::ALL {
            if !self.feeders.iter().any(|f| f.id == id) {
                let (shed, stage) = id.defaults();
                self.feeders.push(Feeder { id, closed: true, shed_on_island: shed, ufls_stage: stage, load: 0.0, tripped_by: None });
            }
        }
    }

    /// Feeder.
    pub fn feeder(&self, id: FeederId) -> &Feeder {
        &self.feeders[crate::keyed::slot(&FeederId::ALL, id)]
    }

    /// Mutable access to the feeder.
    pub fn feeder_mut(&mut self, id: FeederId) -> &mut Feeder {
        &mut self.feeders[crate::keyed::slot(&FeederId::ALL, id)]
    }

    /// Fed.
    pub fn fed(&self, id: FeederId) -> bool {
        !self.dead && self.feeder(id).closed
    }

    /// Connected.
    pub fn connected(&self) -> bool {
        self.grid_cb && self.grid_avail
    }

    /// Supplies for the coming step (decided from the last step's state).
    pub fn supplies(&self) -> Supplies {
        Supplies {
            tok: self.fed(FeederId::TokAux),
            tok_pulse: self.fed(FeederId::TokPulse),
            col: self.fed(FeederId::ColMagnets),
            col_exp: self.fed(FeederId::ColExp),
            // the SMR's station service comes from the grid, or from its own generator in an island
            smr: self.connected() || self.island,
            cryo: self.fed(FeederId::Cryo),
            tritium: self.fed(FeederId::Tritium),
            services: self.fed(FeederId::Services),
            isotopes: self.fed(FeederId::Isotopes),
            sns: self.fed(FeederId::Sns),
        }
    }

    /// Before the facilities step: the 154 kV state, islanding, governor and
    /// dispatch set points.
    pub fn pre_step(&mut self, tok: &Engine, smr: &mut Smr, dt: f64, log: &mut EventLog, t: f64) {
        let was = self.grid_avail;
        self.grid_avail = tok.elec.grid_400kv();
        if was && !self.grid_avail && self.grid_cb && !self.dead {
            self.on_grid_loss(smr, log, t);
        }
        if !was && self.grid_avail {
            log.add(t, Severity::Info, "SITE ELEC", "154 kV supply restored at the switchyard");
        }
        // a dead bus is re-energised automatically when the incomer can close onto the grid
        if self.dead && self.grid_avail && self.grid_cb {
            self.dead = false;
            self.island = false;
            log.add(t, Severity::Info, "SITE ELEC", format!("site bus re-energised from the 154 kV grid after {:.0} s", self.dead_time));
            self.dead_time = 0.0;
        }
        if self.dead {
            self.dead_time += dt;
        }
        smr.island = self.island && !self.dead;
        // governor response
        let df = self.f_filt - F_NOM;
        if smr.island {
            // island load controller: feed-forward from the measured site load,
            // an integral trim on frequency, and droop for the fast response
            self.isoc_int = (self.isoc_int - 2.0 * df * dt).clamp(-12.0, 12.0);
            smr.load_sp = (self.p_load - self.p_tokgen + self.isoc_int).clamp(0.0, 52.0);
            smr.gov_bias = (-K_DROOP * df).clamp(-30.0, 30.0);
        } else if self.gov == GovMode::Droop && self.connected() {
            smr.gov_bias = (-K_DROOP * df).clamp(-12.0, 12.0);
        } else {
            smr.gov_bias = 0.0;
        }
        // load following
        if self.dispatch == Dispatch::LoadFollow && self.connected() && smr.turbine == TurbineState::Online {
            // automatic load following on recirculation flow
            smr.flow_auto = true;
            let want = (self.p_load - self.p_tokgen - self.import_sp).clamp(15.0, 50.0);
            let step = 2.0 / 60.0 * dt;
            self.lf_target += (want - self.lf_target).clamp(-step, step);
            smr.load_sp = self.lf_target;
        } else {
            self.lf_target = smr.p_e.max(15.0);
        }
    }

    fn on_grid_loss(&mut self, smr: &mut Smr, log: &mut EventLog, t: f64) {
        let smr_ok = smr.turbine == TurbineState::Online && smr.p_e > 8.0;
        if self.island_armed && smr_ok {
            self.island = true;
            self.grid_cb = false;
            self.islandings += 1;
            smr.island = true;
            smr.house_load = false;
            smr.load_sp = smr.p_e;
            let mut shed = Vec::new();
            for f in self.feeders.iter_mut().filter(|f| f.shed_on_island && f.closed) {
                f.closed = false;
                f.tripped_by = Some("island scheme".into());
                shed.push(f.id.tag());
            }
            log.add(
                t,
                Severity::Alarm,
                "SITE ELEC",
                format!("154 kV LOST - site islanded on SBR-1 ({:.0} MWe); island scheme shed {}", smr.p_e, shed.join(" ")),
            );
        } else {
            self.dead = true;
            self.island = false;
            self.collapses += 1;
            log.add(
                t,
                Severity::Alarm,
                "SITE ELEC",
                if self.island_armed { "154 kV LOST - SBR-1 not on line: SITE BUS DEAD" } else { "154 kV LOST - island scheme not armed: SITE BUS DEAD" },
            );
        }
    }

    /// After the facilities stepped: loads, flywheel, frequency, protection,
    /// energy accounting.
    #[allow(clippy::too_many_arguments)]
    pub fn post_step(&mut self, tok: &Engine, col: &Collider, smr: &mut Smr, other: [f64; 5], dt: f64, log: &mut EventLog, t: f64, hour: f64) {
        // ---- loads by feeder
        let rc = &tok.v.recirc;
        let col_cryo = col.sectors.iter().filter(|s| s.cryo_on && !s.cryo_tripped).count() as f64 * 3.2;
        let col_exp = if col.exp_feed && col.grid { col.exps.iter().map(|e| if e.solenoid_on { 2.0 } else { 0.5 }).sum::<f64>() } else { 0.0 };
        let col_mag = if col.grid { (col.power_mw - col_cryo - col_exp).max(0.0) } else { 0.0 };
        let tok_on = tok.elec.class4;
        let pulse = if tok_on && tok.elec.pulse_feed { rc.hcd + rc.magnets } else { 0.0 };
        let aux = if tok_on { rc.pumps + rc.safety + 6.0 } else { 0.0 };
        let [cryo, trit, svc, iso, sns] = other;
        let office = 3.0 + if (8.0..18.0).contains(&hour) { 1.5 } else { 0.0 };
        for f in &mut self.feeders {
            f.load = if !f.closed || self.dead {
                0.0
            } else {
                match f.id {
                    FeederId::TokPulse => pulse,
                    FeederId::TokAux => aux,
                    FeederId::ColMagnets => col_mag,
                    FeederId::ColExp => col_exp,
                    FeederId::Cryo => cryo,
                    FeederId::Tritium => trit,
                    FeederId::Services => svc,
                    FeederId::Isotopes => iso,
                    FeederId::Offices => office,
                    FeederId::Sns => sns,
                }
            };
        }

        // ---- flywheel motor-generator: takes the fast part of the pulse
        self.p_pulse = self.feeder(FeederId::TokPulse).load;
        // the grid (and SBR-1) take the slow part of the pulse: a 20 s lag, ramp-limited
        let tau = 20.0;
        let target = self.p_pulse_slow + (self.p_pulse - self.p_pulse_slow) * (dt / tau);
        self.p_pulse_slow += (target - self.p_pulse_slow).clamp(-6.0 * dt, 6.0 * dt);
        let fw = &mut self.flywheel;
        if fw.available() && !self.dead {
            let mut want = self.p_pulse - self.p_pulse_slow;
            if self.island {
                // in an island the flywheel also acts as spinning reserve
                want += (-(self.f_filt - F_NOM) * 60.0).clamp(-fw.p_max, fw.p_max);
            }
            // output tapers as the flywheel slows (converter current limit)
            let avail = fw.p_max * (fw.energy / (0.2 * fw.e_max)).clamp(0.0, 1.0);
            let mut p = want.clamp(-fw.p_max, avail);
            if p > 0.0 && fw.energy <= 0.0 {
                p = 0.0;
            }
            if p < 0.0 && fw.energy >= fw.e_max {
                p = 0.0;
            }
            fw.p_out = p;
            fw.energy = (fw.energy - p * dt).clamp(0.0, fw.e_max);
            // recharge between pulses from the bus
            // (never from an island: there is no spare generation)
            fw.charging = if fw.energy < fw.e_max && self.p_pulse < 1.0 && !self.island { 6.0 } else { 0.0 };
            fw.energy = (fw.energy + fw.charging * dt).min(fw.e_max);
        } else {
            fw.p_out = 0.0;
            fw.charging = 0.0;
            if !fw.in_service || fw.failed {
                // running down on its bearings
                fw.energy = (fw.energy - fw.energy * dt / 1800.0).max(0.0);
            }
        }
        let p_fw = self.flywheel.p_out;
        self.p_unbuffered = self.p_pulse - p_fw;
        self.p_load = self.feeders.iter().map(|f| f.load).sum::<f64>() + self.flywheel.charging;

        // ---- generation
        self.p_smr = if smr.turbine == TurbineState::Online && !self.dead { smr.p_e } else { 0.0 };
        self.p_tokgen = if tok_on { tok.v.p_gross } else { 0.0 };

        // ---- frequency
        if self.dead {
            self.freq = 0.0;
            self.f_filt = 0.0;
            self.rocof = 0.0;
            self.p_import = 0.0;
        } else if self.island {
            // swing equation on the island's rotating mass
            let imb = self.p_smr + self.p_tokgen + p_fw - (self.p_load - self.p_pulse) - self.p_pulse.max(0.0);
            let h = H_SMR_MJ + if self.flywheel.available() { 60.0 } else { 0.0 };
            let dfdt = F_NOM * imb / (2.0 * h);
            self.freq += dfdt * dt;
            self.p_import = 0.0;
        } else {
            // stiff grid: fast pulse edges that the flywheel did not absorb
            self.p_unbuf_lp += (self.p_unbuffered - self.p_unbuf_lp) * (dt / 8.0).min(1.0);
            let fast = self.p_unbuffered - self.p_unbuf_lp;
            self.freq = F_NOM - K_GRID * fast + self.disturbance_hz;
            self.p_import = self.p_load - self.p_smr - self.p_tokgen;
        }
        self.disturbance_hz *= (1.0 - dt / 4.0).max(0.0);
        if !self.dead {
            let f_old = self.f_filt;
            self.f_filt += (self.freq - self.f_filt) * (dt / 0.25).min(1.0);
            self.rocof = (self.f_filt - f_old) / dt;
        }

        // ---- SMR turbine swing (pulse disturbance indicator)
        if self.smr_p_lp == 0.0 || self.p_smr == 0.0 {
            self.smr_p_lp = self.p_smr;
        }
        self.smr_p_lp += (self.p_smr - self.smr_p_lp) * (dt / 30.0).min(1.0);
        let dev = (self.p_smr - self.smr_p_lp).abs();
        self.smr_swing = (self.smr_swing * (1.0 - dt / 60.0)).max(dev);

        // ---- generator protection on SBR-1
        if smr.turbine == TurbineState::Online && !self.dead {
            // RoCoF (loss-of-mains) relay: only in service with the grid connected
            if self.connected() && self.rocof.abs() > self.rocof_set {
                self.rocof_timer += dt;
            } else {
                self.rocof_timer = 0.0;
            }
            if self.f_filt < 47.5 {
                self.uf_timer += dt;
            } else {
                self.uf_timer = 0.0;
            }
            if self.f_filt > 51.5 {
                self.of_timer += dt;
            } else {
                self.of_timer = 0.0;
            }
            let why = if self.rocof_timer > 0.15 {
                Some(format!("rate of change of frequency {:.2} Hz/s", self.rocof))
            } else if self.uf_timer > 1.0 {
                Some(format!("under-frequency {:.2} Hz", self.f_filt))
            } else if self.of_timer > 1.0 {
                Some(format!("over-frequency {:.2} Hz", self.f_filt))
            } else {
                None
            };
            if let Some(why) = why {
                self.smr_gen_trips += 1;
                self.rocof_timer = 0.0;
                self.uf_timer = 0.0;
                self.of_timer = 0.0;
                smr.generator_trip(&why);
                log.add(t, Severity::Alarm, "SITE ELEC", format!("SBR-1 generator tripped: {why}"));
                if self.island {
                    self.island = false;
                    self.dead = true;
                    self.collapses += 1;
                    smr.island = false;
                    log.add(t, Severity::Alarm, "SITE ELEC", "ISLAND COLLAPSED - SITE BUS DEAD");
                }
            }
            // overspeed protection controller: fast-close the control valves
            if self.f_filt > 51.0 {
                smr.tv = (smr.tv - 0.5 * dt).max(0.0);
            }
        }
        // island with no generator left
        if self.island && smr.turbine != TurbineState::Online {
            self.island = false;
            self.dead = true;
            self.collapses += 1;
            smr.island = false;
            log.add(t, Severity::Alarm, "SITE ELEC", "SBR-1 off line - ISLAND COLLAPSED, SITE BUS DEAD");
        }

        // ---- under-frequency load shedding
        if !self.dead {
            for (k, thr) in [49.0, 48.7, 48.4].iter().enumerate() {
                if self.f_filt < *thr {
                    self.ufls_timer[k] += dt;
                } else {
                    self.ufls_timer[k] = 0.0;
                }
                let stage = k as u8 + 1;
                if self.ufls_timer[k] > 0.1 {
                    self.ufls_timer[k] = 0.0;
                    let mut shed = Vec::new();
                    for f in self.feeders.iter_mut().filter(|f| f.ufls_stage == stage && f.closed) {
                        f.closed = false;
                        f.tripped_by = Some(format!("UFLS stage {stage}"));
                        shed.push(f.id.tag());
                    }
                    if !shed.is_empty() {
                        self.ufls_done = self.ufls_done.max(stage);
                        self.ufls_events += 1;
                        log.add(
                            t,
                            Severity::Alarm,
                            "SITE ELEC",
                            format!("UNDER-FREQUENCY LOAD SHEDDING stage {stage} at {:.2} Hz: {}", self.f_filt, shed.join(" ")),
                        );
                    }
                }
            }
        }

        // ---- energy and money
        let h = dt / 3600.0;
        let base = 55.0 + 25.0 * (((hour - 7.0) / 24.0 * std::f64::consts::TAU).sin()).max(0.0);
        self.price += (base - self.price) * (dt / 600.0).min(1.0);
        if self.p_import > 0.0 {
            self.energy_import_mwh += self.p_import * h;
            self.cost_eur += self.p_import * h * self.price;
        } else {
            self.energy_export_mwh += -self.p_import * h;
            self.cost_eur -= -self.p_import * h * self.price * 0.8;
        }
    }

    /// Operator: close the 154 kV incomer. Dead-bus charging is always
    /// allowed; closing onto a live island needs synchronism.
    pub fn close_grid(&mut self, smr: &mut Smr, log: &mut EventLog, t: f64) -> Result<String, crate::error::Refused> {
        if self.grid_cb {
            return Err("154 kV incomer already closed".into());
        }
        if !self.grid_avail {
            return Err("no voltage on the 154 kV side".into());
        }
        if self.island && !self.dead {
            if (self.f_filt - F_NOM).abs() > 0.15 {
                return Err(format!("synchro-check: island at {:.2} Hz, must be within 0.15 Hz of the grid", self.f_filt).into());
            }
            self.island = false;
            smr.island = false;
            self.grid_cb = true;
            log.add(t, Severity::Info, "SITE ELEC", "island resynchronised to the 154 kV grid");
            return Ok("resynchronised".into());
        }
        self.grid_cb = true;
        Ok("154 kV incomer closed".into())
    }

    /// Set the feeder.
    pub fn set_feeder(&mut self, id: FeederId, closed: bool, log: &mut EventLog, t: f64) -> Result<String, crate::error::Refused> {
        if self.dead && closed {
            return Err("site bus dead".into());
        }
        let f = self.feeder_mut(id);
        if f.closed == closed {
            return Err(format!("{} already {}", id.tag(), if closed { "closed" } else { "open" }).into());
        }
        f.closed = closed;
        if closed {
            f.tripped_by = None;
        }
        log.add(t, Severity::Info, "SITE ELEC", format!("{} {} {}", id.tag(), id.label(), if closed { "closed" } else { "opened" }));
        Ok(String::new())
    }

    /// lightning or a storm: a short frequency/voltage dip
    pub fn disturb(&mut self, hz: f64) {
        self.disturbance_hz -= hz;
    }

    /// Total load that would remain in an island with the current scheme \[MW\].
    pub fn island_load_estimate(&self) -> f64 {
        self.feeders.iter().filter(|f| f.closed && !f.shed_on_island).map(|f| f.load).sum()
    }
}
