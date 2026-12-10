//! Translations (English source, Japanese catalogue) and locale formatting.
//!
//! Every user-visible string goes through `t!` (a literal) or `tf!` (a
//! `format!` template). Text that is built elsewhere (the simulation core's
//! alarm texts, log lines and reports) goes through `tr()`, which matches it
//! against the catalogue's templates: `{}` in a template stands for any text,
//! so "pulse {} archived" translates "pulse 1234 archived".
//!
//! The catalogue is `i18n/ja.tsv`: one `English<TAB>Japanese` pair per line.
//! A Japanese template may reorder the arguments with `{0}`, `{1}`.
//! The pseudo-locale wraps every translated string in brackets and accents
//! its letters, so untranslated text stands out on the screen.
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Display language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum Lang {
    /// English (the source language)
    #[default]
    En,
    /// Japanese
    Ja,
    /// pseudo-locale for finding untranslated strings
    Pseudo,
}

impl Lang {
    /// Every language, in menu order.
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Ja, Lang::Pseudo];
    /// Name in its own language.
    pub fn label(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ja => "日本語",
            Lang::Pseudo => "[Ƥšéûðö]",
        }
    }
    /// Settings code.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ja => "ja",
            Lang::Pseudo => "pseudo",
        }
    }
    /// Parse a settings code.
    pub fn parse(s: &str) -> Option<Lang> {
        match s.to_ascii_lowercase().as_str() {
            "en" | "english" => Some(Lang::En),
            "ja" | "jp" | "japanese" | "日本語" => Some(Lang::Ja),
            "pseudo" | "qps" => Some(Lang::Pseudo),
            _ => None,
        }
    }
}

static LANG: AtomicU8 = AtomicU8::new(0);

/// Switch the language (takes effect on the next frame).
pub fn set_lang(l: Lang) {
    LANG.store(l as u8, Ordering::Relaxed);
    CACHE.with(|c| c.borrow_mut().clear());
}

/// Current language.
pub fn lang() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        1 => Lang::Ja,
        2 => Lang::Pseudo,
        _ => Lang::En,
    }
}

/// The Japanese catalogue source.
pub const JA_TSV: &str = include_str!("../i18n/ja.tsv");

/// A template split at its placeholders.
struct Template {
    segs: Vec<String>,
    ja: String,
}

struct Catalog {
    exact: HashMap<String, String>,
    /// templates with placeholders, bucketed by their first literal word
    by_word: HashMap<String, Vec<Template>>,
    /// templates that start with a placeholder
    leading: Vec<Template>,
}

fn first_word(s: &str) -> String {
    s.split([' ', ':', ',']).next().unwrap_or("").to_lowercase()
}

/// Replace format specifications with `{}`: `{:.1}`, `{x}`, `{x:>6}`, `{0}` all
/// become `{}`; `{{` and `}}` stay escaped.
pub fn normalize(fmt: &str) -> String {
    let mut out = String::with_capacity(fmt.len());
    let b = fmt.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'{' {
            if i + 1 < b.len() && b[i + 1] == b'{' {
                out.push('{');
                i += 2;
                continue;
            }
            match fmt[i..].find('}') {
                Some(j) => {
                    out.push_str("{}");
                    i += j + 1;
                }
                None => {
                    out.push('{');
                    i += 1;
                }
            }
        } else if c == b'}' && i + 1 < b.len() && b[i + 1] == b'}' {
            out.push('}');
            i += 2;
        } else {
            let ch = fmt[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Parse the catalogue (also used by the tests).
pub fn parse_catalog(tsv: &str) -> Vec<(String, String)> {
    tsv.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let (a, b) = l.split_once('\t')?;
            Some((unescape(a), unescape(b)))
        })
        .collect()
}

fn unescape(s: &str) -> String {
    s.replace("\\n", "\n").replace("\\t", "\t")
}

fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| {
        let mut c = Catalog { exact: HashMap::new(), by_word: HashMap::new(), leading: Vec::new() };
        for (en, ja) in parse_catalog(JA_TSV) {
            // templates need some words of their own to match free text; pure
            // separator templates ("{} {}") serve tf! only (exact lookup)
            if en.contains("{}") && en.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 2 {
                let segs: Vec<String> = en.split("{}").map(String::from).collect();
                let tpl = Template { segs, ja: ja.clone() };
                if en.starts_with("{}") {
                    c.leading.push(tpl);
                } else {
                    c.by_word.entry(first_word(&en)).or_default().push(tpl);
                }
            }
            c.exact.insert(en, ja);
        }
        c
    })
}

/// Match `s` against a template: the captured arguments.
fn capture<'a>(s: &'a str, segs: &[String]) -> Option<Vec<&'a str>> {
    let first = segs.first()?;
    let mut rest = s.strip_prefix(first.as_str())?;
    let mut args = Vec::with_capacity(segs.len() - 1);
    for (k, seg) in segs.iter().enumerate().skip(1) {
        if k == segs.len() - 1 {
            if seg.is_empty() {
                args.push(rest);
                rest = "";
            } else {
                let a = rest.strip_suffix(seg.as_str())?;
                args.push(a);
                rest = "";
            }
        } else {
            if seg.is_empty() {
                // adjacent placeholders: the earlier one is empty, the later one takes the text
                args.push("");
                continue;
            }
            let j = rest.find(seg.as_str())?;
            args.push(&rest[..j]);
            rest = &rest[j + seg.len()..];
        }
    }
    if rest.is_empty() { Some(args) } else { None }
}

/// Fill a Japanese template with arguments (sequential `{}` or indexed `{0}`).
fn fill(ja: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(ja.len() + 16);
    let mut seq = 0;
    let mut rest = ja;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('}') {
            Some(j) => {
                let inner = &after[..j];
                let idx = if inner.is_empty() {
                    seq += 1;
                    seq - 1
                } else {
                    inner.parse::<usize>().unwrap_or(usize::MAX)
                };
                match args.get(idx) {
                    Some(a) => out.push_str(&tr_arg(a)),
                    None => {
                        out.push('{');
                        out.push_str(inner);
                        out.push('}');
                    }
                }
                rest = &after[j + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Arguments that are themselves catalogue words (labels, states) translate too.
fn tr_arg(a: &str) -> String {
    match catalog().exact.get(a) {
        Some(j) if !a.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == ' ') => j.clone(),
        _ => a.to_string(),
    }
}

fn lookup_ja(s: &str) -> Option<String> {
    let c = catalog();
    if let Some(j) = c.exact.get(s) {
        return Some(j.clone());
    }
    let candidates = c.by_word.get(&first_word(s)).into_iter().flatten().chain(c.leading.iter());
    for t in candidates {
        if let Some(args) = capture(s, &t.segs) {
            return Some(fill(&t.ja, &args));
        }
    }
    None
}

thread_local! {
    static CACHE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static MISSING: RefCell<std::collections::BTreeSet<String>> = const { RefCell::new(std::collections::BTreeSet::new()) };
}

fn pseudo(s: &str) -> String {
    let body: String = s
        .chars()
        .map(|c| match c {
            'a' => 'á',
            'e' => 'é',
            'i' => 'î',
            'o' => 'ö',
            'u' => 'û',
            'A' => 'Å',
            'E' => 'É',
            'O' => 'Ø',
            'S' => 'Š',
            'C' => 'Ç',
            other => other,
        })
        .collect();
    format!("［{body}］")
}

/// Translate any text (exact entry or template match). English passes through.
pub fn tr(s: impl AsRef<str>) -> String {
    let s = s.as_ref();
    match lang() {
        Lang::En => s.to_string(),
        l => {
            // empty, already Japanese, or no letters at all (numbers, units): as is
            if s.is_empty() || s.chars().any(|c| c >= '\u{3000}') || !s.chars().any(|c| c.is_ascii_alphabetic()) {
                return s.to_string();
            }
            if let Some(hit) = CACHE.with(|c| c.borrow().get(s).cloned()) {
                return hit;
            }
            let out = match lookup_ja(s) {
                Some(j) => {
                    if l == Lang::Pseudo {
                        pseudo(s)
                    } else {
                        j
                    }
                }
                None => {
                    MISSING.with(|m| {
                        let mut m = m.borrow_mut();
                        if m.len() < 5000 {
                            m.insert(s.to_string());
                        }
                    });
                    s.to_string()
                }
            };
            CACHE.with(|c| {
                let mut c = c.borrow_mut();
                if c.len() > 40_000 {
                    c.clear();
                }
                c.insert(s.to_string(), out.clone());
            });
            out
        }
    }
}

/// Japanese translation regardless of the display language (subtitles); the
/// English text when there is no translation.
pub fn tr_ja(s: &str) -> String {
    lookup_ja(s).unwrap_or_else(|| s.to_string())
}

/// Translate formatted text, given its template (`out` is the English result).
pub fn trf(template: &str, out: String) -> String {
    if lang() == Lang::En {
        return out;
    }
    let key = normalize(template);
    let c = catalog();
    if let Some(ja) = c.exact.get(&key) {
        let segs: Vec<String> = key.split("{}").map(String::from).collect();
        if let Some(args) = capture(&out, &segs) {
            return if lang() == Lang::Pseudo { pseudo(&out) } else { fill(ja, &args) };
        }
    }
    tr(&out)
}

/// Strings seen on screen without a translation (for the diagnostics page).
pub fn missing() -> Vec<String> {
    MISSING.with(|m| m.borrow().iter().cloned().collect())
}

/// Translate a string literal.
macro_rules! t {
    ($s:expr) => {
        $crate::i18n::tr(&$s)
    };
}

/// `format!` and translate the template.
macro_rules! tf {
    ($fmt:literal $(, $arg:expr)* $(,)?) => {
        $crate::i18n::trf($fmt, format!($fmt $(, $arg)*))
    };
}

pub(crate) use {t, tf};

// ------------------------------------------------------------------ locale formatting

/// Plant date and time in the display language: "2031-01-14 06:00:00" or
/// "2031年1月14日 06:00:00".
pub fn datetime(plant_time: f64) -> String {
    match lang() {
        Lang::En => toksim_core::clock::iso(plant_time),
        _ => toksim_core::clock::ja(plant_time),
    }
}

/// English plural; Japanese has none.
pub fn plural(n: u64, one: &str, many: &str) -> String {
    match lang() {
        Lang::En => format!("{n} {}", if n == 1 { one } else { many }),
        _ => format!("{n} {}", tr(many)),
    }
}

/// A number with thousands separators (both locales use commas).
pub fn number(v: f64, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, v.abs());
    let (int, frac) = s.split_once('.').map(|(a, b)| (a.to_string(), Some(b.to_string()))).unwrap_or((s.clone(), None));
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let sign = if v < 0.0 { "-" } else { "" };
    match frac {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

// ------------------------------------------------------------------ fonts

/// Noto Sans JP (SIL OFL 1.1), bundled for Japanese text.
pub const NOTO_SANS_JP: &[u8] = include_bytes!("../assets/fonts/NotoSansJP-Regular.otf");

/// Add the CJK font as a fallback to both families.
pub fn install_fonts(ctx: &eframe::egui::Context) {
    use eframe::egui::{FontData, FontDefinitions, FontFamily};
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("noto_sans_jp".into(), std::sync::Arc::new(FontData::from_static(NOTO_SANS_JP)));
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(fam).or_default().push("noto_sans_jp".into());
    }
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_format_specs() {
        assert_eq!(normalize("{:.1} MW at {x} ({y:>6})"), "{} MW at {} ({})");
        assert_eq!(normalize("{{literal}} {0}"), "{literal} {}");
    }

    #[test]
    fn captures_and_fills() {
        let segs: Vec<String> = "pulse {} archived in {} s".split("{}").map(String::from).collect();
        let a = capture("pulse 1234 archived in 2.5 s", &segs).unwrap();
        assert_eq!(a, vec!["1234", "2.5"]);
        assert_eq!(fill("{1} 秒でパルス {0} を保存", &a), "2.5 秒でパルス 1234 を保存");
        assert_eq!(number(1234567.891, 1), "1,234,567.9");
        assert_eq!(number(-950.0, 0), "-950");
    }

    #[test]
    fn catalogue_parses_without_duplicates_or_empty_values() {
        let mut seen = std::collections::HashSet::new();
        for (en, ja) in parse_catalog(JA_TSV) {
            assert!(!ja.trim().is_empty(), "empty translation for {en:?}");
            assert!(seen.insert(en.clone()), "duplicate key {en:?}");
            let n_en = en.matches("{}").count();
            let n_ja = ja.matches('{').count();
            assert_eq!(n_en, n_ja, "placeholder count differs for {en:?} -> {ja:?}");
        }
    }
}
