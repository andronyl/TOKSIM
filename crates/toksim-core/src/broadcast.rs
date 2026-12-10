//! The emergency broadcast bar: what the (fictional) island broadcaster puts
//! on air during a general emergency, a tsunami warning or a strong
//! earthquake. The bar shows a map strip (Japan, zooming to Sado and
//! Niigata), a ticker of bilingual headlines and reads bulletins aloud at
//! intervals. This module decides when it is on air and what it says; the
//! workstation draws it.
use serde::{Deserialize, Serialize};

use crate::site::Site;
use crate::site::climate;
use crate::site::events::{tsunami_class, tsunami_label};

/// The broadcaster's name (fictional).
pub const CHANNEL: &str = "TSB Tokisora Broadcasting";
/// The broadcaster's name in Japanese.
pub const CHANNEL_JA: &str = "ときそら放送";
/// Seconds between read bulletins.
pub const BULLETIN_EVERY: f64 = 300.0;
/// JMA intensity that puts the bar on air (shindo 6-).
pub const SHINDO_6_LOWER: f64 = 5.5;
/// How long a strong earthquake keeps the bar on air \[s\].
pub const QUAKE_HOLD: f64 = 3600.0;

/// Why the bar is on air.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    /// a general emergency at SBR-1
    GeneralEmergency,
    /// a tsunami warning or major tsunami warning
    Tsunami,
    /// JMA seismic intensity 6- or stronger
    Earthquake,
}

/// A bilingual headline.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Headline {
    /// Japanese
    pub ja: String,
    /// English
    pub en: String,
    /// priority (higher first)
    pub prio: u8,
}

/// Seismic intensity at a place on the map.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct IntensityPoint {
    /// name
    pub name: String,
    /// latitude, longitude
    pub lat: f64,
    /// longitude
    pub lon: f64,
    /// JMA intensity (continuous)
    pub i: f64,
}

/// A coast with a tsunami warning class.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CoastWarning {
    /// forecast region
    pub region: String,
    /// Japanese name
    pub ja: String,
    /// class: 1 advisory, 2 warning, 3 major warning
    pub class: u8,
}

/// A monitoring post on the map.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PostReading {
    /// place
    pub name: String,
    /// Japanese name
    pub ja: String,
    /// latitude
    pub lat: f64,
    /// longitude
    pub lon: f64,
    /// dose rate \[uSv/h\]
    pub usv_h: f64,
}

/// The broadcast state.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Broadcast {
    /// on air
    pub active: bool,
    /// on air since \[s\]
    pub since: f64,
    /// why
    pub triggers: Vec<Trigger>,
    /// times the bar came on air (the chime plays each time)
    pub serial: u64,
    /// ticker
    pub headlines: Vec<Headline>,
    /// last bulletin read \[s\]
    pub last_bulletin: f64,
    /// bulletins read
    pub bulletin_serial: u64,
    /// bulletin text (English, read by the voice)
    pub bulletin_en: String,
    /// bulletin subtitle (Japanese)
    pub bulletin_ja: String,
    /// seismic intensity map points
    pub intensity: Vec<IntensityPoint>,
    /// tsunami warnings on the coasts
    pub coasts: Vec<CoastWarning>,
    /// monitoring posts
    pub posts: Vec<PostReading>,
}

/// Forecast regions near Sado with their distance factor to the site's
/// tsunami (1.0 = the site's own height).
const COASTS: [(&str, &str, f64); 6] = [
    ("Sado", "佐渡", 1.0),
    ("Niigata Kaetsu", "新潟県上中下越", 0.7),
    ("Niigata Joetsu", "新潟県上越", 0.5),
    ("Yamagata", "山形県", 0.4),
    ("Toyama", "富山県", 0.3),
    ("Ishikawa Noto", "石川県能登", 0.35),
];

/// Places for the intensity squares: name, Japanese, lat, lon.
const SEISMIC: [(&str, &str, f64, f64); 8] = [
    ("Sado", "佐渡市", 38.02, 138.37),
    ("Niigata", "新潟市", 37.92, 139.04),
    ("Nagaoka", "長岡市", 37.45, 138.85),
    ("Joetsu", "上越市", 37.15, 138.24),
    ("Murakami", "村上市", 38.22, 139.48),
    ("Tsuruoka", "鶴岡市", 38.73, 139.83),
    ("Toyama", "富山市", 36.70, 137.21),
    ("Wajima", "輪島市", 37.39, 136.90),
];

fn km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let dy = (lat2 - lat1) * 111.0;
    let dx = (lon2 - lon1) * 111.0 * lat1.to_radians().cos();
    dx.hypot(dy)
}

impl Broadcast {
    /// What should be on air now.
    pub fn triggers_for(site: &Site) -> Vec<Trigger> {
        let t = site.t();
        let mut v = Vec::new();
        if site.u.ecc.declared >= 3 || site.off.known_class() >= 3 {
            v.push(Trigger::GeneralEmergency);
        }
        if site.u.events.tsunami_warning().is_some() {
            v.push(Trigger::Tsunami);
        }
        if site.u.events.recent_intensity(t, QUAKE_HOLD).is_some_and(|i| i >= SHINDO_6_LOWER) {
            v.push(Trigger::Earthquake);
        }
        v
    }

    /// Once a second: go on or off air and refresh the content.
    pub fn step(&mut self, site: &Site) {
        let t = site.t();
        let trig = Self::triggers_for(site);
        if trig.is_empty() {
            if self.active {
                self.active = false;
                self.triggers.clear();
                self.headlines.clear();
            }
            return;
        }
        if !self.active {
            self.active = true;
            self.since = t;
            self.serial += 1;
            self.last_bulletin = f64::NEG_INFINITY;
        }
        self.triggers = trig;
        self.refresh(site);
        if t - self.last_bulletin >= BULLETIN_EVERY {
            self.last_bulletin = t;
            self.bulletin_serial += 1;
            let (en, ja) = self.bulletin(site);
            self.bulletin_en = en;
            self.bulletin_ja = ja;
        }
    }

    fn refresh(&mut self, site: &Site) {
        let t = site.t();
        let mut h: Vec<Headline> = Vec::new();
        let mut add = |prio: u8, ja: String, en: String| h.push(Headline { ja, en, prio });
        // earthquake
        self.intensity.clear();
        if let Some((t0, g)) = site.u.events.seismic
            && t - t0 < QUAKE_HOLD
        {
            let i0 = climate::jma_intensity(g);
            for (n, _ja, lat, lon) in SEISMIC {
                let d = km(38.02, 138.37, lat, lon);
                let i = i0 - 1.6 * (1.0 + d / 25.0).log10();
                self.intensity.push(IntensityPoint { name: n.into(), lat, lon, i });
            }
            add(
                if i0 >= SHINDO_6_LOWER { 9 } else { 5 },
                format!("【地震情報】佐渡で震度{}を観測　原子力施設の状況を確認中", climate::shindo_ja(i0)),
                format!("[EARTHQUAKE] JMA seismic intensity {} observed on Sado; nuclear facilities being checked", climate::shindo(i0)),
            );
        }
        // tsunami
        self.coasts.clear();
        if let Some(ts) = site.u.events.tsunami {
            for (n, ja, f) in COASTS {
                let c = tsunami_class(ts.height * f);
                if c > 0 {
                    self.coasts.push(CoastWarning { region: n.into(), ja: ja.into(), class: c });
                }
            }
            let ja_label = match tsunami_class(ts.height) {
                3 => "大津波警報",
                2 => "津波警報",
                _ => "津波注意報",
            };
            add(
                10,
                format!("【{ja_label}】佐渡・新潟県沿岸　直ちに高台へ避難してください"),
                format!("[{}] Sado and the Niigata coast: move to high ground now", tsunami_label(ts.height)),
            );
            if !ts.arrived {
                let min = ((ts.arrive_at - t) / 60.0).max(0.0).ceil();
                add(9, format!("津波到達予想　あと{min:.0}分"), format!("Tsunami expected in {min:.0} min"));
            }
        }
        // the nuclear emergency
        let off = &site.off;
        if self.triggers.contains(&Trigger::GeneralEmergency) {
            add(
                10,
                "【原子力緊急事態】SBR-1で全面緊急事態　政府が原子力緊急事態宣言".into(),
                "[NUCLEAR EMERGENCY] General emergency at SBR-1; the government has declared a nuclear emergency".into(),
            );
            use crate::offsite::{Action, Zone};
            if off.communities.iter().any(|c| c.zone == Zone::Paz && c.action == Action::Evacuate) {
                let pop = off.zone_pop(Zone::Paz);
                let left = off.zone_left(Zone::Paz);
                add(
                    8,
                    format!("5km圏（PAZ）に避難指示　安定ヨウ素剤を服用してください　避難済み{left}人／{pop}人"),
                    format!("Evacuation order within 5 km (PAZ); take stable iodine. {left} of {pop} residents have left"),
                );
            }
            if off.communities.iter().any(|c| c.zone == Zone::Upz && c.action == Action::Shelter) {
                add(
                    7,
                    "5〜30km圏（UPZ）は屋内退避　窓を閉め換気を止めてください".into(),
                    "5-30 km (UPZ): shelter indoors, close windows, turn off ventilation".into(),
                );
            }
            for o in off.orders.iter().filter(|o| o.why.contains("OIL")).rev().take(2) {
                let names: Vec<&str> = o.communities.iter().filter_map(|&i| off.communities.get(i)).map(|c| c.ja.as_str()).collect();
                let names_en: Vec<&str> = o.communities.iter().filter_map(|&i| off.communities.get(i)).map(|c| c.name.as_str()).collect();
                add(
                    8,
                    format!("{}に{}の指示（モニタリングポスト基準超過）", names.join("・"), o.action.label_ja()),
                    format!("{}: {} ordered (monitoring post above the intervention level)", names_en.join(", "), o.action.label()),
                );
            }
        }
        // monitoring posts
        self.posts.clear();
        for c in &off.communities {
            let (lat, lon) = crate::geo::to_latlon(c.x, c.y);
            self.posts.push(PostReading { name: c.name.clone(), ja: c.ja.clone(), lat, lon, usv_h: c.post_usv_h });
        }
        if let Some(p) = self.posts.iter().max_by(|a, b| a.usv_h.total_cmp(&b.usv_h))
            && p.usv_h > 1.0
        {
            add(6, format!("空間線量率　{}で毎時{:.1}マイクロシーベルト", p.ja, p.usv_h), format!("Dose rate {:.1} uSv/h at {}", p.usv_h, p.name));
        }
        // ferries and roads
        if off.ferries.iter().any(|f| f.suspended) {
            add(4, "佐渡航路　全便欠航".into(), "Sado ferries: all sailings cancelled".into());
        }
        let closed = off.closures.len();
        if closed > 0 {
            add(4, format!("道路{closed}区間で通行止め"), format!("{closed} road sections closed"));
        }
        h.sort_by_key(|x| std::cmp::Reverse(x.prio));
        self.headlines = h;
    }

    /// The bulletin read aloud (English) with its Japanese subtitle.
    pub fn bulletin(&self, site: &Site) -> (String, String) {
        let mut en = format!("This is an emergency bulletin from {CHANNEL}. ");
        let mut ja = format!("{CHANNEL_JA}から緊急放送です。");
        for h in self.headlines.iter().take(3) {
            let e = h.en.split("] ").last().unwrap_or(&h.en);
            en.push_str(e);
            en.push_str(". ");
            let j = h.ja.split('】').next_back().unwrap_or(&h.ja);
            ja.push_str(j);
            ja.push('。');
        }
        en.push_str("The time is ");
        en.push_str(&crate::clock::wall(site.tok.plant_time).strftime("%H:%M").to_string());
        en.push_str(" Japan time. Stay tuned for further information.");
        ja.push_str("引き続き最新の情報にご注意ください。");
        (en, ja)
    }
}
