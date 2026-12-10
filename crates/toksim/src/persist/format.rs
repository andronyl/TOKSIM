//! The versioned save formats and their migrations.
//!
//! Every file TOKSIM writes is a JSON envelope:
//!
//! ```json
//! { "format": "toksim-site", "version": 2, "toksim": "2.3.0", "data": { ... } }
//! ```
//!
//! Files from before 2.3.0 have no envelope; they are format version 1 and are
//! migrated on load. A newer version than this build knows is refused with a
//! clear message rather than half-read. When one part of a site cannot be read
//! (for example the SBR-1 in a save from before it replaced the SMR-1), that
//! part starts fresh and the load reports which parts were reset: the rest of
//! the site survives.
use serde::Serialize;
use serde_json::{Map, Value};
use toksim_core::engine::Engine;
use toksim_core::site::{Site, SiteRest};

/// The kinds of file, by their `format` name.
pub mod kind {
    /// The tokamak plant of one scenario.
    pub const PLANT: &str = "toksim-plant";
    /// The rest of the site (collider, reactors, utilities, off-site, comms).
    pub const SITE: &str = "toksim-site";
    /// A site initial condition (tokamak plus the rest).
    pub const IC: &str = "toksim-ic";
    /// Workstation settings.
    pub const SETTINGS: &str = "toksim-settings";
}

/// The version this build writes.
pub const VERSION: u32 = 2;

/// Why a save could not be read.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// Not JSON at all.
    #[error("not a TOKSIM file: {0}")]
    NotJson(#[source] serde_json::Error),
    /// A different kind of TOKSIM file.
    #[error("this is a {found} file, expected {expected}")]
    WrongKind {
        /// The kind wanted.
        expected: &'static str,
        /// The kind found.
        found: String,
    },
    /// Written by a newer TOKSIM.
    #[error("written by TOKSIM {by} in format version {version}; this is TOKSIM {} (format {VERSION}): update TOKSIM to open it", toksim_core::VERSION)]
    TooNew {
        /// Format version in the file.
        version: u32,
        /// TOKSIM version that wrote it.
        by: String,
    },
    /// The contents do not fit the format.
    #[error("damaged: {0}")]
    Damaged(String),
}

#[derive(Serialize)]
struct Envelope<'a, T: Serialize> {
    format: &'a str,
    version: u32,
    toksim: &'a str,
    data: &'a T,
}

/// Wrap data in the current envelope.
pub fn encode<T: Serialize>(format: &str, data: &T) -> Result<Vec<u8>, SaveError> {
    serde_json::to_vec(&Envelope { format, version: VERSION, toksim: toksim_core::VERSION, data }).map_err(|e| SaveError::Damaged(e.to_string()))
}

/// Unwrap an envelope (or a legacy bare file), migrating it to the current
/// version. Returns the data and the version it was written in.
pub fn open(format: &'static str, bytes: &[u8]) -> Result<(Value, u32), SaveError> {
    let v: Value = serde_json::from_slice(bytes).map_err(SaveError::NotJson)?;
    let Value::Object(mut o) = v else { return Err(SaveError::Damaged("not a JSON object".into())) };
    let (version, data) = if let (Some(Value::String(f)), Some(ver)) = (o.get("format"), o.get("version")) {
        if f != format {
            return Err(SaveError::WrongKind { expected: format, found: f.clone() });
        }
        let ver = ver.as_u64().and_then(|x| u32::try_from(x).ok()).ok_or_else(|| SaveError::Damaged("bad version".into()))?;
        if ver > VERSION {
            let by = o.get("toksim").and_then(Value::as_str).unwrap_or("?").to_string();
            return Err(SaveError::TooNew { version: ver, by });
        }
        (ver, o.remove("data").ok_or_else(|| SaveError::Damaged("no data".into()))?)
    } else {
        (1, Value::Object(o))
    };
    Ok((migrate(format, version, data), version))
}

/// Bring data from `version` up to [`VERSION`], one step at a time.
fn migrate(format: &str, version: u32, mut data: Value) -> Value {
    if version < 2 {
        data = v1_to_v2(format, data);
    }
    data
}

/// 1 -> 2: the envelope arrived; site files gained the research reactor,
/// the off-site response, the broadcast and the running scenario, which load
/// as their defaults when absent.
fn v1_to_v2(_format: &str, data: Value) -> Value {
    data
}

fn object(v: Value) -> Result<Map<String, Value>, SaveError> {
    match v {
        Value::Object(o) => Ok(o),
        _ => Err(SaveError::Damaged("not a JSON object".into())),
    }
}

/// Decode the rest of the site. Parts that cannot be read start fresh; their
/// names are returned so the operator can be told.
pub fn decode_site_rest(data: Value, seed: u64) -> Result<(SiteRest, Vec<&'static str>), SaveError> {
    if let Ok(rest) = serde_json::from_value::<SiteRest>(data.clone()) {
        return Ok((rest, Vec::new()));
    }
    // salvage: replace each unreadable part with a fresh one
    let mut o = object(data)?;
    let fresh = serde_json::to_value(SiteRest::fresh(seed)).map_err(|e| SaveError::Damaged(e.to_string()))?;
    let Value::Object(fresh) = fresh else { return Err(SaveError::Damaged("internal".into())) };
    let mut reset = Vec::new();
    for (key, name) in SiteRest::PARTS {
        let ok = o.get(*key).is_some_and(|v| SiteRest::part_ok(key, v));
        if !ok && let Some(f) = fresh.get(*key) {
            o.insert((*key).to_string(), f.clone());
            reset.push(*name);
        }
    }
    let rest = serde_json::from_value::<SiteRest>(Value::Object(o)).map_err(|e| SaveError::Damaged(e.to_string()))?;
    Ok((rest, reset))
}

/// Decode a tokamak plant.
pub fn decode_plant(data: Value) -> Result<Engine, SaveError> {
    let mut e: Engine = serde_json::from_value(data).map_err(|e| SaveError::Damaged(e.to_string()))?;
    e.post_load();
    Ok(e)
}

/// Decode a whole-site file (plant file + site file bytes), as loading does.
/// Used by tests and the fuzz targets.
pub fn decode_site(plant: &[u8], site: &[u8]) -> Result<(Site, Vec<&'static str>), SaveError> {
    let (p, _) = open(kind::PLANT, plant)?;
    let tok = decode_plant(p)?;
    let (r, _) = open(kind::SITE, site)?;
    let (rest, reset) = decode_site_rest(r, 1)?;
    Ok((Site::from_parts(tok, rest), reset))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn site() -> Site {
        let cfg = toksim_core::config::resolve("compact-hts").unwrap();
        let mut s = Site::new(Engine::new(cfg, 3, false), 3);
        s.advance(5.0);
        s
    }

    #[test]
    fn a_site_round_trips_through_the_envelope() {
        let s = site();
        let plant = encode(kind::PLANT, &s.tok).unwrap();
        let rest = encode(kind::SITE, &super::super::SiteRestRef::of(&s)).unwrap();
        let (back, reset) = decode_site(&plant, &rest).unwrap();
        assert!(reset.is_empty());
        assert_eq!(back.tok.t, s.tok.t);
        assert_eq!(back.rr.v.power_kw, s.rr.v.power_kw);
        assert_eq!(back.smr.v.aprm, s.smr.v.aprm);
    }

    #[test]
    fn legacy_bare_files_load_as_version_1() {
        let s = site();
        let plant = serde_json::to_vec(&s.tok).unwrap();
        let (v, ver) = open(kind::PLANT, &plant).unwrap();
        assert_eq!(ver, 1);
        assert!(decode_plant(v).is_ok());
    }

    #[test]
    fn newer_and_wrong_files_are_refused_clearly() {
        let b = br#"{"format":"toksim-site","version":99,"toksim":"9.0.0","data":{}}"#;
        let e = open(kind::SITE, b).unwrap_err();
        assert!(matches!(e, SaveError::TooNew { version: 99, .. }), "{e}");
        assert!(e.to_string().contains("9.0.0"));
        let b = br#"{"format":"toksim-plant","version":2,"toksim":"2.3.0","data":{}}"#;
        assert!(matches!(open(kind::SITE, b), Err(SaveError::WrongKind { .. })));
    }

    #[test]
    fn an_unreadable_part_starts_fresh_and_the_rest_survives() {
        let s = site();
        let mut v = serde_json::to_value(super::super::SiteRestRef::of(&s)).unwrap();
        v["smr"] = serde_json::json!({"old": "pressurised water reactor"});
        let (rest, reset) = decode_site_rest(v, 1).unwrap();
        assert_eq!(reset, vec!["SBR-1"]);
        assert_eq!(rest.col.t, s.col.t);
    }

    proptest! {
        #[test]
        fn arbitrary_bytes_never_panic(a in prop::collection::vec(any::<u8>(), 0..400), b in prop::collection::vec(any::<u8>(), 0..400)) {
            let _ = decode_site(&a, &b);
        }
    }
}
