//! Every translatable text the workstation shows: the literals in its
//! sources and the texts of the simulation core (alarms, annunciator
//! windows, procedures, technical specifications, scenarios, labels). The
//! coverage test checks that each has a Japanese catalogue entry; with
//! `TOKSIM_DUMP_KEYS=<file>` it also writes the missing ones out.
use std::collections::BTreeSet;
use std::path::Path;

use crate::i18n::normalize;

/// String literals in `s` (contents, unescaped minimally).
fn literals(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'"' {
            let mut j = i + 1;
            let mut lit = String::new();
            while j < b.len() && b[j] != b'"' {
                if b[j] == b'\\' && j + 1 < b.len() {
                    match b[j + 1] {
                        b'n' => lit.push('\n'),
                        b't' => lit.push('\t'),
                        b'"' => lit.push('"'),
                        b'\\' => lit.push('\\'),
                        _ => {}
                    }
                    j += 2;
                    continue;
                }
                let ch = s[j..].chars().next().unwrap_or(' ');
                lit.push(ch);
                j += ch.len_utf8();
            }
            out.push(lit);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// The argument span of a macro or call starting at `open` (an index of '(').
fn span(s: &str, open: usize) -> &str {
    let b = s.as_bytes();
    let mut depth = 0;
    let mut i = open;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str {
            if c == b'\\' {
                i += 2;
                continue;
            }
            if c == b'"' {
                in_str = false;
            }
        } else if c == b'"' {
            in_str = true;
        } else if c == b'(' {
            depth += 1;
        } else if c == b')' {
            depth -= 1;
            if depth == 0 {
                return &s[open + 1..i];
            }
        }
        i += 1;
    }
    ""
}

fn wanted(s: &str) -> bool {
    !s.contains("%Y")
        && !s.contains("%H")
        && s.chars().any(|c| c.is_ascii_alphabetic())
        && !s.chars().any(|c| c >= '\u{3000}')
        && s.chars().filter(char::is_ascii_alphabetic).count() >= 2
}

/// Keys from the workstation sources: every literal inside t!(..), the
/// template of every tf!(..), and literals passed to the self-translating
/// helpers (headers, state tags, mimic text, key-parameter rows).
pub fn source_keys(dir: &Path, keys: &mut BTreeSet<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            source_keys(&p, keys);
            continue;
        }
        if p.extension().is_none_or(|x| x != "rs") || p.file_name().is_some_and(|n| n == "i18n.rs" || n == "i18n_keys.rs") {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(&p) else { continue };
        // unit tests are not user-visible
        let src = src.split("#[cfg(test)]\nmod tests").next().unwrap_or("").to_string();
        for pat in ["t!(", "header(", "state_tag(", ".text(", ".label(", ".block(", "tr(", "btn("] {
            let mut from = 0;
            while let Some(k) = src[from..].find(pat) {
                let at = from + k + pat.len() - 1;
                from = at + 1;
                // skip the macro and function definitions themselves
                let before = &src[..from - pat.len()];
                if before.ends_with("fn ") || before.ends_with("pub fn ") {
                    continue;
                }
                let args = span(&src, at);
                let lits = literals(args);
                for l in lits {
                    if wanted(&l) && !l.contains('{') {
                        keys.insert(l);
                    }
                }
            }
        }
        let mut from = 0;
        while let Some(k) = src[from..].find("tf!(") {
            let at = from + k + 3;
            from = at + 1;
            let args = span(&src, at);
            if let Some(first) = literals(args).into_iter().next()
                && wanted(&first)
            {
                keys.insert(normalize(&first));
            }
        }
        // arrays of labels looped over and translated: for (h, x) in [("Cause", ..), ..] { .. t!(h) .. }
        let mut from = 0;
        while let Some(k) = src[from..].find("for ") {
            let start = from + k;
            from = start + 4;
            let Some(inpos) = src[start..].find(" in [").map(|x| start + x) else { continue };
            if inpos - start > 80 {
                continue;
            }
            let binding = &src[start + 4..inpos];
            let open = inpos + 4;
            // the array: bracket-matched
            let b = src.as_bytes();
            let (mut depth, mut i, mut in_str) = (0i32, open, false);
            while i < b.len() {
                let c = b[i];
                if in_str {
                    if c == b'\\' {
                        i += 2;
                        continue;
                    }
                    if c == b'"' {
                        in_str = false;
                    }
                } else if c == b'"' {
                    in_str = true;
                } else if c == b'[' || c == b'(' {
                    depth += 1;
                } else if c == b']' || c == b')' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                i += 1;
            }
            let arr = &src[open..i.min(src.len())];
            let body = &src[i.min(src.len())..(i + 600).min(src.len())];
            let idents: Vec<&str> = binding.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|x| !x.is_empty()).collect();
            if idents.iter().any(|id| body.contains(&format!("t!({id})")) || body.contains(&format!("t!(*{id})"))) {
                for l in literals(arr) {
                    if wanted(&l) && !l.contains('{') {
                        keys.insert(l);
                    }
                }
            }
        }
        // chart titles and pen labels: title: "..", pen_ch(ch, "label", ..), pc("name", "label", ..)
        for (pat, idx) in [("title: ", 0usize), ("pen_ch(", 1), ("pen(", 1), ("pc(", 1)] {
            let mut from = 0;
            while let Some(k) = src[from..].find(pat) {
                let at = from + k + pat.len();
                from = at;
                let lit = if pat == "title: " {
                    src[at..].starts_with('"').then(|| literals(&src[at..]).into_iter().next()).flatten()
                } else {
                    let args = split_top(span(&src, at - 1));
                    args.get(idx).and_then(|a| arg_text(a))
                };
                if let Some(l) = lit
                    && wanted(&l)
                    && !l.contains('{')
                {
                    keys.insert(l);
                }
            }
        }
        // key-parameter rows: ("Label".into(), ...)
        let mut from = 0;
        while let Some(k) = src[from..].find(".into(), ") {
            let end = from + k;
            from = end + 1;
            if let Some(q) = src[..end].rfind("(\"")
                && end - q < 60
                && src[q..end].ends_with('"')
            {
                let l = &src[q + 2..end - 1];
                if wanted(l) && !l.contains('"') {
                    keys.insert(l.to_string());
                }
            }
        }
    }
}

/// Split an argument list at top-level commas.
fn split_top(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let (mut depth, mut in_str, mut start) = (0i32, false, 0usize);
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if in_str {
            if c == b'\\' {
                i += 2;
                continue;
            }
            if c == b'"' {
                in_str = false;
            }
        } else {
            match c {
                b'"' => in_str = true,
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                b',' if depth == 0 => {
                    out.push(&s[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

/// The text of an argument: a literal, or the template of a format!.
fn arg_text(a: &str) -> Option<String> {
    let a = a.trim();
    let lit = if let Some(rest) = a.strip_prefix("format!(") { rest } else { a };
    if !lit.starts_with('"') {
        return None;
    }
    literals(lit).into_iter().next().map(|l| normalize(&l))
}

/// Runtime texts of the simulation core: log lines, command replies and PA calls.
pub fn core_source_keys(dir: &Path, keys: &mut BTreeSet<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            core_source_keys(&p, keys);
            continue;
        }
        if p.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(&p) else { continue };
        for (pat, idx) in [(".add(", 3usize), ("Err(", 0), ("Ok(", 0), (".pa(", 1), (" add(", 5)] {
            let mut from = 0;
            while let Some(k) = src[from..].find(pat) {
                let at = from + k + pat.len() - 1;
                from = at + 1;
                let args = split_top(span(&src, at));
                if let Some(t) = args.get(idx).and_then(|a| arg_text(a))
                    && wanted(&t)
                    && t.chars().filter(char::is_ascii_alphabetic).count() >= 2
                {
                    keys.insert(t);
                }
            }
        }
    }
}

/// Keys from the simulation core.
pub fn core_keys(keys: &mut BTreeSet<String>) {
    let mut add = |s: &str| {
        if wanted(s) {
            keys.insert(s.to_string());
        }
    };
    {
        use toksim_core::control::alarms::AlarmState;
        use toksim_core::engine::OpMode;
        for a in [AlarmState::ActiveUnack, AlarmState::ActiveAck, AlarmState::RtnUnack, AlarmState::Shelved] {
            add(a.label());
        }
        for m in [OpMode::PlasmaOperation, OpMode::MagnetsEnergised, OpMode::ColdStandby, OpMode::Maintenance] {
            add(m.label());
        }
        use toksim_core::engine::Phase;
        for p in [
            Phase::Idle,
            Phase::PrePulseCheck,
            Phase::GasPrefill,
            Phase::Breakdown,
            Phase::RampUp,
            Phase::FlatTop,
            Phase::RampDown,
            Phase::Termination,
            Phase::PostDisruption,
            Phase::Dwell,
        ] {
            add(p.label());
        }
    }
    let cfg = toksim_core::config::resolve("large-sc-tokamak").expect("built-in scenario");
    for d in toksim_core::control::alarms::default_alarms(&cfg) {
        for t in [d.text, d.cause, d.consequence, d.response] {
            add(t);
        }
    }
    macro_rules! defs {
        ($v:expr) => {
            for d in $v {
                for t in [d.text, d.cause, d.consequence, d.response] {
                    add(t);
                }
            }
        };
    }
    defs!(toksim_core::collider::view::col_alarms());
    defs!(toksim_core::site::uview::util_alarms());
    defs!(toksim_core::rr::rr_alarms());
    for w in toksim_core::smr::annunciator::windows() {
        for l in w.text.split('|') {
            add(l);
        }
        add(&w.text.replace('|', " "));
    }
    for p in toksim_core::engine::procedures::PROCEDURES.iter().chain(toksim_core::smr::procedures::SMR_PROCEDURES) {
        add(p.title);
        add(p.entry);
        for s in p.steps {
            add(s);
        }
    }
    for l in toksim_core::engine::techspec::LCOS {
        add(l.title);
        add(l.requirement);
        add(l.action);
    }
    for d in toksim_core::scenario::scenarios() {
        for i in toksim_core::aar::ideal::ideal_for(d.id) {
            add(i.label);
        }
        add(d.title);
        add(d.brief);
        for s in d.steps {
            add(s.text);
            add(s.hint);
        }
        for o in d.objectives {
            add(o.text);
        }
        for f in d.failures {
            add(f.text);
        }
    }
    for c in toksim_core::site::ecc::CLASSES {
        add(c);
    }
    for (k, ()) in toksim_core::aar::CHANNELS.iter().map(|c| (c.1, ())) {
        add(k);
    }
    for f in crate::app::Fac::ALL {
        add(f.label());
        for (g, _) in crate::app::Disp::groups(f) {
            add(g);
        }
    }
    for d in crate::app::Disp::all() {
        add(d.title());
        add(crate::app::help_context(d));
    }
    for m in toksim_core::rr::RrMode::ALL {
        add(m.label());
    }
    for r in toksim_core::rr::Rod::ALL {
        add(r.label());
    }
    for a in toksim_core::offsite::Agency::ALL {
        add(a.label());
    }
    for (_, k) in toksim_core::offsite::CallKind::OUTGOING {
        add(&k.label());
    }
    for m in toksim_core::rr::RrMalfunction::ALL {
        add(m.description());
    }
    for m in toksim_core::smr::SmrMalfunction::ALL {
        add(m.description());
    }
}

/// Every key.
pub fn all_keys() -> BTreeSet<String> {
    let mut k = BTreeSet::new();
    source_keys(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut k);
    core_keys(&mut k);
    core_source_keys(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../toksim-core/src"), &mut k);
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ui_string_has_a_japanese_translation() {
        let cat: std::collections::HashSet<String> = crate::i18n::parse_catalog(crate::i18n::JA_TSV).into_iter().map(|x| x.0).collect();
        let keys = all_keys();
        assert!(keys.len() > 1500, "only {} keys found", keys.len());
        let missing: Vec<&String> = keys.iter().filter(|k| !cat.contains(*k)).collect();
        if let Ok(path) = std::env::var("TOKSIM_DUMP_KEYS") {
            let text: String = missing.iter().flat_map(|k| [k.replace('\n', "\\n").replace('\t', "\\t"), "\n".to_string()]).collect();
            std::fs::write(path, text).expect("dump");
        }
        assert!(
            missing.is_empty(),
            "{} of {} strings have no Japanese translation, e.g. {:?}",
            missing.len(),
            keys.len(),
            missing.iter().take(12).collect::<Vec<_>>()
        );
    }
}
