//! The dedicated site server (`toksim server`): runs the site headless, serves
//! workstations, saves periodically, answers health checks and shuts down
//! cleanly on SIGINT/SIGTERM (or a Windows service stop), saving first.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use toksim_core::site::Site;

use crate::app::sim::{Sim, SimCtrl};
use crate::appconfig::AppConfig;
use crate::net::Server;

/// What the health endpoint reports.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Health {
    /// "ok", or "degraded" when the simulation lags or saving fails.
    pub status: &'static str,
    /// TOKSIM version.
    pub version: &'static str,
    /// Seconds since the server started.
    pub uptime_s: u64,
    /// Connected stations.
    pub stations: u64,
    /// Plant time [s].
    pub plant_time: f64,
    /// Measured real-time factor.
    pub rtf: f64,
    /// Whether the instructor froze the simulation.
    pub frozen: bool,
    /// Seconds since the last successful save.
    pub last_save_age_s: u64,
    /// The last save error, if the last save failed.
    pub save_error: Option<String>,
}

struct State {
    site: Arc<Mutex<Site>>,
    ctrl: Arc<Mutex<SimCtrl>>,
    server: Mutex<Option<Arc<Server>>>,
    started: Instant,
    last_save: Mutex<(Instant, Option<String>)>,
    speed: f64,
}

impl State {
    fn health(&self) -> Health {
        let plant_time = self.site.lock().unwrap_or_else(PoisonError::into_inner).t();
        let c = self.ctrl.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let (saved, err) = self.last_save.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let stations = self.server.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map_or(0, |s| s.clients());
        let lagging = !c.frozen && self.speed > 0.0 && self.started.elapsed() > Duration::from_secs(30) && c.rtf < 0.5 * self.speed;
        Health {
            status: if lagging || err.is_some() { "degraded" } else { "ok" },
            version: toksim_core::VERSION,
            uptime_s: self.started.elapsed().as_secs(),
            stations,
            plant_time,
            rtf: c.rtf,
            frozen: c.frozen,
            last_save_age_s: saved.elapsed().as_secs(),
            save_error: err,
        }
    }
}

/// Answer one HTTP request: `GET /health` (always 200 while the process runs,
/// with the details) and `GET /ready` (200 once serving, 503 before).
fn answer(stream: &mut TcpStream, st: &State) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    // read the whole request header (it may arrive in pieces): closing the
    // socket with unread bytes would make the kernel reset the connection
    let mut buf = Vec::with_capacity(512);
    let mut chunk = [0u8; 512];
    while buf.len() < 8192 && !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let req = String::from_utf8_lossy(&buf);
    let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
    let (code, body) = match path {
        "/health" | "/healthz" => (200, serde_json::to_string(&st.health()).unwrap_or_default()),
        "/ready" | "/readyz" => {
            if st.server.lock().unwrap_or_else(PoisonError::into_inner).is_some() {
                (200, "{\"ready\":true}".to_string())
            } else {
                (503, "{\"ready\":false}".to_string())
            }
        }
        _ => (404, "{\"error\":\"not found\"}".to_string()),
    };
    let reason = match code {
        200 => "OK",
        503 => "Service Unavailable",
        _ => "Not Found",
    };
    let resp = format!("HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn health_endpoint(bind: &str, st: Arc<State>, quit: Arc<AtomicBool>) -> Result<(), String> {
    let l = TcpListener::bind(bind).map_err(|e| format!("health endpoint on {bind}: {e}"))?;
    tracing::info!(%bind, "health endpoint at /health and /ready");
    std::thread::Builder::new()
        .name("toksim-health".into())
        .spawn(move || {
            for mut s in l.incoming().flatten() {
                if quit.load(Ordering::Relaxed) {
                    break;
                }
                answer(&mut s, &st);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Query a health endpoint (for container health checks). Exit code 0 when ok.
pub fn probe(addr: &str) -> i32 {
    let res = (|| -> std::io::Result<String> {
        let sa = std::net::ToSocketAddrs::to_socket_addrs(addr)?.next().ok_or_else(|| std::io::Error::other("no address"))?;
        let mut s = TcpStream::connect_timeout(&sa, Duration::from_secs(3))?;
        s.set_read_timeout(Some(Duration::from_secs(3)))?;
        s.write_all(format!("GET /health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n").as_bytes())?;
        let mut out = String::new();
        s.read_to_string(&mut out)?;
        Ok(out)
    })();
    match res {
        Ok(r) if r.starts_with("HTTP/1.1 200") => {
            println!("{}", r.split("\r\n\r\n").nth(1).unwrap_or(""));
            i32::from(r.contains("\"degraded\""))
        }
        Ok(r) => {
            eprintln!("toksim: health check failed: {}", r.lines().next().unwrap_or(""));
            1
        }
        Err(e) => {
            eprintln!("toksim: health check failed: {e}");
            1
        }
    }
}

fn save(st: &State) {
    let r = crate::persist::save_site(&st.site.lock().unwrap_or_else(PoisonError::into_inner));
    let mut ls = st.last_save.lock().unwrap_or_else(PoisonError::into_inner);
    match r {
        Ok(p) => {
            *ls = (Instant::now(), None);
            tracing::debug!(file = %p.display(), "site saved");
        }
        Err(e) => {
            tracing::error!(error = %e, "site save failed");
            ls.1 = Some(e);
        }
    }
}

/// Run the dedicated server until `quit` is set (signal or service stop).
/// Returns the process exit code.
pub fn run(cfg: &AppConfig, fresh: bool, quit: &Arc<AtomicBool>) -> i32 {
    let password = match cfg.password() {
        Ok(p) => p,
        Err(e) => {
            tracing::error!(error = %e, "cannot read the password file");
            return 2;
        }
    };
    let tok = match toksim_core::config::resolve(&cfg.server.scenario) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "bad scenario");
            return 2;
        }
    };
    let (site, msg) = crate::persist::load_site(tok, fresh);
    tracing::info!("{msg}");
    let sim = match Sim::start(site) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "cannot start the simulation thread");
            return 2;
        }
    };
    sim.ctrl().speed = cfg.server.speed;
    let st = Arc::new(State {
        site: sim.site.clone(),
        ctrl: sim.ctrl.clone(),
        server: Mutex::new(None),
        started: Instant::now(),
        last_save: Mutex::new((Instant::now(), None)),
        speed: cfg.server.speed,
    });
    if cfg.server.health_port != 0
        && let Err(e) = health_endpoint(&format!("{}:{}", cfg.server.health_bind, cfg.server.health_port), st.clone(), quit.clone())
    {
        tracing::error!("{e}");
        return 1;
    }
    let addr = format!("{}:{}", cfg.server.bind, cfg.server.port);
    let server = match Server::start_with(sim.site.clone(), sim.ctrl.clone(), &addr, &password, None, cfg.limits.server_limits()) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            tracing::error!("{e}");
            return 1;
        }
    };
    *st.server.lock().unwrap_or_else(PoisonError::into_inner) = Some(server.clone());
    tracing::info!(
        version = toksim_core::VERSION,
        addr = %server.addr,
        password = if password.is_empty() { "none" } else { "set" },
        "TOKSIM site server ready; workstations: toksim join <host>:{}",
        cfg.server.port
    );
    let mut last_save = Instant::now();
    let mut last_status = Instant::now();
    while !quit.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(200));
        for m in server.drain_log() {
            tracing::info!("{m}");
        }
        if last_status.elapsed() >= Duration::from_secs(cfg.server.status_secs.max(1)) {
            last_status = Instant::now();
            let h = st.health();
            let s = sim.lock();
            tracing::info!(
                clock = %s.clock(),
                rtf = format!("{:.2}", h.rtf),
                stations = h.stations,
                tokamak = s.tok.phase.label(),
                collider = s.col.mode.label(),
                sbr1 = format!("{:.0}%{}", s.smr.v.n * 100.0, if s.smr.tripped { " tripped" } else { "" }),
                emergency = s.emergency().0,
                "status"
            );
        }
        if last_save.elapsed() >= Duration::from_secs(cfg.server.autosave_secs) {
            last_save = Instant::now();
            save(&st);
        }
    }
    tracing::info!("shutting down: saving the site");
    server.stop();
    save(&st);
    let ok = st.last_save.lock().unwrap_or_else(PoisonError::into_inner).1.is_none();
    drop(sim);
    tracing::info!("stopped");
    i32::from(!ok)
}

/// Install SIGINT/SIGTERM handling that asks [`run`] to stop.
pub fn quit_on_signal() -> Arc<AtomicBool> {
    let quit = Arc::new(AtomicBool::new(false));
    let q = quit.clone();
    let _ = ctrlc::set_handler(move || {
        if q.swap(true, Ordering::Relaxed) {
            // a second signal while saving: give up at once
            std::process::exit(130);
        }
    });
    quit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_health_and_stops_cleanly() {
        let data = std::env::temp_dir().join(format!("toksim-svc-{}", std::process::id()));
        toksim_core::engine::archive::set_data_dir(data.clone());
        let mut cfg = AppConfig::default();
        cfg.server.scenario = "compact-hts".into();
        cfg.server.bind = "127.0.0.1".into();
        cfg.server.port = 47_391;
        cfg.server.health_port = 47_392;
        cfg.server.autosave_secs = 5;
        let quit = Arc::new(AtomicBool::new(false));
        let q = quit.clone();
        let cfg2 = cfg.clone();
        let h = std::thread::spawn(move || run(&cfg2, true, &q));
        let mut ok = false;
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(100));
            if probe("127.0.0.1:47392") == 0 {
                ok = true;
                break;
            }
        }
        assert!(ok, "health endpoint never answered");
        // back-to-back probes, as container health checks do: none may be reset
        for _ in 0..30 {
            assert_eq!(probe("127.0.0.1:47392"), 0);
        }
        let c = crate::net::Client::connect(
            "127.0.0.1:47391",
            &toksim_core::site::Operator {
                name: "t".into(),
                role: toksim_core::engine::Role::Operator,
                desk: toksim_core::site::Desk::Supervisor,
                team: String::new(),
            },
            "",
        )
        .unwrap();
        assert!(c.connected());
        quit.store(true, Ordering::Relaxed);
        assert_eq!(h.join().unwrap(), 0);
        let _ = std::fs::remove_dir_all(data);
    }
}
