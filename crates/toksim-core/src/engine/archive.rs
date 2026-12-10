//! Pulse archive (JSON summary + CSV trend) and data directories.
use std::io::Write;
use std::path::{Path, PathBuf};

use super::snapshot::CHANNELS;
use super::trend::Trend;

static DATA_DIR_OVERRIDE: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

/// Point every file TOKSIM writes at `dir` for the rest of the process (tests,
/// sandboxes). Takes precedence over `TOKSIM_DATA`.
pub fn set_data_dir(dir: PathBuf) {
    *DATA_DIR_OVERRIDE.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dir);
}

/// Where the plant state, archives, settings and voices live:
/// the [`set_data_dir`] override, else `TOKSIM_DATA` if set; on Windows `%APPDATA%\toksim`; otherwise
/// `$XDG_DATA_HOME/toksim` or `~/.local/share/toksim`.
pub fn data_dir() -> PathBuf {
    if let Some(d) = DATA_DIR_OVERRIDE.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone() {
        return d;
    }
    if let Ok(x) = std::env::var("TOKSIM_DATA")
        && !x.is_empty()
    {
        return PathBuf::from(x);
    }
    if cfg!(windows)
        && let Ok(a) = std::env::var("APPDATA")
        && !a.is_empty()
    {
        return PathBuf::from(a).join("toksim");
    }
    if let Ok(x) = std::env::var("XDG_DATA_HOME")
        && !x.is_empty()
    {
        return PathBuf::from(x).join("toksim");
    }
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local").join("share").join("toksim")
}

/// Export historian data from `t_from` onwards as CSV.
pub fn export_csv(trend: &Trend, path: &Path, t_from: Option<f64>) -> std::io::Result<()> {
    let f = std::fs::File::create(path)?;
    let mut w = std::io::BufWriter::new(f);
    let names: Vec<&str> = CHANNELS.iter().map(|c| c.0).collect();
    writeln!(w, "time_s,{}", names.join(","))?;
    let i0 = t_from.map_or(0, |t| trend.t.partition_point(|&x| x < t));
    for i in i0..trend.t.len() {
        write!(w, "{:.3}", trend.t[i])?;
        for v in trend.row(i) {
            write!(w, ",{}", fmt_g(f64::from(*v)))?;
        }
        writeln!(w)?;
    }
    w.flush()
}

/// printf-style %.6g
pub fn fmt_g(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if !v.is_finite() {
        return "nan".into();
    }
    let e = v.abs().log10().floor() as i32;
    if (-5..6).contains(&e) {
        let dec = (5 - e).max(0) as usize;
        let s = format!("{v:.dec$}");
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
    } else {
        let s = format!("{v:.5e}");
        // trim trailing zeros in mantissa
        if let Some((m, ex)) = s.split_once('e') {
            let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
            let exn: i32 = ex.parse().unwrap_or(0);
            return format!("{m}e{}{:02}", if exn < 0 { '-' } else { '+' }, exn.abs());
        }
        s
    }
}
