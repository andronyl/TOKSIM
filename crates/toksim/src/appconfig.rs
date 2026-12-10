//! The TOKSIM configuration file, `toksim.toml`, for the dedicated server and
//! the operational settings of every process.
//!
//! One file, three layers, later ones winning:
//! 1. built-in defaults;
//! 2. the file: `--config <path>`, else `toksim.toml` in the data directory
//!    (optional);
//! 3. environment variables `TOKSIM_<SECTION>_<KEY>`, for example
//!    `TOKSIM_SERVER_PORT=47100` or `TOKSIM_LOGGING_LEVEL=debug`.
//!
//! Unknown keys are errors (a typo must not be silently ignored), every value
//! is range-checked, and `toksim config schema` prints the JSON Schema that
//! editors can use to validate the file as it is typed
//! (`docs/toksim.schema.json`). `toksim config check` validates a file and
//! `toksim config show` prints the effective configuration.
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The whole configuration.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AppConfig {
    /// The dedicated site server (`toksim server`).
    pub server: ServerConfig,
    /// Protection of the server against misbehaving stations.
    pub limits: LimitsConfig,
    /// Logging.
    pub logging: LoggingConfig,
}

/// The dedicated site server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    /// Tokamak scenario of the site (built-in name or a .toml path).
    pub scenario: String,
    /// Address to listen on.
    pub bind: String,
    /// TCP port for workstations.
    pub port: u16,
    /// Session password; empty admits anyone. Prefer `password_file`.
    pub password: String,
    /// File holding the session password (first line), e.g. a secret mount.
    pub password_file: Option<PathBuf>,
    /// Port of the HTTP health endpoint (`/health`, `/ready`); 0 turns it off.
    pub health_port: u16,
    /// Address the health endpoint listens on.
    pub health_bind: String,
    /// Simulation speed (1 = real time).
    pub speed: f64,
    /// Seconds between automatic saves.
    pub autosave_secs: u64,
    /// Seconds between status lines in the log.
    pub status_secs: u64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            scenario: toksim_core::scenario::SCENARIO_TOKAMAK.into(),
            bind: "0.0.0.0".into(),
            port: crate::net::DEFAULT_PORT,
            password: String::new(),
            password_file: None,
            health_port: crate::net::DEFAULT_PORT + 1,
            health_bind: "127.0.0.1".into(),
            speed: 1.0,
            autosave_secs: 120,
            status_secs: 60,
        }
    }
}

/// Limits the server enforces on stations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LimitsConfig {
    /// Most stations connected at once.
    pub max_clients: usize,
    /// Failed logins from one address before it is locked out.
    pub max_failures: u32,
    /// Lock-out after too many failed logins [s].
    pub lockout_secs: u64,
    /// Commands per second per station.
    pub cmd_rate: f64,
    /// Command burst per station.
    pub cmd_burst: f64,
    /// Disconnect a silent station after this long [s].
    pub idle_timeout_secs: u64,
}

impl Default for LimitsConfig {
    fn default() -> Self {
        let l = crate::net::ServerLimits::default();
        LimitsConfig {
            max_clients: l.max_clients,
            max_failures: l.max_failures,
            lockout_secs: l.lockout.as_secs(),
            cmd_rate: l.cmd_rate,
            cmd_burst: l.cmd_burst,
            idle_timeout_secs: l.idle_timeout.as_secs(),
        }
    }
}

/// Logging.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LoggingConfig {
    /// error, warn, info, debug, trace, or a tracing filter.
    pub level: String,
    /// Also write rotating daily log files to the data directory.
    pub files: bool,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        LoggingConfig { level: "info".into(), files: true }
    }
}

/// A configuration that could not be used.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The file could not be read.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// Not valid TOML, or unknown or mistyped keys.
    #[error("{path}: {message}")]
    Parse {
        /// The file.
        path: String,
        /// What the parser said.
        message: String,
    },
    /// An environment override that does not fit its key.
    #[error("environment variable {var}: {message}")]
    Env {
        /// The variable.
        var: String,
        /// Why.
        message: String,
    },
    /// Values outside their allowed range.
    #[error("invalid configuration:\n  {}", .0.join("\n  "))]
    Invalid(Vec<String>),
}

impl LimitsConfig {
    /// The limits as the server takes them.
    pub fn server_limits(&self) -> crate::net::ServerLimits {
        crate::net::ServerLimits {
            max_clients: self.max_clients,
            max_failures: self.max_failures,
            lockout: std::time::Duration::from_secs(self.lockout_secs),
            cmd_rate: self.cmd_rate,
            cmd_burst: self.cmd_burst,
            idle_timeout: std::time::Duration::from_secs(self.idle_timeout_secs),
        }
    }
}

/// The default location of the file.
pub fn default_path() -> PathBuf {
    toksim_core::engine::archive::data_dir().join("toksim.toml")
}

impl AppConfig {
    /// Load with the three layers: defaults, the file (if any), the environment.
    pub fn load(path: Option<&Path>) -> Result<AppConfig, ConfigError> {
        let (text, name) = if let Some(p) = path {
            (std::fs::read_to_string(p).map_err(|source| ConfigError::Io { path: p.to_path_buf(), source })?, p.display().to_string())
        } else {
            let p = default_path();
            match std::fs::read_to_string(&p) {
                Ok(t) => (t, p.display().to_string()),
                Err(_) => (String::new(), "defaults".into()),
            }
        };
        Self::from_sources(&text, &name, std::env::vars())
    }

    /// Build from TOML text and an environment (for tests).
    pub fn from_sources(text: &str, name: &str, env: impl Iterator<Item = (String, String)>) -> Result<AppConfig, ConfigError> {
        let parse = |message: String| ConfigError::Parse { path: name.to_string(), message };
        // the file over the defaults
        let mut table = toml::Table::try_from(AppConfig::default()).map_err(|e| parse(e.to_string()))?;
        let file: toml::Table = text.parse().map_err(|e: toml::de::Error| parse(e.message().to_string()))?;
        for (sec, v) in file {
            match (table.get_mut(&sec), v) {
                (Some(toml::Value::Table(dst)), toml::Value::Table(src)) => dst.extend(src),
                (_, v) => {
                    table.insert(sec, v);
                }
            }
        }
        // the environment over the file
        for (var, val) in env {
            let Some(rest) = var.strip_prefix("TOKSIM_") else { continue };
            let lower = rest.to_ascii_lowercase();
            let Some((sec, key)) = ["server", "limits", "logging"].iter().find_map(|s| lower.strip_prefix(&format!("{s}_")).map(|k| (*s, k.to_string())))
            else {
                continue;
            };
            let Some(toml::Value::Table(t)) = table.get_mut(sec) else { continue };
            let Some(cur) = t.get(&key) else {
                return Err(ConfigError::Env { var, message: format!("no key {key} in [{sec}]") });
            };
            let new = match cur {
                toml::Value::Integer(_) => val.trim().parse::<i64>().map(toml::Value::Integer).map_err(|e| e.to_string()),
                toml::Value::Float(_) => val.trim().parse::<f64>().map(toml::Value::Float).map_err(|e| e.to_string()),
                toml::Value::Boolean(_) => match val.trim().to_ascii_lowercase().as_str() {
                    "1" | "true" | "yes" | "on" => Ok(toml::Value::Boolean(true)),
                    "0" | "false" | "no" | "off" => Ok(toml::Value::Boolean(false)),
                    _ => Err("expected true or false".into()),
                },
                _ => Ok(toml::Value::String(val.clone())),
            }
            .map_err(|message| ConfigError::Env { var: var.clone(), message })?;
            t.insert(key, new);
        }
        // optional keys that are absent from the defaults (password_file)
        if let Ok(v) = std::env::var("TOKSIM_SERVER_PASSWORD_FILE")
            && let Some(toml::Value::Table(t)) = table.get_mut("server")
        {
            t.insert("password_file".into(), toml::Value::String(v));
        }
        let cfg: AppConfig = toml::Value::Table(table).try_into().map_err(|e: toml::de::Error| parse(e.message().to_string()))?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Check every value's range.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let mut e = Vec::new();
        let s = &self.server;
        if s.port == 0 {
            e.push("server.port must be 1-65535".to_string());
        }
        if s.health_port != 0 && s.health_port == s.port && s.health_bind == s.bind {
            e.push("server.health_port must differ from server.port".into());
        }
        if !(0.0..=1000.0).contains(&s.speed) || !s.speed.is_finite() {
            e.push(format!("server.speed {} must be 0-1000 (0 = as fast as possible)", s.speed));
        }
        if s.autosave_secs < 5 {
            e.push("server.autosave_secs must be at least 5".into());
        }
        if s.bind.trim().is_empty() {
            e.push("server.bind must not be empty".into());
        }
        if toksim_core::config::resolve(&s.scenario).is_err() {
            e.push(format!("server.scenario: no scenario {}", s.scenario));
        }
        let l = &self.limits;
        if !(1..=1000).contains(&l.max_clients) {
            e.push("limits.max_clients must be 1-1000".into());
        }
        if l.max_failures == 0 {
            e.push("limits.max_failures must be at least 1".into());
        }
        if !(l.cmd_rate > 0.0 && l.cmd_rate <= 10_000.0) {
            e.push("limits.cmd_rate must be above 0 and at most 10000".into());
        }
        if l.cmd_burst < 1.0 {
            e.push("limits.cmd_burst must be at least 1".into());
        }
        if l.idle_timeout_secs < 10 {
            e.push("limits.idle_timeout_secs must be at least 10 (stations ping every 5 s)".into());
        }
        if crate::logging::filter(&self.logging.level).to_string().is_empty() {
            e.push(format!("logging.level {} is not a log filter", self.logging.level));
        }
        if e.is_empty() { Ok(()) } else { Err(ConfigError::Invalid(e)) }
    }

    /// The session password, from `password_file` if set.
    pub fn password(&self) -> Result<String, ConfigError> {
        match &self.server.password_file {
            Some(p) => std::fs::read_to_string(p)
                .map(|t| t.lines().next().unwrap_or("").trim().to_string())
                .map_err(|source| ConfigError::Io { path: p.clone(), source }),
            None => Ok(self.server.password.clone()),
        }
    }

    /// The effective configuration as TOML, password redacted.
    pub fn to_toml_redacted(&self) -> String {
        let mut c = self.clone();
        if !c.server.password.is_empty() {
            c.server.password = "********".into();
        }
        toml::to_string_pretty(&c).unwrap_or_default()
    }
}

/// The JSON Schema of the configuration file.
pub fn schema() -> String {
    serde_json::to_string_pretty(&schemars::schema_for!(AppConfig)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(v: &[(&str, &str)]) -> impl Iterator<Item = (String, String)> {
        v.iter().map(|(a, b)| ((*a).to_string(), (*b).to_string())).collect::<Vec<_>>().into_iter()
    }

    #[test]
    fn defaults_are_valid() {
        let c = AppConfig::from_sources("", "t", env(&[])).unwrap();
        assert_eq!(c, AppConfig::default());
    }

    #[test]
    fn file_then_environment() {
        let c = AppConfig::from_sources(
            "[server]\nport = 4000\nspeed = 2.0\n[logging]\nlevel = \"debug\"\n",
            "t",
            env(&[("TOKSIM_SERVER_PORT", "5000"), ("TOKSIM_LOGGING_FILES", "off")]),
        )
        .unwrap();
        assert_eq!(c.server.port, 5000);
        assert!((c.server.speed - 2.0).abs() < 1e-12);
        assert_eq!(c.logging.level, "debug");
        assert!(!c.logging.files);
    }

    #[test]
    fn unknown_keys_and_bad_values_are_refused() {
        let e = AppConfig::from_sources("[server]\nprot = 1\n", "t", env(&[])).unwrap_err();
        assert!(e.to_string().contains("prot"), "{e}");
        let e = AppConfig::from_sources("[server]\nspeed = -1.0\nport = 0\n", "t", env(&[])).unwrap_err();
        let msg = e.to_string();
        assert!(msg.contains("server.speed") && msg.contains("server.port"), "{msg}");
        let e = AppConfig::from_sources("", "t", env(&[("TOKSIM_SERVER_PORT", "lots")])).unwrap_err();
        assert!(matches!(e, ConfigError::Env { .. }), "{e}");
        let e = AppConfig::from_sources("", "t", env(&[("TOKSIM_SERVER_NOPE", "1")])).unwrap_err();
        assert!(e.to_string().contains("no key nope"), "{e}");
    }

    #[test]
    fn the_committed_schema_is_current() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/toksim.schema.json");
        let now = schema();
        if std::env::var_os("UPDATE_SCHEMA").is_some() {
            std::fs::write(&path, &now).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap_or_default(), now, "regenerate docs/toksim.schema.json with UPDATE_SCHEMA=1");
    }

    #[test]
    fn the_example_file_is_valid() {
        let text = include_str!("../../../packaging/toksim.example.toml");
        AppConfig::from_sources(text, "toksim.example.toml", env(&[])).unwrap();
    }
}
