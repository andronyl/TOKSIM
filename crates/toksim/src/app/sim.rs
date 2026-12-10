//! Simulation thread: advances the whole site in real time (or faster)
//! independent of the display and of network clients, so a slow frame never
//! stalls the plant.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use toksim_core::engine::DT;
use toksim_core::site::Site;

use crate::persist::{self, Facility};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SimCtrl {
    /// simulated seconds per wall second; 0 = as fast as possible
    pub speed: f64,
    pub frozen: bool,
    /// measured real-time factor
    pub rtf: f64,
    pub step_us: f64,
    /// fast time: simulated seconds still to run at maximum speed (instructor)
    pub fast_time: f64,
}

/// Simulator (instructor) controls; also sent over the network.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SimControl {
    Speed(f64),
    Freeze(bool),
    FastTime(f64),
    Reset(Facility),
    SaveIc(String),
    LoadIc(String),
    LoadScenario(String),
    Save,
    /// start a training exercise / scored scenario (the career site is saved first)
    StartScenario(String),
    /// end the running scenario now and score it
    EndScenario,
    /// leave the scenario and reload the saved site
    ReturnToSite,
}

pub struct Sim {
    pub site: Arc<Mutex<Site>>,
    pub ctrl: Arc<Mutex<SimCtrl>>,
    quit: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Sim {
    /// Start the simulation thread. Fails only if the OS refuses a new thread.
    pub fn start(site: Site) -> std::io::Result<Self> {
        let site = Arc::new(Mutex::new(site));
        crate::crash::watch(&site);
        let ctrl = Arc::new(Mutex::new(SimCtrl { speed: 1.0, ..Default::default() }));
        let quit = Arc::new(AtomicBool::new(false));
        let (s2, c2, q2) = (site.clone(), ctrl.clone(), quit.clone());
        let handle = std::thread::Builder::new().name("toksim-sim".into()).spawn(move || run(s2, c2, q2))?;
        Ok(Self { site, ctrl, quit, handle: Some(handle) })
    }

    pub fn lock(&self) -> MutexGuard<'_, Site> {
        self.site.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn ctrl(&self) -> MutexGuard<'_, SimCtrl> {
        self.ctrl.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Drop for Sim {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Apply a simulator control on the machine that runs the site.
pub fn apply(site: &Mutex<Site>, ctrl: &Mutex<SimCtrl>, c: SimControl) -> Result<String, String> {
    let lock = || site.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let lockc = || ctrl.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match c {
        SimControl::Speed(v) => {
            let mut c = lockc();
            c.speed = v.max(0.0);
            c.frozen = false;
            Ok(if v == 0.0 { "simulator at maximum speed".into() } else { format!("simulator speed {v}x") })
        }
        SimControl::Freeze(f) => {
            lockc().frozen = f;
            Ok(if f { "SIMULATOR FROZEN".into() } else { "simulator running".into() })
        }
        SimControl::FastTime(s) => {
            lockc().fast_time = s.max(0.0);
            Ok(format!("fast time: {:.1} h", s / 3600.0))
        }
        SimControl::Reset(which) => {
            let mut s = lock();
            persist::reset_site(&mut s, which);
            Ok(format!("IC-0 loaded for {which:?} (previous state backed up)"))
        }
        SimControl::SaveIc(name) => {
            let s = lock();
            persist::save_ic(&s, &name).map(|p| format!("IC saved to {}", p.display()))
        }
        SimControl::LoadIc(name) => {
            let path = persist::ic_dir().join(format!("{}.site", name.replace(['/', '\\', '.'], "_")));
            let new = persist::load_ic(&path)?;
            *lock() = new;
            Ok(format!("IC {name} loaded"))
        }
        SimControl::LoadScenario(name) => {
            let cfg = toksim_core::config::resolve(&name).map_err(|e| e.to_string())?;
            let mut s = lock();
            let _ = persist::save(&s.tok);
            let (tok, msg) = persist::load_or_new(cfg, false);
            s.tok = tok;
            s.col.plant_time = s.tok.plant_time;
            s.smr.plant_time = s.tok.plant_time;
            Ok(msg)
        }
        SimControl::Save => {
            let s = lock();
            if s.scenario.is_some() {
                return Ok(String::new());
            }
            persist::save_site(&s).map(|p| format!("site saved ({})", p.display()))
        }
        SimControl::StartScenario(id) => {
            {
                let s = lock();
                if s.scenario.is_none() {
                    persist::save_site(&s)?;
                }
            }
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
            // build the scenario site outside the lock (setups can take seconds)
            let new = toksim_core::scenario::start(&id, seed).map_err(|e| e.to_string())?;
            let title = new.scenario.as_ref().and_then(toksim_core::scenario::ScenarioRun::def).map_or("", |d| d.title);
            let msg = format!("scenario started: {title}");
            *lock() = new;
            lockc().frozen = false;
            Ok(msg)
        }
        SimControl::EndScenario => {
            let mut s = lock();
            let mut r = s.scenario.take().ok_or("no scenario running")?;
            r.abandon(&s);
            let sc = r.score();
            s.scenario = Some(r);
            Ok(format!("run ended: {} / {} points, grade {}", sc.points, sc.max, sc.grade))
        }
        SimControl::ReturnToSite => {
            let cfg = toksim_core::config::resolve(toksim_core::scenario::SCENARIO_TOKAMAK).map_err(|e| e.to_string())?;
            let (site, msg) = persist::load_site(cfg, false);
            *lock() = site;
            Ok(format!("back to the site: {msg}"))
        }
    }
}

fn run(site: Arc<Mutex<Site>>, ctrl: Arc<Mutex<SimCtrl>>, quit: Arc<AtomicBool>) {
    let mut last = Instant::now();
    let mut debt = 0.0f64;
    let mut acc_sim = 0.0;
    let mut acc_wall = 0.0;
    let mut us_avg = 0.0;
    while !quit.load(Ordering::Relaxed) {
        let now = Instant::now();
        let wall_dt = (now - last).as_secs_f64().min(0.25);
        last = now;
        let (speed, frozen, fast) = {
            let c = ctrl.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            (c.speed, c.frozen, c.fast_time)
        };
        if frozen {
            std::thread::sleep(Duration::from_millis(10));
            let mut c = ctrl.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            c.rtf = 0.0;
            continue;
        }
        let budget = Duration::from_millis(12);
        let t0 = Instant::now();
        let stepped;
        let mut n = 0u32;
        {
            let mut s = site.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let sim0 = s.t();
            if fast > 0.0 || speed <= 0.0 {
                while t0.elapsed() < budget {
                    for _ in 0..20 {
                        s.step();
                        n += 1;
                    }
                }
            } else {
                let target = sim0 + speed * wall_dt + debt;
                while s.t() < target - 1e-9 && t0.elapsed() < budget {
                    s.step();
                    n += 1;
                }
                // carry both lag and overshoot (a step is 10 ms of plant time)
                debt = (target - s.t()).clamp(-2.0 * DT, 0.5 * speed.max(DT));
            }
            stepped = s.t() - sim0;
        }
        if n > 0 {
            let us = t0.elapsed().as_secs_f64() * 1e6 / f64::from(n);
            us_avg += (us - us_avg) * 0.05;
        }
        {
            let mut c = ctrl.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            c.step_us = us_avg;
            if c.fast_time > 0.0 {
                c.fast_time = (c.fast_time - stepped).max(0.0);
            }
        }
        acc_sim += stepped;
        acc_wall += wall_dt;
        if acc_wall > 0.5 {
            let mut c = ctrl.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            c.rtf = acc_sim / acc_wall;
            acc_sim = 0.0;
            acc_wall = 0.0;
        }
        // leave the lock free for the display and the network between batches
        std::thread::sleep(Duration::from_millis(if speed <= 0.0 || fast > 0.0 { 1 } else { 4 }));
    }
}
