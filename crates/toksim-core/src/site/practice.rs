//! Japanese operating practice: KY (kiken yochi, danger prediction) before
//! maintenance, the shift handover meeting (hikitsugi) and point-and-call
//! (shisa kanko) confirmation of important operations.
use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::Desk;

/// A hazard named in a KY check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Hazard {
    /// fall from height
    Fall,
    /// slip on ice and snow
    SlipSnow,
    /// electric shock or arc flash
    Electrical,
    /// caught in or between moving parts
    Pinch,
    /// burns from hot surfaces or steam
    Burn,
    /// external radiation exposure
    Radiation,
    /// radioactive contamination (including tritium)
    Contamination,
    /// oxygen deficiency (helium, nitrogen)
    OxygenDeficiency,
    /// heavy lift and slinging
    HeavyLift,
    /// stored pressure in pipes and vessels
    Pressure,
    /// cryogenic burns and embrittlement
    Cryogenic,
    /// strong magnetic field (tools pulled in)
    Magnetic,
}

impl Hazard {
    /// Every hazard, in checklist order.
    pub const ALL: [Hazard; 12] = [
        Hazard::Fall,
        Hazard::SlipSnow,
        Hazard::Electrical,
        Hazard::Pinch,
        Hazard::Burn,
        Hazard::Radiation,
        Hazard::Contamination,
        Hazard::OxygenDeficiency,
        Hazard::HeavyLift,
        Hazard::Pressure,
        Hazard::Cryogenic,
        Hazard::Magnetic,
    ];
    /// Label.
    pub fn label(self) -> &'static str {
        match self {
            Hazard::Fall => "fall from height",
            Hazard::SlipSnow => "slip on snow and ice",
            Hazard::Electrical => "electric shock / arc flash",
            Hazard::Pinch => "caught in moving parts",
            Hazard::Burn => "burns (hot surfaces, steam)",
            Hazard::Radiation => "radiation exposure",
            Hazard::Contamination => "contamination",
            Hazard::OxygenDeficiency => "oxygen deficiency",
            Hazard::HeavyLift => "heavy lift",
            Hazard::Pressure => "stored pressure",
            Hazard::Cryogenic => "cryogenic burns",
            Hazard::Magnetic => "strong magnetic field",
        }
    }
    /// Japanese label (the usual KY wording).
    pub fn label_ja(self) -> &'static str {
        match self {
            Hazard::Fall => "墜落・転落",
            Hazard::SlipSnow => "転倒（積雪・凍結）",
            Hazard::Electrical => "感電・アークフラッシュ",
            Hazard::Pinch => "挟まれ・巻き込まれ",
            Hazard::Burn => "やけど（高温部・蒸気）",
            Hazard::Radiation => "被ばく",
            Hazard::Contamination => "汚染",
            Hazard::OxygenDeficiency => "酸素欠乏",
            Hazard::HeavyLift => "重量物・玉掛け",
            Hazard::Pressure => "残圧",
            Hazard::Cryogenic => "凍傷（極低温）",
            Hazard::Magnetic => "強磁場",
        }
    }
}

/// The real hazards of a maintenance job template (`ops::TEMPLATES` index);
/// outdoor jobs add the snow hazard in winter.
pub fn job_hazards(template: usize, snow_cm: f64) -> Vec<Hazard> {
    use Hazard::{Burn, Contamination, Cryogenic, Electrical, Fall, HeavyLift, Magnetic, OxygenDeficiency, Pinch, Pressure, Radiation, SlipSnow};
    let (mut h, outdoor): (Vec<Hazard>, bool) = match template {
        0 => (vec![Pinch, HeavyLift, Electrical], false),
        1..=4 => (vec![HeavyLift, Pinch, Pressure], false),
        5 => (vec![Pressure, Cryogenic, OxygenDeficiency], false),
        6 => (vec![Burn, Pressure, OxygenDeficiency], false),
        7 => (vec![Fall, Pinch], true),
        8 => (vec![Radiation, Contamination, HeavyLift], false),
        9 => (vec![Electrical, OxygenDeficiency, Magnetic], false),
        10 => (vec![Radiation, Contamination, Fall, HeavyLift], false),
        11 => (vec![Contamination, Pinch], false),
        _ => (vec![Pinch], false),
    };
    if outdoor && snow_cm > 5.0 {
        h.push(SlipSnow);
    }
    h
}

/// A KY (danger prediction) check held before a job is released.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct KyRecord {
    /// time \[s\]
    pub t: f64,
    /// KY leader
    pub leader: String,
    /// hazards the team named
    pub named: Vec<Hazard>,
    /// countermeasure ("we will ... , yoshi!")
    pub countermeasure: String,
    /// real hazards the team missed
    pub missed: Vec<Hazard>,
}

/// Topic of a handover item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Topic {
    /// plant status by facility
    PlantStatus,
    /// abnormal conditions and faults
    Abnormal,
    /// operating limits and margins
    Limits,
    /// work in progress
    Work,
    /// standing alarms
    Alarms,
    /// schedule
    Schedule,
    /// safety: KY, weather, emergency class
    Safety,
}

impl Topic {
    /// Label.
    pub fn label(self) -> &'static str {
        match self {
            Topic::PlantStatus => "plant status",
            Topic::Abnormal => "abnormal conditions",
            Topic::Limits => "limits and margins",
            Topic::Work => "work in progress",
            Topic::Alarms => "standing alarms",
            Topic::Schedule => "schedule",
            Topic::Safety => "safety",
        }
    }
    /// Japanese label.
    pub fn label_ja(self) -> &'static str {
        match self {
            Topic::PlantStatus => "プラント状態",
            Topic::Abnormal => "異常・不具合",
            Topic::Limits => "運転制限・余裕",
            Topic::Work => "作業状況",
            Topic::Alarms => "発生中警報",
            Topic::Schedule => "予定",
            Topic::Safety => "安全（KY・気象・緊急時区分）",
        }
    }
}

/// One item of the handover meeting.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HandoverItem {
    /// topic
    pub topic: Topic,
    /// what the outgoing shift reports
    pub text: String,
    /// confirmed by (incoming)
    pub ack: Option<String>,
}

/// A shift handover meeting in progress or held.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HandoverMeeting {
    /// started at \[s\]
    pub started: f64,
    /// outgoing supervisor
    pub outgoing: String,
    /// incoming supervisor (who completed it)
    pub incoming: Option<String>,
    /// items
    pub items: Vec<HandoverItem>,
    /// completed at
    pub completed: Option<f64>,
}

impl HandoverMeeting {
    /// Every item confirmed.
    pub fn all_acked(&self) -> bool {
        self.items.iter().all(|i| i.ack.is_some())
    }
}

/// A point-and-call confirmation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PointCall {
    /// time \[s\]
    pub t: f64,
    /// operator
    pub who: String,
    /// desk
    pub desk: Desk,
    /// the phrase called
    pub phrase: String,
    /// used by a command
    pub used: bool,
}

/// Seconds a point-and-call stays valid for the command that follows it.
pub const PC_WINDOW: f64 = 60.0;

/// The site's operating practice records.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Practice {
    /// meeting in progress
    pub meeting: Option<HandoverMeeting>,
    /// meetings held
    pub meetings: Vec<HandoverMeeting>,
    /// last completed handover \[s\]
    pub last_handover: f64,
    /// recent point-and-call confirmations
    pub calls: VecDeque<PointCall>,
    /// confirmed operations
    pub pc_done: u64,
    /// operations that needed point-and-call and went without
    pub pc_skipped: u64,
    /// KY checks held
    pub ky_held: u32,
    /// hazards missed in KY checks
    pub ky_missed: u32,
    /// near misses (hiyari-hatto) during work
    pub near_misses: u32,
    /// lost-time injuries during work
    pub injuries: u32,
}

impl Practice {
    /// Record a point-and-call.
    pub fn point_call(&mut self, t: f64, who: &str, desk: Desk, phrase: &str) {
        self.calls.push_back(PointCall { t, who: who.into(), desk, phrase: phrase.into(), used: false });
        while self.calls.len() > 200 {
            self.calls.pop_front();
        }
    }

    /// A command needing `phrase` is about to run: consume a matching recent
    /// point-and-call by this operator, or count it as skipped. Returns
    /// whether it was confirmed.
    pub fn consume(&mut self, t: f64, who: &str, phrase: &str) -> bool {
        let hit = self.calls.iter_mut().rev().find(|c| !c.used && c.who == who && t - c.t <= PC_WINDOW && (c.phrase == phrase || c.phrase.is_empty()));
        if let Some(c) = hit {
            c.used = true;
            self.pc_done += 1;
            true
        } else {
            self.pc_skipped += 1;
            false
        }
    }

    /// Fraction of point-and-call operations confirmed.
    pub fn pc_rate(&self) -> f64 {
        let n = self.pc_done + self.pc_skipped;
        if n == 0 { 1.0 } else { self.pc_done as f64 / n as f64 }
    }
}
