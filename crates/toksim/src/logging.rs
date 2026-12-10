//! Structured logging with `tracing`.
//!
//! * stderr: human-readable, for the command line and services (journald
//!   picks it up from there);
//! * files: `<data dir>/logs/toksim.log.YYYY-MM-DD`, rotated daily, the last 14
//!   kept;
//! * memory: the last [`TAIL`] lines, for the diagnostics display and crash
//!   reports.
//!
//! The level comes from `--log-level`, overridden by the `TOKSIM_LOG`
//! environment variable; both accept a tracing filter such as
//! `info,toksim_app::net=debug`.
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// Lines kept in memory.
pub const TAIL: usize = 500;
/// Daily log files kept.
pub const KEEP_FILES: usize = 14;

fn tail() -> &'static Mutex<VecDeque<String>> {
    static T: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(VecDeque::with_capacity(TAIL)))
}

/// The most recent log lines, oldest first.
pub fn recent(n: usize) -> Vec<String> {
    let t = tail().lock().unwrap_or_else(PoisonError::into_inner);
    t.iter().skip(t.len().saturating_sub(n)).cloned().collect()
}

/// Where the log files go.
pub fn log_dir() -> PathBuf {
    toksim_core::engine::archive::data_dir().join("logs")
}

struct TailWriter;

impl std::io::Write for TailWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut t = tail().lock().unwrap_or_else(PoisonError::into_inner);
        for line in String::from_utf8_lossy(buf).lines().filter(|l| !l.trim().is_empty()) {
            if t.len() >= TAIL {
                t.pop_front();
            }
            t.push_back(line.to_string());
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for TailWriter {
    type Writer = TailWriter;
    fn make_writer(&'a self) -> Self::Writer {
        TailWriter
    }
}

/// Keeps the file writer flushing; drop it last, at exit.
pub struct LogGuard(#[allow(dead_code)] Option<tracing_appender::non_blocking::WorkerGuard>);

/// The filter for a `--log-level` value (TOKSIM_LOG wins). Third-party crates
/// stay at `warn` unless named.
pub fn filter(level: &str) -> EnvFilter {
    let spec = std::env::var("TOKSIM_LOG").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| level.to_string());
    let spec = if spec.contains('=') || spec.contains(',') { spec } else { format!("warn,toksim_app={spec},toksim_core={spec},toksim={spec}") };
    EnvFilter::try_new(&spec).unwrap_or_else(|_| EnvFilter::new("warn,toksim_app=info"))
}

/// Install the logger. `files`: also write rotating log files.
pub fn init(level: &str, files: bool) -> LogGuard {
    let ansi = std::io::IsTerminal::is_terminal(&std::io::stderr());
    let stderr = tracing_subscriber::fmt::layer().with_writer(std::io::stderr).with_ansi(ansi).with_target(false).compact();
    let mem = tracing_subscriber::fmt::layer().with_writer(TailWriter).with_ansi(false).with_target(false).compact();
    let (file, guard) = if files {
        // the rotation prunes old files on start and needs the folder to exist
        let _ = std::fs::create_dir_all(log_dir());
        let appender = tracing_appender::rolling::Builder::new()
            .rotation(tracing_appender::rolling::Rotation::DAILY)
            .filename_prefix("toksim.log")
            .max_log_files(KEEP_FILES)
            .build(log_dir());
        match appender {
            Ok(a) => {
                let (nb, g) = tracing_appender::non_blocking(a);
                (Some(tracing_subscriber::fmt::layer().with_writer(nb).with_ansi(false)), Some(g))
            }
            Err(e) => {
                eprintln!("toksim: log files disabled ({e})");
                (None, None)
            }
        }
    } else {
        (None, None)
    };
    let _ = tracing_subscriber::registry().with(filter(level)).with(stderr).with(mem).with(file).try_init();
    LogGuard(guard)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_levels_become_crate_filters() {
        assert!(filter("debug").to_string().contains("toksim_app=debug"));
        assert!(filter("info,toksim_app::net=trace").to_string().contains("toksim_app::net=trace"));
    }
}
