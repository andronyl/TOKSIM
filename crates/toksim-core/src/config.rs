//! Plant configuration: machine description, subsystems and pulse programme.
//!
//! Scenario files are TOML.  Every field has a default, so a scenario only needs
//! to state what differs.  Validation is strict: unknown sections or keys and
//! wrong types are errors (an integer is accepted where a float is expected).

use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::physics::radiation::Species;

/// A plant configuration that could not be read or is not valid.
#[derive(Debug, Clone, thiserror::Error, PartialEq)]
pub enum ConfigError {
    /// The configuration is not valid; the message says why.
    #[error("{0}")]
    Msg(String),
}

fn err(s: String) -> ConfigError {
    ConfigError::Msg(s)
}

/// How the plasma is fuelled.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum FuelMode {
    /// Gas puffing only.
    Gas,
    /// Pellets only.
    Pellet,
    /// Gas and pellets.
    Mixed,
}

impl FuelMode {
    /// As str.
    pub fn as_str(self) -> &'static str {
        match self {
            FuelMode::Gas => "gas",
            FuelMode::Pellet => "pellet",
            FuelMode::Mixed => "mixed",
        }
    }
    /// Parse.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "gas" => Some(FuelMode::Gas),
            "pellet" => Some(FuelMode::Pellet),
            "mixed" => Some(FuelMode::Mixed),
            _ => None,
        }
    }
}

/// Conversion from a TOML value with Python-compatible type rules.
trait FromToml: Sized {
    const TYPE: &'static str;
    fn from_toml(v: &toml::Value) -> Result<Self, String>;
    fn to_toml(&self) -> String;
}

fn type_name(v: &toml::Value) -> &'static str {
    match v {
        toml::Value::String(_) => "str",
        toml::Value::Integer(_) => "int",
        toml::Value::Float(_) => "float",
        toml::Value::Boolean(_) => "bool",
        toml::Value::Datetime(_) => "datetime",
        toml::Value::Array(_) => "list",
        toml::Value::Table(_) => "dict",
    }
}

impl FromToml for f64 {
    const TYPE: &'static str = "float";
    fn from_toml(v: &toml::Value) -> Result<Self, String> {
        match v {
            toml::Value::Float(f) => Ok(*f),
            toml::Value::Integer(i) => Ok(*i as f64),
            _ => Err(type_name(v).into()),
        }
    }
    fn to_toml(&self) -> String {
        // Python repr of a float
        if self.fract() == 0.0 && self.abs() < 1e16 { format!("{self:.1}") } else { format!("{self}") }
    }
}

impl FromToml for u32 {
    const TYPE: &'static str = "int";
    fn from_toml(v: &toml::Value) -> Result<Self, String> {
        match v {
            toml::Value::Integer(i) if u32::try_from(*i).is_ok() => Ok(*i as u32),
            toml::Value::Integer(_) => Err("int out of range".into()),
            _ => Err(type_name(v).into()),
        }
    }
    fn to_toml(&self) -> String {
        self.to_string()
    }
}

impl FromToml for bool {
    const TYPE: &'static str = "bool";
    fn from_toml(v: &toml::Value) -> Result<Self, String> {
        match v {
            toml::Value::Boolean(b) => Ok(*b),
            _ => Err(type_name(v).into()),
        }
    }
    fn to_toml(&self) -> String {
        if *self { "true".into() } else { "false".into() }
    }
}

impl FromToml for String {
    const TYPE: &'static str = "str";
    fn from_toml(v: &toml::Value) -> Result<Self, String> {
        match v {
            toml::Value::String(s) => Ok(s.clone()),
            _ => Err(type_name(v).into()),
        }
    }
    fn to_toml(&self) -> String {
        format!("\"{}\"", self.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

impl FromToml for Species {
    const TYPE: &'static str = "str";
    fn from_toml(v: &toml::Value) -> Result<Self, String> {
        match v {
            toml::Value::String(s) => Species::parse(s).ok_or_else(|| format!("unknown species '{s}'")),
            _ => Err(type_name(v).into()),
        }
    }
    fn to_toml(&self) -> String {
        format!("\"{}\"", self.name())
    }
}

impl FromToml for FuelMode {
    const TYPE: &'static str = "str";
    fn from_toml(v: &toml::Value) -> Result<Self, String> {
        match v {
            toml::Value::String(s) => FuelMode::parse(s).ok_or_else(|| format!("unknown fuel mode '{s}'")),
            _ => Err(type_name(v).into()),
        }
    }
    fn to_toml(&self) -> String {
        format!("\"{}\"", self.as_str())
    }
}

macro_rules! section {
    ($name:ident, $sec:literal { $( $field:ident : $ty:ty = $def:expr => $key:literal ),* $(,)? }) => {
        #[doc = concat!("The `[", $sec, "]` section of a plant configuration.")]
        #[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
        pub struct $name { $( #[doc = concat!("`", $key, "` in the configuration file.")] pub $field: $ty, )* }

        impl Default for $name {
            fn default() -> Self { Self { $( $field: $def, )* } }
        }

        impl $name {
            /// The section's name in the configuration file.
            pub const SECTION: &'static str = $sec;
            /// The keys the section accepts.
            pub const KEYS: &'static [&'static str] = &[$($key),*];

            fn set(&mut self, key: &str, v: &toml::Value, src: &str) -> Result<(), ConfigError> {
                match key {
                    $( $key => {
                        self.$field = <$ty as FromToml>::from_toml(v).map_err(|got| {
                            if got.contains(' ') {
                                err(format!("{src}: [{}].{}: {got}", $sec, $key))
                            } else {
                                err(format!("{src}: [{}].{} expects {}, got {got}", $sec, $key, <$ty as FromToml>::TYPE))
                            }
                        })?;
                    } )*
                    _ => return Err(err(format!("{src}: unknown key '{key}' in [{}]", $sec))),
                }
                Ok(())
            }

            fn dump(&self, out: &mut String) {
                let _ = writeln!(out, "[{}]", $sec);
                $( let _ = writeln!(out, "{} = {}", $key, FromToml::to_toml(&self.$field)); )*
                out.push('\n');
            }
        }
    };
}

section!(MachineCfg, "machine" {
    name: String = "UNNAMED".into() => "name",
    description: String = String::new() => "description",
    r0: f64 = 6.2 => "R0",
    a: f64 = 2.0 => "a",
    kappa: f64 = 1.70 => "kappa",
    delta: f64 = 0.33 => "delta",
    kappa_max: f64 = 1.85 => "kappa_max",
    b0: f64 = 5.3 => "b0",
    ip_max: f64 = 17.0 => "ip_max",
    h98: f64 = 1.0 => "h98",
    beta_n_limit: f64 = 3.5 => "beta_n_limit",
    alpha_crit: f64 = 1.10 => "alpha_crit",
    wall_reflectivity: f64 = 0.6 => "wall_reflectivity",
    first_wall_area: f64 = 0.0 => "first_wall_area",
    lowz_species: Species = Species::Be => "lowz_species",
    lowz_conc: f64 = 0.01 => "lowz_conc",
    t_cq_min_ms: f64 = 50.0 => "t_cq_min_ms",
});

section!(MagnetCfg, "magnets" {
    tf_type: String = "LTS".into() => "tf_type",
    tf_op_temp: f64 = 4.5 => "tf_op_temp",
    tf_tcs: f64 = 6.5 => "tf_tcs",
    tf_ramp_time: f64 = 45.0 => "tf_ramp_time",
    tf_dump_tau: f64 = 11.0 => "tf_dump_tau",
    tf_stored_energy: f64 = 41.0 => "tf_stored_energy",
    tf_heat_capacity: f64 = 900.0 => "tf_heat_capacity",
    cs_flux: f64 = 300.0 => "cs_flux",
    cs_vmax: f64 = 20.0 => "cs_vmax",
    cs_recharge_rate: f64 = 2.5 => "cs_recharge_rate",
    cryo_capacity: f64 = 75.0 => "cryo_capacity",
    cryo_static: f64 = 30.0 => "cryo_static",
    nuclear_heating: f64 = 0.030 => "nuclear_heating",
    cryo_cop: f64 = 250.0 => "cryo_cop",
});

section!(HeatingCfg, "heating" {
    nbi_max: f64 = 33.0 => "nbi_max",
    nbi_energy: f64 = 1000.0 => "nbi_energy",
    nbi_units: u32 = 2 => "nbi_units",
    nbi_eff: f64 = 0.35 => "nbi_eff",
    nbi_shine_limit: f64 = 0.12 => "nbi_shine_limit",
    ecrh_max: f64 = 20.0 => "ecrh_max",
    ecrh_freq: f64 = 170.0 => "ecrh_freq",
    ecrh_units: u32 = 24 => "ecrh_units",
    ecrh_eff: f64 = 0.40 => "ecrh_eff",
    icrh_max: f64 = 20.0 => "icrh_max",
    icrh_eff: f64 = 0.55 => "icrh_eff",
    standby_frac: f64 = 0.06 => "standby_frac",
});

section!(FuellingCfg, "fuelling" {
    gas_max: f64 = 400.0 => "gas_max",
    pellet_size: f64 = 30.0 => "pellet_size",
    pellet_max_hz: f64 = 16.0 => "pellet_max_hz",
    pellet_speed: f64 = 300.0 => "pellet_speed",
    pump_speed: f64 = 1.0 => "pump_speed",
    seed_max: f64 = 2.0 => "seed_max",
    he_tau_ratio: f64 = 5.0 => "he_tau_ratio",
});

section!(BlanketCfg, "blanket" {
    multiplication: f64 = 1.18 => "multiplication",
    tbr: f64 = 0.0 => "tbr",
    coolant: String = "H2O".into() => "coolant",
    t_in: f64 = 100.0 => "t_in",
    t_out_design: f64 = 150.0 => "t_out_design",
    p_th_design: f64 = 1000.0 => "p_th_design",
    heat_capacity: f64 = 1200.0 => "heat_capacity",
    conversion: bool = false => "conversion",
    eta_design: f64 = 0.33 => "eta_design",
    pump_frac: f64 = 0.02 => "pump_frac",
    divertor_spread: f64 = 100.0 => "divertor_spread",
    divertor_q_limit: f64 = 10.0 => "divertor_q_limit",
    divertor_t_cool: f64 = 120.0 => "divertor_t_cool",
});

section!(SiteCfg, "site" {
    base_load: f64 = 60.0 => "base_load",
    tritium_plant: f64 = 15.0 => "tritium_plant",
    t_storage: f64 = 3000.0 => "t_storage",
    t_invessel_limit: f64 = 700.0 => "t_invessel_limit",
    t_retention: f64 = 0.002 => "t_retention",
    t_process_time: f64 = 900.0 => "t_process_time",
    t_extract_time: f64 = 1800.0 => "t_extract_time",
});

section!(PulseCfg, "pulse" {
    ip_flattop: f64 = 15.0 => "ip_flattop",
    ip_breakdown: f64 = 0.5 => "ip_breakdown",
    ip_ramp_rate: f64 = 0.25 => "ip_ramp_rate",
    ip_rampdown_rate: f64 = 0.20 => "ip_rampdown_rate",
    flattop: f64 = 400.0 => "flattop",
    density_fg: f64 = 0.85 => "density_fg",
    tritium_frac: f64 = 0.5 => "tritium_frac",
    nbi: f64 = 33.0 => "nbi",
    ecrh: f64 = 20.0 => "ecrh",
    icrh: f64 = 20.0 => "icrh",
    ecrh_rho: f64 = 0.35 => "ecrh_rho",
    heating_at: f64 = 0.6 => "heating_at",
    fuel_mode: FuelMode = FuelMode::Gas => "fuel_mode",
    seeding: bool = true => "seeding",
    seed_species: Species = Species::Ne => "seed_species",
    q_div_target: f64 = 7.0 => "q_div_target",
    rmp: bool = false => "rmp",
    pfus_control: bool = false => "pfus_control",
    pfus_target: f64 = 500.0 => "pfus_target",
});

/// A complete tokamak plant configuration (one of the built-in scenarios, or a TOML file).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Config {
    /// Machine.
    pub machine: MachineCfg,
    /// Magnets.
    pub magnets: MagnetCfg,
    /// Heating.
    pub heating: HeatingCfg,
    /// Fuelling.
    pub fuelling: FuellingCfg,
    /// Blanket.
    pub blanket: BlanketCfg,
    /// Site.
    pub site: SiteCfg,
    /// Pulse number.
    pub pulse: PulseCfg,
    /// Where this configuration came from (file path or built-in name).
    pub source: String,
    /// Built-in scenario key if loaded from the built-in set.
    #[serde(default)]
    pub scenario_key: String,
}

const BUILTIN: &[(&str, &str)] = &[
    ("compact-hts", include_str!("../../../scenarios/compact-hts.toml")),
    ("demo-class", include_str!("../../../scenarios/demo-class.toml")),
    ("large-sc-tokamak", include_str!("../../../scenarios/large-sc-tokamak.toml")),
    ("pilot-plant-hts", include_str!("../../../scenarios/pilot-plant-hts.toml")),
];

/// Built-in scenarios as (name, TOML text), sorted by name.
pub fn builtin_scenarios() -> &'static [(&'static str, &'static str)] {
    BUILTIN
}

/// Parse a configuration from TOML text; `source` names it in error messages.
pub fn from_toml_str(text: &str, source: &str) -> Result<Config, ConfigError> {
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| err(format!("{source}: TOML syntax error: {}", e.message())))?;
    let mut cfg = Config { source: source.to_string(), ..Default::default() };
    for (sec, value) in &table {
        let toml::Value::Table(t) = value else {
            return Err(err(format!("{source}: [{sec}] must be a table")));
        };
        for (k, v) in t {
            match sec.as_str() {
                "machine" => cfg.machine.set(k, v, source)?,
                "magnets" => cfg.magnets.set(k, v, source)?,
                "heating" => cfg.heating.set(k, v, source)?,
                "fuelling" => cfg.fuelling.set(k, v, source)?,
                "blanket" => cfg.blanket.set(k, v, source)?,
                "site" => cfg.site.set(k, v, source)?,
                "pulse" => cfg.pulse.set(k, v, source)?,
                _ => return Err(err(format!("{source}: unknown section [{sec}]"))),
            }
        }
    }
    cfg.validate()?;
    Ok(cfg)
}

/// Load a configuration from a TOML file.
pub fn load(path: &Path) -> Result<Config, ConfigError> {
    let text = std::fs::read_to_string(path).map_err(|e| err(format!("{}: {e}", path.display())))?;
    from_toml_str(&text, &path.display().to_string())
}

/// Resolve a built-in scenario name or a path to a configuration.
pub fn resolve(name_or_path: &str) -> Result<Config, ConfigError> {
    let p = Path::new(name_or_path);
    if p.extension().is_some_and(|e| e == "toml") && p.exists() {
        return load(p);
    }
    if let Some((name, text)) = BUILTIN.iter().find(|(n, _)| *n == name_or_path) {
        let mut c = from_toml_str(text, &format!("<built-in>/{name}.toml"))?;
        c.scenario_key = name.to_string();
        return Ok(c);
    }
    if p.extension().is_some_and(|e| e == "toml") {
        return Err(err(format!("{name_or_path}: file not found")));
    }
    let names: Vec<_> = BUILTIN.iter().map(|b| b.0).collect();
    Err(err(format!("scenario '{name_or_path}' not found (built-in: {})", names.join(", "))))
}

/// Write a configuration out as TOML.
pub fn dump_toml(cfg: &Config) -> String {
    let mut s = String::new();
    cfg.machine.dump(&mut s);
    cfg.magnets.dump(&mut s);
    cfg.heating.dump(&mut s);
    cfg.fuelling.dump(&mut s);
    cfg.blanket.dump(&mut s);
    cfg.site.dump(&mut s);
    cfg.pulse.dump(&mut s);
    s
}

impl Config {
    /// Physical sanity checks so that no scenario can produce a NaN plant.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let src = &self.source;
        let bad = |sec: &str, k: &str, v: f64| err(format!("{src}: [{sec}].{k} out of range ({v})"));
        let m = &self.machine;
        let chk = |cond: bool, sec: &str, k: &str, v: f64| if cond { Ok(()) } else { Err(bad(sec, k, v)) };
        chk(m.a > 0.0 && m.a.is_finite(), "machine", "a", m.a)?;
        chk(m.r0 > m.a * 1.05 && m.r0.is_finite(), "machine", "R0", m.r0)?;
        chk((1.0..=3.0).contains(&m.kappa), "machine", "kappa", m.kappa)?;
        chk((0.0..0.95).contains(&m.delta), "machine", "delta", m.delta)?;
        chk(m.kappa_max >= 1.0, "machine", "kappa_max", m.kappa_max)?;
        chk(m.b0 > 0.0 && m.b0 < 30.0, "machine", "b0", m.b0)?;
        chk(m.ip_max > 0.0, "machine", "ip_max", m.ip_max)?;
        chk(m.h98 > 0.0 && m.h98 < 5.0, "machine", "h98", m.h98)?;
        chk(m.beta_n_limit > 0.0, "machine", "beta_n_limit", m.beta_n_limit)?;
        chk(m.alpha_crit > 0.0, "machine", "alpha_crit", m.alpha_crit)?;
        chk((0.0..1.0).contains(&m.wall_reflectivity), "machine", "wall_reflectivity", m.wall_reflectivity)?;
        chk((0.0..0.2).contains(&m.lowz_conc), "machine", "lowz_conc", m.lowz_conc)?;
        chk(m.t_cq_min_ms > 0.0, "machine", "t_cq_min_ms", m.t_cq_min_ms)?;
        let g = &self.magnets;
        chk(g.tf_op_temp > 0.0 && g.tf_tcs > g.tf_op_temp, "magnets", "tf_tcs", g.tf_tcs)?;
        chk(g.tf_ramp_time > 0.0, "magnets", "tf_ramp_time", g.tf_ramp_time)?;
        chk(g.tf_dump_tau > 0.0, "magnets", "tf_dump_tau", g.tf_dump_tau)?;
        chk(g.tf_heat_capacity > 0.0, "magnets", "tf_heat_capacity", g.tf_heat_capacity)?;
        chk(g.cs_flux > 0.0, "magnets", "cs_flux", g.cs_flux)?;
        chk(g.cs_vmax > 0.0, "magnets", "cs_vmax", g.cs_vmax)?;
        chk(g.cryo_capacity > 0.0, "magnets", "cryo_capacity", g.cryo_capacity)?;
        let h = &self.heating;
        for (k, v) in [("nbi_max", h.nbi_max), ("ecrh_max", h.ecrh_max), ("icrh_max", h.icrh_max)] {
            chk((0.0..1000.0).contains(&v), "heating", k, v)?;
        }
        for (k, v) in [("nbi_eff", h.nbi_eff), ("ecrh_eff", h.ecrh_eff), ("icrh_eff", h.icrh_eff)] {
            chk(v > 0.0 && v <= 1.0, "heating", k, v)?;
        }
        chk(h.nbi_energy > 0.0, "heating", "nbi_energy", h.nbi_energy)?;
        chk(h.ecrh_freq > 0.0, "heating", "ecrh_freq", h.ecrh_freq)?;
        let f = &self.fuelling;
        chk(f.gas_max > 0.0, "fuelling", "gas_max", f.gas_max)?;
        chk(f.pellet_size > 0.0, "fuelling", "pellet_size", f.pellet_size)?;
        chk(f.pellet_speed > 0.0, "fuelling", "pellet_speed", f.pellet_speed)?;
        chk(f.pump_speed > 0.0, "fuelling", "pump_speed", f.pump_speed)?;
        chk(f.seed_max >= 0.0, "fuelling", "seed_max", f.seed_max)?;
        let b = &self.blanket;
        chk(b.t_out_design > b.t_in, "blanket", "t_out_design", b.t_out_design)?;
        chk(b.p_th_design > 0.0, "blanket", "p_th_design", b.p_th_design)?;
        chk(b.heat_capacity > 0.0, "blanket", "heat_capacity", b.heat_capacity)?;
        chk(b.divertor_spread > 0.0, "blanket", "divertor_spread", b.divertor_spread)?;
        chk(b.divertor_q_limit > 0.0, "blanket", "divertor_q_limit", b.divertor_q_limit)?;
        let s = &self.site;
        chk(s.t_process_time > 0.0, "site", "t_process_time", s.t_process_time)?;
        chk(s.t_extract_time > 0.0, "site", "t_extract_time", s.t_extract_time)?;
        let p = &self.pulse;
        chk(p.ip_flattop > 0.0 && p.ip_flattop <= m.ip_max * 1.0001, "pulse", "ip_flattop", p.ip_flattop)?;
        chk(p.ip_breakdown > 0.0 && p.ip_breakdown < p.ip_flattop, "pulse", "ip_breakdown", p.ip_breakdown)?;
        chk(p.ip_ramp_rate > 0.0, "pulse", "ip_ramp_rate", p.ip_ramp_rate)?;
        chk(p.ip_rampdown_rate > 0.0, "pulse", "ip_rampdown_rate", p.ip_rampdown_rate)?;
        chk(p.flattop > 0.0, "pulse", "flattop", p.flattop)?;
        chk(p.density_fg > 0.05 && p.density_fg < 1.5, "pulse", "density_fg", p.density_fg)?;
        chk((0.0..=1.0).contains(&p.tritium_frac), "pulse", "tritium_frac", p.tritium_frac)?;
        chk((0.0..=0.9).contains(&p.ecrh_rho), "pulse", "ecrh_rho", p.ecrh_rho)?;
        chk((0.0..=1.0).contains(&p.heating_at), "pulse", "heating_at", p.heating_at)?;
        Ok(())
    }

    /// Short machine tag, e.g. "LSC-1".
    pub fn tag(&self) -> String {
        self.machine.name.split_whitespace().next().unwrap_or("PLANT").to_string()
    }

    /// Key used for per-plant persistent state.
    pub fn plant_key(&self) -> String {
        if self.scenario_key.is_empty() { self.tag().to_lowercase() } else { self.scenario_key.clone() }
    }
}
