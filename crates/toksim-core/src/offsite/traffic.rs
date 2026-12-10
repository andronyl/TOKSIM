//! Vehicles on the island's roads and the ferries off it.
//!
//! One evacuee "car" on the map is a platoon of about fifty cars carrying
//! `CAR_GROUP` people; buses carry `BUS_SEATS`. Speeds follow the road class,
//! cut by congestion (vehicles per kilometre against the road's capacity),
//! snow, and closures from earthquake damage, tsunami flooding and snowbound
//! mountain passes. The ferries run Ryotsu - Niigata and Ogi - Naoetsu and
//! stop when the sea is too rough or a tsunami warning is in force.
use serde::{Deserialize, Serialize};

use super::{CAR_GROUP, Inputs, OffsiteResponse, Zone};
use crate::Severity;
use crate::geo::{self, Geo};
use crate::site::env::Environment;

/// A route: (edge, from node) legs.
type Route = Vec<(usize, usize)>;

/// Most vehicles shown on the roads at once.
pub const MAX_VEHICLES: usize = 600;
/// Ferry capacity \[people\].
pub const FERRY_CAP: u32 = 1500;
/// Island ports: Ryotsu, Ogi.
pub const PORTS: [&str; 2] = ["Ryotsu port", "Ogi port"];
/// Reception centres outside the UPZ (north of the island).
pub const RECEPTION: [&str; 3] = ["Iwayaguchi", "Kitakoura", "Washizaki"];

/// What a vehicle is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleKind {
    /// a platoon of evacuees' cars
    Car,
    /// an evacuation bus
    Bus,
    /// a fire engine on its way to the site
    FireEngine,
    /// a power supply truck on its way to the site
    PowerTruck,
    /// an ambulance
    Ambulance,
}

impl VehicleKind {
    /// Car equivalents on the road.
    pub fn pcu(self) -> f64 {
        match self {
            VehicleKind::Car => f64::from(CAR_GROUP) / 2.4,
            VehicleKind::Bus => 2.5,
            VehicleKind::FireEngine | VehicleKind::PowerTruck => 2.0,
            VehicleKind::Ambulance => 1.0,
        }
    }
    /// Blue lights: other traffic makes way.
    pub fn priority(self) -> bool {
        matches!(self, VehicleKind::FireEngine | VehicleKind::PowerTruck | VehicleKind::Ambulance)
    }
    /// Label.
    pub fn label(self) -> &'static str {
        match self {
            VehicleKind::Car => "cars",
            VehicleKind::Bus => "bus",
            VehicleKind::FireEngine => "fire engine",
            VehicleKind::PowerTruck => "power truck",
            VehicleKind::Ambulance => "ambulance",
        }
    }
}

/// Where a vehicle is going.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dest {
    /// reception centre (index into `RECEPTION`)
    Reception(u8),
    /// island port (index into `PORTS`)
    Port(u8),
    /// the site
    Site,
    /// the regional hospital
    Hospital,
    /// back to a community (empty bus)
    Home(usize),
}

/// A vehicle on the road.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Vehicle {
    /// serial
    pub id: u64,
    /// kind
    pub kind: VehicleKind,
    /// people aboard
    pub people: u32,
    /// community the people come from (usize::MAX: none)
    pub from: usize,
    /// destination
    pub dest: Dest,
    /// node the destination is at
    pub dest_node: usize,
    /// route: (edge, from node)
    pub route: Vec<(usize, usize)>,
    /// current leg
    pub leg: usize,
    /// distance along the current edge \[m\]
    pub s: f64,
    /// position (island coordinates) \[m\]
    pub x: f64,
    /// position (island coordinates) \[m\]
    pub y: f64,
    /// speed \[km/h\]
    pub kmh: f64,
    /// time spent stopped \[s\]
    pub stuck: f64,
    /// dose to one occupant \[mSv\]
    pub dose_msv: f64,
    /// arrived
    pub done: bool,
}

/// Ferry state.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FerryState {
    /// alongside at the island port
    Loading,
    /// island to mainland
    Outbound,
    /// alongside at the mainland port
    Mainland,
    /// mainland to island
    Inbound,
    /// chartered ship on its way (leaves the mainland at this time)
    Called(f64),
}

/// A ferry.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Ferry {
    /// name
    pub name: String,
    /// Japanese name
    pub ja: String,
    /// island port (0 Ryotsu, 1 Ogi)
    pub port: u8,
    /// geo ferry route index
    pub route: usize,
    /// the route's points run from the island (false: from the mainland)
    pub from_island: bool,
    /// state
    pub state: FerryState,
    /// time the state began
    pub since: f64,
    /// crossing time \[s\]
    pub crossing: f64,
    /// evacuees aboard by community
    pub aboard: Vec<(usize, u32)>,
    /// evacuees carried in all
    pub carried: u32,
    /// sailings suspended
    pub suspended: bool,
    /// position (island coordinates) \[m\]
    pub x: f64,
    /// position (island coordinates) \[m\]
    pub y: f64,
}

impl Ferry {
    /// People aboard.
    pub fn aboard_n(&self) -> u32 {
        self.aboard.iter().map(|a| a.1).sum()
    }
    /// Fraction of the way to the mainland.
    pub fn progress(&self, t: f64) -> f64 {
        let f = ((t - self.since) / self.crossing).clamp(0.0, 1.0);
        match self.state {
            FerryState::Loading | FerryState::Called(_) => 0.0,
            FerryState::Outbound => f,
            FerryState::Mainland => 1.0,
            FerryState::Inbound => 1.0 - f,
        }
    }
}

/// A road closure.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Closure {
    /// edge
    pub edge: usize,
    /// closed until \[s\]
    pub until: f64,
    /// why
    pub cause: String,
}

/// The two regular ferries.
pub fn ferries() -> Vec<Ferry> {
    let g = geo::geo();
    let mut out = Vec::new();
    for (port, (name, crossing)) in [("Niigata-Ryotsu", 2.5 * 3600.0), ("Naoetsu-Ogi", 1.7 * 3600.0)].into_iter().enumerate() {
        let Some(r) = g.ferries.iter().position(|f| f.name == name) else { continue };
        let p = g.place(PORTS[port]).map_or((0.0, 0.0), |p| (p.x, p.y));
        let pts = &g.ferries[r].pts;
        let d = |q: Option<&(f64, f64)>| q.map_or(f64::INFINITY, |q| (q.0 - p.0).hypot(q.1 - p.1));
        let from_island = d(pts.first()) < d(pts.last());
        out.push(Ferry {
            name: g.ferries[r].name.clone(),
            ja: g.ferries[r].ja.clone(),
            port: port as u8,
            route: r,
            from_island,
            state: FerryState::Loading,
            since: -1800.0 * port as f64,
            crossing,
            aboard: Vec::new(),
            carried: 0,
            suspended: false,
            x: p.0,
            y: p.1,
        });
    }
    out
}

/// A chartered ferry on the Ryotsu route.
pub fn charter(o: &mut OffsiteResponse, t: f64) {
    let mut f = ferries().into_iter().next().unwrap_or_else(ferries_fallback);
    f.name = format!("{} (charter)", f.name);
    f.state = FerryState::Called(t + 4.0 * 3600.0 - f.crossing);
    f.since = t;
    o.ferries.push(f);
}

fn ferries_fallback() -> Ferry {
    Ferry {
        name: "charter".into(),
        ja: "臨時便".into(),
        port: 0,
        route: 0,
        from_island: true,
        state: FerryState::Loading,
        since: 0.0,
        crossing: 9000.0,
        aboard: Vec::new(),
        carried: 0,
        suspended: false,
        x: 0.0,
        y: 0.0,
    }
}

fn place_node(g: &Geo, name: &str) -> Option<usize> {
    g.place(name).map(|p| g.nearest_node(p.x, p.y))
}

/// Edge speed factor (0 = closed) for the present road state.
pub fn edge_factor(o: &OffsiteResponse, occ: &[f64], e: usize, priority: bool) -> f64 {
    let g = geo::geo();
    if o.closures.iter().any(|c| c.edge == e && c.until > o.last) {
        return 0.0;
    }
    let ed = &g.edges[e];
    if o.snow_cm > 40.0 && ed.max_elev > 350.0 {
        return 0.0;
    }
    let snow = 1.0 / (1.0 + o.snow_cm / 25.0);
    let cap = ed.class.capacity() * if o.traffic_control_at.is_some_and(|t0| o.last >= t0) { 1.4 } else { 1.0 };
    // a platoon strings out over at least a kilometre and a half
    let dens = occ.get(e).copied().unwrap_or(0.0) / (ed.len / 1000.0).max(1.5) / cap;
    let cong = if dens < 1.0 { 1.0 - 0.3 * dens } else { (0.7 / dens.powf(1.5)).max(0.08) };
    snow * if priority { cong.max(0.6) } else { cong }
}

fn occupancy(o: &OffsiteResponse) -> Vec<f64> {
    let g = geo::geo();
    let mut occ = vec![0.0; g.edges.len()];
    for v in &o.vehicles {
        if let Some((e, _)) = v.route.get(v.leg) {
            occ[*e] += v.kind.pcu();
        }
    }
    occ
}

fn ferries_running(o: &OffsiteResponse, port: u8) -> bool {
    o.ferries.iter().any(|f| f.port == port && !f.suspended)
}

/// Put a vehicle on the road from a community; false if the roads are full
/// or no destination can be reached.
pub fn spawn_evacuees(o: &mut OffsiteResponse, i: usize, kind: VehicleKind, people: u32, t: f64) -> bool {
    if o.vehicles.len() >= MAX_VEHICLES {
        return false;
    }
    let g = geo::geo();
    let occ = occupancy(o);
    let from = o.communities[i].node;
    let mut cands: Vec<(Dest, usize)> = RECEPTION.iter().enumerate().filter_map(|(k, n)| place_node(g, n).map(|nd| (Dest::Reception(k as u8), nd))).collect();
    // a community outside the UPZ shelters its own people
    if o.communities[i].zone == Zone::Outside {
        cands.clear();
        cands.push((Dest::Reception(0), from));
    }
    for (k, n) in PORTS.iter().enumerate() {
        if ferries_running(o, k as u8)
            && o.port_waiting[k] < 4000
            && let Some(nd) = place_node(g, n)
        {
            cands.push((Dest::Port(k as u8), nd));
        }
    }
    let f = |e: usize| edge_factor(o, &occ, e, false);
    let mut best: Option<(f64, Dest, usize, Route)> = None;
    for (d, nd) in cands {
        let Some(r) = (if nd == from { Some(Vec::new()) } else { g.route(from, nd, &f) }) else { continue };
        let time: f64 = r.iter().map(|(e, _)| g.edges[*e].len / (g.edges[*e].class.speed() / 3.6 * f(*e).max(0.01))).sum();
        // a ferry adds its crossing; prefer staying on the island when close
        let time = time + if matches!(d, Dest::Port(_)) { 1800.0 } else { 0.0 };
        if best.as_ref().is_none_or(|b| time < b.0) {
            best = Some((time, d, nd, r));
        }
    }
    let Some((_, dest, dest_node, route)) = best else { return false };
    o.vehicle_serial += 1;
    let (x, y) = g.nodes[from];
    o.vehicles.push(Vehicle {
        id: o.vehicle_serial,
        kind,
        people,
        from: i,
        dest,
        dest_node,
        route,
        leg: 0,
        s: 0.0,
        x,
        y,
        kmh: 0.0,
        stuck: 0.0,
        dose_msv: 0.0,
        done: false,
    });
    let _ = t;
    true
}

fn spawn_to(o: &mut OffsiteResponse, kind: VehicleKind, from: usize, dest: Dest, dest_node: usize) {
    let g = geo::geo();
    let occ = occupancy(o);
    let f = |e: usize| edge_factor(o, &occ, e, true);
    let Some(route) = g.route(from, dest_node, &f) else { return };
    o.vehicle_serial += 1;
    let (x, y) = g.nodes[from];
    o.vehicles.push(Vehicle {
        id: o.vehicle_serial,
        kind,
        people: 0,
        from: usize::MAX,
        dest,
        dest_node,
        route,
        leg: 0,
        s: 0.0,
        x,
        y,
        kmh: 0.0,
        stuck: 0.0,
        dose_msv: 0.0,
        done: false,
    });
}

/// An ambulance from the fire headquarters to the site (then the hospital).
pub fn spawn_ambulance(o: &mut OffsiteResponse, t: f64) {
    let g = geo::geo();
    let Some(from) = place_node(g, "Island fire HQ (Kanai)") else { return };
    let site = g.nearest_node(geo::SITE.0, geo::SITE.1);
    spawn_to(o, VehicleKind::Ambulance, from, Dest::Site, site);
    o.log.add(t, Severity::Info, "OFFSITE", "ambulance on its way to the site");
}

fn responder_origin(from: &str) -> &'static str {
    if from.contains("Ryotsu") {
        "Fire station (Ryotsu)"
    } else if from.contains("Ogi") {
        "Fire station (Ogi)"
    } else if from.contains("Aikawa") {
        "Fire station (Aikawa)"
    } else {
        "Island fire HQ (Kanai)"
    }
}

/// Advance every vehicle and ferry by `dt`.
pub fn step(o: &mut OffsiteResponse, inp: &Inputs, env: &Environment, dt: f64) {
    let g = geo::geo();
    let t = inp.t;
    o.snow_cm = inp.snow_cm;
    closures(o, inp);
    // responders from the plant's portable equipment list
    while o.responders_spawned < inp.responders.len() {
        let (kind, from) = inp.responders[o.responders_spawned].clone();
        o.responders_spawned += 1;
        if let Some(nd) = place_node(g, responder_origin(&from)) {
            let site = g.nearest_node(geo::SITE.0, geo::SITE.1);
            spawn_to(o, kind, nd, Dest::Site, site);
        }
    }
    let occ = occupancy(o);
    let mut arrivals = Vec::new();
    for vi in 0..o.vehicles.len() {
        let pri = o.vehicles[vi].kind.priority();
        let mut left = dt;
        let mut guard = 0;
        while left > 0.0 && guard < 8 {
            guard += 1;
            let v = &o.vehicles[vi];
            let Some(&(e, from)) = v.route.get(v.leg) else {
                arrivals.push(vi);
                break;
            };
            let f = edge_factor(o, &occ, e, pri);
            let ed = &g.edges[e];
            if f <= 0.0 {
                // closed ahead: wait, then try another way from the last node
                let v = &mut o.vehicles[vi];
                v.kmh = 0.0;
                v.stuck += left;
                if v.stuck > 60.0 && v.s < 1.0 {
                    let dn = v.dest_node;
                    let fac = |k: usize| edge_factor(o, &occ, k, pri);
                    if let Some(r) = g.route(from, dn, &fac) {
                        let v = &mut o.vehicles[vi];
                        v.route = r;
                        v.leg = 0;
                        v.stuck = 0.0;
                    }
                }
                break;
            }
            let speed = ed.class.speed() / 3.6 * f;
            let v = &mut o.vehicles[vi];
            v.kmh = speed * 3.6;
            v.stuck = 0.0;
            let rem = ed.len - v.s;
            if speed * left < rem {
                v.s += speed * left;
                left = 0.0;
            } else {
                left -= rem / speed;
                v.s = 0.0;
                v.leg += 1;
                if v.leg >= v.route.len() {
                    arrivals.push(vi);
                    break;
                }
            }
        }
        let v = &mut o.vehicles[vi];
        if let Some(&(e, from)) = v.route.get(v.leg) {
            let (x, y) = g.edges[e].point(from, v.s);
            v.x = x;
            v.y = y;
        } else if let Some(p) = g.nodes.get(v.dest_node) {
            v.x = p.0;
            v.y = p.1;
        }
        // dose on the road
        let (sx, sy) = geo::geo_to_site(v.x, v.y);
        let d = env.dose_rate_at(sx, sy) * dt / 3.6e6;
        v.dose_msv += d;
        o.collective += d * f64::from(v.people);
    }
    arrivals.sort_unstable();
    arrivals.dedup();
    for vi in arrivals {
        arrive(o, vi, t);
    }
    o.vehicles.retain(|v| !v.done);
    ferry_step(o, inp, t);
    o.port_waiting = [0, 0];
    for (p, _, n) in &o.port_queue {
        o.port_waiting[*p as usize] += n;
    }
}

fn arrive(o: &mut OffsiteResponse, vi: usize, t: f64) {
    let g = geo::geo();
    let v = o.vehicles[vi].clone();
    o.vehicles[vi].done = true;
    match v.dest {
        Dest::Reception(_) => {
            if let Some(c) = o.communities.get_mut(v.from) {
                c.transit = c.transit.saturating_sub(v.people);
                c.safe += v.people;
            }
        }
        Dest::Port(p) => {
            if v.people > 0 {
                o.port_queue.push((p, v.from, v.people));
            }
        }
        Dest::Site => {
            if v.kind == VehicleKind::Ambulance
                && let Some(h) = place_node(g, "Regional hospital (Sawata)")
            {
                spawn_to(o, VehicleKind::Ambulance, v.dest_node, Dest::Hospital, h);
                o.log.add(t, Severity::Info, "OFFSITE", "ambulance leaving the site for the regional hospital");
            }
            return;
        }
        Dest::Hospital => return,
        Dest::Home(_) => {
            o.buses_free += 1;
            return;
        }
    }
    // an empty bus goes back for more
    if v.kind == VehicleKind::Bus && v.from != usize::MAX {
        let home = o.communities[v.from].node;
        let still = o.communities[v.from].need_bus > 0;
        if still {
            spawn_to(o, VehicleKind::Bus, v.dest_node, Dest::Home(v.from), home);
            if let Some(last) = o.vehicles.last_mut() {
                last.kind = VehicleKind::Bus;
            }
        } else {
            o.buses_free += 1;
        }
    }
}

fn ferry_step(o: &mut OffsiteResponse, inp: &Inputs, t: f64) {
    let g = geo::geo();
    let rough = inp.wave_m > 4.0 || inp.typhoon || inp.tsunami.is_some();
    let mut carried = Vec::new();
    let mut msgs = Vec::new();
    for fi in 0..o.ferries.len() {
        let el = t - o.ferries[fi].since;
        let f = &mut o.ferries[fi];
        let was = f.suspended;
        f.suspended = rough;
        if f.suspended && !was {
            msgs.push(format!("{}: sailings suspended", f.name));
        } else if !f.suspended && was {
            msgs.push(format!("{}: sailings resumed", f.name));
        }
        match f.state {
            FerryState::Called(t_leave) if t >= t_leave && !f.suspended => {
                f.state = FerryState::Inbound;
                f.since = t;
            }
            FerryState::Loading => {
                // board evacuees waiting at this port
                let port = f.port;
                let mut room = FERRY_CAP.saturating_sub(f.aboard.iter().map(|a| a.1).sum());
                for q in o.port_queue.iter_mut().filter(|q| q.0 == port) {
                    if room == 0 {
                        break;
                    }
                    let n = q.2.min(room);
                    q.2 -= n;
                    room -= n;
                    f.aboard.push((q.1, n));
                }
                let full = room == 0;
                let dwell = if f.aboard.is_empty() { 3600.0 } else { 2400.0 };
                if !f.suspended && (el > dwell || (full && el > 900.0)) {
                    f.state = FerryState::Outbound;
                    f.since = t;
                }
            }
            FerryState::Outbound if el > f.crossing => {
                for (c, n) in f.aboard.drain(..) {
                    carried.push((c, n));
                    f.carried += n;
                }
                f.state = FerryState::Mainland;
                f.since = t;
            }
            FerryState::Mainland if el > 3600.0 && !f.suspended => {
                f.state = FerryState::Inbound;
                f.since = t;
            }
            FerryState::Inbound if el > f.crossing => {
                f.state = FerryState::Loading;
                f.since = t;
            }
            _ => {}
        }
        // position along the route
        let pts = g.ferries.get(f.route).map_or(&[][..], |r| r.pts.as_slice());
        let mut p = f.progress(t);
        if !f.from_island {
            p = 1.0 - p;
        }
        if let Some(xy) = along(pts, p) {
            f.x = xy.0;
            f.y = xy.1;
        }
    }
    o.port_queue.retain(|q| q.2 > 0);
    for (c, n) in carried {
        o.off_island += n;
        if let Some(cm) = o.communities.get_mut(c) {
            cm.transit = cm.transit.saturating_sub(n);
            cm.safe += n;
        }
    }
    for m in msgs {
        o.log.add(t, Severity::Warn, "FERRY", m);
    }
}

/// Point a fraction `p` along a polyline.
pub fn along(pts: &[(f64, f64)], p: f64) -> Option<(f64, f64)> {
    if pts.len() < 2 {
        return pts.first().copied();
    }
    let total: f64 = pts.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
    let mut s = p.clamp(0.0, 1.0) * total;
    for w in pts.windows(2) {
        let l = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        if s <= l && l > 0.0 {
            let f = s / l;
            return Some((w[0].0 + (w[1].0 - w[0].0) * f, w[0].1 + (w[1].1 - w[0].1) * f));
        }
        s -= l;
    }
    pts.last().copied()
}

/// Earthquake damage and tsunami flooding close roads.
fn closures(o: &mut OffsiteResponse, inp: &Inputs) {
    let g = geo::geo();
    let t = inp.t;
    if let Some(i) = inp.quake
        && i >= 4.5
    {
        let mut n = 0;
        for (k, e) in g.edges.iter().enumerate() {
            let mid = e.pts[e.pts.len() / 2];
            let d_km = geo::dist_to_site(mid.0, mid.1) / 1000.0;
            let local = i - 1.2 * (1.0 + d_km / 10.0).log10();
            let p = (0.035 * (local - 4.5)).clamp(0.0, 0.25) * (e.len / 2000.0).min(1.5);
            if o.rng.random() < p {
                let hours = 3.0 + o.rng.random() * 15.0;
                o.closures.push(Closure { edge: k, until: t + hours * 3600.0, cause: "earthquake damage".into() });
                n += 1;
            }
        }
        if n > 0 {
            o.log.add(t, Severity::Alarm, "ROADS", format!("earthquake: {n} road sections closed (landslides, damaged surfaces)"));
        }
    }
    match inp.tsunami {
        Some((h, true)) if !o.tsunami_done => {
            o.tsunami_done = true;
            let mut n = 0;
            for (k, e) in g.edges.iter().enumerate() {
                let runup = h * (0.5 + 0.5 * o.rng.random());
                if e.min_elev < runup {
                    o.closures.push(Closure { edge: k, until: t + 4.0 * 3600.0, cause: "tsunami inundation".into() });
                    n += 1;
                }
            }
            o.log.add(t, Severity::Alarm, "ROADS", format!("tsunami: {n} coastal road sections flooded"));
        }
        None => o.tsunami_done = false,
        _ => {}
    }
    o.closures.retain(|c| c.until > t);
}
