//! Medical isotope production at SBR-1.
//!
//! Targets go into four irradiation positions in the SBR-1 reflector on a
//! schedule, are pulled after their irradiation time, cool in the pool, are
//! processed in the hot cells and shipped. Activity follows production minus
//! decay, so the delivered (decay-corrected) yield depends on reactor power
//! during the irradiation and on how quickly the product gets out of the door.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;
use crate::rng::Rng;

/// A medical isotope product of the SBR-1 irradiation facility.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Product {
    /// Molybdenum-99 (for Tc-99m generators).
    Mo99,
    /// Lutetium-177.
    Lu177,
    /// Iridium-192.
    Ir192,
    /// from TeO2 targets in the research reactor
    I131,
    /// from enriched Sm2O3 in the research reactor
    Sm153,
}

impl Product {
    /// Every variant, in display order.
    pub const ALL: [Product; 5] = [Product::Mo99, Product::Lu177, Product::Ir192, Product::I131, Product::Sm153];
    /// Products made in the research reactor.
    pub const RR: [Product; 2] = [Product::I131, Product::Sm153];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Product::Mo99 => "Mo-99",
            Product::Lu177 => "Lu-177",
            Product::Ir192 => "Ir-192",
            Product::I131 => "I-131",
            Product::Sm153 => "Sm-153",
        }
    }
    /// Half life \[h\].
    pub fn half_life_h(self) -> f64 {
        match self {
            Product::Mo99 => 65.94,
            Product::Lu177 => 159.5,
            Product::Ir192 => 1771.0,
            Product::I131 => 192.5,
            Product::Sm153 => 46.3,
        }
    }
    /// Lambda.
    pub fn lambda(self) -> f64 {
        std::f64::consts::LN_2 / (self.half_life_h() * 3600.0)
    }
    /// saturation activity per target at rated flux \[GBq\]
    pub fn saturation_gbq(self) -> f64 {
        match self {
            Product::Mo99 => 1.6e4,
            Product::Lu177 => 3.0e3,
            Product::Ir192 => 9.0e3,
            Product::I131 => 1.2e3,
            Product::Sm153 => 2.5e3,
        }
    }
    /// nominal irradiation time \[h\]
    pub fn irradiation_h(self) -> f64 {
        match self {
            Product::Mo99 => 120.0,
            Product::Lu177 => 240.0,
            Product::Ir192 => 720.0,
            Product::I131 => 96.0,
            Product::Sm153 => 60.0,
        }
    }
    /// price per delivered GBq \[EUR\]
    pub fn price(self) -> f64 {
        match self {
            Product::Mo99 => 9.0,
            Product::Lu177 => 45.0,
            Product::Ir192 => 1.5,
            Product::I131 => 30.0,
            Product::Sm153 => 25.0,
        }
    }
}

/// Where an isotope target is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    /// Core.
    Core(usize),
    /// Pool.
    Pool,
    /// Hot cell.
    HotCell,
    /// Shipped.
    Shipped,
    /// Failed.
    Failed,
}

/// An isotope target in the irradiation facility.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Target {
    /// Identifier.
    pub id: u32,
    /// Product.
    pub product: Product,
    /// Pos.
    pub pos: Position,
    /// Loaded.
    pub loaded: f64,
    /// Unload at.
    pub unload_at: f64,
    /// Moved.
    pub moved: f64,
    /// \[GBq\].
    pub gbq: f64,
    /// activity at end of irradiation
    pub eoi_gbq: f64,
    /// delivered activity, decay-corrected to the customer's calibration time
    pub delivered_gbq: f64,
}

/// An isotope laboratory fault the instructor can insert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum IsoFault {
    /// Irradiation target cladding failure in core.
    TargetFailure,
    /// Irradiation target cladding failure in core.
    HandlingIncident,
}

impl IsoFault {
    /// Every variant, in display order.
    pub const ALL: [IsoFault; 2] = [IsoFault::TargetFailure, IsoFault::HandlingIncident];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            IsoFault::TargetFailure => "irradiation target cladding failure in core",
            IsoFault::HandlingIncident => "target dropped in the hot cell",
        }
    }
    /// Short key used in saves, the protocol and the command line.
    pub fn key(self) -> &'static str {
        match self {
            IsoFault::TargetFailure => "iso_target_fail",
            IsoFault::HandlingIncident => "iso_handling",
        }
    }
}

/// A customer delivery on the isotope schedule.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ScheduleEntry {
    /// site time of the load
    pub at: f64,
    /// Product.
    pub product: Product,
    /// Slot.
    pub slot: usize,
    /// Whether When it was done, and by whom.
    pub done: bool,
}

/// Medical isotope production: targets, the hot cell and deliveries.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct IsotopeLab {
    /// Targets.
    pub targets: Vec<Target>,
    /// Next identifier.
    pub next_id: u32,
    /// Schedule.
    pub schedule: Vec<ScheduleEntry>,
    /// Whether it is in automatic.
    pub auto: bool,
    /// hot cell contaminated after a handling incident: no processing until decontaminated \[s left\]
    pub hotcell_decon: f64,
    /// Hotcell dose \[uSv\] \[h\].
    pub hotcell_dose_usv_h: f64,
    /// release from the hot-cell stack \[Bq/s\] (iodine-equivalent)
    pub release_bq_s: f64,
    /// Operator dose \[mSv\].
    pub operator_dose_msv: f64,
    /// Revenue.
    pub revenue: f64,
    /// Delivered \[GBq\].
    pub delivered_gbq: f64,
    /// Failed targets.
    pub failed_targets: u32,
    /// Whether it has power.
    pub powered: bool,
    /// Electrical power.
    pub p_elec: f64,
    /// Random number generator.
    pub rng: Rng,
}

impl Default for IsotopeLab {
    fn default() -> Self {
        Self {
            targets: Vec::new(),
            next_id: 1,
            schedule: Vec::new(),
            auto: true,
            hotcell_decon: 0.0,
            hotcell_dose_usv_h: 0.5,
            release_bq_s: 0.0,
            operator_dose_msv: 0.0,
            revenue: 0.0,
            delivered_gbq: 0.0,
            failed_targets: 0,
            powered: true,
            p_elec: 0.6,
            rng: Rng::new(0x1507, 5),
        }
    }
}

/// Number of irradiation slots.
pub const SLOTS: usize = 4;

impl IsotopeLab {
    /// In core.
    pub fn in_core(&self, slot: usize) -> Option<&Target> {
        self.targets.iter().find(|x| x.pos == Position::Core(slot))
    }

    /// Fill the schedule two weeks ahead: Mo-99 twice a week in slots 0-1,
    /// Lu-177 fortnightly in slot 2, Ir-192 monthly in slot 3.
    pub fn plan(&mut self, t: f64) {
        let last = self.schedule.iter().map(|s| s.at).fold(t, f64::max);
        if last > t + 7.0 * 86400.0 {
            return;
        }
        let day = 86400.0;
        let base = (last / day).floor() * day + day;
        for d in 0..14 {
            let at = base + f64::from(d) * day + 8.0 * 3600.0;
            if d % 7 == 0 || d % 7 == 3 {
                self.schedule.push(ScheduleEntry { at, product: Product::Mo99, slot: (d % 2) as usize, done: false });
            }
            if d % 14 == 1 {
                self.schedule.push(ScheduleEntry { at, product: Product::Lu177, slot: 2, done: false });
            }
            if d == 2 && !self.targets.iter().any(|x| x.pos == Position::Core(3)) {
                self.schedule.push(ScheduleEntry { at, product: Product::Ir192, slot: 3, done: false });
            }
        }
        self.schedule.retain(|s| !s.done || s.at > t - 14.0 * day);
    }

    /// Load.
    pub fn load(&mut self, slot: usize, product: Product, t: f64, smr_n: f64) -> Result<String, crate::error::Refused> {
        if slot >= SLOTS {
            return Err("no such irradiation position".into());
        }
        if self.in_core(slot).is_some() {
            return Err(format!("position R{} occupied", slot + 1).into());
        }
        if smr_n > 1.15 {
            return Err("no target movements above rated power".into());
        }
        let id = self.next_id;
        self.next_id += 1;
        self.targets.push(Target {
            id,
            product,
            pos: Position::Core(slot),
            loaded: t,
            unload_at: t + product.irradiation_h() * 3600.0,
            moved: t,
            gbq: 0.0,
            eoi_gbq: 0.0,
            delivered_gbq: 0.0,
        });
        Ok(format!("target T{id:04} ({}) loaded into R{}", product.label(), slot + 1))
    }

    /// Unload.
    pub fn unload(&mut self, slot: usize, t: f64) -> Result<String, crate::error::Refused> {
        let x = self.targets.iter_mut().find(|x| x.pos == Position::Core(slot)).ok_or("position empty")?;
        x.pos = Position::Pool;
        x.eoi_gbq = x.gbq;
        x.moved = t;
        Ok(format!("T{:04} to the pool at {:.0} GBq", x.id, x.gbq))
    }

    /// Insert an instructor fault.
    pub fn inject(&mut self, f: IsoFault, log: &mut EventLog, t: f64) -> f64 {
        log.add(t, Severity::Info, "INSTRUCTOR", format!("malfunction: {}", f.label()));
        match f {
            IsoFault::TargetFailure => {
                // the hottest target in core fails: its activity goes to the coolant
                if let Some(x) = self.targets.iter_mut().filter(|x| matches!(x.pos, Position::Core(_))).max_by(|a, b| a.gbq.total_cmp(&b.gbq)) {
                    x.pos = Position::Failed;
                    self.failed_targets += 1;
                    log.add(t, Severity::Alarm, "ISOTOPES", format!("T{:04} CLADDING FAILURE in core - fission products to the coolant", x.id));
                    return 5.0 + x.gbq / 200.0;
                }
                0.0
            }
            IsoFault::HandlingIncident => {
                let x = self.targets.iter_mut().find(|x| x.pos == Position::HotCell || x.pos == Position::Pool);
                let gbq = x.map(|x| {
                    x.pos = Position::Failed;
                    x.gbq
                });
                self.failed_targets += 1;
                self.hotcell_decon = 12.0 * 3600.0;
                self.hotcell_dose_usv_h = 250.0 + gbq.unwrap_or(500.0) * 0.05;
                self.release_bq_s = gbq.unwrap_or(500.0) * 1e9 * 1e-6;
                self.operator_dose_msv += 2.5;
                log.add(t, Severity::Alarm, "ISOTOPES", "HOT CELL HANDLING INCIDENT - target dropped and breached; cell evacuated");
                0.0
            }
        }
    }

    /// Returns the coolant activity added by target failures (relative units).
    /// A target irradiated in the research reactor arrives at the pool for processing.
    pub fn receive(&mut self, product: Product, gbq: f64, t: f64) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.targets.push(Target { id, product, pos: Position::Pool, loaded: t, unload_at: t, moved: t, gbq, eoi_gbq: gbq, delivered_gbq: 0.0 });
        id
    }

    /// Advance the model by one time step.
    pub fn step(&mut self, dt: f64, t: f64, smr_n: f64, log: &mut EventLog) {
        let flux = smr_n.clamp(0.0, 1.2);
        let hot_ok = self.hotcell_decon <= 0.0 && self.powered;
        let mut msgs: Vec<(Severity, String)> = Vec::new();
        for x in &mut self.targets {
            let l = x.product.lambda();
            if let Position::Core(_) = x.pos {
                x.gbq += (x.product.saturation_gbq() * flux * l - l * x.gbq) * dt;
            } else if x.pos != Position::Shipped {
                x.gbq -= l * x.gbq * dt;
            }
            match x.pos {
                Position::Pool if t - x.moved > 6.0 * 3600.0 && hot_ok => {
                    x.pos = Position::HotCell;
                    x.moved = t;
                }
                Position::HotCell if t - x.moved > 12.0 * 3600.0 && hot_ok => {
                    // calibration: one day after dispatch
                    let cal = x.gbq * (-x.product.lambda() * 86400.0).exp();
                    x.delivered_gbq = cal;
                    x.pos = Position::Shipped;
                    x.moved = t;
                    self.delivered_gbq += cal;
                    self.revenue += cal * x.product.price();
                    msgs.push((
                        Severity::Info,
                        format!("T{:04} {} shipped: {:.0} GBq at calibration (EOI {:.0} GBq)", x.id, x.product.label(), cal, x.eoi_gbq),
                    ));
                }
                _ => {}
            }
        }
        for (s, m) in msgs {
            log.add(t, s, "ISOTOPES", m);
        }
        // automatic programme
        if self.auto {
            for slot in 0..SLOTS {
                if let Some(x) = self.in_core(slot)
                    && t >= x.unload_at
                    && let Ok(m) = self.unload(slot, t)
                {
                    log.add(t, Severity::Info, "ISOTOPES", m);
                }
            }
            let due: Vec<(usize, usize, Product)> = self
                .schedule
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.done && t >= s.at && t < s.at + 6.0 * 3600.0)
                .map(|(i, s)| (i, s.slot, s.product))
                .collect();
            for (i, slot, product) in due {
                if self.in_core(slot).is_none()
                    && let Ok(m) = self.load(slot, product, t, smr_n)
                {
                    self.schedule[i].done = true;
                    log.add(t, Severity::Info, "ISOTOPES", m);
                }
            }
            for s in self.schedule.iter_mut().filter(|s| !s.done && t >= s.at + 6.0 * 3600.0) {
                s.done = true;
                log.add(t, Severity::Warn, "ISOTOPES", format!("{} load into R{} missed", s.product.label(), s.slot + 1));
            }
        }
        if self.hotcell_decon > 0.0 {
            self.hotcell_decon -= dt;
            self.hotcell_dose_usv_h += (0.5 - self.hotcell_dose_usv_h) * (dt / 7200.0).min(1.0);
            if self.hotcell_decon <= 0.0 {
                log.add(t, Severity::Info, "ISOTOPES", "hot cell decontaminated and released for processing");
            }
        }
        self.release_bq_s *= 1.0 - (dt / 1800.0).min(1.0);
        self.targets.retain(|x| !(x.pos == Position::Shipped && t - x.moved > 30.0 * 86400.0));
        self.p_elec = if self.powered { 0.6 + if self.hotcell_decon > 0.0 { 0.3 } else { 0.0 } } else { 0.0 };
        self.plan(t);
    }
}
