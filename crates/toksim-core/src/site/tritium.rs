//! Site tritium facility and radioactive waste store.
//!
//! The facility holds the site tritium stock on three uranium storage beds,
//! runs the isotope separation system (ISS) that cleans up the LSC exhaust,
//! keeps the tokamak's fuel-cycle storage topped up through the supply line,
//! and detritiates the facility air (atmospheric detritiation, ADS). SBR-1
//! makes a little tritium in its coolant (boron and lithium activation),
//! which leaves with the liquid and gaseous effluents.
//!
//! Nuclear-material accountancy: a book inventory is carried forward from
//! measured transfers (breeding, burn-up, decay, stack releases) and compared
//! with the measured physical inventory at every balance period. The
//! difference is the material unaccounted for (MUF).
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;
use crate::engine::Engine;
use crate::plant::tritium::T_DECAY;
use crate::rng::Rng;
use crate::smr::Smr;

/// activity of one gram of tritium \[Bq\]
pub const BQ_PER_G: f64 = 3.57e14;

/// State of a tritium storage bed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BedState {
    /// Idle.
    Idle,
    /// Absorbing.
    Absorbing,
    /// Delivering.
    Delivering,
    /// Leaking.
    Leaking,
}

/// A tritium storage bed.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Bed {
    /// Tag.
    pub tag: String,
    /// Grams.
    pub grams: f64,
    /// Temperature.
    pub temp: f64,
    /// Current state.
    pub state: BedState,
}

/// A tritium facility fault the instructor can insert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TritFault {
    /// Storage bed SB-2 containment leak.
    BedLeak,
    /// Storage bed SB-2 containment leak.
    IssUpset,
    /// Storage bed SB-2 containment leak.
    AdsFanFail,
    /// Storage bed SB-2 containment leak.
    InstrumentDrift,
    /// Storage bed SB-2 containment leak.
    Permeation,
}

impl TritFault {
    /// Every variant, in display order.
    pub const ALL: [TritFault; 5] = [TritFault::BedLeak, TritFault::IssUpset, TritFault::AdsFanFail, TritFault::InstrumentDrift, TritFault::Permeation];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            TritFault::BedLeak => "storage bed SB-2 containment leak",
            TritFault::IssUpset => "isotope separation column upset",
            TritFault::AdsFanFail => "detritiation fans tripped",
            TritFault::InstrumentDrift => "bed calorimetry drift (accountancy)",
            TritFault::Permeation => "permeation into the glovebox structure",
        }
    }
    /// Short key used in saves, the protocol and the command line.
    pub fn key(self) -> &'static str {
        match self {
            TritFault::BedLeak => "trit_bed_leak",
            TritFault::IssUpset => "trit_iss_upset",
            TritFault::AdsFanFail => "trit_ads_fail",
            TritFault::InstrumentDrift => "trit_drift",
            TritFault::Permeation => "trit_permeation",
        }
    }
}

/// The radioactive waste store.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct WasteStore {
    /// Llw drums.
    pub llw_drums: f64,
    /// Ilw drums.
    pub ilw_drums: f64,
    /// Tritium drums.
    pub trit_drums: f64,
    /// stored activity \[GBq\]
    pub activity_gbq: f64,
    /// Capacity.
    pub capacity: f64,
    /// Shipments.
    pub shipments: u32,
    /// Last ship.
    pub last_ship: f64,
    /// Shipped drums.
    pub shipped_drums: f64,
    /// Cost eur.
    pub cost_eur: f64,
}

impl WasteStore {
    /// Drums.
    pub fn drums(&self) -> f64 {
        self.llw_drums + self.ilw_drums + self.trit_drums
    }
    /// Fill.
    pub fn fill(&self) -> f64 {
        self.drums() / self.capacity.max(1.0)
    }
    /// Add an entry.
    pub fn add(&mut self, llw: f64, ilw: f64, trit: f64, gbq: f64) {
        self.llw_drums += llw;
        self.ilw_drums += ilw;
        self.trit_drums += trit;
        self.activity_gbq += gbq;
    }
    /// Ship.
    pub fn ship(&mut self, t: f64) -> Result<String, crate::error::Refused> {
        if t - self.last_ship < 24.0 * 3600.0 && self.shipments > 0 {
            return Err("one consignment per 24 h (transport licence)".into());
        }
        let llw = self.llw_drums.min(80.0);
        let ilw = self.ilw_drums.min(8.0);
        if llw + ilw < 1.0 {
            return Err("nothing ready for shipment".into());
        }
        let frac = (llw + ilw) / self.drums().max(1.0);
        self.llw_drums -= llw;
        self.ilw_drums -= ilw;
        self.activity_gbq *= 1.0 - frac * 0.5;
        self.shipments += 1;
        self.shipped_drums += llw + ilw;
        self.last_ship = t;
        let cost = llw * 1800.0 + ilw * 22000.0;
        self.cost_eur += cost;
        Ok(format!("consignment shipped: {llw:.0} LLW + {ilw:.0} ILW drums (EUR {cost:.0})"))
    }
}

/// The site tritium facility: storage beds, the detritiation system and waste.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TritiumFacility {
    /// Beds.
    pub beds: Vec<Bed>,
    /// isotope separation hold-up \[g\]
    pub iss_g: f64,
    /// Whether isotope separation system on.
    pub iss_on: bool,
    /// LSC exhaust received and waiting for separation \[g\]
    pub exhaust_g: f64,
    /// Whether supply on.
    pub supply_on: bool,
    /// LSC fuel-cycle storage kept at this level \[g\]
    pub tok_target_g: f64,
    /// Supplied acceleration.
    pub supplied_g: f64,
    /// Recovered acceleration.
    pub recovered_g: f64,
    /// facility room air inventory \[g\]
    pub room_g: f64,
    /// ADS on.
    pub ads_on: [bool; 2],
    /// facility stack release rate \[g/s\] and total \[g\]
    pub stack_g_s: f64,
    /// Stack total acceleration.
    pub stack_total_g: f64,
    /// SBR-1 coolant tritium \[Bq\] and effluent release rate \[Bq/s\]
    pub smr_coolant_bq: f64,
    /// SBR-1 release \[Bq\] \[s\].
    pub smr_release_bq_s: f64,
    /// SBR-1 released \[Bq\].
    pub smr_released_bq: f64,
    // accountancy
    /// Book acceleration.
    pub book_g: f64,
    /// Measured acceleration.
    pub measured_g: f64,
    /// Muf acceleration.
    pub muf_g: f64,
    /// Last balance.
    pub last_balance: f64,
    /// Balance period.
    pub balance_period: f64,
    /// Balances.
    pub balances: Vec<(f64, f64, f64)>,
    /// Whether it is initialised.
    pub initialised: bool,
    hidden_loss_g: f64,
    drift: f64,
    last_tok_bred: f64,
    last_tok_burned: f64,
    /// Whether it has power.
    pub powered: bool,
    /// Electrical power.
    pub p_elec: f64,
    /// Active instructor faults.
    pub faults: Vec<TritFault>,
    /// Waste.
    pub waste: WasteStore,
    last_pulses: usize,
    /// Random number generator.
    pub rng: Rng,
}

impl Default for TritiumFacility {
    fn default() -> Self {
        let bed = |i: usize, g: f64| Bed { tag: format!("SB-{}", i + 1), grams: g, temp: 25.0, state: BedState::Idle };
        Self {
            beds: vec![bed(0, 900.0), bed(1, 700.0), bed(2, 400.0)],
            iss_g: 45.0,
            iss_on: true,
            exhaust_g: 0.0,
            supply_on: true,
            tok_target_g: 2500.0,
            supplied_g: 0.0,
            recovered_g: 0.0,
            room_g: 0.0,
            ads_on: [true, false],
            stack_g_s: 0.0,
            stack_total_g: 0.0,
            smr_coolant_bq: 2.0e12,
            smr_release_bq_s: 0.0,
            smr_released_bq: 0.0,
            book_g: 0.0,
            measured_g: 0.0,
            muf_g: 0.0,
            last_balance: 0.0,
            balance_period: 3600.0,
            balances: Vec::new(),
            initialised: false,
            hidden_loss_g: 0.0,
            drift: 0.0,
            last_tok_bred: 0.0,
            last_tok_burned: 0.0,
            powered: true,
            p_elec: 0.0,
            faults: Vec::new(),
            waste: WasteStore { capacity: 2400.0, llw_drums: 820.0, ilw_drums: 64.0, trit_drums: 41.0, activity_gbq: 3.2e4, ..Default::default() },
            last_pulses: 0,
            rng: Rng::new(0x7417, 3),
        }
    }
}

impl TritiumFacility {
    /// Has.
    pub fn has(&self, f: TritFault) -> bool {
        self.faults.contains(&f)
    }

    /// Insert an instructor fault.
    pub fn inject(&mut self, f: TritFault, log: &mut EventLog, t: f64) {
        if !self.faults.contains(&f) {
            self.faults.push(f);
        }
        if f == TritFault::BedLeak {
            self.beds[1].state = BedState::Leaking;
        }
        log.add(t, Severity::Info, "INSTRUCTOR", format!("malfunction: {}", f.label()));
    }

    /// Clear faults.
    pub fn clear_faults(&mut self) {
        self.faults.clear();
        for b in &mut self.beds {
            if b.state == BedState::Leaking {
                b.state = BedState::Idle;
            }
        }
    }

    /// Bed total.
    pub fn bed_total(&self) -> f64 {
        self.beds.iter().map(|b| b.grams).sum()
    }

    /// Isolate a leaking bed: the leak stops, the bed is out of service.
    pub fn isolate_bed(&mut self, i: usize) -> Result<String, crate::error::Refused> {
        let b = self.beds.get_mut(i).ok_or("no such bed")?;
        let was = b.state;
        b.state = BedState::Idle;
        if was == BedState::Leaking {
            self.faults.retain(|f| *f != TritFault::BedLeak);
            Ok(format!("{} isolated: secondary containment leak stopped", b.tag))
        } else {
            Ok(format!("{} isolated", b.tag))
        }
    }

    /// Facility room air concentration relative to the derived air concentration.
    pub fn room_dac(&self) -> f64 {
        // 20 000 m3 of hall air; 1 DAC of HTO ~ 8e5 Bq/m3
        self.room_g * BQ_PER_G / 20000.0 / 8.0e5
    }

    /// Advance the model by one time step.
    pub fn step(&mut self, dt: f64, t: f64, tok: &mut Engine, smr: &Smr, log: &mut EventLog) {
        let powered = self.powered;
        if !self.initialised {
            self.initialised = true;
            self.last_tok_bred = tok.trit.bred;
            self.last_tok_burned = tok.trit.burned;
            self.last_pulses = tok.pulses.len();
            self.book_g = self.physical(tok);
            self.measured_g = self.book_g;
            self.last_balance = t;
        }
        // ---- LSC exhaust to the ISS, products back to the beds
        let ex = tok.trit.processing;
        if ex > 0.0 && powered {
            tok.trit.processing = 0.0;
            self.exhaust_g += ex;
        }
        let iss_ok = self.iss_on && powered && !self.has(TritFault::IssUpset);
        if iss_ok {
            let m = self.exhaust_g * (dt / 1800.0).min(1.0);
            self.exhaust_g -= m;
            self.iss_g += m;
            let out = (self.iss_g - 45.0).max(0.0) * (dt / 600.0).min(1.0);
            self.iss_g -= out;
            self.recovered_g += out;
            // to the emptiest working bed
            if let Some(b) = self.beds.iter_mut().filter(|b| b.state != BedState::Leaking).min_by(|a, b| a.grams.total_cmp(&b.grams)) {
                b.grams += out;
                b.state = if out > 1e-9 { BedState::Absorbing } else { BedState::Idle };
            }
        } else if self.has(TritFault::IssUpset) && self.iss_on {
            // an upset column breaks through to the facility glovebox exhaust
            let m = self.iss_g * 0.002 * dt / 60.0;
            self.iss_g -= m;
            self.room_g += m;
        }
        // ---- fuel supply to the LSC storage
        if self.supply_on && powered && tok.trit.storage < self.tok_target_g {
            let want = ((self.tok_target_g - tok.trit.storage) * dt / 600.0).min(0.05 * dt);
            if let Some(b) = self.beds.iter_mut().filter(|b| b.state != BedState::Leaking && b.grams > 1.0).max_by(|a, b| a.grams.total_cmp(&b.grams)) {
                let m = want.min(b.grams);
                b.grams -= m;
                b.state = BedState::Delivering;
                b.temp += (450.0 - b.temp) * (dt / 300.0).min(1.0);
                tok.trit.storage += m;
                self.supplied_g += m;
            }
        }
        for b in &mut self.beds {
            if b.state != BedState::Delivering {
                b.temp += (25.0 - b.temp) * (dt / 900.0).min(1.0);
            }
        }
        // ---- leaks
        for b in self.beds.iter_mut().filter(|b| b.state == BedState::Leaking) {
            let m = (b.grams * 1e-6 * dt / 60.0).min(b.grams);
            b.grams -= m;
            self.room_g += m;
        }
        if self.has(TritFault::Permeation) {
            // invisible to the room monitors: shows up only in the balance
            let m = 0.5 * dt / 3600.0;
            if let Some(b) = self.beds.iter_mut().max_by(|a, b| a.grams.total_cmp(&b.grams)) {
                let m = m.min(b.grams);
                b.grams -= m;
                self.hidden_loss_g += m;
            }
        }
        // ---- detritiation of the room air; residual to the stack
        let ads = if self.has(TritFault::AdsFanFail) || !powered { 0.0 } else { self.ads_on.iter().filter(|a| **a).count() as f64 };
        let removed = self.room_g * (ads * dt / 600.0).min(1.0);
        self.room_g -= removed;
        self.iss_g += removed * 0.99;
        let mut stack = removed * 0.01;
        // normal extract ventilation when the ADS is not running
        if ads == 0.0 {
            let out = self.room_g * (dt / 1200.0).min(1.0);
            self.room_g -= out;
            stack += out;
        }
        self.stack_g_s = stack / dt;
        self.stack_total_g += stack;
        // ---- SBR-1 reactor water tritium (ternary fission; boron after SLC)
        let prod = 1.2e4 * smr.kin.n.clamp(0.0, 1.2) + 50.0 * smr.boron;
        let out = self.smr_coolant_bq * dt / (90.0 * 86400.0);
        self.smr_coolant_bq += (prod - out / dt) * dt;
        self.smr_release_bq_s = out / dt;
        self.smr_released_bq += out;
        // ---- decay of the facility inventories
        let k = 1.0 - T_DECAY * dt;
        for b in &mut self.beds {
            b.grams *= k;
        }
        self.iss_g *= k;
        self.exhaust_g *= k;
        self.room_g *= k;
        // ---- accountancy: book inventory carried forward from measured transfers
        let bred = tok.trit.bred - self.last_tok_bred;
        let burned = tok.trit.burned - self.last_tok_burned;
        self.last_tok_bred = tok.trit.bred;
        self.last_tok_burned = tok.trit.burned;
        self.book_g += bred - burned - self.book_g * T_DECAY * dt - stack - tok.conf.stack_rate * dt;
        if self.has(TritFault::InstrumentDrift) {
            self.drift += 2.0 * dt / 3600.0;
        }
        if t - self.last_balance >= self.balance_period {
            self.last_balance = t;
            let noise = self.rng.gauss(0.0, 0.3);
            self.measured_g = self.physical(tok) - self.hidden_loss_g + self.drift + noise;
            self.muf_g = self.book_g - self.measured_g;
            self.balances.push((t, self.book_g, self.measured_g));
            if self.balances.len() > 200 {
                self.balances.remove(0);
            }
            let sev = if self.muf_g.abs() > 5.0 { Severity::Alarm } else { Severity::Info };
            log.add(t, sev, "TRITIUM", format!("inventory balance: book {:.1} g, measured {:.1} g, MUF {:+.2} g", self.book_g, self.measured_g, self.muf_g));
        }
        // ---- waste arisings
        let pulses = tok.pulses.len();
        if pulses > self.last_pulses {
            self.waste.add(0.5 * (pulses - self.last_pulses) as f64, 0.0, 0.05, 2.0);
            self.last_pulses = pulses;
        }
        let at_power = smr.kin.n.clamp(0.0, 1.0);
        self.waste.add(0.4 * at_power * dt / 86400.0, 0.02 * at_power * dt / 86400.0, 0.15 * dt / 86400.0, 5.0 * at_power * dt / 86400.0);
        self.p_elec = if powered { 2.5 + 0.8 * ads + if self.iss_on { 1.2 } else { 0.0 } } else { 0.0 };
    }

    /// Physical inventory: everything the site holds \[g\]
    pub fn physical(&self, tok: &Engine) -> f64 {
        self.bed_total() + self.iss_g + self.exhaust_g + self.room_g + tok.trit.total() + tok.conf.zones.iter().map(|z| z.tritium).sum::<f64>()
    }

    /// Release rates to the environment for the plume model \[Bq/s\]: (facility stack, LSC stack, SBR-1 effluent)
    pub fn releases_bq_s(&self, tok: &Engine) -> (f64, f64, f64) {
        (self.stack_g_s * BQ_PER_G, tok.conf.stack_rate * BQ_PER_G, self.smr_release_bq_s)
    }
}
