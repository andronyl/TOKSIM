//! Shared site services: weather, cooling towers and water treatment, fire
//! water and the site fire brigade, site fires and flooding of low areas.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;
use crate::rng::Rng;

/// The weather.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Weather {
    /// dry-bulb \[C\]
    pub temp: f64,
    /// Humidity.
    pub humidity: f64,
    /// heatwave offset \[C\] (event)
    pub heat: f64,
    /// Heat target.
    pub heat_target: f64,
    /// event rain \[mm/h\] (storms, typhoons, flash floods)
    pub rain: f64,
    /// day of the year (set from the plant clock each step)
    #[serde(default)]
    pub doy: f64,
    /// wind at the met mast (speed m/s, from deg), set each step
    #[serde(default)]
    pub wind: (f64, f64),
    /// natural showers \[mm/h water equivalent\]
    #[serde(default)]
    pub showers: f64,
    /// Shower timer.
    #[serde(default)]
    pub shower_timer: f64,
    /// heavy-snow event: extra snowfall \[cm/h\]
    #[serde(default)]
    pub snow_event: f64,
    /// snowfall now \[cm/h\] and lying snow \[cm\]
    #[serde(default)]
    pub snowfall: f64,
    /// Snow cm.
    #[serde(default)]
    pub snow_cm: f64,
    /// significant wave height in the strait \[m\]
    #[serde(default)]
    pub wave_m: f64,
    /// salt deposit on outdoor insulators 0..1 (winter monsoon spray)
    #[serde(default)]
    pub salt: f64,
}

impl Weather {
    /// Create a new weather.
    pub fn new(doy: f64) -> Self {
        let t = super::climate::mean_temp(doy);
        Self {
            temp: t,
            humidity: 75.0,
            heat: 0.0,
            heat_target: 0.0,
            rain: 0.0,
            doy,
            wind: (6.0, 310.0),
            showers: 0.0,
            shower_timer: 0.0,
            snow_event: 0.0,
            snowfall: 0.0,
            snow_cm: if t < 5.0 { 25.0 } else { 0.0 },
            wave_m: 2.0,
            salt: 0.2,
        }
    }

    /// Total precipitation \[mm/h water equivalent\].
    pub fn precip(&self) -> f64 {
        self.rain + self.showers + self.snow_event
    }

    /// Advance the island weather by `dt` seconds.
    pub fn step(&mut self, dt: f64, hour: f64, rng: &mut Rng) {
        use super::climate;
        let doy = self.doy;
        self.heat += (self.heat_target - self.heat) * (dt / 3600.0).min(1.0);
        let diurnal = climate::diurnal(doy) * ((hour - 8.0) / 24.0 * std::f64::consts::TAU).sin();
        let base = climate::mean_temp(doy) + diurnal + self.heat;
        self.temp += (base - self.temp) * (dt / 900.0).min(1.0);
        // showers come and go in spells of 30-90 min
        self.shower_timer -= dt;
        if self.shower_timer <= 0.0 {
            self.shower_timer = 1800.0 + rng.random() * 3600.0;
            let m = climate::monsoon(doy);
            self.showers = if rng.random() < climate::wet_chance(doy) { (0.5 + rng.random() * 3.0) * (1.0 + m) } else { 0.0 };
        }
        let p = self.precip();
        let snowing = self.temp < 1.5;
        self.snowfall = if snowing { p * 1.1 } else { 0.0 };
        self.snow_cm += self.snowfall * dt / 3600.0;
        if self.temp > 0.5 || (!snowing && p > 0.0) {
            self.snow_cm -= ((self.temp - 0.5).max(0.0) * 0.25 + if snowing { 0.0 } else { p * 0.08 }) * dt / 3600.0;
        }
        self.snow_cm = self.snow_cm.clamp(0.0, 400.0);
        let (ws, wd) = self.wind;
        let wave = climate::wave_height(ws, wd);
        self.wave_m += (wave - self.wave_m) * (dt / 3600.0).min(1.0);
        // salt spray from on-shore gales; washed off by steady rain in calm weather
        if ws > 11.0 && ((250.0..=360.0).contains(&wd) || wd < 20.0) {
            self.salt += 0.12 * (ws - 11.0) / 10.0 * dt / 3600.0;
        } else if p > 2.0 && !snowing && ws < 8.0 {
            self.salt -= 0.3 * dt / 3600.0;
        } else {
            self.salt -= 0.004 * dt / 3600.0;
        }
        self.salt = self.salt.clamp(0.0, 1.0);
        let rh = (75.0 - 1.5 * (self.temp - 10.0) + p * 3.0).clamp(20.0, 98.0);
        self.humidity += (rh - self.humidity) * (dt / 900.0).min(1.0);
    }

    /// Wet bulb.
    pub fn wet_bulb(&self) -> f64 {
        // Stull's approximation
        let t = self.temp;
        let rh = self.humidity.clamp(5.0, 99.0);
        t * (0.151977 * (rh + 8.313659).sqrt()).atan() + (t + rh).atan() - (rh - 1.676331).atan() + 0.00391838 * rh.powf(1.5) * (0.023101 * rh).atan()
            - 4.686035
    }
}

/// A cooling tower cell.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TowerCell {
    /// Tag.
    pub tag: String,
    /// Whether fans.
    pub fans: bool,
    /// Whether it has failed.
    pub failed: bool,
}

/// Where the fire brigade is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrigadeState {
    /// Station.
    Station,
    /// Responding.
    Responding,
    /// On scene.
    OnScene,
    /// Returning.
    Returning,
}

/// Where on site a fire is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteFireLoc {
    /// 154 kV grid transformer SGT-1.
    Transformer,
    /// 154 kV grid transformer SGT-1.
    CryoHall,
    /// 154 kV grid transformer SGT-1.
    CoolingTower,
    /// 154 kV grid transformer SGT-1.
    WasteStore,
    /// 154 kV grid transformer SGT-1.
    HotCell,
}

impl SiteFireLoc {
    /// Every variant, in display order.
    pub const ALL: [SiteFireLoc; 5] =
        [SiteFireLoc::Transformer, SiteFireLoc::CryoHall, SiteFireLoc::CoolingTower, SiteFireLoc::WasteStore, SiteFireLoc::HotCell];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            SiteFireLoc::Transformer => "154 kV grid transformer SGT-1",
            SiteFireLoc::CryoHall => "cryoplant compressor hall",
            SiteFireLoc::CoolingTower => "cooling tower CT-2 fill",
            SiteFireLoc::WasteStore => "radioactive waste store",
            SiteFireLoc::HotCell => "isotope hot cell facility",
        }
    }
}

/// A fire on site.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SiteFire {
    /// Loc.
    pub loc: SiteFireLoc,
    /// Start time \[s\].
    pub t0: f64,
    /// Size.
    pub size: f64,
    /// Whether Outputs of the last step.
    pub out: bool,
}

/// A site area that can flood.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Area {
    /// HCR-18 shaft PX-4 sump.
    ColliderShaft,
    /// HCR-18 shaft PX-4 sump.
    SmrBasement,
    /// HCR-18 shaft PX-4 sump.
    CryoHall,
    /// HCR-18 shaft PX-4 sump.
    WasteStore,
}

impl Area {
    /// Every variant, in display order.
    pub const ALL: [Area; 4] = [Area::ColliderShaft, Area::SmrBasement, Area::CryoHall, Area::WasteStore];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            Area::ColliderShaft => "HCR-18 shaft PX-4 sump",
            Area::SmrBasement => "SBR-1 auxiliary building basement",
            Area::CryoHall => "cryoplant hall floor",
            Area::WasteStore => "waste store lower bay",
        }
    }
}

/// Flooding in one area.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FloodArea {
    /// Area.
    pub area: Area,
    /// water depth \[m\]
    pub level: f64,
    /// Whether pumps on.
    pub pumps_on: bool,
    /// Whether pump failed.
    pub pump_failed: bool,
    /// inflow \[m/h\]
    pub inflow: f64,
    /// Whether barrier.
    pub barrier: bool,
}

/// Site services: weather, cooling towers, fire brigade and flood protection.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Services {
    /// Weather.
    pub weather: Weather,
    /// Towers.
    pub towers: Vec<TowerCell>,
    /// heat to reject \[MW thermal\]
    pub heat_load: f64,
    /// Capacity.
    pub capacity: f64,
    /// cold water temperature \[C\]
    pub cw_temp: f64,
    /// Basin.
    pub basin: f64,
    /// Whether makeup on.
    pub makeup_on: bool,
    /// Conductivity.
    pub conductivity: f64,
    /// Whether biocide.
    pub biocide: bool,
    /// Legionella.
    pub legionella: f64,
    // fire protection
    /// Fire tank.
    pub fire_tank: f64,
    /// Whether fire pump electrical.
    pub fire_pump_elec: bool,
    /// Whether fire pump diesel.
    pub fire_pump_diesel: bool,
    /// Fire main bar.
    pub fire_main_bar: f64,
    /// Brigade.
    pub brigade: BrigadeState,
    /// Brigade timer.
    pub brigade_timer: f64,
    /// Brigade target.
    pub brigade_target: String,
    /// Brigade calls.
    pub brigade_calls: u32,
    /// Fires.
    pub fires: Vec<SiteFire>,
    /// Floods.
    #[serde(deserialize_with = "de_floods")]
    pub floods: Vec<FloodArea>,
    /// Whether it has power.
    pub powered: bool,
    /// Electrical power.
    pub p_elec: f64,
    /// Random number generator.
    pub rng: Rng,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            weather: Weather::new(13.0),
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
            floods: Area::ALL.iter().map(|&a| FloodArea::new(a)).collect(),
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
    /// SBR-1 basement flooded (AFW pump room) 0..1
    pub smr_basement: f64,
    /// Collider shaft.
    pub collider_shaft: f64,
    /// Cryogenic hall.
    pub cryo_hall: f64,
}

impl FloodArea {
    /// A dry area with its pumps running.
    pub fn new(area: Area) -> Self {
        FloodArea { area, level: 0.0, pumps_on: true, pump_failed: false, inflow: 0.0, barrier: false }
    }
}

fn de_floods<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<FloodArea>, D::Error> {
    let v = <Vec<FloodArea> as serde::Deserialize>::deserialize(d)?;
    Ok(crate::keyed::complete(v, &Area::ALL, |f| f.area, FloodArea::new))
}

impl Services {
    /// Flood.
    pub fn flood(&self, a: Area) -> &FloodArea {
        &self.floods[crate::keyed::slot(&Area::ALL, a)]
    }
    /// Mutable access to the flood.
    pub fn flood_mut(&mut self, a: Area) -> &mut FloodArea {
        &mut self.floods[crate::keyed::slot(&Area::ALL, a)]
    }

    /// Ignite.
    pub fn ignite(&mut self, loc: SiteFireLoc, t: f64, log: &mut EventLog) {
        if self.fires.iter().any(|f| f.loc == loc && !f.out) {
            return;
        }
        self.fires.push(SiteFire { loc, t0: t, size: 0.1, out: false });
        log.add(t, Severity::Alarm, "FIRE", format!("FIRE ALARM: {}", loc.label()));
    }

    /// Call brigade.
    pub fn call_brigade(&mut self, target: &str, t: f64, log: &mut EventLog) -> Result<String, crate::error::Refused> {
        match self.brigade {
            BrigadeState::Station | BrigadeState::Returning => {
                self.brigade = BrigadeState::Responding;
                self.brigade_timer = 6.0 * 60.0;
                self.brigade_target = target.into();
                self.brigade_calls += 1;
                log.add(t, Severity::Warn, "FIRE", format!("site fire brigade turned out to {target} (ETA 6 min)"));
                Ok("fire brigade responding".into())
            }
            _ => Err(format!("brigade already committed to {}", self.brigade_target).into()),
        }
    }

    /// Active fires.
    pub fn active_fires(&self) -> usize {
        self.fires.iter().filter(|f| !f.out).count()
    }

    /// `tok_fire`: a fire is burning in the LSC; `heat` = (SMR condenser, LSC, cryo, collider) heat to reject \[MW\]
    pub fn step(&mut self, dt: f64, t: f64, hour: f64, heat: [f64; 4], tok_fire: Option<String>, log: &mut EventLog) -> ServiceEffects {
        // ---- weather
        self.weather.step(dt, hour, &mut self.rng);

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
        for f in &mut self.floods {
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
            1.5 + 0.35 * fans
                + 3.0
                + if self.makeup_on { 0.4 } else { 0.0 }
                + if self.fire_pump_elec { 0.9 } else { 0.0 }
                + self.floods.iter().filter(|f| f.pumps_on).count() as f64 * 0.05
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
