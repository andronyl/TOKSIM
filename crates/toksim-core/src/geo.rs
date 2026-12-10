//! Sado Island, Niigata: the geography the research site sits in.
//!
//! Coastline, trunk to tertiary roads, ferry routes and places come from
//! OpenStreetMap (c) OpenStreetMap contributors, ODbL 1.0; terrain from the
//! Mapzen/AWS terrain tiles. `tools/build_sado_geo.py` turns them into
//! `data/sado.geo` (text) and `data/sado.dem` (heights on a 200 m grid).
//!
//! Coordinates are metres east (x) and north (y) of 38.05 N 138.38 E. Site
//! coordinates (`site::env`) are metres from the site centre `SITE`.
use std::collections::BinaryHeap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// Latitude of the site \[deg\].
pub const LAT0: f64 = 38.05;
/// Longitude of the site \[deg\].
pub const LON0: f64 = 138.38;
const KX: f64 = 111_320.0 * 0.787_642; // cos(38.05 deg)
const KY: f64 = 110_950.0;

/// The research site centre (Kosado west coast between Mano and Nishimikawa).
pub const SITE: (f64, f64) = (-6800.0, -12600.0);
/// Platform level of the site \[m above sea level\] and the seawall crest.
pub const SITE_GRADE: f64 = 12.0;
/// Height of the site seawall above mean sea level \[m\].
pub const SEAWALL: f64 = 15.0;
/// Emergency planning zones \[m\]: precautionary action zone and urgent
/// protective action planning zone.
pub const PAZ: f64 = 5_000.0;
/// Radius of the urgent protective action planning zone \[m\].
pub const UPZ: f64 = 30_000.0;

/// Map coordinates \[m\] to latitude and longitude \[deg\].
pub fn to_latlon(x: f64, y: f64) -> (f64, f64) {
    (LAT0 + y / KY, LON0 + x / KX)
}
/// Latitude and longitude \[deg\] to map coordinates \[m\].
pub fn from_latlon(lat: f64, lon: f64) -> (f64, f64) {
    ((lon - LON0) * KX, (lat - LAT0) * KY)
}
/// Site coordinates to island coordinates.
pub fn site_to_geo(x: f64, y: f64) -> (f64, f64) {
    (SITE.0 + x, SITE.1 + y)
}
/// Map coordinates to coordinates relative to the site \[m\].
pub fn geo_to_site(x: f64, y: f64) -> (f64, f64) {
    (x - SITE.0, y - SITE.1)
}
/// Distance of a map point from the site \[m\].
pub fn dist_to_site(x: f64, y: f64) -> f64 {
    (x - SITE.0).hypot(y - SITE.1)
}

/// What kind of place a map place is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaceKind {
    /// Town.
    Town,
    /// Village.
    Village,
    /// Port.
    Port,
    /// Airport.
    Airport,
    /// Hospital.
    Hospital,
    /// Fire.
    Fire,
    /// Police.
    Police,
    /// Office.
    Office,
    /// Peak.
    Peak,
}

impl PlaceKind {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "town" => Self::Town,
            "village" => Self::Village,
            "port" => Self::Port,
            "airport" => Self::Airport,
            "hospital" => Self::Hospital,
            "fire" => Self::Fire,
            "police" => Self::Police,
            "office" => Self::Office,
            "peak" => Self::Peak,
            _ => return None,
        })
    }
}

/// A named place on the island map.
#[derive(Clone, Debug)]
pub struct Place {
    /// Kind.
    pub kind: PlaceKind,
    /// X coordinate \[m\].
    pub x: f64,
    /// Y coordinate \[m\].
    pub y: f64,
    /// residents (towns, villages) or elevation \[m\] (peaks)
    pub n: u32,
    /// English text.
    pub en: String,
    /// Japanese name.
    pub ja: String,
}

/// Road class, which sets speed and capacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadClass {
    /// Trunk.
    Trunk,
    /// Primary.
    Primary,
    /// Secondary.
    Secondary,
    /// Tertiary.
    Tertiary,
}

impl RoadClass {
    /// free-flow speed \[km/h\]
    pub fn speed(self) -> f64 {
        match self {
            RoadClass::Trunk => 60.0,
            RoadClass::Primary => 50.0,
            RoadClass::Secondary => 40.0,
            RoadClass::Tertiary => 30.0,
        }
    }
    /// vehicles per km per lane before speed falls off
    pub fn capacity(self) -> f64 {
        match self {
            RoadClass::Trunk => 40.0,
            RoadClass::Primary => 32.0,
            RoadClass::Secondary => 25.0,
            RoadClass::Tertiary => 18.0,
        }
    }
}

/// A road link between two nodes of the road network.
#[derive(Clone, Debug)]
pub struct Edge {
    /// Minor radius \[m\].
    pub a: usize,
    /// B.
    pub b: usize,
    /// Class.
    pub class: RoadClass,
    /// Reference.
    pub reference: String,
    /// Name.
    pub name: String,
    /// polyline from node a to node b, end points included \[m\]
    pub pts: Vec<(f64, f64)>,
    /// Len.
    pub len: f64,
    /// lowest ground along the road \[m\]: coastal roads flood in a tsunami
    pub min_elev: f64,
    /// highest ground along the road \[m\]: mountain passes close in snow
    pub max_elev: f64,
}

impl Edge {
    /// Point at distance `s` from node `from` along the edge.
    pub fn point(&self, from: usize, s: f64) -> (f64, f64) {
        let s = if from == self.a { s } else { self.len - s }.clamp(0.0, self.len);
        let mut acc = 0.0;
        for w in self.pts.windows(2) {
            let l = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
            if acc + l >= s && l > 0.0 {
                let f = (s - acc) / l;
                return (w[0].0 + (w[1].0 - w[0].0) * f, w[0].1 + (w[1].1 - w[0].1) * f);
            }
            acc += l;
        }
        *self.pts.last().unwrap_or(&(0.0, 0.0))
    }
    /// Other.
    pub fn other(&self, n: usize) -> usize {
        if n == self.a { self.b } else { self.a }
    }
}

/// A ferry route from the island to the mainland.
#[derive(Clone, Debug)]
pub struct FerryRoute {
    /// Name.
    pub name: String,
    /// Japanese name.
    pub ja: String,
    /// Pts.
    pub pts: Vec<(f64, f64)>,
}

/// The island's digital elevation model.
pub struct Dem {
    /// Nx.
    pub nx: usize,
    /// Ny.
    pub ny: usize,
    /// X0.
    pub x0: f64,
    /// Y0.
    pub y0: f64,
    /// Cell.
    pub cell: f64,
    /// Height.
    pub h: Vec<f32>,
    /// Land.
    pub land: Vec<bool>,
}

impl Dem {
    fn raw(&self, i: usize, j: usize) -> f64 {
        f64::from(self.h[j.min(self.ny - 1) * self.nx + i.min(self.nx - 1)])
    }
    /// Ground (or sea floor) height \[m\], bilinear; the site platform is graded.
    pub fn height(&self, x: f64, y: f64) -> f64 {
        let fx = ((x - self.x0) / self.cell).clamp(0.0, (self.nx - 1) as f64);
        let fy = ((y - self.y0) / self.cell).clamp(0.0, (self.ny - 1) as f64);
        let (i, j) = (fx.floor() as usize, fy.floor() as usize);
        let (u, v) = (fx - i as f64, fy - j as f64);
        let h =
            self.raw(i, j) * (1.0 - u) * (1.0 - v) + self.raw(i + 1, j) * u * (1.0 - v) + self.raw(i, j + 1) * (1.0 - u) * v + self.raw(i + 1, j + 1) * u * v;
        let d = dist_to_site(x, y);
        if d < 1600.0 {
            let w = ((1600.0 - d) / 500.0).clamp(0.0, 1.0);
            h * (1.0 - w) + SITE_GRADE * w
        } else {
            h
        }
    }
    /// Whether land.
    pub fn is_land(&self, x: f64, y: f64) -> bool {
        let i = ((x - self.x0) / self.cell).round();
        let j = ((y - self.y0) / self.cell).round();
        if i < 0.0 || j < 0.0 || i as usize >= self.nx || j as usize >= self.ny {
            return false;
        }
        self.land[j as usize * self.nx + i as usize] || dist_to_site(x, y) < 1100.0
    }
}

/// The island geography: places, roads, ferry routes and terrain.
pub struct Geo {
    /// Places.
    pub places: Vec<Place>,
    /// Coast.
    pub coast: Vec<Vec<(f64, f64)>>,
    /// Nodes.
    pub nodes: Vec<(f64, f64)>,
    /// Edges.
    pub edges: Vec<Edge>,
    /// edges at each node
    pub adj: Vec<Vec<usize>>,
    /// Ferries.
    pub ferries: Vec<FerryRoute>,
    /// Dem.
    pub dem: Dem,
}

static GEO: OnceLock<Geo> = OnceLock::new();

/// The island, loaded once.
pub fn geo() -> &'static Geo {
    GEO.get_or_init(|| Geo::parse(include_str!("../data/sado.geo"), include_bytes!("../data/sado.dem")))
}

fn pt(s: &str) -> Option<(f64, f64)> {
    let (a, b) = s.split_once(',')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

impl Geo {
    fn parse(text: &str, dem: &[u8]) -> Geo {
        let u32_at = |o: usize| u32::from_le_bytes([dem[o], dem[o + 1], dem[o + 2], dem[o + 3]]);
        let f32_at = |o: usize| f32::from_le_bytes([dem[o], dem[o + 1], dem[o + 2], dem[o + 3]]);
        assert_eq!(&dem[0..4], b"SDEM");
        let (nx, ny) = (u32_at(4) as usize, u32_at(8) as usize);
        let (x0, y0, cell) = (f64::from(f32_at(12)), f64::from(f32_at(16)), f64::from(f32_at(20)));
        let h: Vec<f32> = (0..nx * ny).map(|k| f32::from(i16::from_le_bytes([dem[24 + 2 * k], dem[25 + 2 * k]]))).collect();
        let mut g = Geo {
            places: Vec::new(),
            coast: Vec::new(),
            nodes: Vec::new(),
            edges: Vec::new(),
            adj: Vec::new(),
            ferries: Vec::new(),
            dem: Dem { nx, ny, x0, y0, cell, h, land: vec![false; nx * ny] },
        };
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f[0] {
                "P" if f.len() >= 7 => {
                    if let Some(kind) = PlaceKind::parse(f[1]) {
                        g.places.push(Place {
                            kind,
                            x: f[2].parse().unwrap_or(0.0),
                            y: f[3].parse().unwrap_or(0.0),
                            n: f[4].parse().unwrap_or(0),
                            en: f[5].into(),
                            ja: f[6].into(),
                        });
                    }
                }
                "C" if f.len() >= 2 => g.coast.push(f[1].split(' ').filter_map(pt).collect()),
                "N" if f.len() >= 3 => g.nodes.push((f[1].parse().unwrap_or(0.0), f[2].parse().unwrap_or(0.0))),
                "E" if f.len() >= 6 => {
                    let a: usize = f[1].parse().unwrap_or(0);
                    let b: usize = f[2].parse().unwrap_or(0);
                    let class = match f[3] {
                        "0" => RoadClass::Trunk,
                        "1" => RoadClass::Primary,
                        "2" => RoadClass::Secondary,
                        _ => RoadClass::Tertiary,
                    };
                    let mut pts = vec![g.nodes[a]];
                    if f[5] != "-" {
                        pts.extend(f[5].split(' ').filter_map(pt));
                    }
                    pts.push(g.nodes[b]);
                    let len = pts.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum::<f64>().max(1.0);
                    let reference = if f[4] == "-" { String::new() } else { f[4].into() };
                    g.edges.push(Edge { a, b, class, reference, name: f.get(6).unwrap_or(&"").to_string(), pts, len, min_elev: 0.0, max_elev: 0.0 });
                }
                "F" if f.len() >= 3 => g.ferries.push(FerryRoute {
                    name: f[1].split('|').next().unwrap_or("").into(),
                    ja: f[1].split('|').nth(1).unwrap_or("").into(),
                    pts: f[2].split(' ').filter_map(pt).collect(),
                }),
                _ => {}
            }
        }
        // land mask: scanline fill of every coast ring (even-odd)
        for ring in &g.coast {
            if ring.len() < 3 {
                continue;
            }
            let (ymin, ymax) = ring.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
            let j0 = (((ymin - y0) / cell).ceil().max(0.0)) as usize;
            let j1 = (((ymax - y0) / cell).floor().min((ny - 1) as f64)).max(0.0) as usize;
            for j in j0..=j1 {
                let y = y0 + j as f64 * cell;
                let mut xs: Vec<f64> = Vec::new();
                for k in 0..ring.len() {
                    let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
                    if (p.1 <= y && q.1 > y) || (q.1 <= y && p.1 > y) {
                        xs.push(p.0 + (y - p.1) / (q.1 - p.1) * (q.0 - p.0));
                    }
                }
                xs.sort_by(f64::total_cmp);
                for pair in xs.chunks(2) {
                    if pair.len() < 2 {
                        continue;
                    }
                    let i0 = ((pair[0] - x0) / cell).ceil().max(0.0) as usize;
                    let i1 = ((pair[1] - x0) / cell).floor().min((nx - 1) as f64);
                    if i1 < 0.0 {
                        continue;
                    }
                    for i in i0..=(i1 as usize) {
                        let k = j * nx + i;
                        g.dem.land[k] = !g.dem.land[k];
                    }
                }
            }
        }
        // land is never below 1 m; sea never above -2 m
        for k in 0..nx * ny {
            if g.dem.land[k] {
                g.dem.h[k] = g.dem.h[k].max(1.0);
            } else {
                g.dem.h[k] = g.dem.h[k].min(-2.0);
            }
        }
        // a sea floor that deepens away from the coast (the tiles are flat offshore)
        let mut dist = vec![f32::MAX; nx * ny];
        let mut q = std::collections::VecDeque::new();
        for k in 0..nx * ny {
            if g.dem.land[k] {
                dist[k] = 0.0;
                q.push_back(k);
            }
        }
        while let Some(k) = q.pop_front() {
            let (i, j) = (k % nx, k / nx);
            for (di, dj) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (a, b) = (i as i64 + di, j as i64 + dj);
                if a < 0 || b < 0 || a >= nx as i64 || b >= ny as i64 {
                    continue;
                }
                let kk = b as usize * nx + a as usize;
                if dist[kk] > dist[k] + 1.0 {
                    dist[kk] = dist[k] + 1.0;
                    q.push_back(kk);
                }
            }
        }
        for k in 0..nx * ny {
            if !g.dem.land[k] {
                let d = dist[k] * cell as f32;
                g.dem.h[k] = g.dem.h[k].min(-2.0 - d * 0.02).max(-400.0);
            }
        }
        g.adj = vec![Vec::new(); g.nodes.len()];
        for (k, e) in g.edges.iter().enumerate() {
            g.adj[e.a].push(k);
            if e.b != e.a {
                g.adj[e.b].push(k);
            }
        }
        let elev: Vec<(f64, f64)> = g
            .edges
            .iter()
            .map(|e| {
                let mut lo = f64::MAX;
                let mut hi = f64::MIN;
                for k in 0..=8 {
                    let p = e.point(e.a, e.len * f64::from(k) / 8.0);
                    let h = g.dem.height(p.0, p.1);
                    lo = lo.min(h);
                    hi = hi.max(h);
                }
                (lo, hi)
            })
            .collect();
        for (e, (lo, hi)) in g.edges.iter_mut().zip(elev) {
            e.min_elev = lo;
            e.max_elev = hi;
        }
        g
    }

    /// Place.
    pub fn place(&self, en: &str) -> Option<&Place> {
        self.places.iter().find(|p| p.en == en)
    }

    /// Residential places (towns and villages).
    pub fn settlements(&self) -> impl Iterator<Item = &Place> {
        self.places.iter().filter(|p| matches!(p.kind, PlaceKind::Town | PlaceKind::Village))
    }

    /// Nearest node.
    pub fn nearest_node(&self, x: f64, y: f64) -> usize {
        // prefer nodes with roads attached
        (0..self.nodes.len())
            .filter(|&k| !self.adj[k].is_empty())
            .min_by(|&a, &b| {
                let da = (self.nodes[a].0 - x).hypot(self.nodes[a].1 - y);
                let db = (self.nodes[b].0 - x).hypot(self.nodes[b].1 - y);
                da.total_cmp(&db)
            })
            .unwrap_or(0)
    }

    /// Fastest route as a list of (edge, from node), using travel time with the
    /// given per-edge speed factor (0 = closed). None if unreachable.
    pub fn route(&self, from: usize, to: usize, factor: &dyn Fn(usize) -> f64) -> Option<Vec<(usize, usize)>> {
        #[derive(PartialEq)]
        struct S(f64, usize);
        impl Eq for S {}
        impl PartialOrd for S {
            fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for S {
            fn cmp(&self, o: &Self) -> std::cmp::Ordering {
                o.0.total_cmp(&self.0)
            }
        }
        let n = self.nodes.len();
        let mut best = vec![f64::INFINITY; n];
        let mut prev: Vec<Option<(usize, usize)>> = vec![None; n];
        let mut heap = BinaryHeap::new();
        best[from] = 0.0;
        heap.push(S(0.0, from));
        while let Some(S(c, u)) = heap.pop() {
            if u == to {
                break;
            }
            if c > best[u] {
                continue;
            }
            for &k in &self.adj[u] {
                let e = &self.edges[k];
                let f = factor(k);
                if f <= 0.01 {
                    continue;
                }
                let v = e.other(u);
                let nc = c + e.len / (e.class.speed() / 3.6 * f);
                if nc < best[v] {
                    best[v] = nc;
                    prev[v] = Some((k, u));
                    heap.push(S(nc, v));
                }
            }
        }
        if !best[to].is_finite() {
            return None;
        }
        let mut path = Vec::new();
        let mut at = to;
        while at != from {
            let (k, u) = prev[at]?;
            path.push((k, u));
            at = u;
        }
        path.reverse();
        Some(path)
    }

    /// Emergency planning zone of a point: 0 = PAZ, 1 = UPZ, 2 = outside.
    pub fn zone(x: f64, y: f64) -> u8 {
        let d = dist_to_site(x, y);
        if d <= PAZ {
            0
        } else if d <= UPZ {
            1
        } else {
            2
        }
    }
}
