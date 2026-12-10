//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use toksim_core::config::{builtin_scenarios, dump_toml, from_toml_str, resolve};

#[test]
fn builtin_scenarios_load() {
    let names: Vec<_> = builtin_scenarios().iter().map(|s| s.0).collect();
    assert_eq!(names, ["compact-hts", "demo-class", "large-sc-tokamak", "pilot-plant-hts"]);
    for (n, _) in builtin_scenarios() {
        let c = resolve(n).unwrap();
        assert!(c.machine.r0 > c.machine.a && c.machine.a > 0.0);
    }
}

#[test]
fn unknown_key_rejected() {
    let e = from_toml_str("[machine]\nR0 = 6.2\nmajor_radius_typo = 1.0\n", "x.toml").unwrap_err();
    assert_eq!(e.to_string(), "x.toml: unknown key 'major_radius_typo' in [machine]");
}

#[test]
fn unknown_section_rejected() {
    assert!(from_toml_str("[reactor]\nx=1\n", "x").is_err());
}

#[test]
fn wrong_type_rejected() {
    let e = from_toml_str("[machine]\nR0 = \"six\"\n", "x.toml").unwrap_err();
    assert_eq!(e.to_string(), "x.toml: [machine].R0 expects float, got str");
}

#[test]
fn int_accepted_for_float() {
    assert_eq!(from_toml_str("[machine]\nR0 = 6\n", "x").unwrap().machine.r0, 6.0);
}

#[test]
fn defaults_match_reference() {
    let c = from_toml_str("", "x").unwrap();
    assert_eq!((c.machine.r0, c.machine.alpha_crit, c.magnets.cs_flux, c.pulse.density_fg), (6.2, 1.10, 300.0, 0.85));
}

#[test]
fn dump_roundtrip() {
    let c = resolve("compact-hts").unwrap();
    let c2 = from_toml_str(&dump_toml(&c), "rt").unwrap();
    assert_eq!(dump_toml(&c), dump_toml(&c2));
}

#[test]
fn rejects_nonphysical_geometry() {
    for bad in
        ["[machine]\na = 0\n", "[machine]\nR0 = 1.0\na = 2.0\n", "[machine]\nkappa = -1\n", "[pulse]\nip_flattop = 0\n", "[machine]\nlowz_species = \"Xx\"\n"]
    {
        assert!(from_toml_str(bad, "x").is_err(), "{bad}");
    }
}

#[test]
fn syntax_error_is_message() {
    assert!(from_toml_str("[machine\nR0 = ", "x").unwrap_err().to_string().contains("syntax"));
}
