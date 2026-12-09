//! Shared site services: weather, cooling towers and water treatment, fire
//! water and the site fire brigade, site fires and flooding of low areas.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;
use crate::rng::Rng;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Weather {
    /// dry-bulb [C]
    pub temp: f64,
    pub humidity: f64,
    /// heatwave offset [C] (event)
    pub heat: f64,
    pub heat_target: f64,
    /// rain [mm/h]
    pub rain: f64,
}

impl Weather {
    pub fn wet_bulb(&self) -> f64 {
        // Stull's approximation
        let t = self.temp;
        let rh = self.humidity.clamp(5.0, 99.0);
        t * (0.151977 * (rh + 8.313659).sqrt()).atan() + (t + rh).atan() - (rh - 1.676331).atan() + 0.00391838 * rh.powf(1.5) * (0.023101 * rh).atan() - 4.686035
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TowerCell {
    pub tag: String,
    pub fans: bool,
    pub failed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrigadeState {
    Station,
    Responding,
    OnScene,
    Returning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteFireLoc {
    Transformer,
    CryoHall,
    CoolingTower,
    WasteStore,
    HotCell,
}

impl SiteFireLoc {
    pub const ALL: [SiteFireLoc; 5] = [SiteFireLoc::Transformer, SiteFireLoc::CryoHall, SiteFireLoc::CoolingTower, SiteFireLoc::WasteStore, SiteFireLoc::HotCell];
    pub fn label(self) -> &'static str {
        match self {
            SiteFireLoc::Transformer => "400 kV grid transformer SGT-1",
            SiteFireLoc::CryoHall => "cryoplant compressor hall",
            SiteFireLoc::CoolingTower => "cooling tower CT-2 fill",
            SiteFireLoc::WasteStore => "radioactive waste store",
            SiteFireLoc::HotCell => "isotope hot cell facility",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SiteFire {
    pub loc: SiteFireLoc,
    pub t0: f64,
    pub size: f64,
    pub out: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Area {
    ColliderShaft,
    SmrBasement,
    CryoHall,
    WasteStore,
}

impl Area {
    pub const ALL: [Area; 4] = [Area::ColliderShaft, Area::SmrBasement, Area::CryoHall, Area::WasteStore];
    pub fn label(self) -> &'static str {
        match self {
            Area::ColliderShaft => "HCR-18 shaft PX-4 sump",
            Area::SmrBasement => "SMR-1 auxiliary building basement",
            Area::CryoHall => "cryoplant hall floor",
            Area::WasteStore => "waste store lower bay",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FloodArea {
    pub area: Area,
    /// water depth [m]
    pub level: f64,
    pub pumps_on: bool,
    pub pump_failed: bool,
    /// inflow [m/h]
    pub inflow: f64,
    pub barrier: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Services {
    pub weather: Weather,
    pub towers: Vec<TowerCell>,
    /// heat to reject [MW thermal]
    pub heat_load: f64,
    pub capacity: f64,
    /// cold water temperature [C]
    pub cw_temp: f64,
    pub basin: f64,
    pub makeup_on: bool,
    pub conductivity: f64,
    pub biocide: bool,
    pub legionella: f64,
    // fire protection
    pub fire_tank: f64,
    pub fire_pump_elec: bool,
    pub fire_pump_diesel: bool,
    pub fire_main_bar: f64,
    pub brigade: BrigadeState,
    pub brigade_timer: f64,
    pub brigade_target: String,
    pub brigade_calls: u32,
    pub fires: Vec<SiteFire>,
    pub floods: Vec<FloodArea>,
    pub powered: bool,
    pub p_elec: f64,
    pub rng: Rng,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            weather: Weather { temp: 14.0, humidity: 65.0, heat: 0.0, heat_target: 0.0, rain: 0.0 },
            towers: (0..4).map(|i| TowerCell { tag: format!("CT-{}", i + 1), fans: i < 3, failed: false }).collect(),
            heat_load: 0.0,
            capacity: 0.0,
            cw_temp: 22.0,
            basin: 0.8,
            makeup_on: true,
            conductivity: 900.0,
            biocide: true,
            legionella: 50.0,
            fire_tank: 1.0,
            fire_pump_elec: false,
            fire_pump_diesel: false,
            fire_main_bar: 9.0,
            brigade: BrigadeState::Station,
            brigade_timer: 0.0,
            brigade_target: String::new(),
            brigade_calls: 0,
            fires: Vec::new(),
            floods: Area::ALL.iter().map(|&a| FloodArea { area: a, level: 0.0, pumps_on: true, pump_failed: false, inflow: 0.0, barrier: false }).collect(),
            powered: true,
            p_elec: 0.0,
            rng: Rng::new(0x5E7C, 11),
        }
    }
}

/// What the services hand back to the plants.
#[derive(Clone, Copy, Debug)]
pub struct ServiceEffects {
    /// SMR condenser performance (1 = design)
    pub smr_cw: f64,
    /// cryoplant aftercooler performance
    pub cryo_cooling: f64,
    /// SMR-1 basement flooded (AFW pump room) 0..1
    pub smr_basement: f64,
    pub collider_shaft: f64,
    pub cryo_hall: f64,
}

impl Services {
    pub fn flood(&self, a: Area) -> &FloodArea {
        self.floods.iter().find(|f| f.area == a).expect("area")
    }
    pub fn flood_mut(&mut self, a: Area) -> &mut FloodArea {
        self.floods.iter_mut().find(|f| f.area == a).expect("area")
    }

    pub fn ignite(&mut self, loc: SiteFireLoc, t: f64, log: &mut EventLog) {
        if self.fires.iter().any(|f| f.loc == loc && !f.out) {
            return;
        }
        self.fires.push(SiteFire { loc, t0: t, size: 0.1, out: false });
        log.add(t, Severity::Alarm, "FIRE", format!("FIRE ALARM: {}", loc.label()));
    }

    pub fn call_brigade(&mut self, target: &str, t: f64, log: &mut EventLog) -> Result<String, String> {
        match self.brigade {
            BrigadeState::Station | BrigadeState::Returning => {
                self.brigade = BrigadeState::Responding;
                self.brigade_timer = 6.0 * 60.0;
                self.brigade_target = target.into();
                self.brigade_calls += 1;
                log.add(t, Severity::Warn, "FIRE", format!("site fire brigade turned out to {target} (ETA 6 min)"));
                Ok("fire brigade responding".into())
            }
            _ => Err(format!("brigade already committed to {}", self.brigade_target)),
        }
    }

    pub fn active_fires(&self) -> usize {
        self.fires.iter().filter(|f| !f.out).count()
    }

    /// `tok_fire`: a fire is burning in the LSC; `heat` = (SMR condenser, LSC, cryo, collider) heat to reject [MW]
    pub fn step(&mut self, dt: f64, t: f64, hour: f64, heat: [f64; 4], tok_fire: Option<String>, log: &mut EventLog) -> ServiceEffects {
        // ---- weather
        let w = &mut self.weather;
        w.heat += (w.heat_target - w.heat) * (dt / 3600.0).min(1.0);
        let diurnal = 6.0 * ((hour - 9.0) / 24.0 * std::f64::consts::TAU).sin();
        let base = 14.0 + diurnal + w.heat;
        w.temp += (base - w.temp) * (dt / 900.0).min(1.0);
        let rh = (70.0 - 1.5 * (w.temp - 14.0) + w.rain * 3.0).clamp(20.0, 98.0);
        w.humidity += (rh - w.humidity) * (dt / 900.0).min(1.0);

        // ---- cooling towers
        let powered = self.powered;
        self.heat_load = heat.iter().sum();
        let cells = self.towers.iter().filter(|c| !c.failed).count() as f64;
        let fans = self.towers.iter().filter(|c| c.fans && !c.failed).count() as f64;
        let per_cell = 90.0 * if powered { 1.0 } else { 0.25 };
        // natural draught only without fans
        self.capacity = per_cell * (fans + 0.25 * (cells - fans)) * if self.legionella > 1000.0 { 0.0 } else { 1.0 };
        let wb = self.weather.wet_bulb();
        let ratio = self.heat_load / self.capacity.max(1.0);
        let approach = 4.0 + 6.0 * ratio + 25.0 * (ratio - 1.0).max(0.0);
        let range = 8.0 * ratio.min(1.5);
        let cw = wb + approach + range * 0.3;
        self.cw_temp += (cw - self.cw_temp) * (dt / 300.0).min(1.0);
        // basin and chemistry
        let evap = self.heat_load / 2400.0; // m3/s ~ MW / latent
        let makeup = if self.makeup_on && powered { 0.12 } else { 0.0 };
        self.basin = (self.basin + (makeup - evap * 0.9 - 0.01) * dt / 3000.0).clamp(0.0, 1.0);
        let conc = if makeup > 0.0 { 1.0 } else { 3.0 };
        self.conductivity += ((800.0 + 150.0 * ratio) * conc - self.conductivity) * (dt / 7200.0).min(1.0);
        let growth = (self.cw_temp - 24.0).max(0.0) * if self.biocide && powered { 0.02 } else { 0.25 };
        let kill = if self.biocide && powered { 0.3 } else { 0.0 };
        self.legionella = (self.legionella * (1.0 + (growth - kill) * dt / 3600.0)).clamp(10.0, 1.0e5);
        if self.basin < 0.05 {
            self.capacity = 0.0;
        }

        // ---- floods
        for f in self.floods.iter_mut() {
            let pump = if f.pumps_on && !f.pump_failed && powered { 0.8 } else { 0.0 };
            let inflow = if f.barrier { f.inflow * 0.2 } else { f.inflow } + self.weather.rain * 0.002;
            f.level = (f.level + (inflow - pump) * dt / 3600.0).clamp(0.0, 3.0);
        }

        // ---- fires: LSC fires call the brigade automatically
        if let Some(zone) = tok_fire
            && self.brigade == BrigadeState::Station
        {
            let _ = self.call_brigade(&zone, t, log);
        }
        let any_fire = self.active_fires() > 0;
        if any_fire && self.brigade == BrigadeState::Station {
            let loc = self.fires.iter().find(|f| !f.out).map(|f| f.loc.label().to_string()).unwrap_or_default();
            let _ = self.call_brigade(&loc, t, log);
        }
        // fire water: jockey keeps the main up; the pumps start on demand
        let demand = any_fire || self.brigade == BrigadeState::OnScene;
        self.fire_pump_elec = demand && powered;
        self.fire_pump_diesel = demand && !powered;
        let flow = if demand { 0.002 } else { 0.0 };
        self.fire_tank = (self.fire_tank - flow * dt / 60.0 + if !demand && powered { 0.0005 * dt / 60.0 } else { 0.0 }).clamp(0.0, 1.0);
        self.fire_main_bar = if self.fire_tank <= 0.0 {
            0.5
        } else if self.fire_pump_elec || self.fire_pump_diesel {
            10.5
        } else {
            9.0
        };
        match self.brigade {
            BrigadeState::Responding => {
                self.brigade_timer -= dt;
                if self.brigade_timer <= 0.0 {
                    self.brigade = BrigadeState::OnScene;
                    self.brigade_timer = 0.0;
                    log.add(t, Severity::Info, "FIRE", format!("fire brigade in attendance at {}", self.brigade_target));
                }
            }
            BrigadeState::OnScene => {
                self.brigade_timer += dt;
                if !any_fire && self.brigade_timer > 15.0 * 60.0 {
                    self.brigade = BrigadeState::Returning;
                    self.brigade_timer = 10.0 * 60.0;
                    log.add(t, Severity::Info, "FIRE", "fire brigade: stop message, returning to station");
                }
            }
            BrigadeState::Returning => {
                self.brigade_timer -= dt;
                if self.brigade_timer <= 0.0 {
                    self.brigade = BrigadeState::Station;
                }
            }
            BrigadeState::Station => {}
        }
        let on_scene = self.brigade == BrigadeState::OnScene && self.fire_main_bar > 2.0;
        for f in self.fires.iter_mut().filter(|f| !f.out) {
            if on_scene {
                f.size -= dt / 600.0;
            } else {
                f.size += dt / 1200.0;
            }
            f.size = f.size.min(1.0);
            if f.size <= 0.0 {
                f.out = true;
                log.add(t, Severity::Info, "FIRE", format!("fire extinguished: {}", f.loc.label()));
            }
        }
        self.fires.retain(|f| !f.out || t - f.t0 < 6.0 * 3600.0);
        // a cooling tower fire takes its cell out
        if self.fires.iter().any(|f| f.loc == SiteFireLoc::CoolingTower && !f.out && f.size > 0.5) {
            self.towers[1].failed = true;
        }

        self.p_elec = if powered {
            1.5 + 0.35 * fans + 3.0 + if self.makeup_on { 0.4 } else { 0.0 } + if self.fire_pump_elec { 0.9 } else { 0.0 } + self.floods.iter().filter(|f| f.pumps_on).count() as f64 * 0.05
        } else {
            0.0
        };

        let cw_factor = (1.0 - (self.cw_temp - 26.0).max(0.0) / 14.0).clamp(0.0, 1.05);
        ServiceEffects {
            smr_cw: if self.capacity <= 0.0 { 0.0 } else { cw_factor },
            cryo_cooling: (1.0 - (self.cw_temp - 28.0).max(0.0) / 20.0).clamp(0.2, 1.0),
            smr_basement: (self.flood(Area::SmrBasement).level / 0.6).clamp(0.0, 1.0),
            collider_shaft: (self.flood(Area::ColliderShaft).level / 1.0).clamp(0.0, 1.0),
            cryo_hall: (self.flood(Area::CryoHall).level / 0.4).clamp(0.0, 1.0),
        }
    }
}
