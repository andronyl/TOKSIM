//! Operations: cross-facility maintenance planning, shift handover reports,
//! the experiment schedule and the site budget.
use serde::{Deserialize, Serialize};

use crate::plant::maintenance::WoState;

/// Which facility a planned job is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobFacility {
    /// The LSC-1 tokamak.
    Lsc,
    /// The HCR-18 collider.
    Hcr,
    /// The SBR-1 reactor.
    Smr,
    /// Cryo.
    Cryo,
    /// Tritium.
    Tritium,
    /// Services.
    Services,
    /// Electrical.
    Electrical,
}

impl JobFacility {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            JobFacility::Lsc => "LSC",
            JobFacility::Hcr => "HCR-18",
            JobFacility::Smr => "SBR-1",
            JobFacility::Cryo => "CRYO",
            JobFacility::Tritium => "TRITIUM",
            JobFacility::Services => "SERVICES",
            JobFacility::Electrical => "ELECTRICAL",
        }
    }
}

/// Plant condition a planned job needs before it can be worked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobCond {
    /// None.
    Any,
    /// LSC: no plasma.
    LscNoPlasma,
    /// LSC: TF de-energised.
    LscTfOff,
    /// HCR-18: no beam.
    HcrNoBeam,
    /// SBR-1: reactor shut down.
    SmrShutdown,
    /// SBR-1: refuelling outage.
    SmrOutage,
    /// Pulses.
    CompressorStopped(usize),
    /// Flywheel MG out of service.
    FlywheelOut,
    /// Pulses.
    TowerCellOff(usize),
    /// ADS train B in standby.
    AdsStandby,
}

impl JobCond {
    /// Display label.
    pub fn label(self) -> String {
        match self {
            JobCond::Any => "none".into(),
            JobCond::LscNoPlasma => "LSC: no plasma".into(),
            JobCond::LscTfOff => "LSC: TF de-energised".into(),
            JobCond::HcrNoBeam => "HCR-18: no beam".into(),
            JobCond::SmrShutdown => "SBR-1: reactor shut down".into(),
            JobCond::SmrOutage => "SBR-1: refuelling outage".into(),
            JobCond::CompressorStopped(i) => format!("cryo compressor CC-{} stopped", i + 1),
            JobCond::FlywheelOut => "flywheel MG out of service".into(),
            JobCond::TowerCellOff(i) => format!("cooling tower CT-{} fans off", i + 1),
            JobCond::AdsStandby => "ADS train B in standby".into(),
        }
    }
}

/// What a planned job takes out of service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobEffect {
    /// Pulses.
    None,
    /// Pulses.
    FlywheelOverhaul,
    /// Pulses.
    CompressorOverhaul(usize),
    /// Pulses.
    TowerOverhaul(usize),
    /// Pulses.
    PurifierService,
    /// Pulses.
    ColdBoxRegen,
    /// Pulses.
    LscInspection,
    /// Pulses.
    HcrQpsTest,
    /// Pulses.
    SmrSgInspection,
}

/// (title, facility, condition, hours, effect)
pub const TEMPLATES: [(&str, JobFacility, JobCond, f64, JobEffect); 12] = [
    ("Flywheel MG bearing inspection", JobFacility::Electrical, JobCond::FlywheelOut, 16.0, JobEffect::FlywheelOverhaul),
    ("Cryo compressor CC-1 major overhaul", JobFacility::Cryo, JobCond::CompressorStopped(0), 48.0, JobEffect::CompressorOverhaul(0)),
    ("Cryo compressor CC-2 major overhaul", JobFacility::Cryo, JobCond::CompressorStopped(1), 48.0, JobEffect::CompressorOverhaul(1)),
    ("Cryo compressor CC-3 major overhaul", JobFacility::Cryo, JobCond::CompressorStopped(2), 48.0, JobEffect::CompressorOverhaul(2)),
    ("Cryo compressor CC-4 major overhaul", JobFacility::Cryo, JobCond::CompressorStopped(3), 48.0, JobEffect::CompressorOverhaul(3)),
    ("Purifier adsorber replacement", JobFacility::Cryo, JobCond::Any, 8.0, JobEffect::PurifierService),
    ("Cold box warm regeneration", JobFacility::Cryo, JobCond::HcrNoBeam, 6.0, JobEffect::ColdBoxRegen),
    ("Cooling tower CT-4 fill and drift eliminator", JobFacility::Services, JobCond::TowerCellOff(3), 24.0, JobEffect::TowerOverhaul(3)),
    ("LSC in-vessel inspection (remote handling)", JobFacility::Lsc, JobCond::LscTfOff, 36.0, JobEffect::LscInspection),
    ("HCR-18 QPS and energy extraction test", JobFacility::Hcr, JobCond::HcrNoBeam, 12.0, JobEffect::HcrQpsTest),
    ("SBR-1 jet pump and core shroud inspection", JobFacility::Smr, JobCond::SmrOutage, 72.0, JobEffect::SmrSgInspection),
    ("ADS train B filter change", JobFacility::Tritium, JobCond::AdsStandby, 6.0, JobEffect::None),
];

/// A planned maintenance job.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PlannedJob {
    /// Identifier.
    pub id: u32,
    /// Title.
    pub title: String,
    /// Facility.
    pub facility: JobFacility,
    /// Cond.
    pub cond: JobCond,
    /// Hours.
    pub hours: f64,
    /// When it was done, and by whom \[h\].
    pub done_h: f64,
    /// Current state.
    pub state: WoState,
    /// Creation time \[s\].
    pub created: f64,
    /// Completion time \[s\], if any.
    pub completed: Option<f64>,
    /// Effect.
    pub effect: JobEffect,
    /// the LSC work order raised for it, if any
    pub tok_wo: Option<u32>,
    /// template it was planned from (index into `TEMPLATES`)
    #[serde(default)]
    pub template: usize,
    /// KY (danger prediction) check
    #[serde(default)]
    pub ky: Option<super::practice::KyRecord>,
}

impl PlannedJob {
    /// Progress.
    pub fn progress(&self) -> f64 {
        (self.done_h / self.hours.max(1e-9)).clamp(0.0, 1.0)
    }
}

/// A shift handover report.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Handover {
    /// Time \[s\].
    pub t: f64,
    /// Clock.
    pub clock: String,
    /// Author.
    pub author: String,
    /// Team.
    pub team: String,
    /// Text.
    pub text: String,
}

/// Kind of block on the operations schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockKind {
    /// LSC plasma pulses
    Pulses,
    /// HCR-18 integrated luminosity \[pb-1\]
    Luminosity,
    /// SBR-1 electrical energy \[MWh\]
    Energy,
    /// isotope deliveries \[GBq\]
    Isotopes,
    /// HSN-1 beam on target \[MWh\]
    Neutrons,
}

impl BlockKind {
    /// Unit.
    pub fn unit(self) -> &'static str {
        match self {
            BlockKind::Pulses => "pulses",
            BlockKind::Luminosity => "pb-1",
            BlockKind::Energy => "MWh",
            BlockKind::Isotopes => "GBq",
            BlockKind::Neutrons => "MWh",
        }
    }
}

/// A block on the operations schedule.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Block {
    /// Identifier.
    pub id: u32,
    /// Title.
    pub title: String,
    /// Kind.
    pub kind: BlockKind,
    /// Start.
    pub start: f64,
    /// End.
    pub end: f64,
    /// Target.
    pub target: f64,
    /// counter value when the block started
    pub base: Option<f64>,
    /// Achieved.
    pub achieved: f64,
    /// Whether it is closed.
    pub closed: bool,
}

/// The site operating budget.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Budget {
    /// annual operating budget \[EUR\]
    pub annual: f64,
    /// Staff rate.
    pub staff_rate: f64,
    /// Maintenance rate.
    pub maintenance_rate: f64,
    /// Staff.
    pub staff: f64,
    /// Maintenance.
    pub maintenance: f64,
    /// Start time \[s\].
    pub started: f64,
}

impl Default for Budget {
    fn default() -> Self {
        Self { annual: 140.0e6, staff_rate: 4200.0, maintenance_rate: 180.0, staff: 0.0, maintenance: 0.0, started: 0.0 }
    }
}

/// Planned work, the schedule, the budget and shift handovers.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Operations {
    /// Jobs.
    pub jobs: Vec<PlannedJob>,
    /// Next job.
    pub next_job: u32,
    /// Handovers.
    pub handovers: Vec<Handover>,
    /// Shift len.
    pub shift_len: f64,
    /// Last handover.
    pub last_handover: f64,
    /// Blocks.
    pub blocks: Vec<Block>,
    /// Next block.
    pub next_block: u32,
    /// Budget.
    pub budget: Budget,
    /// Whether it is initialised.
    pub initialised: bool,
}

impl Default for Operations {
    fn default() -> Self {
        Self {
            jobs: Vec::new(),
            next_job: 1,
            handovers: Vec::new(),
            shift_len: 8.0 * 3600.0,
            last_handover: 0.0,
            blocks: Vec::new(),
            next_block: 1,
            budget: Budget::default(),
            initialised: false,
        }
    }
}

impl Operations {
    /// Plan job.
    pub fn plan_job(&mut self, k: usize, t: f64) -> Result<String, crate::error::Refused> {
        let (title, facility, cond, hours, effect) = *TEMPLATES.get(k).ok_or("no such job template")?;
        if self.jobs.iter().any(|j| j.title == title && !matches!(j.state, WoState::Completed | WoState::Cancelled)) {
            return Err(format!("'{title}' is already planned").into());
        }
        let id = self.next_job;
        self.next_job += 1;
        self.jobs.push(PlannedJob {
            id,
            title: title.into(),
            facility,
            cond,
            hours,
            done_h: 0.0,
            state: WoState::Open,
            created: t,
            completed: None,
            effect,
            tok_wo: None,
            template: k,
            ky: None,
        });
        Ok(format!("PJ-{id:04} planned: {title}"))
    }

    /// Mutable access to the job.
    pub fn job_mut(&mut self, id: u32) -> Result<&mut PlannedJob, crate::error::Refused> {
        self.jobs.iter_mut().find(|j| j.id == id).ok_or_else(|| format!("no job PJ-{id:04}").into())
    }

    /// A week of experiment blocks starting at `t`.
    pub fn default_schedule(&mut self, t: f64) {
        let day = 86400.0;
        let d0 = (t / day).floor() * day;
        for d in 0..7 {
            let s = d0 + f64::from(d) * day;
            if d % 7 < 5 {
                self.add_block(format!("LSC physics campaign day {}", d + 1), BlockKind::Pulses, s + 8.0 * 3600.0, s + 20.0 * 3600.0, 6.0);
            }
            self.add_block(format!("HCR-18 physics fills day {}", d + 1), BlockKind::Luminosity, s, s + day, 400.0);
        }
        self.add_block("SBR-1 contracted generation (week)".into(), BlockKind::Energy, d0, d0 + 7.0 * day, 7000.0);
        self.add_block("Isotope deliveries (week)".into(), BlockKind::Isotopes, d0, d0 + 7.0 * day, 4.0e4);
        self.add_block("HSN-1 neutron user programme (week)".into(), BlockKind::Neutrons, d0, d0 + 7.0 * day, 110.0);
    }

    /// Add block.
    pub fn add_block(&mut self, title: String, kind: BlockKind, start: f64, end: f64, target: f64) {
        let id = self.next_block;
        self.next_block += 1;
        self.blocks.push(Block { id, title, kind, start, end, target, base: None, achieved: 0.0, closed: false });
    }

    /// Advance the schedule with the current counters (pulses, pb-1, MWh, GBq).
    pub fn update_blocks(&mut self, t: f64, counters: [f64; 5]) {
        for b in self.blocks.iter_mut().filter(|b| !b.closed) {
            let c = match b.kind {
                BlockKind::Pulses => counters[0],
                BlockKind::Luminosity => counters[1],
                BlockKind::Energy => counters[2],
                BlockKind::Isotopes => counters[3],
                BlockKind::Neutrons => counters[4],
            };
            if t >= b.start && b.base.is_none() {
                b.base = Some(c);
            }
            if let Some(base) = b.base {
                b.achieved = c - base;
            }
            if t >= b.end {
                b.closed = true;
            }
        }
        let last_end = self.blocks.iter().map(|b| b.end).fold(0.0, f64::max);
        if last_end < t + 86400.0 {
            self.default_schedule(last_end.max(t));
        }
        if self.blocks.len() > 120 {
            self.blocks.drain(..40);
        }
    }

    /// Fraction of closed blocks that met their target.
    pub fn delivery(&self) -> f64 {
        let closed: Vec<&Block> = self.blocks.iter().filter(|b| b.closed).collect();
        if closed.is_empty() {
            return 1.0;
        }
        closed.iter().filter(|b| b.achieved >= b.target).count() as f64 / closed.len() as f64
    }
}
