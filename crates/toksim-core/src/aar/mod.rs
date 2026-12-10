//! After-action review: a session recorder, replay data with a timeline,
//! comparison with the scenario's ideal response and a Markdown shift report.
//!
//! The recorder samples the site every `interval` seconds into compact frames
//! (one value per channel), gathers every log entry and operator command, and
//! evaluates the ideal response checks once per sample. A recording is plain
//! JSON (versioned) so it can be saved next to the plant and replayed later.
pub mod ideal;
pub mod report;

use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::site::Site;
pub use ideal::{IdealAction, ideal_for};

/// Recording format version.
pub const VERSION: u32 = 1;

/// A recorded channel: key, label, unit, sampler.
pub type ChannelDef = (&'static str, &'static str, &'static str, fn(&Site) -> f64);

/// Channels recorded in every frame.
pub const CHANNELS: [ChannelDef; 17] = [
    ("sbr_aprm", "SBR-1 APRM", "%", |s| s.smr.aprm()),
    ("sbr_level", "SBR-1 RPV level", "m", |s| s.smr.level),
    ("sbr_p", "SBR-1 reactor pressure", "MPa", |s| s.smr.p),
    ("sbr_pool", "SBR-1 suppression pool", "C", |s| s.smr.cont.pool_t),
    ("sbr_dw", "SBR-1 drywell pressure", "kPa", |s| s.smr.cont.p_dw),
    ("sbr_cd", "SBR-1 core damage", "%", |s| s.smr.sa.core_damage * 100.0),
    ("sbr_mwe", "SBR-1 generator", "MWe", |s| s.smr.p_e),
    ("srr_kw", "SRR-1 power", "kW", |s| s.rr.indicated_kw()),
    ("srr_level", "SRR-1 pool level", "m", |s| s.rr.level),
    ("lsc_ip", "LSC plasma current", "MA", |s| s.tok.v.ip),
    ("hcr_o2", "HCR-18 tunnel O2 (min)", "%", |s| s.col.v.o2_min),
    ("site_hz", "site frequency", "Hz", |s| s.u.elec.f_filt),
    ("site_mw", "site load", "MW", |s| s.u.elec.p_load),
    ("class", "emergency class declared", "", |s| f64::from(s.u.ecc.declared)),
    ("post_max", "highest off-site post", "uSv/h", |s| s.off.communities.iter().map(|c| c.post_usv_h).fold(0.0, f64::max)),
    ("paz_left", "PAZ residents left", "%", |s| {
        f64::from(s.off.zone_left(crate::offsite::Zone::Paz)) * 100.0 / f64::from(s.off.zone_pop(crate::offsite::Zone::Paz).max(1))
    }),
    ("public_dose", "public collective dose", "person-mSv", |s| s.off.collective),
];

/// One sample of every channel.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Frame {
    /// site time \[s\]
    pub t: f64,
    /// values in `CHANNELS` order
    pub v: Vec<f32>,
}

/// Kind of a timeline mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkKind {
    /// plant or site log entry
    Log,
    /// operator command
    Command,
    /// scenario progress
    Scenario,
}

/// An event on the timeline.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Mark {
    /// site time \[s\]
    pub t: f64,
    /// kind
    pub kind: MarkKind,
    /// severity
    pub severity: Severity,
    /// source (facility or operator)
    pub source: String,
    /// text
    pub text: String,
}

/// How an ideal action went.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct IdealResult {
    /// what should be done
    pub label: String,
    /// by when (seconds after the start), if timed
    pub by: Option<f64>,
    /// when it was done (seconds after the start)
    pub met: Option<f64>,
}

impl IdealResult {
    /// Done in time.
    pub fn on_time(&self) -> bool {
        match (self.met, self.by) {
            (Some(m), Some(b)) => m <= b,
            (Some(_), None) => true,
            _ => false,
        }
    }
}

/// A recorded session.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Recording {
    /// format version
    pub version: u32,
    /// title (scenario title or "free play")
    pub title: String,
    /// scenario id
    pub scenario: Option<String>,
    /// plant clock at the start
    pub started: String,
    /// site time at the start \[s\]
    pub t0: f64,
    /// sampling interval \[s\]
    pub interval: f64,
    /// channel keys, labels and units (as recorded)
    pub channels: Vec<(String, String, String)>,
    /// frames
    pub frames: Vec<Frame>,
    /// timeline marks
    pub marks: Vec<Mark>,
    /// ideal response comparison
    pub ideal: Vec<IdealResult>,
    /// final score (points, max, grade)
    pub score: Option<(u32, u32, char)>,
    /// summary lines captured at the end
    pub summary: Vec<String>,
}

impl Recording {
    /// Duration \[s\].
    pub fn duration(&self) -> f64 {
        self.frames.last().map_or(0.0, |f| f.t - self.t0)
    }

    /// Index of the frame at or just before `t`.
    pub fn frame_at(&self, t: f64) -> Option<usize> {
        if self.frames.is_empty() {
            return None;
        }
        let i = self.frames.partition_point(|f| f.t <= t);
        Some(i.saturating_sub(1))
    }

    /// Values of one channel over time.
    pub fn series(&self, ch: usize) -> Vec<(f64, f64)> {
        self.frames.iter().filter_map(|f| f.v.get(ch).map(|v| (f.t - self.t0, f64::from(*v)))).collect()
    }

    /// Marks up to time `t`.
    pub fn marks_until(&self, t: f64) -> impl Iterator<Item = &Mark> {
        self.marks.iter().take_while(move |m| m.t <= t)
    }

    /// Save as JSON.
    pub fn to_json(&self) -> Result<String, AarError> {
        serde_json::to_string(self).map_err(AarError::Json)
    }

    /// Load from JSON (checks the version).
    pub fn from_json(text: &str) -> Result<Self, AarError> {
        let r: Recording = serde_json::from_str(text).map_err(AarError::Json)?;
        if r.version > VERSION {
            return Err(AarError::Version(r.version));
        }
        Ok(r)
    }
}

/// Recording errors.
#[derive(Debug, thiserror::Error)]
pub enum AarError {
    /// not valid JSON or not a recording
    #[error("not a recording: {0}")]
    Json(serde_json::Error),
    /// written by a newer version
    #[error("recording format {0} is newer than this program understands")]
    Version(u32),
}

/// Where the recorder has read up to in one log or audit trail.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
struct Cursor {
    serial: u64,
    t: f64,
    n_at_t: usize,
}

/// Records a running site.
#[derive(Clone, Debug)]
pub struct Recorder {
    /// the recording so far
    pub rec: Recording,
    ideal: Vec<IdealAction>,
    logs: [u64; 6],
    audits: [Cursor; 4],
    scenario_events: usize,
    next: f64,
}

impl Recorder {
    /// Start recording `site` now, sampling every `interval` seconds.
    pub fn new(site: &Site, interval: f64) -> Self {
        let scenario = site.scenario.as_ref().map(|r| r.id.clone());
        let title = site.scenario.as_ref().and_then(super::scenario::ScenarioRun::def).map_or_else(|| "free play".to_string(), |d| d.title.to_string());
        let ideal = scenario.as_deref().map(ideal_for).unwrap_or_default();
        let t0 = site.scenario.as_ref().map_or(site.t(), |r| r.t0);
        let rec = Recording {
            version: VERSION,
            title,
            scenario,
            started: site.clock(),
            t0,
            interval: interval.max(0.5),
            channels: CHANNELS.iter().map(|c| (c.0.to_string(), c.1.to_string(), c.2.to_string())).collect(),
            frames: Vec::new(),
            marks: Vec::new(),
            ideal: ideal.iter().map(|a| IdealResult { label: a.label.to_string(), by: a.by, met: None }).collect(),
            score: None,
            summary: Vec::new(),
        };
        let logs = [site.tok.log.serial, site.col.log.serial, site.smr.log.serial, site.rr.log.serial, site.u.log.serial, site.off.log.serial];
        let cur = |a: &[crate::engine::info::AuditEntry]| {
            let t = a.last().map_or(f64::NEG_INFINITY, |e| e.t);
            Cursor { serial: 0, t, n_at_t: a.iter().filter(|e| e.t == t).count() }
        };
        let audits = [cur(&site.tok.info.audit), cur(&site.col.info.audit), cur(&site.smr.info.audit), cur(&site.rr.info.audit)];
        Self { rec, ideal, logs, audits, scenario_events: 0, next: site.t() }
    }

    /// Call after every site step (cheap unless a sample is due).
    pub fn observe(&mut self, site: &Site) {
        let t = site.t();
        if t + 1e-9 < self.next {
            return;
        }
        self.next = t + self.rec.interval;
        self.rec.frames.push(Frame { t, v: CHANNELS.iter().map(|c| (c.3)(site) as f32).collect() });
        self.collect_logs(site);
        self.collect_audits(site);
        if let Some(run) = &site.scenario {
            for (e, text) in run.events.iter().skip(self.scenario_events) {
                self.rec.marks.push(Mark { t: run.t0 + e, kind: MarkKind::Scenario, severity: Severity::Info, source: "SCENARIO".into(), text: text.clone() });
            }
            self.scenario_events = run.events.len();
            let sc = run.score();
            self.rec.score = Some((sc.points, sc.max, sc.grade));
        }
        let e = t - self.rec.t0;
        for (i, a) in self.ideal.iter().enumerate() {
            if self.rec.ideal[i].met.is_none() && (a.check)(site) {
                self.rec.ideal[i].met = Some(e);
            }
        }
        self.rec.marks.sort_by(|a, b| a.t.total_cmp(&b.t));
    }

    fn collect_logs(&mut self, site: &Site) {
        let logs = [
            ("LSC", &site.tok.log),
            ("HCR-18", &site.col.log),
            ("SBR-1", &site.smr.log),
            ("SRR-1", &site.rr.log),
            ("SITE", &site.u.log),
            ("OFF-SITE", &site.off.log),
        ];
        for (k, (fac, log)) in logs.iter().enumerate() {
            for e in log.since(self.logs[k]) {
                let src = if e.source.is_empty() { (*fac).to_string() } else { format!("{fac}/{}", e.source) };
                self.rec.marks.push(Mark { t: e.t, kind: MarkKind::Log, severity: e.severity, source: src, text: e.text.clone() });
            }
            self.logs[k] = log.serial;
        }
    }

    fn collect_audits(&mut self, site: &Site) {
        let trails = [("LSC", &site.tok.info.audit), ("HCR-18", &site.col.info.audit), ("SBR-1", &site.smr.info.audit), ("SRR-1", &site.rr.info.audit)];
        for (k, (fac, a)) in trails.iter().enumerate() {
            let c = &mut self.audits[k];
            let mut seen_at_t = 0;
            for e in *a {
                if e.t < c.t {
                    continue;
                }
                if e.t == c.t {
                    seen_at_t += 1;
                    if seen_at_t <= c.n_at_t {
                        continue;
                    }
                }
                self.rec.marks.push(Mark {
                    t: e.t,
                    kind: MarkKind::Command,
                    severity: Severity::Info,
                    source: format!("{fac}/{}", e.user),
                    text: e.action.clone(),
                });
            }
            if let Some(last) = a.last() {
                c.t = last.t;
                c.n_at_t = a.iter().filter(|e| e.t == last.t).count();
            }
        }
    }

    /// Finish: one last sample and the end-of-run summary.
    pub fn finish(mut self, site: &Site) -> Recording {
        self.next = f64::NEG_INFINITY;
        self.observe(site);
        let mut sum = Vec::new();
        sum.push(format!("emergency class declared: {}", crate::site::ecc::CLASSES[site.u.ecc.max_declared.min(3) as usize]));
        sum.push(format!("point-and-call: {} confirmed, {} skipped", site.u.practice.pc_done, site.u.practice.pc_skipped));
        sum.push(format!(
            "KY checks: {} held, {} hazards missed; near misses {}, injuries {}",
            site.u.practice.ky_held, site.u.practice.ky_missed, site.u.practice.near_misses, site.u.practice.injuries
        ));
        if site.off.active() {
            sum.extend(site.off.summary());
        }
        // scored objectives join the ideal-response table
        if let Some(run) = &site.scenario
            && let Some(d) = run.def()
        {
            for (i, o) in d.objectives.iter().enumerate() {
                if o.kind == crate::scenario::ObjKind::Achieve && !self.rec.ideal.iter().any(|r| r.label == o.text) {
                    self.rec.ideal.push(IdealResult { label: o.text.to_string(), by: None, met: run.obj.get(i).and_then(|x| x.met) });
                }
            }
        }
        self.rec.summary = sum;
        self.rec
    }
}
