//! The Markdown shift report of a recording, in the operator's language.
use std::fmt::Write;

use super::{MarkKind, Recording};
use crate::Severity;

/// Elapsed time as +h:mm:ss.
pub fn elapsed(s: f64) -> String {
    let s = s.max(0.0).round() as u64;
    format!("+{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// The report. `tr` translates fixed texts and log lines (identity for
/// English); `major_only` keeps the timeline to warnings, alarms, commands
/// and scenario progress.
pub fn markdown(rec: &Recording, tr: &dyn Fn(&str) -> String, major_only: bool) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# {}: {}\n", tr("Shift report"), tr(&rec.title));
    let _ = writeln!(s, "- {}: {}", tr("Started"), rec.started);
    let _ = writeln!(s, "- {}: {}", tr("Duration"), elapsed(rec.duration()));
    if let Some(id) = &rec.scenario {
        let _ = writeln!(s, "- {}: {id}", tr("Scenario"));
    }
    if let Some((p, m, g)) = rec.score {
        let _ = writeln!(s, "- {}: {p} / {m} ({g})", tr("Score"));
    }
    if !rec.ideal.is_empty() {
        let _ = writeln!(s, "\n## {}\n", tr("Ideal response"));
        let _ = writeln!(s, "| {} | {} | {} | {} |", tr("Action"), tr("Ideal by"), tr("Done at"), tr("Result"));
        let _ = writeln!(s, "|---|---|---|---|");
        for r in &rec.ideal {
            let by = r.by.map_or_else(|| "-".to_string(), elapsed);
            let met = r.met.map_or_else(|| "-".to_string(), elapsed);
            let res = if r.on_time() {
                tr("on time")
            } else if r.met.is_some() {
                tr("late")
            } else {
                tr("not done")
            };
            let _ = writeln!(s, "| {} | {by} | {met} | {res} |", tr(&r.label));
        }
        let on = rec.ideal.iter().filter(|r| r.on_time()).count();
        let _ = writeln!(s, "\n{}: {on} / {}", tr("Actions on time"), rec.ideal.len());
    }
    let _ = writeln!(s, "\n## {}\n", tr("Key parameters"));
    let _ = writeln!(s, "| {} | {} | {} | {} | {} |", tr("Channel"), tr("Start"), tr("End"), tr("Min"), tr("Max"));
    let _ = writeln!(s, "|---|---|---|---|---|");
    for (i, (_, label, unit)) in rec.channels.iter().enumerate() {
        let ser = rec.series(i);
        let (Some(first), Some(last)) = (ser.first(), ser.last()) else { continue };
        let lo = ser.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
        let hi = ser.iter().map(|x| x.1).fold(f64::NEG_INFINITY, f64::max);
        if hi - lo < 1e-9 && first.1.abs() < 1e-9 {
            continue;
        }
        let _ = writeln!(s, "| {} [{unit}] | {} | {} | {} | {} |", tr(label), num(first.1), num(last.1), num(lo), num(hi));
    }
    if !rec.summary.is_empty() {
        let _ = writeln!(s, "\n## {}\n", tr("Summary"));
        for l in &rec.summary {
            let _ = writeln!(s, "- {}", tr(l));
        }
    }
    let _ = writeln!(s, "\n## {}\n", tr("Timeline"));
    for m in &rec.marks {
        let keep = !major_only || m.kind != MarkKind::Log || matches!(m.severity, Severity::Warn | Severity::Alarm);
        if !keep {
            continue;
        }
        let tag = match m.kind {
            MarkKind::Command => "▶",
            MarkKind::Scenario => "★",
            MarkKind::Log => match m.severity {
                Severity::Alarm => "‼",
                Severity::Warn => "!",
                Severity::Info => "·",
            },
        };
        let _ = writeln!(s, "- `{}` {tag} **{}** {}", elapsed(m.t - rec.t0), m.source, tr(&m.text));
    }
    s
}

fn num(x: f64) -> String {
    if x.abs() >= 1000.0 {
        format!("{x:.0}")
    } else if x.abs() >= 10.0 {
        format!("{x:.1}")
    } else {
        format!("{x:.2}")
    }
}
