//! Off-site emergency response on Sado Island.
//!
//! The precautionary action zone (PAZ, 5 km) and the urgent protective action
//! planning zone (UPZ, 30 km) around the site; the people of every town and
//! village with the protective actions ordered for them (prepare, shelter,
//! evacuate, relocate, stable iodine) and the dose they receive; the
//! notifications and calls between the site and the authorities (all
//! fictional or generic organisations); a provisional INES rating; and the
//! evacuation itself: cars and buses on the island's real road network,
//! emergency vehicles, and the ferries from Ryotsu and Ogi, all slowed by
//! congestion, snow, earthquake damage and tsunami flooding.
//!
//! The framework follows the Japanese scheme: emergency action levels
//! (alert, site area emergency, general emergency) trigger pre-planned
//! actions in the PAZ and UPZ, and operational intervention levels measured
//! at the monitoring posts (OIL1 500 uSv/h, OIL2 20 uSv/h) trigger evacuation
//! and relocation outside them.
pub mod calls;
pub mod traffic;

use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;
use crate::geo::{self, PlaceKind};
use crate::rng::Rng;
use crate::site::env::Environment;
pub use calls::{Agency, Call, CallKind};
pub use traffic::{Closure, Ferry, FerryState, Vehicle, VehicleKind};

/// OIL1: evacuate within hours \[uSv/h\].
pub const OIL1: f64 = 500.0;
/// OIL2: relocate within about a day \[uSv/h\].
pub const OIL2: f64 = 20.0;
/// Minutes between the authorities learning of a class and their order.
pub const ORDER_DELAY_MIN: f64 = 10.0;
/// Minutes before the regulator learns of an unreported class through its
/// own plant data link.
pub const DATA_LINK_MIN: f64 = 30.0;

/// Emergency planning zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Zone {
    /// precautionary action zone (within 5 km)
    Paz,
    /// urgent protective action planning zone (5 to 30 km)
    Upz,
    /// beyond 30 km
    Outside,
}

impl Zone {
    /// Zone of a point in island coordinates.
    pub fn of(x: f64, y: f64) -> Self {
        match geo::Geo::zone(x, y) {
            0 => Zone::Paz,
            1 => Zone::Upz,
            _ => Zone::Outside,
        }
    }
    /// Short label.
    pub fn label(self) -> &'static str {
        match self {
            Zone::Paz => "PAZ",
            Zone::Upz => "UPZ",
            Zone::Outside => "outside",
        }
    }
}

/// Protective action in force for a community.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Action {
    /// no action
    Normal,
    /// prepare to evacuate (vulnerable residents move first)
    Prepare,
    /// shelter indoors, windows closed, ventilation off
    Shelter,
    /// evacuate now
    Evacuate,
    /// relocate (OIL2): leave within about a day
    Relocate,
}

impl Action {
    /// Label.
    pub fn label(self) -> &'static str {
        match self {
            Action::Normal => "normal",
            Action::Prepare => "prepare to evacuate",
            Action::Shelter => "shelter indoors",
            Action::Evacuate => "EVACUATE",
            Action::Relocate => "relocate",
        }
    }
    /// Japanese label.
    pub fn label_ja(self) -> &'static str {
        match self {
            Action::Normal => "平常",
            Action::Prepare => "避難準備",
            Action::Shelter => "屋内退避",
            Action::Evacuate => "避難",
            Action::Relocate => "一時移転",
        }
    }
    /// The residents leave home under this action.
    pub fn leaving(self) -> bool {
        matches!(self, Action::Evacuate | Action::Relocate)
    }
}

/// Stable iodine (potassium iodide) status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Iodine {
    /// none at hand
    None,
    /// tablets in the homes (PAZ: distributed in advance)
    Distributed,
    /// residents told to take them
    Taken,
}

/// A town or village.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Community {
    /// English name
    pub name: String,
    /// Japanese name
    pub ja: String,
    /// position (island coordinates) \[m\]
    pub x: f64,
    /// position (island coordinates) \[m\]
    pub y: f64,
    /// distance to the site \[km\]
    pub km: f64,
    /// road node the residents leave from
    pub node: usize,
    /// planning zone
    pub zone: Zone,
    /// residents
    pub pop: u32,
    /// still at home
    pub home: u32,
    /// on the road or waiting at a port
    pub transit: u32,
    /// reached a reception centre or left the island
    pub safe: u32,
    /// residents who need a bus (elderly, hospital, no car)
    pub need_bus: u32,
    /// protective action
    pub action: Action,
    /// time the action took effect
    pub action_t: f64,
    /// stable iodine
    pub iodine: Iodine,
    /// average dose to a resident \[mSv\]
    pub dose_msv: f64,
    /// average thyroid dose to a child \[mSv\]
    pub thyroid_msv: f64,
    /// dose rate at the local monitoring post \[uSv/h\]
    pub post_usv_h: f64,
    /// ground deposition \[Bq/m2\]
    pub ground: f64,
    /// time the post first exceeded OIL1 / OIL2
    pub oil1_since: Option<f64>,
    /// time the post first exceeded OIL2
    pub oil2_since: Option<f64>,
    /// fractional departures carried between steps
    #[serde(default)]
    pub carry: f64,
}

/// A protective action order issued by the authorities.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Order {
    /// time \[s\]
    pub t: f64,
    /// who issued it
    pub by: Agency,
    /// affected communities (indices) and the action
    pub communities: Vec<usize>,
    /// action
    pub action: Action,
    /// iodine instruction issued with it
    pub iodine: bool,
    /// reason
    pub why: String,
}

/// Commands from the emergency control centre to the outside world.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum OffCommand {
    /// place a call to an agency
    Call(Agency, CallKind),
    /// answer an incoming call
    Answer(u64),
    /// recommend a protective action for one community
    Recommend(usize, Action),
    /// report a provisional INES rating to the regulator
    ReportInes(u8),
    /// instructor: a monitoring post fails
    FailPost(usize),
}

impl OffCommand {
    /// Audit text.
    pub fn describe(&self) -> String {
        match self {
            OffCommand::Call(a, k) => format!("call {}: {}", a.label(), k.label()),
            OffCommand::Answer(id) => format!("answer call {id}"),
            OffCommand::Recommend(i, a) => format!("recommend {} for community {i}", a.label()),
            OffCommand::ReportInes(l) => format!("report INES {l}"),
            OffCommand::FailPost(i) => format!("monitoring post {i} failed"),
        }
    }
}

/// Plant and site conditions the off-site response reacts to, gathered by
/// the site once per second.
#[derive(Clone, Debug, Default)]
pub struct Inputs {
    /// site time \[s\]
    pub t: f64,
    /// hour of the day (JST)
    pub hour: f64,
    /// class the conditions call for (0..3)
    pub recommended: u8,
    /// class declared by the site
    pub declared: u8,
    /// time the site told the regulator / the prefecture and towns (art. 10) /
    /// the government (art. 15)
    pub told: [Option<f64>; 4],
    /// snow depth \[cm\]
    pub snow_cm: f64,
    /// significant wave height \[m\]
    pub wave_m: f64,
    /// typhoon passing
    pub typhoon: bool,
    /// new earthquake: JMA intensity at the site
    pub quake: Option<f64>,
    /// tsunami expected run-up \[m\] and whether it has arrived
    pub tsunami: Option<(f64, bool)>,
    /// provisional INES from the plants
    pub ines_plants: u8,
    /// fire engines / power trucks on the way to the site (from where)
    pub responders: Vec<(VehicleKind, String)>,
    /// injured at the site waiting for an ambulance
    pub injured: u32,
}

/// The off-site emergency organisation and the island's people.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OffsiteResponse {
    /// towns and villages
    pub communities: Vec<Community>,
    /// orders issued
    pub orders: Vec<Order>,
    /// telephone log
    pub calls: Vec<Call>,
    /// call serial
    pub call_serial: u64,
    /// class the authorities know about and when they learned it
    pub known: [Option<f64>; 4],
    /// notification made late (after the deadline) or found by the data link
    pub late_notifications: u32,
    /// vehicles on the roads
    pub vehicles: Vec<Vehicle>,
    /// vehicle serial
    pub vehicle_serial: u64,
    /// the two ferries
    pub ferries: Vec<Ferry>,
    /// people waiting at the ports (Ryotsu, Ogi)
    pub port_waiting: [u32; 2],
    /// port queues: (port, community, people) in arrival order
    pub port_queue: Vec<(u8, usize, u32)>,
    /// portable equipment already shown on the roads
    pub responders_spawned: usize,
    /// tsunami flooding applied to the roads
    pub tsunami_done: bool,
    /// snow depth on the roads \[cm\]
    pub snow_cm: f64,
    /// people carried off the island
    pub off_island: u32,
    /// buses available on the island
    pub buses_free: u32,
    /// buses promised by the prefecture (arrive at)
    pub buses_due: Vec<(f64, u32)>,
    /// police traffic control in force from
    pub traffic_control_at: Option<f64>,
    /// UPZ iodine distribution due at
    pub iodine_upz_at: Option<f64>,
    /// UPZ iodine distributed
    pub iodine_upz_done: bool,
    /// road closures
    pub closures: Vec<Closure>,
    /// INES reported to the regulator (level, time)
    pub ines_reported: Option<(u8, f64)>,
    /// highest provisional INES suggested so far
    pub ines_max: u8,
    /// collective dose to the public \[person-mSv\]
    pub collective: f64,
    /// failed monitoring posts (community indices)
    pub failed_posts: Vec<usize>,
    /// last step time
    pub last: f64,
    /// random numbers
    pub rng: Rng,
    /// message log
    pub log: EventLog,
}

impl Default for OffsiteResponse {
    fn default() -> Self {
        Self::new()
    }
}

/// Fraction of residents who need a bus.
const BUS_FRACTION: f64 = 0.15;
/// Buses on the island at the start.
const BUSES: u32 = 40;
/// Residents per car group (one vehicle on the map stands for a platoon).
pub const CAR_GROUP: u32 = 120;
/// Seats in a bus.
pub const BUS_SEATS: u32 = 40;

impl OffsiteResponse {
    /// Every town and village at home, ferries in service.
    pub fn new() -> Self {
        let g = geo::geo();
        let communities = g
            .settlements()
            .map(|p| {
                let zone = Zone::of(p.x, p.y);
                Community {
                    name: p.en.clone(),
                    ja: p.ja.clone(),
                    x: p.x,
                    y: p.y,
                    km: geo::dist_to_site(p.x, p.y) / 1000.0,
                    node: g.nearest_node(p.x, p.y),
                    zone,
                    pop: p.n,
                    home: p.n,
                    transit: 0,
                    safe: 0,
                    need_bus: (f64::from(p.n) * BUS_FRACTION).round() as u32,
                    action: Action::Normal,
                    action_t: 0.0,
                    iodine: if zone == Zone::Paz { Iodine::Distributed } else { Iodine::None },
                    dose_msv: 0.0,
                    thyroid_msv: 0.0,
                    post_usv_h: 0.04,
                    ground: 0.0,
                    oil1_since: None,
                    oil2_since: None,
                    carry: 0.0,
                }
            })
            .collect();
        Self {
            communities,
            orders: Vec::new(),
            calls: Vec::new(),
            call_serial: 0,
            known: [Some(0.0), None, None, None],
            late_notifications: 0,
            vehicles: Vec::new(),
            vehicle_serial: 0,
            ferries: traffic::ferries(),
            port_waiting: [0, 0],
            port_queue: Vec::new(),
            responders_spawned: 0,
            tsunami_done: false,
            snow_cm: 0.0,
            off_island: 0,
            buses_free: BUSES,
            buses_due: Vec::new(),
            traffic_control_at: None,
            iodine_upz_at: None,
            iodine_upz_done: false,
            closures: Vec::new(),
            ines_reported: None,
            ines_max: 0,
            collective: 0.0,
            failed_posts: Vec::new(),
            last: 0.0,
            rng: Rng::new(0x0FF5, 29),
            log: EventLog::default(),
        }
    }

    /// Index of a community by English name.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.communities.iter().position(|c| c.name == name)
    }

    /// Residents of a zone.
    pub fn zone_pop(&self, z: Zone) -> u32 {
        self.communities.iter().filter(|c| c.zone == z).map(|c| c.pop).sum()
    }

    /// Residents of a zone who have left (in transit or safe).
    pub fn zone_left(&self, z: Zone) -> u32 {
        self.communities.iter().filter(|c| c.zone == z).map(|c| c.transit + c.safe).sum()
    }

    /// Residents of a zone who are safe.
    pub fn zone_safe(&self, z: Zone) -> u32 {
        self.communities.iter().filter(|c| c.zone == z).map(|c| c.safe).sum()
    }

    /// Highest individual (community average) dose \[mSv\].
    pub fn max_dose(&self) -> f64 {
        self.communities.iter().map(|c| c.dose_msv).fold(0.0, f64::max)
    }

    /// Highest thyroid dose \[mSv\].
    pub fn max_thyroid(&self) -> f64 {
        self.communities.iter().map(|c| c.thyroid_msv).fold(0.0, f64::max)
    }

    /// The highest class the authorities know about.
    pub fn known_class(&self) -> u8 {
        (0..4).rev().find(|k| self.known[*k].is_some()).unwrap_or(0) as u8
    }

    /// Is the response active (anything beyond normal)?
    pub fn active(&self) -> bool {
        self.known_class() > 0 || self.communities.iter().any(|c| c.action != Action::Normal) || !self.vehicles.is_empty()
    }

    /// Unanswered incoming calls.
    pub fn ringing(&self) -> impl Iterator<Item = &Call> {
        self.calls.iter().filter(|c| c.incoming && c.answered.is_none() && !c.missed)
    }

    /// Provisional INES level from the plants and the release so far.
    pub fn ines_suggested(&self, ines_plants: u8, env: &Environment) -> u8 {
        let tbq = env.released_i_bq / 1e12;
        let rel = if tbq > 5e4 {
            7
        } else if tbq > 5e3 {
            6
        } else if tbq > 5e2 {
            5
        } else if self.max_dose() > 1.0 {
            4
        } else {
            0
        };
        ines_plants.max(rel)
    }

    /// One-second step.
    pub fn step(&mut self, inp: &Inputs, env: &Environment) {
        let t = inp.t;
        let dt = (t - self.last).clamp(0.0, 10.0);
        self.last = t;
        if dt <= 0.0 {
            return;
        }
        self.learn(inp);
        self.decide(inp);
        self.doses(env, dt, t);
        self.monitoring(inp);
        self.depart(dt, t);
        traffic::step(self, inp, env, dt);
        calls::incoming(self, inp);
        self.ines_max = self.ines_max.max(self.ines_suggested(inp.ines_plants, env));
    }

    /// The authorities learn of each class from the site's notification or,
    /// failing that, from the regulator's plant data link.
    fn learn(&mut self, inp: &Inputs) {
        let t = inp.t;
        // stand-down: the site has withdrawn the class and the conditions are gone
        for k in 1..4usize {
            if self.known[k].is_some() && (inp.declared as usize) < k && (inp.recommended as usize) < k {
                self.known[k] = None;
                self.log.add(t, Severity::Info, "OFFSITE", format!("authorities: {} stood down", crate::site::ecc::CLASSES[k]));
            }
        }
        for k in 1..4usize {
            if self.known[k].is_some() {
                continue;
            }
            if let Some(tn) = inp.told[k]
                && inp.declared as usize >= k
            {
                self.known[k] = Some(tn.max(0.0));
                self.log.add(t, Severity::Warn, "OFFSITE", format!("authorities notified: {}", crate::site::ecc::CLASSES[k]));
                continue;
            }
            // conditions present but not reported: the data link shows them
            if inp.recommended as usize >= k {
                let since = self.cond_since(k, t);
                if t - since > DATA_LINK_MIN * 60.0 {
                    self.known[k] = Some(t);
                    self.late_notifications += 1;
                    self.log.add(
                        t,
                        Severity::Alarm,
                        "OFFSITE",
                        format!("regulator: {} identified on the plant data link without a report from the site", crate::site::ecc::CLASSES[k]),
                    );
                    calls::add(self, Agency::Regulator, CallKind::Query, true, t, "Why has this not been reported? Report immediately.".into());
                }
            }
        }
    }

    /// Time the conditions for class `k` were first seen (tracked in the
    /// call log as a hidden marker to keep the save small).
    fn cond_since(&mut self, k: usize, t: f64) -> f64 {
        let tag = format!("cond{k}");
        if let Some(c) = self.calls.iter().find(|c| c.kind == CallKind::Marker && c.text == tag) {
            c.t
        } else {
            self.calls.push(Call {
                id: 0,
                t,
                agency: Agency::Regulator,
                kind: CallKind::Marker,
                incoming: false,
                text: tag,
                reply: String::new(),
                answered: Some(t),
                missed: false,
            });
            t
        }
    }

    /// Pre-planned orders on the classes the authorities know of.
    fn decide(&mut self, inp: &Inputs) {
        let t = inp.t;
        let paz: Vec<usize> = (0..self.communities.len()).filter(|&i| self.communities[i].zone == Zone::Paz).collect();
        let upz: Vec<usize> = (0..self.communities.len()).filter(|&i| self.communities[i].zone == Zone::Upz).collect();
        let due = |k: usize| self.known[k].is_some_and(|tk| t - tk >= ORDER_DELAY_MIN * 60.0);
        if due(3) {
            self.order(t, Agency::Government, &paz, Action::Evacuate, true, "general emergency: PAZ evacuation and stable iodine");
            self.order(t, Agency::Government, &upz, Action::Shelter, false, "general emergency: UPZ sheltering");
        } else if due(2) {
            self.order(t, Agency::Prefecture, &paz, Action::Prepare, false, "site area emergency: PAZ prepare, vulnerable residents move");
            self.order(t, Agency::Prefecture, &upz, Action::Prepare, false, "site area emergency: UPZ prepare to shelter");
        }
    }

    /// Issue an order to the communities whose action is weaker.
    fn order(&mut self, t: f64, by: Agency, who: &[usize], action: Action, iodine: bool, why: &str) {
        let mut hit = Vec::new();
        for &i in who {
            let c = &mut self.communities[i];
            let iod = iodine && c.iodine == Iodine::Distributed;
            if c.action < action || iod {
                if c.action < action {
                    c.action = action;
                    c.action_t = t;
                }
                if iod {
                    c.iodine = Iodine::Taken;
                }
                hit.push(i);
            }
        }
        if hit.is_empty() {
            return;
        }
        let names: Vec<&str> = hit.iter().map(|&i| self.communities[i].name.as_str()).collect();
        self.log.add(t, Severity::Alarm, "OFFSITE", format!("{} ORDER: {} - {} ({})", by.label(), action.label(), names.join(", "), why));
        self.orders.push(Order { t, by, communities: hit, action, iodine, why: why.into() });
    }

    /// Dose at every community from the plume and the ground.
    fn doses(&mut self, env: &Environment, dt: f64, t: f64) {
        let mut coll = 0.0;
        for c in &mut self.communities {
            let (sx, sy) = geo::geo_to_site(c.x, c.y);
            let (cloud, inh_i, hto) = env.dose_parts_at(sx, sy);
            let (_, conc_i, _) = env.conc_at(sx, sy);
            // iodine and particulates deposit; I-131 half-life 8 days
            c.ground += dt * (crate::site::env::V_DEP * conc_i - c.ground * 1.0e-6);
            let ground = c.ground * crate::site::env::DCF_GROUND * 3.6e9;
            c.post_usv_h = 0.04 + cloud + ground;
            let (k_cloud, k_inh) = match c.action {
                Action::Shelter | Action::Prepare if t - c.action_t > 1200.0 => (0.5, 0.4),
                _ => (0.9, 1.0),
            };
            let block = if c.iodine == Iodine::Taken { 0.1 } else { 1.0 };
            let rate = cloud * k_cloud + ground * 0.4 + inh_i * k_inh * block + hto * k_inh;
            let d = rate * dt / 3.6e6;
            c.dose_msv += d;
            c.thyroid_msv += inh_i * k_inh * block * 20.0 * dt / 3.6e6;
            coll += d * f64::from(c.home);
        }
        self.collective += coll;
    }

    /// OIL1 and OIL2 at the monitoring posts.
    fn monitoring(&mut self, inp: &Inputs) {
        let t = inp.t;
        let mut oil1 = Vec::new();
        let mut oil2 = Vec::new();
        for (i, c) in self.communities.iter_mut().enumerate() {
            if self.failed_posts.contains(&i) {
                continue;
            }
            if c.post_usv_h > OIL1 {
                c.oil1_since.get_or_insert(t);
            }
            if c.post_usv_h > OIL2 {
                c.oil2_since.get_or_insert(t);
            }
            if c.oil1_since.is_some_and(|t0| t - t0 > 600.0) && c.action < Action::Evacuate {
                oil1.push(i);
            } else if c.oil2_since.is_some_and(|t0| t - t0 > 3600.0) && c.action < Action::Relocate && c.action != Action::Evacuate {
                oil2.push(i);
            }
        }
        if !oil1.is_empty() {
            self.order(t, Agency::Government, &oil1, Action::Evacuate, true, "OIL1 exceeded at the monitoring post");
        }
        if !oil2.is_empty() {
            self.order(t, Agency::Government, &oil2, Action::Relocate, true, "OIL2 exceeded at the monitoring post");
        }
    }

    /// Residents leave home under an evacuation or relocation order: cars in
    /// platoons, the rest by bus as buses become free.
    fn depart(&mut self, dt: f64, t: f64) {
        let n = self.communities.len();
        for i in 0..n {
            let c = &self.communities[i];
            if !c.action.leaving() || c.home == 0 {
                continue;
            }
            // mobilisation: half the people are on the road after tau
            let tau = if c.action == Action::Evacuate { 2400.0 } else { 7200.0 };
            let el = t - c.action_t;
            let target = (f64::from(c.pop) * (1.0 - (-el / tau).exp())).min(f64::from(c.pop));
            let gone = f64::from(c.pop - c.home);
            let want = (target - gone + c.carry).max(0.0);
            let car_people = c.home.saturating_sub(c.need_bus);
            // car platoons
            let mut groups = (want / f64::from(CAR_GROUP)).floor() as u32;
            if groups == 0 && car_people > 0 && car_people < CAR_GROUP && want + 0.5 >= f64::from(car_people) {
                groups = 1;
            }
            groups = groups.min(car_people.div_ceil(CAR_GROUP)).min(4);
            for _ in 0..groups {
                let people = CAR_GROUP.min(self.communities[i].home.saturating_sub(self.communities[i].need_bus));
                if people == 0 {
                    break;
                }
                if traffic::spawn_evacuees(self, i, VehicleKind::Car, people, t) {
                    let c = &mut self.communities[i];
                    c.home -= people;
                    c.transit += people;
                } else {
                    break;
                }
            }
            // buses for those without cars
            let need = self.communities[i].need_bus.min(self.communities[i].home);
            if need > 0 && self.buses_free > 0 && el > 600.0 {
                let people = BUS_SEATS.min(need);
                if traffic::spawn_evacuees(self, i, VehicleKind::Bus, people, t) {
                    self.buses_free -= 1;
                    let c = &mut self.communities[i];
                    c.home -= people;
                    c.need_bus -= people;
                    c.transit += people;
                }
            }
            let c = &mut self.communities[i];
            let gone_now = f64::from(c.pop - c.home);
            c.carry = (target - gone_now).clamp(0.0, f64::from(CAR_GROUP));
            let _ = dt;
        }
        // buses promised by the prefecture arrive by ferry
        let (arrived, rest): (Vec<_>, Vec<_>) = self.buses_due.iter().partition(|(ta, _)| t >= *ta);
        for (_, n) in &arrived {
            self.buses_free += n;
            self.log.add(t, Severity::Info, "OFFSITE", format!("{n} buses from the mainland arrived at Ryotsu"));
        }
        self.buses_due = rest;
    }

    /// Execute a command from the emergency control centre.
    pub fn command(&mut self, cmd: OffCommand, who: &str, t: f64, ines_now: u8) -> Result<String, crate::error::Refused> {
        match cmd {
            OffCommand::Call(a, k) => calls::place(self, a, k, who, t),
            OffCommand::Answer(id) => calls::answer(self, id, t),
            OffCommand::Recommend(i, action) => {
                let c = self.communities.get(i).ok_or("no such community")?;
                if self.known_class() == 0 && action != Action::Normal {
                    return Err("the authorities act on a recommendation only once an emergency is notified".into());
                }
                let name = c.name.clone();
                let by = if action >= Action::Evacuate { Agency::Government } else { Agency::Prefecture };
                self.order(t, by, &[i], action, action.leaving(), "on the site's recommendation");
                Ok(format!("{} for {name}", action.label()))
            }
            OffCommand::ReportInes(level) => {
                let level = level.min(7);
                self.ines_reported = Some((level, t));
                let fit = if level.abs_diff(ines_now) <= 1 { "consistent with the plant state" } else { "regulator queries the rating" };
                calls::add(self, Agency::Regulator, CallKind::Ines, false, t, format!("provisional INES level {level} reported ({fit})"));
                Ok(format!("INES {level} reported"))
            }
            OffCommand::FailPost(i) => {
                if i >= self.communities.len() {
                    return Err("no such post".into());
                }
                if !self.failed_posts.contains(&i) {
                    self.failed_posts.push(i);
                }
                Ok(format!("monitoring post at {} failed", self.communities[i].name))
            }
        }
    }

    /// Short status lines for the report.
    pub fn summary(&self) -> Vec<String> {
        let mut out = Vec::new();
        for z in [Zone::Paz, Zone::Upz] {
            out.push(format!("{}: {} residents, {} left home, {} safe", z.label(), self.zone_pop(z), self.zone_left(z), self.zone_safe(z)));
        }
        out.push(format!("off the island by ferry: {}; waiting at Ryotsu {}, Ogi {}", self.off_island, self.port_waiting[0], self.port_waiting[1]));
        out.push(format!(
            "public collective dose {:.1} person-mSv; highest average {:.2} mSv; highest child thyroid {:.1} mSv",
            self.collective,
            self.max_dose(),
            self.max_thyroid()
        ));
        out.push(format!(
            "orders issued: {}; road closures: {}; vehicles on the road: {}",
            self.orders.len(),
            self.closures.iter().filter(|c| c.until > self.last).count(),
            self.vehicles.len()
        ));
        if let Some((l, _)) = self.ines_reported {
            out.push(format!("INES reported: level {l} (suggested {})", self.ines_max));
        } else {
            out.push(format!("INES not reported (suggested {})", self.ines_max));
        }
        out
    }

    /// Places of a kind (island coordinates).
    pub fn places(kind: PlaceKind) -> Vec<(String, f64, f64)> {
        geo::geo().places.iter().filter(|p| p.kind == kind).map(|p| (p.en.clone(), p.x, p.y)).collect()
    }

    /// Projected 7-day dose \[mSv\] at a point (island coordinates) if the
    /// present release and weather continued and nobody acted.
    pub fn projected_7d(env: &Environment, x: f64, y: f64) -> f64 {
        let (sx, sy) = geo::geo_to_site(x, y);
        let (cloud, inh, hto) = env.dose_parts_at(sx, sy);
        let (_, ci, _) = env.conc_at(sx, sy);
        // ground builds up linearly over the week (half the final value on average)
        let ground_end = crate::site::env::V_DEP * ci * 7.0 * 86400.0 * crate::site::env::DCF_GROUND * 3.6e9;
        (cloud + inh + hto + 0.5 * ground_end) * 168.0 / 1000.0
    }

    /// Projected 7-day dose grid \[mSv\]: `n` x `n` cells over the island
    /// bounding box (row 0 north).
    pub fn projection_grid(env: &Environment, n: usize) -> (Vec<f32>, (f64, f64, f64, f64)) {
        let (x0, x1, y0, y1) = (-22000.0, 24000.0, -34000.0, 32000.0);
        let mut out = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                let x = x0 + (i as f64 + 0.5) * (x1 - x0) / n as f64;
                let y = y1 - (j as f64 + 0.5) * (y1 - y0) / n as f64;
                out.push(Self::projected_7d(env, x, y) as f32);
            }
        }
        (out, (x0, x1, y0, y1))
    }
}
