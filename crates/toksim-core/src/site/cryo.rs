//! Central helium refrigeration plant, shared by the HCR-18 collider sectors
//! (1.9 K superfluid) and the LSC tokamak TF/PF coils (4.5 K).
//!
//! Four screw compressors feed one cold box. Refrigeration capacity is quoted
//! as equivalent kW at 4.5 K. When capacity falls below the combined demand
//! the shift chooses who is protected: the allocation priority decides which
//! machine gets its full share and which one warms up. A liquid-helium dewar
//! can make up a deficit for a while.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;
use crate::rng::Rng;

/// Number of cryoplant compressors.
pub const N_COMP: usize = 4;
/// refrigeration per running compressor at design conditions \[kW eq. 4.5 K\]
pub const KW_PER_COMP: f64 = 34.0;
/// electrical power per loaded compressor \[MW\]
pub const MW_PER_COMP: f64 = 8.5;
/// helium inventory in the magnet circuits at design \[kg\]
pub const CIRCUIT_NOM: f64 = 6000.0;
/// dewar capacity \[litres of liquid helium\]
pub const DEWAR_MAX: f64 = 20000.0;
/// liquid helium density \[kg/L\] and latent heat \[kJ/kg\]
const LHE_RHO: f64 = 0.125;
const LHE_LATENT: f64 = 20.9;

/// State of a cryoplant compressor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompState {
    /// Stopped.
    Stopped,
    /// starting, unloaded, loading up (seconds left)
    Starting,
    /// Running.
    Running,
    /// Tripped.
    Tripped,
}

/// A cryoplant helium compressor.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Compressor {
    /// Tag.
    pub tag: String,
    /// Current state.
    pub state: CompState,
    /// Timer \[s\].
    pub timer: f64,
    /// Hours.
    pub hours: f64,
    /// Trip reason.
    pub trip_reason: String,
    /// discharge temperature \[C\]
    pub t_dis: f64,
}

/// Who gets cooling first when the cryoplant is short.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CryoPriority {
    /// share the deficit in proportion to demand
    Balanced,
    /// the collider gets its full demand first
    Collider,
    /// the tokamak gets its full demand first
    Tokamak,
}

impl CryoPriority {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            CryoPriority::Balanced => "BALANCED",
            CryoPriority::Collider => "PROTECT HCR-18",
            CryoPriority::Tokamak => "PROTECT LSC",
        }
    }
}

/// A cryoplant fault the instructor can insert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CryoFault {
    /// Cryoplant compressor trip.
    CompressorTrip,
    /// Cryoplant compressor trip.
    ColdBoxContamination,
    /// Cryoplant compressor trip.
    HeliumLeak,
    /// Cryoplant compressor trip.
    PurifierBlocked,
}

impl CryoFault {
    /// Every variant, in display order.
    pub const ALL: [CryoFault; 4] = [CryoFault::CompressorTrip, CryoFault::ColdBoxContamination, CryoFault::HeliumLeak, CryoFault::PurifierBlocked];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            CryoFault::CompressorTrip => "cryoplant compressor trip",
            CryoFault::ColdBoxContamination => "cold box contamination (air ingress)",
            CryoFault::HeliumLeak => "helium leak from the distribution line",
            CryoFault::PurifierBlocked => "purifier bed blocked",
        }
    }
    /// Short key used in saves, the protocol and the command line.
    pub fn key(self) -> &'static str {
        match self {
            CryoFault::CompressorTrip => "cryo_comp_trip",
            CryoFault::ColdBoxContamination => "cryo_contamination",
            CryoFault::HeliumLeak => "cryo_he_leak",
            CryoFault::PurifierBlocked => "cryo_purifier",
        }
    }
}

/// The shared site cryoplant.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cryoplant {
    /// Components.
    pub comps: Vec<Compressor>,
    /// Priority.
    pub priority: CryoPriority,
    /// available refrigeration \[kW eq.\]
    pub capacity: f64,
    /// Demand collider.
    pub demand_col: f64,
    /// Demand tokamak.
    pub demand_tok: f64,
    /// Allocation collider.
    pub alloc_col: f64,
    /// Allocation tokamak.
    pub alloc_tok: f64,
    /// HSN-1 cold moderator (hydrogen safety: always served first)
    #[serde(default)]
    pub demand_sns: f64,
    /// Allocation spallation source.
    #[serde(default)]
    pub alloc_sns: f64,
    /// impurity in the cold box (0 clean .. 1 blocked heat exchangers)
    pub contamination: f64,
    /// purifier bed saturation (two beds, one on line)
    pub purifier: [f64; 2],
    /// Purifier online.
    pub purifier_online: usize,
    /// remaining regeneration time of the cold box \[s\]
    pub regen: f64,
    /// helium in the magnet circuits \[kg\]
    pub circuit_kg: f64,
    /// helium in the gas storage tanks \[kg\]
    pub storage_kg: f64,
    /// liquid helium in the dewar \[L\]
    pub dewar_l: f64,
    /// Whether dewar support.
    pub dewar_support: bool,
    /// refrigeration drawn from the dewar \[kW\]
    pub dewar_kw: f64,
    /// Leak \[kg\] \[h\].
    pub leak_kg_h: f64,
    /// helium released into the cryo hall \[kg\] (oxygen deficiency)
    pub hall_he: f64,
    /// Hall oxygen.
    pub hall_o2: f64,
    /// Electrical power.
    pub p_elec: f64,
    /// Whether it has power.
    pub powered: bool,
    /// aftercooler performance from the cooling towers (1 = design)
    pub cooling: f64,
    /// Active instructor faults.
    pub faults: Vec<CryoFault>,
    /// helium deliveries on order: (arrival time, kg)
    pub orders: Vec<(f64, f64)>,
    /// Helium bought \[kg\].
    pub helium_bought_kg: f64,
    /// Helium cost.
    pub helium_cost: f64,
    /// Deficit time.
    pub deficit_time: f64,
    /// Trips.
    pub trips: u32,
    /// Random number generator.
    pub rng: Rng,
}

impl Default for Cryoplant {
    fn default() -> Self {
        let comp = |i: usize| Compressor {
            tag: format!("CC-{}", i + 1),
            state: CompState::Running,
            timer: 0.0,
            hours: 12000.0 + 3100.0 * i as f64,
            trip_reason: String::new(),
            t_dis: 85.0,
        };
        Self {
            comps: (0..N_COMP).map(comp).collect(),
            priority: CryoPriority::Balanced,
            capacity: N_COMP as f64 * KW_PER_COMP,
            demand_col: 0.0,
            demand_tok: 0.0,
            alloc_col: 0.0,
            alloc_tok: 0.0,
            demand_sns: 0.0,
            alloc_sns: 0.0,
            contamination: 0.05,
            purifier: [0.2, 0.0],
            purifier_online: 0,
            regen: 0.0,
            circuit_kg: CIRCUIT_NOM,
            storage_kg: 2500.0,
            dewar_l: 15000.0,
            dewar_support: true,
            dewar_kw: 0.0,
            leak_kg_h: 0.0,
            hall_he: 0.0,
            hall_o2: 20.9,
            p_elec: 0.0,
            powered: true,
            cooling: 1.0,
            faults: Vec::new(),
            orders: Vec::new(),
            helium_bought_kg: 0.0,
            helium_cost: 0.0,
            deficit_time: 0.0,
            trips: 0,
            rng: Rng::new(0xC140, 7),
        }
    }
}

/// What the cryoplant delivers to the two machines.
#[derive(Clone, Copy, Debug)]
pub struct CryoSupply {
    /// fraction of the collider's demand delivered (>= 1 fully cooled)
    pub col: f64,
    /// tokamak refrigeration \[kW eq.\]
    pub tok_kw: f64,
    /// fraction of the HSN-1 moderator demand delivered
    pub sns: f64,
}

impl Cryoplant {
    /// Whether it is running.
    pub fn running(&self) -> usize {
        self.comps.iter().filter(|c| c.state == CompState::Running).count()
    }

    /// Has.
    pub fn has(&self, f: CryoFault) -> bool {
        self.faults.contains(&f)
    }

    /// Insert an instructor fault.
    pub fn inject(&mut self, f: CryoFault, log: &mut EventLog, t: f64) {
        if !self.faults.contains(&f) {
            self.faults.push(f);
        }
        log.add(t, Severity::Info, "INSTRUCTOR", format!("malfunction: {}", f.label()));
        if f == CryoFault::CompressorTrip {
            let running: Vec<usize> = (0..N_COMP).filter(|i| self.comps[*i].state == CompState::Running).collect();
            if !running.is_empty() {
                let i = running[self.rng.below(running.len() as u64) as usize];
                self.trip(i, "high discharge temperature", log, t);
            }
            self.faults.retain(|x| *x != CryoFault::CompressorTrip);
        }
    }

    /// Clear faults.
    pub fn clear_faults(&mut self) {
        self.faults.clear();
    }

    fn trip(&mut self, i: usize, why: &str, log: &mut EventLog, t: f64) {
        let c = &mut self.comps[i];
        if matches!(c.state, CompState::Running | CompState::Starting) {
            c.state = CompState::Tripped;
            c.trip_reason = why.into();
            if why.contains("discharge") {
                c.t_dis = c.t_dis.max(135.0);
            }
            self.trips += 1;
            log.add(t, Severity::Alarm, "CRYOPLANT", format!("{} TRIPPED: {why}", c.tag));
        }
    }

    /// Trip all but `n_left` running compressors (keeping the highest-numbered).
    pub fn trip_all_but(&mut self, n_left: usize, why: &str, log: &mut EventLog, t: f64) {
        let running: Vec<usize> = (0..N_COMP).filter(|i| self.comps[*i].state == CompState::Running).collect();
        let n = running.len().saturating_sub(n_left.min(N_COMP));
        for i in running.into_iter().take(n) {
            self.trip(i, why, log, t);
        }
    }

    /// Trip every running compressor (loss of power, earthquake).
    pub fn trip_all(&mut self, why: &str, log: &mut EventLog, t: f64) {
        for i in 0..N_COMP {
            self.trip(i, why, log, t);
        }
    }

    /// Start.
    pub fn start(&mut self, i: usize) -> Result<String, crate::error::Refused> {
        if !self.powered {
            return Err("cryoplant feeder de-energised".into());
        }
        let c = self.comps.get_mut(i).ok_or("no such compressor")?;
        match c.state {
            CompState::Stopped => {
                c.state = CompState::Starting;
                c.timer = 120.0;
                Ok(format!("{} starting (2 min to load)", c.tag))
            }
            CompState::Tripped => Err(format!("{} tripped: reset first", c.tag).into()),
            _ => Err(format!("{} already running", c.tag).into()),
        }
    }

    /// Stop.
    pub fn stop(&mut self, i: usize) -> Result<String, crate::error::Refused> {
        let c = self.comps.get_mut(i).ok_or("no such compressor")?;
        if matches!(c.state, CompState::Running | CompState::Starting) {
            c.state = CompState::Stopped;
            Ok(format!("{} stopped", c.tag))
        } else {
            Err(format!("{} not running", c.tag).into())
        }
    }

    /// Reset.
    pub fn reset(&mut self, i: usize) -> Result<String, crate::error::Refused> {
        let c = self.comps.get_mut(i).ok_or("no such compressor")?;
        if c.state != CompState::Tripped {
            return Err(format!("{} not tripped", c.tag).into());
        }
        if c.trip_reason.contains("unavailable") {
            return Err(format!("{}: {} - needs a work order", c.tag, c.trip_reason).into());
        }
        if c.t_dis > 105.0 {
            return Err(format!("{} discharge still {:.0} C: wait for it to cool", c.tag, c.t_dis).into());
        }
        c.state = CompState::Stopped;
        c.trip_reason.clear();
        Ok(format!("{} reset", c.tag))
    }

    /// Switch purifier.
    pub fn switch_purifier(&mut self) -> String {
        self.purifier_online = 1 - self.purifier_online;
        self.faults.retain(|f| *f != CryoFault::PurifierBlocked);
        format!("purifier bed {} on line, bed {} to regeneration", self.purifier_online + 1, 2 - self.purifier_online)
    }

    /// Regenerate.
    pub fn regenerate(&mut self) -> Result<String, crate::error::Refused> {
        if self.regen > 0.0 {
            return Err("cold box regeneration already in progress".into());
        }
        self.regen = 4.0 * 3600.0;
        Ok("cold box warm regeneration started: capacity halved for 4 h".into())
    }

    /// Order helium.
    pub fn order_helium(&mut self, t: f64, kg: f64) -> String {
        self.orders.push((t + 8.0 * 3600.0, kg));
        self.helium_cost += kg * 35.0;
        format!("{kg:.0} kg of helium ordered (tanker due in 8 h, EUR {:.0})", kg * 35.0)
    }

    /// Refrigeration demand from the collider (8 sectors) \[kW eq.\]
    pub fn collider_demand(sector_temps: &[f64], cryo_on: &[bool]) -> f64 {
        sector_temps
            .iter()
            .zip(cryo_on)
            .filter(|(_, on)| **on)
            .map(|(t, _)| {
                // superfluid at 1.9 K costs about 6 kW eq. per sector; recovering a warm sector more
                6.0 + if *t > 2.2 { (2.0 + (*t - 2.2) * 0.4).min(10.0) } else { 0.0 }
            })
            .sum()
    }

    /// Advance the model by one time step.
    pub fn step(&mut self, dt: f64, t: f64, demand_col: f64, demand_tok: f64, demand_sns: f64, log: &mut EventLog) -> CryoSupply {
        // ---- compressors
        let powered = self.powered;
        let cooling = self.cooling;
        let mut trips = Vec::new();
        for (i, c) in self.comps.iter_mut().enumerate() {
            let target_t = match c.state {
                CompState::Running | CompState::Starting => 85.0 + 30.0 * (1.0 - cooling).max(0.0) * 2.0,
                _ => 30.0,
            };
            c.t_dis += (target_t - c.t_dis) * (dt / 300.0).min(1.0);
            match c.state {
                CompState::Starting => {
                    c.timer -= dt;
                    if c.timer <= 0.0 {
                        c.state = CompState::Running;
                    }
                }
                CompState::Running => {
                    c.hours += dt / 3600.0;
                }
                _ => {}
            }
            if matches!(c.state, CompState::Running | CompState::Starting) {
                if !powered {
                    trips.push((i, "loss of supply voltage"));
                } else if c.t_dis > 110.0 {
                    trips.push((i, "high discharge temperature"));
                } else if self.rng.chance(1.0 / (4000.0 * 3600.0), dt) {
                    trips.push((i, "oil pressure low"));
                }
            }
        }
        for (i, why) in trips {
            self.trip(i, why, log, t);
        }

        // ---- cold box contamination and purifier
        let blocked = self.has(CryoFault::PurifierBlocked) || self.purifier[self.purifier_online] >= 1.0;
        let ingress = if self.has(CryoFault::ColdBoxContamination) { 0.10 } else { 0.004 };
        let running = self.running() as f64;
        let p = self.purifier_online;
        if running > 0.0 {
            self.purifier[p] = (self.purifier[p] + ingress * 0.6 * dt / 3600.0).min(1.0);
            let pass = if blocked { 1.0 } else { 0.1 };
            self.contamination = (self.contamination + ingress * pass * dt / 3600.0).min(1.0);
        }
        // the off-line bed regenerates
        self.purifier[1 - p] = (self.purifier[1 - p] - dt / (8.0 * 3600.0)).max(0.0);
        if self.regen > 0.0 {
            self.regen -= dt;
            self.contamination = (self.contamination - dt / (4.0 * 3600.0)).max(0.0);
            if self.regen <= 0.0 {
                log.add(t, Severity::Info, "CRYOPLANT", "cold box regeneration complete");
            }
        }

        // ---- helium inventory
        self.leak_kg_h = if self.has(CryoFault::HeliumLeak) { 60.0 } else { 0.4 };
        let leak = self.leak_kg_h * dt / 3600.0;
        self.circuit_kg -= leak;
        self.hall_he += if self.has(CryoFault::HeliumLeak) { leak } else { 0.0 };
        // the hall extract fans clear the helium
        self.hall_he = (self.hall_he - self.hall_he * dt / 900.0).max(0.0);
        self.hall_o2 = 20.9 * (1.0 - (self.hall_he / 150.0).min(0.9));
        // automatic make-up from the gas storage
        if self.circuit_kg < CIRCUIT_NOM && self.storage_kg > 0.0 {
            let m = (CIRCUIT_NOM - self.circuit_kg).min(self.storage_kg).min(200.0 * dt / 3600.0);
            self.circuit_kg += m;
            self.storage_kg -= m;
        }
        let mut arrived = 0.0;
        self.orders.retain(|(at, kg)| {
            if t >= *at {
                arrived += kg;
                false
            } else {
                true
            }
        });
        if arrived > 0.0 {
            self.storage_kg += arrived;
            self.helium_bought_kg += arrived;
            log.add(t, Severity::Info, "CRYOPLANT", format!("helium tanker unloaded: {arrived:.0} kg to gas storage"));
        }

        // ---- capacity
        let inv = ((self.circuit_kg / CIRCUIT_NOM - 0.80) / 0.20).clamp(0.0, 1.0);
        let fouling = 1.0 - 0.7 * self.contamination;
        let regen = if self.regen > 0.0 { 0.5 } else { 1.0 };
        let aftercool = (1.0 - 0.6 * (1.0 - cooling).max(0.0)).clamp(0.3, 1.0);
        let starting = self.comps.iter().filter(|c| c.state == CompState::Starting).count() as f64 * 0.3;
        self.capacity = if powered { (running + starting) * KW_PER_COMP * fouling * regen * aftercool * inv } else { 0.0 };

        // ---- allocation between the machines
        self.demand_col = demand_col;
        self.demand_tok = demand_tok;
        self.demand_sns = demand_sns;
        let total = demand_col + demand_tok + demand_sns;
        let mut cap = self.capacity;
        let deficit = (total - cap).max(0.0);
        self.dewar_kw = if self.dewar_support && deficit > 0.0 && self.dewar_l > 0.0 { deficit.min(25.0) } else { 0.0 };
        cap += self.dewar_kw;
        self.dewar_l = (self.dewar_l - self.dewar_kw / LHE_LATENT / LHE_RHO * dt).max(0.0);
        // surplus refills the dewar (liquefaction at about a third of the surplus)
        let surplus = (self.capacity - total).max(0.0);
        if surplus > 0.0 && self.dewar_l < DEWAR_MAX {
            self.dewar_l = (self.dewar_l + surplus * 0.3 / LHE_LATENT / LHE_RHO * dt * 0.1).min(DEWAR_MAX);
        }
        // the hydrogen moderator first, then the two machines
        self.alloc_sns = demand_sns.min(cap);
        cap -= self.alloc_sns;
        let total = demand_col + demand_tok;
        let (a_col, a_tok) = match self.priority {
            CryoPriority::Collider => {
                let c = demand_col.min(cap);
                (c, (cap - c).max(0.0))
            }
            CryoPriority::Tokamak => {
                let k = demand_tok.min(cap);
                ((cap - k).max(0.0), k)
            }
            CryoPriority::Balanced => {
                if total <= cap || total <= 0.0 {
                    (demand_col + (cap - total) * 0.5, demand_tok + (cap - total) * 0.5)
                } else {
                    (cap * demand_col / total, cap * demand_tok / total)
                }
            }
        };
        self.alloc_col = a_col;
        self.alloc_tok = a_tok;
        if total > cap + 0.5 {
            self.deficit_time += dt;
        } else {
            self.deficit_time = 0.0;
        }

        // ---- electrical load
        let loaded = self.comps.iter().filter(|c| matches!(c.state, CompState::Running | CompState::Starting)).count() as f64;
        self.p_elec = if powered { loaded * MW_PER_COMP + 1.5 } else { 0.0 };

        CryoSupply {
            col: if demand_col > 0.0 { a_col / demand_col } else { 1.0 },
            tok_kw: a_tok,
            sns: if demand_sns > 0.0 { self.alloc_sns / demand_sns } else { 1.0 },
        }
    }
}
