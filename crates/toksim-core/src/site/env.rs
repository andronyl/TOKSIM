//! Site radiation monitoring and the environment: meteorological mast, a
//! Gaussian plume model for the stacks, the fence-line monitoring ring and
//! environmental sampling.
//!
//! Site coordinates are metres east (x) and north (y) of the site centre.
//! Wind direction is the meteorological convention: the direction the wind
//! comes FROM, degrees clockwise from north.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;
use crate::rng::Rng;

/// Pasquill stability classes A (very unstable) .. F (stable)
pub const STAB: [&str; 6] = ["A", "B", "C", "D", "E", "F"];

/// The meteorological mast.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MetMast {
    /// Speed.
    pub speed: f64,
    /// Dir.
    pub dir: f64,
    /// Dir target.
    pub dir_target: f64,
    /// Stability.
    pub stability: usize,
    /// Temperature.
    pub temp: f64,
    /// Rain.
    pub rain: f64,
    /// storm: gusts and higher mean wind
    pub storm: bool,
    /// gale from a typhoon or a winter storm: mean wind \[m/s\], 0 = none
    #[serde(default)]
    pub gale: f64,
}

/// A release point of the site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceId {
    /// SBR-1 stack.
    SmrStack,
    /// Tokamak stack.
    LscStack,
    /// SBR-1 vent stack.
    TritiumStack,
    /// SBR-1 vent stack.
    HotCellStack,
    /// Spallation source stack.
    SnsStack,
    /// SRR-1 research reactor stack (Ar-41)
    RrStack,
}

impl SourceId {
    /// Every variant, in display order.
    pub const ALL: [SourceId; 6] =
        [SourceId::SmrStack, SourceId::LscStack, SourceId::TritiumStack, SourceId::HotCellStack, SourceId::SnsStack, SourceId::RrStack];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            SourceId::SmrStack => "SBR-1 vent stack",
            SourceId::LscStack => "LSC stack",
            SourceId::TritiumStack => "tritium facility stack",
            SourceId::HotCellStack => "hot cell stack",
            SourceId::SnsStack => "HSN-1 target station vent",
            SourceId::RrStack => "SRR-1 research reactor stack",
        }
    }
    /// (x, y, effective height)
    pub fn pos(self) -> (f64, f64, f64) {
        match self {
            SourceId::SmrStack => (-320.0, 180.0, 55.0),
            SourceId::LscStack => (160.0, -120.0, 80.0),
            SourceId::TritiumStack => (330.0, 60.0, 40.0),
            SourceId::HotCellStack => (-220.0, 330.0, 30.0),
            SourceId::SnsStack => (470.0, -520.0, 35.0),
            SourceId::RrStack => (-560.0, -260.0, 30.0),
        }
    }
}

/// Release rates \[Bq/s\] by species group.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Release {
    /// noble gases (external gamma)
    pub noble: f64,
    /// iodines and particulates (inhalation, deposition)
    pub iodine: f64,
    /// tritium as HTO
    pub tritium: f64,
}

/// An environmental gamma monitoring post.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Monitor {
    /// Tag.
    pub tag: String,
    /// X coordinate \[m\].
    pub x: f64,
    /// Y coordinate \[m\].
    pub y: f64,
    /// gamma dose rate \[uSv/h\]
    pub gamma: f64,
    /// air concentrations \[Bq/m3\]
    pub air_t: f64,
    /// Air current.
    pub air_i: f64,
    /// ground deposition of iodine/particulates \[Bq/m2\]
    pub ground: f64,
    /// integrated dose to a person standing here \[mSv\]
    pub dose: f64,
    /// time-integrated concentrations for the samples \[Bq s/m3\]
    pub int_t: f64,
    /// Int current.
    pub int_i: f64,
    /// Whether it has failed.
    pub failed: bool,
}

/// Kind of environmental sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SampleKind {
    /// Air filter.
    AirFilter,
    /// Air filter.
    Grass,
    /// Air filter.
    Milk,
    /// Air filter.
    Water,
}

impl SampleKind {
    /// Every variant, in display order.
    pub const ALL: [SampleKind; 4] = [SampleKind::AirFilter, SampleKind::Grass, SampleKind::Milk, SampleKind::Water];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            SampleKind::AirFilter => "air filter",
            SampleKind::Grass => "grass",
            SampleKind::Milk => "milk",
            SampleKind::Water => "surface water",
        }
    }
    /// Unit.
    pub fn unit(self) -> &'static str {
        match self {
            SampleKind::AirFilter => "Bq/m3 I-131 eq",
            SampleKind::Grass => "Bq/kg I-131",
            SampleKind::Milk => "Bq/L I-131",
            SampleKind::Water => "Bq/L H-3",
        }
    }
    /// level above which a result is flagged
    pub fn action_level(self) -> f64 {
        match self {
            SampleKind::AirFilter => 1.0,
            SampleKind::Grass => 1000.0,
            SampleKind::Milk => 500.0,
            SampleKind::Water => 10000.0,
        }
    }
}

/// An environmental sample and its result.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Sample {
    /// Identifier.
    pub id: u32,
    /// Kind.
    pub kind: SampleKind,
    /// Monitor.
    pub monitor: usize,
    /// Taken.
    pub taken: f64,
    /// Ready.
    pub ready: f64,
    /// Value, if any.
    pub value: Option<f64>,
}

/// Weather, dispersion, monitoring posts and samples.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Environment {
    /// Meteorology.
    pub met: MetMast,
    /// Monitors.
    pub monitors: Vec<Monitor>,
    /// Releases.
    pub releases: Vec<(SourceId, Release)>,
    /// Samples.
    pub samples: Vec<Sample>,
    /// Next sample.
    pub next_sample: u32,
    /// Last routine.
    pub last_routine: f64,
    /// maximum fence-line gamma \[uSv/h\] and dose \[mSv\]
    pub max_gamma: f64,
    /// Maximum dose.
    pub max_dose: f64,
    /// Released time \[Bq\].
    pub released_t_bq: f64,
    /// Released current \[Bq\].
    pub released_i_bq: f64,
    /// Released ng \[Bq\].
    pub released_ng_bq: f64,
    /// Random number generator.
    pub rng: Rng,
    last: f64,
}

/// Natural background dose rate \[uSv/h\].
pub const BACKGROUND_USV_H: f64 = 0.09;

impl Default for Environment {
    fn default() -> Self {
        let mut monitors: Vec<Monitor> = (0..12)
            .map(|i| {
                let a = (f64::from(i) * 30.0).to_radians();
                Monitor {
                    tag: format!("FM-{:02}", i + 1),
                    x: 950.0 * a.sin(),
                    y: 950.0 * a.cos(),
                    gamma: BACKGROUND_USV_H,
                    air_t: 0.0,
                    air_i: 0.0,
                    ground: 0.0,
                    dose: 0.0,
                    int_t: 0.0,
                    int_i: 0.0,
                    failed: false,
                }
            })
            .collect();
        for (tag, x, y) in [("VIL-N", 600.0, 2600.0), ("VIL-SE", 2400.0, -1900.0), ("FARM-W", -3100.0, -400.0)] {
            monitors.push(Monitor {
                tag: tag.into(),
                x,
                y,
                gamma: BACKGROUND_USV_H,
                air_t: 0.0,
                air_i: 0.0,
                ground: 0.0,
                dose: 0.0,
                int_t: 0.0,
                int_i: 0.0,
                failed: false,
            });
        }
        Self {
            met: MetMast { speed: 8.0, dir: 310.0, dir_target: 310.0, stability: 3, temp: 3.0, rain: 0.0, storm: false, gale: 0.0 },
            monitors,
            releases: SourceId::ALL.iter().map(|&s| (s, Release::default())).collect(),
            samples: Vec::new(),
            next_sample: 1,
            last_routine: 0.0,
            max_gamma: BACKGROUND_USV_H,
            max_dose: 0.0,
            released_t_bq: 0.0,
            released_i_bq: 0.0,
            released_ng_bq: 0.0,
            rng: Rng::new(0xE771, 13),
            last: 0.0,
        }
    }
}

/// Briggs open-country dispersion parameters \[m\] at downwind distance x \[m\].
pub fn sigmas(x: f64, stab: usize) -> (f64, f64) {
    let x = x.max(1.0);
    match stab.min(5) {
        0 => (0.22 * x / (1.0 + 0.0001 * x).sqrt(), 0.20 * x),
        1 => (0.16 * x / (1.0 + 0.0001 * x).sqrt(), 0.12 * x),
        2 => (0.11 * x / (1.0 + 0.0001 * x).sqrt(), 0.08 * x / (1.0 + 0.0002 * x).sqrt()),
        3 => (0.08 * x / (1.0 + 0.0001 * x).sqrt(), 0.06 * x / (1.0 + 0.0015 * x).sqrt()),
        4 => (0.06 * x / (1.0 + 0.0001 * x).sqrt(), 0.03 * x / (1.0 + 0.0003 * x)),
        _ => (0.04 * x / (1.0 + 0.0001 * x).sqrt(), 0.016 * x / (1.0 + 0.0003 * x)),
    }
}

/// Ground-level dilution factor chi/Q \[s/m3\] at (x, y) from a source at
/// (sx, sy) of effective height h, for wind FROM `dir` degrees at `u` m/s.
pub fn chi_q(x: f64, y: f64, sx: f64, sy: f64, h: f64, u: f64, dir: f64, stab: usize) -> f64 {
    // unit vector the plume travels along (towards dir + 180)
    let to = (dir + 180.0).to_radians();
    let (ex, ey) = (to.sin(), to.cos());
    let (dx, dy) = (x - sx, y - sy);
    let down = dx * ex + dy * ey;
    if down <= 1.0 {
        return 0.0;
    }
    let cross = -dx * ey + dy * ex;
    let (sy_, sz) = sigmas(down, stab);
    let u = u.max(0.5);
    (1.0 / (std::f64::consts::PI * u * sy_ * sz)) * (-cross * cross / (2.0 * sy_ * sy_)).exp() * (-h * h / (2.0 * sz * sz)).exp()
}

// dose conversion
/// external gamma from a semi-infinite noble-gas cloud \[Sv/s per Bq/m3\]
const DCF_CLOUD: f64 = 2.0e-15;
/// external gamma from an iodine cloud (I-131 submersion) \[Sv/s per Bq/m3\]
const DCF_CLOUD_I: f64 = 1.7e-14;
/// inhalation, iodine-equivalent \[Sv/Bq\]
const DCF_INH_I: f64 = 7.4e-9;
/// HTO inhalation plus skin absorption \[Sv/Bq\]
const DCF_HTO: f64 = 2.7e-11;
/// ground shine \[Sv/s per Bq/m2\]
pub const DCF_GROUND: f64 = 1.5e-16;
const BREATHING: f64 = 3.3e-4;
/// dry deposition velocity \[m/s\]
pub const V_DEP: f64 = 0.003;

impl Environment {
    /// Set the release.
    pub fn set_release(&mut self, src: SourceId, r: Release) {
        match self.releases.iter_mut().find(|(s, _)| *s == src) {
            Some(x) => x.1 = r,
            None => self.releases.push((src, r)),
        }
    }

    /// Release.
    pub fn release(&self, src: SourceId) -> Release {
        self.releases.iter().find(|(s, _)| *s == src).map(|x| x.1).unwrap_or_default()
    }

    /// Air concentrations (noble, iodine, tritium) \[Bq/m3\] at a point.
    pub fn conc_at(&self, x: f64, y: f64) -> (f64, f64, f64) {
        let m = &self.met;
        let mut c = (0.0, 0.0, 0.0);
        for (src, r) in &self.releases {
            if r.noble + r.iodine + r.tritium <= 0.0 {
                continue;
            }
            let (sx, sy, h) = src.pos();
            let k = chi_q(x, y, sx, sy, h, m.speed, m.dir, m.stability);
            c.0 += k * r.noble;
            c.1 += k * r.iodine;
            c.2 += k * r.tritium;
        }
        c
    }

    /// Dose rate to a person at (x, y) \[uSv/h\] (cloud gamma, inhalation, HTO).
    pub fn dose_rate_at(&self, x: f64, y: f64) -> f64 {
        let (a, b, c) = self.dose_parts_at(x, y);
        a + b + c
    }

    /// Dose rate parts at (x, y) \[uSv/h\]: cloud gamma, iodine inhalation, HTO.
    pub fn dose_parts_at(&self, x: f64, y: f64) -> (f64, f64, f64) {
        let (ng, i, t) = self.conc_at(x, y);
        (ng * DCF_CLOUD * 3.6e9 + i * DCF_CLOUD_I * 3.6e9, i * DCF_INH_I * BREATHING * 3.6e9, t * DCF_HTO * BREATHING * 3.6e9)
    }

    /// Dose-rate map for the display: n x n cells over \[-extent, extent\] m \[uSv/h\].
    pub fn map(&self, n: usize, extent: f64) -> Vec<f32> {
        let mut out = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                let x = -extent + (i as f64 + 0.5) * 2.0 * extent / n as f64;
                let y = extent - (j as f64 + 0.5) * 2.0 * extent / n as f64;
                out.push(self.dose_rate_at(x, y) as f32);
            }
        }
        out
    }

    /// Take sample.
    pub fn take_sample(&mut self, kind: SampleKind, monitor: usize, t: f64) -> Result<String, crate::error::Refused> {
        if monitor >= self.monitors.len() {
            return Err("no such location".into());
        }
        let id = self.next_sample;
        self.next_sample += 1;
        let lab = match kind {
            SampleKind::AirFilter => 2.0,
            SampleKind::Water => 6.0,
            _ => 8.0,
        };
        self.samples.push(Sample { id, kind, monitor, taken: t, ready: t + lab * 3600.0, value: None });
        Ok(format!("sample S{id:04} ({}) taken at {}: result in {lab:.0} h", kind.label(), self.monitors[monitor].tag))
    }

    /// Advance the model by one time step.
    pub fn step(&mut self, t: f64, hour: f64, doy: f64, weather_temp: f64, rain: f64, log: &mut EventLog) {
        let dt = t - self.last;
        if dt < 1.0 {
            return;
        }
        self.last = t;
        let dt = dt.min(60.0);
        // ---- met mast
        let m = &mut self.met;
        let day = (7.0..19.0).contains(&hour);
        let (pdir, pspeed) = super::climate::prevailing(doy, hour);
        let mean = if m.gale > 0.0 {
            m.gale
        } else if m.storm {
            pspeed.max(14.0)
        } else {
            pspeed * if day { 1.1 } else { 0.8 }
        };
        let gust = if m.gale > 0.0 {
            2.0
        } else if m.storm {
            1.2
        } else {
            0.15
        };
        m.speed += (mean - m.speed) * (dt / 1800.0) + self.rng.gauss(0.0, gust) * (dt / 10.0).sqrt();
        m.speed = m.speed.clamp(0.5, 50.0);
        if self.rng.chance(1.0 / 7200.0, dt) {
            // wander, but drift back towards the seasonal wind
            let back = (pdir - m.dir_target + 540.0).rem_euclid(360.0) - 180.0;
            m.dir_target = (m.dir_target + 0.5 * back + self.rng.gauss(0.0, 30.0)).rem_euclid(360.0);
        }
        let mut d = (m.dir_target - m.dir + 540.0).rem_euclid(360.0) - 180.0;
        d = d.clamp(-dt * 0.05, dt * 0.05);
        m.dir = (m.dir + d + self.rng.gauss(0.0, 1.0) * (dt / 10.0).sqrt()).rem_euclid(360.0);
        // Pasquill: daytime unstable at low wind, night stable at low wind, D in strong wind or rain
        let target = if m.speed > 6.0 || rain > 0.5 || m.storm {
            3
        } else if day {
            if m.speed < 2.0 {
                0
            } else if m.speed < 4.0 {
                1
            } else {
                2
            }
        } else if m.speed < 3.0 {
            5
        } else {
            4
        };
        if target != m.stability && self.rng.chance(1.0 / 900.0, dt) {
            m.stability = if target > m.stability { m.stability + 1 } else { m.stability - 1 };
        }
        m.temp = weather_temp;
        m.rain = rain;

        // ---- releases integrated
        for (_, r) in &self.releases {
            self.released_t_bq += r.tritium * dt;
            self.released_i_bq += r.iodine * dt;
            self.released_ng_bq += r.noble * dt;
        }

        // ---- monitors
        let washout = 1.0 + rain * 2.0;
        let mut maxg: f64 = 0.0;
        let mut maxd: f64 = 0.0;
        let concs: Vec<(f64, f64, f64)> = self.monitors.iter().map(|mo| self.conc_at(mo.x, mo.y)).collect();
        for (mo, (ng, i, tr)) in self.monitors.iter_mut().zip(concs) {
            mo.air_t = tr;
            mo.air_i = i;
            mo.ground += i * V_DEP * washout * dt;
            mo.ground *= 1.0 - dt / (8.0 * 86400.0) * 0.5;
            mo.int_t += tr * dt;
            mo.int_i += i * dt;
            let rate_sv_s = ng * DCF_CLOUD + i * DCF_INH_I * BREATHING + tr * DCF_HTO * BREATHING + mo.ground * DCF_GROUND;
            mo.gamma = if mo.failed { 0.0 } else { BACKGROUND_USV_H + (ng * DCF_CLOUD + mo.ground * DCF_GROUND) * 3.6e9 };
            mo.dose += rate_sv_s * 1000.0 * dt;
            maxg = maxg.max(mo.gamma);
            maxd = maxd.max(mo.dose);
        }
        if maxg > 1.0 && self.max_gamma <= 1.0 {
            log.add(t, Severity::Alarm, "ENVIRONMENT", format!("fence-line gamma above 1 uSv/h ({maxg:.2} uSv/h)"));
        }
        self.max_gamma = maxg;
        self.max_dose = maxd;

        // ---- samples: routine daily air filters at the four quadrant stations
        if t - self.last_routine > 86400.0 {
            self.last_routine = t;
            for k in [0, 3, 6, 9] {
                let _ = self.take_sample(SampleKind::AirFilter, k, t);
            }
        }
        for s in self.samples.iter_mut().filter(|s| s.value.is_none() && t >= s.ready) {
            let mo = &self.monitors[s.monitor];
            let window = (t - s.taken).max(3600.0);
            let v = match s.kind {
                SampleKind::AirFilter => mo.int_i / window * 0.5 + 0.0005,
                SampleKind::Grass => mo.ground * 0.25 + 0.5,
                SampleKind::Milk => mo.ground * 0.25 * 0.3 + 0.1,
                SampleKind::Water => mo.int_t / 86400.0 * 50.0 + 2.0,
            };
            s.value = Some(v);
            let sev = if v > s.kind.action_level() { Severity::Alarm } else { Severity::Info };
            log.add(t, sev, "ENVIRONMENT", format!("sample S{:04} {} at {}: {:.3} {}", s.id, s.kind.label(), mo.tag, v, s.kind.unit()));
        }
        if self.samples.len() > 400 {
            self.samples.drain(..100);
        }
    }

    /// The monitor most directly downwind of a source.
    pub fn downwind_monitor(&self, src: SourceId) -> usize {
        let (sx, sy, h) = src.pos();
        let m = &self.met;
        (0..12)
            .max_by(|a, b| {
                let ka = chi_q(self.monitors[*a].x, self.monitors[*a].y, sx, sy, h, m.speed, m.dir, m.stability);
                let kb = chi_q(self.monitors[*b].x, self.monitors[*b].y, sx, sy, h, m.speed, m.dir, m.stability);
                ka.total_cmp(&kb)
            })
            .unwrap_or(0)
    }
}
