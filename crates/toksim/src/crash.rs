//! Crash handling: on a panic, write a report (version, platform, thread,
//! message, location, backtrace, recent log lines) to
//! `<data dir>/crash/crash-<time>.txt`, and save the running site to
//! `<data dir>/crash/site-<time>.toksim` so no work is lost. The report path is
//! printed, and the normal panic message follows.
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use toksim_core::site::Site;

static SITE: OnceLock<Mutex<Option<Arc<Mutex<Site>>>>> = OnceLock::new();

/// Register the site to save if the process panics.
pub fn watch(site: &Arc<Mutex<Site>>) {
    if let Ok(mut s) = SITE.get_or_init(|| Mutex::new(None)).lock() {
        *s = Some(site.clone());
    }
}

/// Where crash reports go.
pub fn crash_dir() -> PathBuf {
    toksim_core::engine::archive::data_dir().join("crash")
}

/// Install the panic hook. Call once, early in `main`.
pub fn install() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let stamp = chrono::Local::now().format("%Y%m%dT%H%M%S").to_string();
        let dir = crash_dir();
        let _ = std::fs::create_dir_all(&dir);
        let saved = emergency_save(&dir, &stamp);
        let report = format!(
            "TOKSIM {} crash report\ntime: {}\nplatform: {} {}\nthread: {}\nmessage: {}\nlocation: {}\nsite saved: {}\n\nbacktrace:\n{}\n\nrecent log:\n{}\n",
            toksim_core::VERSION,
            chrono::Local::now().to_rfc3339(),
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::thread::current().name().unwrap_or("?"),
            panic_message(info),
            info.location().map_or_else(|| "?".into(), |l| format!("{}:{}", l.file(), l.line())),
            saved.as_ref().map_or_else(|| "no".into(), |p| p.display().to_string()),
            std::backtrace::Backtrace::force_capture(),
            crate::logging::recent(60).join("\n"),
        );
        let path = dir.join(format!("crash-{stamp}.txt"));
        if std::fs::write(&path, report).is_ok() {
            eprintln!("toksim: crash report written to {}", path.display());
        }
        tracing::error!(message = %panic_message(info), "crash");
        previous(info);
    }));
}

fn panic_message(info: &std::panic::PanicHookInfo<'_>) -> String {
    if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "(no message)".into()
    }
}

/// Save the watched site, if it can be locked within a second (the panicking
/// thread may hold it).
fn emergency_save(dir: &std::path::Path, stamp: &str) -> Option<PathBuf> {
    let site = SITE.get()?.lock().ok()?.clone()?;
    let t0 = Instant::now();
    let guard = loop {
        match site.try_lock() {
            Ok(g) => break g,
            Err(std::sync::TryLockError::Poisoned(p)) => break p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) if t0.elapsed() < Duration::from_secs(1) => std::thread::sleep(Duration::from_millis(20)),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        }
    };
    #[derive(serde::Serialize)]
    struct Ref<'a> {
        tok: &'a toksim_core::engine::Engine,
        rest: crate::persist::SiteRestRef<'a>,
    }
    let bytes =
        crate::persist::format::encode(crate::persist::format::kind::IC, &Ref { tok: &guard.tok, rest: crate::persist::SiteRestRef::of(&guard) }).ok()?;
    let path = dir.join(format!("site-{stamp}.site"));
    std::fs::write(&path, bytes).ok()?;
    Some(path)
}
