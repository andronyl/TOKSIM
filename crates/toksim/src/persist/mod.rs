//! Persistent plant state: one plant per scenario, saved automatically.
//!
//! Files are written atomically with rotating backups ([`atomic`]) in a
//! versioned envelope ([`format`]); a file that cannot be read is replaced by
//! its newest readable backup before anything starts fresh.
pub mod atomic;
pub mod format;

use std::path::{Path, PathBuf};

use format::{SaveError, kind};

use toksim_core::config::Config;
use toksim_core::engine::Engine;
use toksim_core::engine::archive::data_dir;

pub fn plant_path(cfg: &Config) -> PathBuf {
    data_dir().join("plants").join(format!("{}.toksim", cfg.plant_key()))
}

/// The historian record kept next to the plant state.
pub fn hist_path(cfg: &Config) -> PathBuf {
    plant_path(cfg).with_extension("hist")
}

/// Rows of historian kept on disk (about 13 MB at 76 channels).
const HIST_ROWS: usize = 40_000;

fn restore_history(e: &mut Engine) {
    let hp = hist_path(&e.cfg);
    if !hp.exists() {
        return;
    }
    match toksim_core::engine::Trend::load_bin(&hp, toksim_core::engine::snapshot::NCH) {
        // only a record that ends at (or before) the restored plant time belongs to it
        Ok(tr) if tr.t.last().is_none_or(|&t| t <= e.t + 1e-6) => e.trend = tr,
        Ok(_) => e.log.add(e.t, toksim_core::Severity::Warn, "SYSTEM", "historian record is newer than the plant state; history discarded"),
        Err(err) => e.log.add(e.t, toksim_core::Severity::Warn, "SYSTEM", format!("historian not restored: {err}")),
    }
}

/// Load the saved plant for this scenario, or build a new one.
pub fn load_or_new(cfg: Config, fresh: bool) -> (Engine, String) {
    let path = plant_path(&cfg);
    if !fresh && path.exists() {
        match load_with_backups(&path, |b| format::open(kind::PLANT, b).and_then(|(v, _)| format::decode_plant(v))) {
            Ok((mut e, from)) => {
                // the scenario file may have been edited: keep the plant, refresh the source
                e.cfg.source.clone_from(&cfg.source);
                restore_history(&mut e);
                // a new workstation session starts with the operator logged in
                if e.info.role != toksim_core::engine::info::Role::Operator {
                    let _ = e.command(toksim_core::engine::Command::Login(toksim_core::engine::info::Role::Operator));
                }
                let msg = format!("plant state restored from {}", from.display());
                e.log.add(e.t, toksim_core::Severity::Info, "SYSTEM", msg.clone());
                return (e, msg);
            }
            Err(err) => {
                let bad = path.with_extension("unreadable");
                let _ = std::fs::rename(&path, &bad);
                let e = Engine::new(cfg, seed(), true);
                return (e, format!("saved plant unreadable ({err}); moved to {} and started a new plant", bad.display()));
            }
        }
    }
    if fresh && path.exists() {
        // --fresh replaces the saved plant at the next save: keep it as a backup
        let stamp = chrono::Local::now().format("%Y%m%dT%H%M%S");
        let bak = path.with_extension(format!("{stamp}.bak"));
        let _ = std::fs::copy(&path, &bak);
        let _ = std::fs::remove_file(hist_path(&cfg));
        return (Engine::new(cfg, seed(), true), format!("new plant (IC-0, as built); previous plant kept as {}", bak.display()));
    }
    (Engine::new(cfg, seed(), true), "new plant (IC-0, as built)".into())
}

/// Read `path`, or failing that its newest readable backup. Returns the value
/// and the file it came from.
pub fn load_with_backups<T>(path: &Path, decode: impl Fn(&[u8]) -> Result<T, SaveError>) -> Result<(T, PathBuf), SaveError> {
    let first = std::fs::read(path).map_err(|e| SaveError::Damaged(e.to_string())).and_then(|b| decode(&b));
    let err = match first {
        Ok(v) => return Ok((v, path.to_path_buf())),
        Err(e) => e,
    };
    // a newer TOKSIM's file is not damaged: do not fall back to older backups
    if matches!(err, SaveError::TooNew { .. }) {
        return Err(err);
    }
    for b in atomic::backups(path) {
        if let Ok(v) = std::fs::read(&b).map_err(|e| SaveError::Damaged(e.to_string())).and_then(|x| decode(&x)) {
            tracing::warn!(file = %path.display(), backup = %b.display(), error = %err, "save unreadable; restored the backup");
            return Ok((v, b));
        }
    }
    Err(err)
}

fn write_hist(path: &Path, tr: &Trend) -> std::io::Result<()> {
    atomic::write(path, &tr.to_bytes(HIST_ROWS))
}

pub fn save(e: &Engine) -> Result<PathBuf, String> {
    let path = plant_path(&e.cfg);
    let bytes = format::encode(kind::PLANT, e).map_err(|err| err.to_string())?;
    atomic::write(&path, &bytes).map_err(|err| format!("plant state save failed: {err}"))?;
    write_hist(&hist_path(&e.cfg), &e.trend).map_err(|err| format!("historian save failed: {err}"))?;
    Ok(path)
}

/// IC-0: replace the plant with a factory-fresh one, keeping a backup.
pub fn reset(e: &Engine) -> Engine {
    let path = plant_path(&e.cfg);
    if path.exists() {
        let stamp = chrono::Local::now().format("%Y%m%dT%H%M%S");
        let _ = std::fs::copy(&path, path.with_extension(format!("{stamp}.bak")));
    }
    let _ = std::fs::remove_file(hist_path(&e.cfg));
    let mut cfg = e.cfg.clone();
    if let Ok(fresh) = toksim_core::config::resolve(if cfg.scenario_key.is_empty() { &cfg.source } else { &cfg.scenario_key }) {
        cfg = fresh;
    }
    Engine::new(cfg, seed(), true)
}

pub fn seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
}

// ---------------------------------------------------------------- the site
use toksim_core::collider::{COL_CHANNELS, Collider};
use toksim_core::engine::Trend;
use toksim_core::site::{Comms, Site};
use toksim_core::smr::{SMR_CHANNELS, Smr};

/// The collider, the SMR and the site comms live in one site file; the
/// tokamak keeps its per-scenario plant file.
pub fn site_path() -> PathBuf {
    data_dir().join("plants").join("site.toksim")
}

fn col_hist() -> PathBuf {
    data_dir().join("plants").join("collider.hist")
}

fn smr_hist() -> PathBuf {
    data_dir().join("plants").join("smr.hist")
}

/// The rest of a site, borrowed for saving (every part: the reactors, the
/// off-site response, the broadcast and a running scenario included).
#[derive(serde::Serialize)]
pub struct SiteRestRef<'a> {
    col: &'a Collider,
    smr: &'a Smr,
    comms: &'a Comms,
    scenario: &'a Option<toksim_core::scenario::ScenarioRun>,
    u: &'a toksim_core::site::Utilities,
    rr: &'a toksim_core::rr::ResearchReactor,
    off: &'a toksim_core::offsite::OffsiteResponse,
    bc: &'a toksim_core::broadcast::Broadcast,
}

impl<'a> SiteRestRef<'a> {
    /// Borrow the rest of `s`.
    pub fn of(s: &'a Site) -> Self {
        SiteRestRef { col: &s.col, smr: &s.smr, comms: &s.comms, scenario: &s.scenario, u: &s.u, rr: &s.rr, off: &s.off, bc: &s.bc }
    }
}

fn util_hist() -> PathBuf {
    data_dir().join("plants").join("site.hist")
}

/// Load the whole site: the tokamak plant for `cfg` and the shared site file.
pub fn load_site(cfg: Config, fresh: bool) -> (Site, String) {
    let (tok, mut msg) = load_or_new(cfg, fresh);
    let path = site_path();
    if !fresh && path.exists() {
        let seed = seed();
        let rest = load_with_backups(&path, |b| format::open(kind::SITE, b).and_then(|(v, _)| format::decode_site_rest(v, seed)));
        match rest {
            Ok(((rest, reset), from)) => {
                if from != path {
                    let _ = std::fmt::Write::write_fmt(&mut msg, format_args!("; site file unreadable, restored {}", from.display()));
                }
                if !reset.is_empty() {
                    let _ = std::fmt::Write::write_fmt(&mut msg, format_args!("; could not read and restarted: {}", reset.join(", ")));
                }
                let mut s = Site::from_parts(tok, rest);
                if let Ok(tr) = Trend::load_bin(&col_hist(), COL_CHANNELS.len())
                    && tr.t.last().is_none_or(|&t| t <= s.col.t + 1e-6)
                {
                    s.col.trend = Some(tr);
                }
                if let Ok(tr) = Trend::load_bin(&smr_hist(), SMR_CHANNELS.len())
                    && tr.t.last().is_none_or(|&t| t <= s.smr.t + 1e-6)
                {
                    s.smr.trend = Some(tr);
                }
                if let Ok(tr) = Trend::load_bin(&util_hist(), toksim_core::site::uview::UTIL_CHANNELS.len())
                    && tr.t.last().is_none_or(|&t| t <= s.t() + 1e-6)
                {
                    s.u.trend = Some(tr);
                }
                msg.push_str("; collider, reactors and site utilities restored");
                return (s, msg);
            }
            Err(e) => {
                let bad = path.with_extension("unreadable");
                let _ = std::fs::rename(&path, &bad);
                let _ = std::fmt::Write::write_fmt(&mut msg, format_args!("; site file unreadable ({e}), moved to {}", bad.display()));
            }
        }
    } else if fresh && path.exists() {
        let stamp = chrono::Local::now().format("%Y%m%dT%H%M%S");
        let _ = std::fs::copy(&path, path.with_extension(format!("{stamp}.bak")));
    }
    (Site::new(tok, seed()), msg)
}

pub fn save_site(s: &Site) -> Result<PathBuf, String> {
    save(&s.tok)?;
    let path = site_path();
    let bytes = format::encode(kind::SITE, &SiteRestRef::of(s)).map_err(|e| e.to_string())?;
    atomic::write(&path, &bytes).map_err(|e| format!("site save failed: {e}"))?;
    for (tr, p) in [(s.col.trend.as_ref(), col_hist()), (s.smr.trend.as_ref(), smr_hist()), (s.u.trend.as_ref(), util_hist())] {
        if let Some(tr) = tr
            && let Err(e) = write_hist(&p, tr)
        {
            tracing::warn!(file = %p.display(), error = %e, "historian save failed");
        }
    }
    Ok(path)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Facility {
    Tokamak,
    Collider,
    Smr,
    Utilities,
    All,
}

/// IC-0 for one facility (or the whole site), keeping backups.
pub fn reset_site(s: &mut Site, which: Facility) {
    let _ = save_site(s);
    let stamp = chrono::Local::now().format("%Y%m%dT%H%M%S");
    let sp = site_path();
    if sp.exists() && which != Facility::Tokamak {
        let _ = std::fs::copy(&sp, sp.with_extension(format!("{stamp}.bak")));
    }
    if matches!(which, Facility::Tokamak | Facility::All) {
        let fresh = reset(&s.tok);
        s.tok = fresh;
    }
    if matches!(which, Facility::Collider | Facility::All) {
        let _ = std::fs::remove_file(col_hist());
        s.col = Collider::new(seed());
        s.col.plant_time = s.tok.plant_time;
    }
    if matches!(which, Facility::Smr | Facility::All) {
        let _ = std::fs::remove_file(smr_hist());
        s.smr = Smr::new(seed());
        s.smr.plant_time = s.tok.plant_time;
    }
    if matches!(which, Facility::Utilities | Facility::All) {
        let _ = std::fs::remove_file(util_hist());
        s.u = toksim_core::site::Utilities::default();
        s.u.post_load();
        s.scenario = None;
    }
}

pub fn ic_dir() -> PathBuf {
    data_dir().join("ics")
}

pub fn save_ic(s: &Site, name: &str) -> Result<PathBuf, String> {
    let dir = ic_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.site", name.replace(['/', '\\', '.'], "_")));
    #[derive(serde::Serialize)]
    struct Ref<'a> {
        tok: &'a Engine,
        rest: SiteRestRef<'a>,
    }
    let r = Ref { tok: &s.tok, rest: SiteRestRef::of(s) };
    atomic::write(&path, &format::encode(kind::IC, &r).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn load_ic(path: &std::path::Path) -> Result<Site, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let (mut v, _) = format::open(kind::IC, &b).map_err(|e| format!("{}: {e}", path.display()))?;
    let tok = format::decode_plant(v.get_mut("tok").map(serde_json::Value::take).unwrap_or_default()).map_err(|e| format!("{}: {e}", path.display()))?;
    let (rest, _) =
        format::decode_site_rest(v.get_mut("rest").map(serde_json::Value::take).unwrap_or_default(), seed()).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Site::from_parts(tok, rest))
}

pub fn list_ics() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(ic_dir())
        .map(|rd| rd.filter_map(std::result::Result::ok).map(|x| x.path()).filter(|x| x.extension().is_some_and(|e| e == "site")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

// ------------------------------------------------------------- scenario scores

fn scores_path() -> PathBuf {
    toksim_core::engine::archive::data_dir().join("scores.json")
}

/// Best grade per scenario id ("A 92/100").
pub fn load_scores() -> std::collections::BTreeMap<String, String> {
    std::fs::read(scores_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_scores(m: &std::collections::BTreeMap<String, String>) {
    let p = scores_path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(b) = serde_json::to_vec_pretty(m) {
        let _ = atomic::write(&p, &b);
    }
}

#[cfg(test)]
mod demo {
    /// Builds a busy site for screenshots: `TOKSIM_DEMO=1 XDG_DATA_HOME=... cargo test demo_site -- --ignored`
    #[test]
    #[ignore = "builds the screenshot demo site; run on demand"]
    fn demo_site() {
        use toksim_core::collider::{BeamMode, ColCommand};
        use toksim_core::engine::Command;
        use toksim_core::engine::info::Role;
        use toksim_core::site::{Desk, Operator, SiteCommand};
        use toksim_core::smr::{SmrCommand, SmrMalfunction, ValveMode};
        let cfg = toksim_core::config::resolve("large-sc-tokamak").unwrap();
        let (mut s, _) = super::load_site(cfg, true);
        let inst = Operator { name: "inst".into(), role: Role::Instructor, desk: Desk::Instructor, team: String::new() };
        let case = std::env::var("TOKSIM_DEMO").unwrap_or_default();
        s.command(SiteCommand::Col(ColCommand::Inject), &inst).unwrap();
        let mut guard = 0;
        while s.col.mode != BeamMode::PrepareRamp && guard < 2000 {
            s.advance(1.0);
            guard += 1;
        }
        s.command(SiteCommand::Col(ColCommand::StartRamp), &inst).unwrap();
        while s.col.mode != BeamMode::FlatTop && guard < 4000 {
            s.advance(1.0);
            guard += 1;
        }
        s.command(SiteCommand::Col(ColCommand::StartSqueeze), &inst).unwrap();
        while s.col.mode != BeamMode::Adjust && guard < 6000 {
            s.advance(1.0);
            guard += 1;
        }
        s.advance(70.0);
        s.command(SiteCommand::Col(ColCommand::DeclareStableBeams), &inst).unwrap();
        // physics running: 12 h fills, dump, refill (fast) so the histograms have data
        let fills = if case == "physics" { 8 } else { 0 };
        s.advance(3.0 * 3600.0);
        for _ in 0..fills {
            let t0 = s.t();
            while s.col.beam_present() && s.t() - t0 < 12.0 * 3600.0 {
                s.advance(60.0);
            }
            let _ = s.command(SiteCommand::Col(ColCommand::Dump), &inst);
            while s.col.mode != BeamMode::NoBeam {
                s.advance(10.0);
            }
            if s.command(SiteCommand::Col(ColCommand::Inject), &inst).is_err() {
                break;
            }
            for (m, c) in [(BeamMode::PrepareRamp, None), (BeamMode::FlatTop, Some(ColCommand::StartRamp)), (BeamMode::Adjust, Some(ColCommand::StartSqueeze))]
            {
                if let Some(c) = c {
                    let _ = s.command(SiteCommand::Col(c), &inst);
                }
                let mut g = 0;
                while s.col.mode != m && g < 3000 {
                    s.advance(1.0);
                    g += 1;
                }
            }
            s.advance(70.0);
            let _ = s.command(SiteCommand::Col(ColCommand::DeclareStableBeams), &inst);
        }
        if fills > 0 {
            s.advance(2.0 * 3600.0);
        }
        s.command(SiteCommand::Tok(Command::TfEnergise), &inst).unwrap();
        s.advance(60.0);
        let _ = s.command(SiteCommand::Tok(Command::StartPulse), &inst);
        s.advance(170.0);
        if case == "smr" {
            s.command(SiteCommand::Smr(SmrCommand::Inject(SmrMalfunction::SrvStuck)), &inst).unwrap();
            s.command(SiteCommand::Smr(SmrCommand::Srv(3, ValveMode::Open)), &inst).unwrap();
            s.advance(2.0);
            s.command(SiteCommand::Smr(SmrCommand::Srv(3, ValveMode::Auto)), &inst).unwrap();
            s.advance(420.0);
        }
        s.command(
            SiteCommand::Chat { to: None, text: "GPD-A: detector ready, HV on in stable beams".into(), team: None },
            &Operator { name: "bob".into(), role: Role::Operator, desk: Desk::Experiments, team: String::new() },
        )
        .unwrap();
        s.command(
            SiteCommand::Chat { to: Some(Desk::Smr), text: "SMR, confirm SRV-4 position please".into(), team: None },
            &Operator { name: "ss1".into(), role: Role::Supervisor, desk: Desk::Supervisor, team: String::new() },
        )
        .unwrap();
        if case == "util" {
            use toksim_core::site::UtilCommand as U;
            use toksim_core::site::tritium::TritFault;
            let ss = Operator { name: "ss1".into(), role: Role::Supervisor, desk: Desk::Supervisor, team: "blue".into() };
            s.u.env.met.dir = 225.0;
            s.u.env.met.dir_target = 225.0;
            s.command(SiteCommand::Util(U::TritFault(TritFault::AdsFanFail)), &inst).unwrap();
            s.command(SiteCommand::Util(U::TritFault(TritFault::BedLeak)), &inst).unwrap();
            s.command(SiteCommand::Util(U::FlywheelFail), &inst).unwrap();
            s.command(SiteCommand::Util(U::CryoFault(toksim_core::site::cryo::CryoFault::CompressorTrip)), &inst).unwrap();
            s.advance(1500.0);
            s.command(SiteCommand::Util(U::Declare(1)), &ss).unwrap();
            s.command(SiteCommand::Util(U::Check(toksim_core::site::ecc::EccTask::Pa)), &ss).unwrap();
            s.command(SiteCommand::Util(U::Muster(2)), &ss).unwrap();
            s.command(SiteCommand::Util(U::TakeSample(toksim_core::site::env::SampleKind::AirFilter, 2)), &ss).unwrap();
            s.command(SiteCommand::Util(U::PlanJob(0)), &ss).unwrap();
            s.advance(600.0);
        }
        super::save_site(&s).unwrap();
    }
}
