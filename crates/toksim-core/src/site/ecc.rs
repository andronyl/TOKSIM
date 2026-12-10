//! Emergency control centre: classification, notifications and muster.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;

/// Emergency classes, from normal to general emergency.
pub const CLASSES: [&str; 4] = ["NORMAL", "ALERT", "SITE AREA EMERGENCY", "GENERAL EMERGENCY"];

/// Assembly points: name and position.
pub const ASSEMBLY: [(&str, f64, f64); 3] =
    [("AP-A north gate", 80.0, 1150.0), ("AP-B east car park", 1180.0, -90.0), ("AP-C south-west field", -880.0, -820.0)];

/// An item on the emergency response checklist.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CheckItem {
    /// Key.
    pub key: EccTask,
    /// Text.
    pub text: String,
    /// lowest class this item applies to
    pub class: u8,
    /// minutes after declaration
    pub deadline_min: f64,
    /// When it was done, and by whom.
    pub done: Option<(f64, String)>,
}

/// Site muster: who is accounted for, and the dose at the assembly point.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Muster {
    /// Ordered, if any.
    pub ordered: Option<f64>,
    /// Point.
    pub point: usize,
    /// On site.
    pub on_site: u32,
    /// Accounted.
    pub accounted: u32,
    /// Missing.
    pub missing: u32,
    /// Injured.
    pub injured: u32,
    /// collective dose received at the assembly point \[person-mSv\]
    pub dose_person_msv: f64,
    /// dose to one person at the assembly point \[mSv\]
    pub dose_msv: f64,
}

/// A task on the emergency response checklist. Serialised as its short key
/// (`"pa"`, `"art10"`, ...), which is also how saves and the protocol name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EccTask {
    /// Site PA announcement and site alarm.
    Pa,
    /// Emergency response centre staffed.
    Ecc,
    /// Initial notification to the regulator.
    Regulator,
    /// Site muster ordered.
    Muster,
    /// Article 10 notification.
    Art10,
    /// Off-site monitoring teams deployed.
    Teams,
    /// Article 15 report.
    Art15,
    /// Protective action recommendation.
    Shelter,
    /// Stable iodine distribution requested.
    Iodine,
    /// Holding statement to the press.
    Press,
    /// Follow-up report to the regulator.
    Followup,
}

impl EccTask {
    /// Every task, in checklist order.
    pub const ALL: [EccTask; 11] = [
        EccTask::Pa,
        EccTask::Ecc,
        EccTask::Regulator,
        EccTask::Muster,
        EccTask::Art10,
        EccTask::Teams,
        EccTask::Art15,
        EccTask::Shelter,
        EccTask::Iodine,
        EccTask::Press,
        EccTask::Followup,
    ];

    /// The short key used in saves, the protocol and the command line.
    pub fn key(self) -> &'static str {
        match self {
            EccTask::Pa => "pa",
            EccTask::Ecc => "ecc",
            EccTask::Regulator => "regulator",
            EccTask::Muster => "muster",
            EccTask::Art10 => "art10",
            EccTask::Teams => "teams",
            EccTask::Art15 => "art15",
            EccTask::Shelter => "shelter",
            EccTask::Iodine => "iodine",
            EccTask::Press => "press",
            EccTask::Followup => "followup",
        }
    }

    /// Parse a short key.
    pub fn from_key(k: &str) -> Option<EccTask> {
        EccTask::ALL.into_iter().find(|t| t.key() == k)
    }
}

/// The emergency control centre: declared class, checklist and muster.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Ecc {
    /// Declared.
    pub declared: u8,
    /// Declared time.
    pub declared_t: f64,
    /// Declared by.
    pub declared_by: String,
    /// Recommended.
    pub recommended: u8,
    /// Reasons.
    pub reasons: Vec<String>,
    /// Whether it is activated.
    pub activated: bool,
    /// Checklist.
    pub checklist: Vec<CheckItem>,
    /// Muster.
    pub muster: Muster,
    /// Whether shelter.
    pub shelter: bool,
    /// Maximum declared.
    pub max_declared: u8,
}

impl Default for Ecc {
    fn default() -> Self {
        Self {
            declared: 0,
            declared_t: 0.0,
            declared_by: String::new(),
            recommended: 0,
            reasons: Vec::new(),
            activated: false,
            checklist: Vec::new(),
            muster: Muster { ordered: None, point: 0, on_site: 380, accounted: 0, missing: 0, injured: 0, dose_person_msv: 0.0, dose_msv: 0.0 },
            shelter: false,
            max_declared: 0,
        }
    }
}

const ITEMS: [(EccTask, &str, u8, f64); 11] = [
    (EccTask::Pa, "Site PA announcement and site alarm sounded", 1, 5.0),
    (EccTask::Ecc, "Emergency response centre staffed and activated", 1, 15.0),
    (EccTask::Regulator, "Initial notification to the national nuclear regulator", 1, 15.0),
    (EccTask::Muster, "Site muster ordered (assembly point chosen against the wind)", 2, 15.0),
    (EccTask::Art10, "Article 10 notification: regulator, prefectural government and town offices", 2, 15.0),
    (EccTask::Teams, "Off-site monitoring teams deployed", 2, 30.0),
    (EccTask::Art15, "Article 15 report: general emergency reported to the national government", 3, 15.0),
    (EccTask::Shelter, "Protective action recommendation: PAZ evacuation, UPZ sheltering", 3, 30.0),
    (EccTask::Iodine, "Stable iodine distribution in the PAZ requested", 3, 30.0),
    (EccTask::Press, "Holding statement to the press", 2, 60.0),
    (EccTask::Followup, "Follow-up report to the regulator", 1, 60.0),
];

impl Ecc {
    /// Declare.
    pub fn declare(&mut self, class: u8, who: &str, t: f64, log: &mut EventLog) -> Result<String, crate::error::Refused> {
        let class = class.min(3);
        if class == self.declared {
            return Err(format!("{} already declared", CLASSES[class as usize]).into());
        }
        let up = class > self.declared;
        self.declared = class;
        self.declared_t = t;
        self.declared_by = who.into();
        self.max_declared = self.max_declared.max(class);
        if class == 0 {
            log.add(t, Severity::Info, "ECC", format!("emergency stood down by {who}"));
            return Ok("stood down".into());
        }
        for (key, text, c, dl) in ITEMS {
            if c <= class && !self.checklist.iter().any(|i| i.key == key) {
                self.checklist.push(CheckItem { key, text: text.into(), class: c, deadline_min: dl, done: None });
            }
        }
        log.add(t, Severity::Alarm, "ECC", format!("{} {} by {who}", CLASSES[class as usize], if up { "DECLARED" } else { "(downgraded)" }));
        Ok(CLASSES[class as usize].into())
    }

    /// Check.
    pub fn check(&mut self, key: EccTask, who: &str, t: f64, log: &mut EventLog) -> Result<String, crate::error::Refused> {
        let item = self.checklist.iter_mut().find(|i| i.key == key).ok_or("no such checklist item")?;
        if item.done.is_some() {
            return Err("already done".into());
        }
        item.done = Some((t, who.into()));
        let text = item.text.clone();
        match key {
            EccTask::Ecc => self.activated = true,
            EccTask::Shelter => self.shelter = true,
            _ => {}
        }
        log.add(t, Severity::Info, "ECC", format!("checklist: {text} ({who})"));
        Ok(text)
    }

    /// Order muster.
    pub fn order_muster(&mut self, point: usize, t: f64, log: &mut EventLog) -> Result<String, crate::error::Refused> {
        if point >= ASSEMBLY.len() {
            return Err("no such assembly point".into());
        }
        let m = &mut self.muster;
        let first = m.ordered.is_none();
        m.point = point;
        if first {
            m.ordered = Some(t);
            m.accounted = 0;
        }
        if let Some(i) = self.checklist.iter_mut().find(|i| i.key == EccTask::Muster && i.done.is_none()) {
            i.done = Some((t, "ECC".into()));
        }
        log.add(t, Severity::Alarm, "ECC", format!("SITE MUSTER {}: assemble at {}", if first { "ORDERED" } else { "REDIRECTED" }, ASSEMBLY[point].0));
        Ok(ASSEMBLY[point].0.into())
    }

    /// Items past their deadline and not done.
    pub fn overdue(&self, t: f64) -> usize {
        self.checklist.iter().filter(|i| i.done.is_none() && self.declared >= i.class && t > self.declared_t + i.deadline_min * 60.0).count()
    }

    /// `dose_rate`: dose rate at the chosen assembly point \[uSv/h\]
    pub fn step(&mut self, dt: f64, t: f64, hour: f64, dose_rate: f64, log: &mut EventLog) {
        let m = &mut self.muster;
        m.on_site = if (7.0..19.0).contains(&hour) { 380 } else { 62 };
        if let Some(t0) = m.ordered {
            let el = t - t0;
            let target = m.on_site.saturating_sub(m.missing);
            let frac = 1.0 - (-el / 240.0).exp();
            let acc = (f64::from(target) * frac).round() as u32;
            if acc > m.accounted {
                m.accounted = acc;
            }
            // missing persons are found by the search teams
            if m.missing > 0 && el > 1200.0 && (el as u64).is_multiple_of(600) && dt >= 1.0 {
                m.missing -= 1;
                m.accounted += 1;
                log.add(t, Severity::Warn, "ECC", "search team: missing person found and brought to the assembly point");
            }
            let dose = dose_rate * dt / 3.6e6; // uSv/h * s -> mSv
            m.dose_msv += dose;
            m.dose_person_msv += dose * f64::from(m.accounted);
        }
    }

    /// All accounted.
    pub fn all_accounted(&self) -> bool {
        self.muster.ordered.is_some() && self.muster.missing == 0 && self.muster.accounted >= self.muster.on_site
    }
}
