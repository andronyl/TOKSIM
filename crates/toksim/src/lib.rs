//! TOKSIM workstation, server and command-line tools.
//!
//! The binary in `main.rs` only attaches the Windows console and calls
//! [`run_cli`]; everything else lives here so tests, benchmarks and fuzz
//! targets can reach it.
pub mod app;
pub mod appconfig;
pub mod audio;
pub mod cli;
pub mod crash;
pub mod i18n;
#[cfg(test)]
mod i18n_keys;
pub mod logging;
pub mod net;
pub mod persist;
pub mod service;
pub mod winservice;

use clap::Parser;

/// Parse the command line and run what it asks for. Returns the exit code.
pub fn run_cli() -> i32 {
    let args = cli::Cli::parse();
    crash::install();
    // the level: --log-level, else the configuration file, else info
    let file_cfg = appconfig::AppConfig::load(args.config.as_deref()).ok();
    let level = args.log_level.clone().or_else(|| file_cfg.as_ref().map(|c| c.logging.level.clone())).unwrap_or_else(|| "info".into());
    let _log = logging::init(&level, file_cfg.as_ref().is_none_or(|c| c.logging.files));
    tracing::debug!(version = toksim_core::VERSION, os = std::env::consts::OS, "TOKSIM starting");
    match args.cmd {
        None => app::run_menu(false),
        Some(cli::Cmd::Gui { scenario, fresh, mute, speed, host, port, password, name, desk, role, team }) => {
            match cli::parse_operator(&name, &desk, &role, &team) {
                Ok(op) => gui(scenario, fresh, mute, speed, if host { Some((format!("0.0.0.0:{port}"), password)) } else { None }, op),
                Err(e) => {
                    eprintln!("toksim: {e}");
                    2
                }
            }
        }
        Some(cli::Cmd::Join { server, name, desk, role, team, password, mute }) => match cli::parse_operator(&name, &desk, &role, &team) {
            Ok(op) => app::run(app::Launch::Join { server, password }, op, mute),
            Err(e) => {
                eprintln!("toksim: {e}");
                2
            }
        },
        Some(cli::Cmd::Server { scenario, port, bind, password, fresh, speed }) => {
            cli::server(args.config.as_deref(), scenario, bind, port, password, fresh, speed)
        }
        Some(cli::Cmd::Config { what }) => cli::config(args.config.as_deref(), &what),
        Some(cli::Cmd::Health { addr }) => service::probe(&addr),
        Some(cli::Cmd::Service { what }) => winservice::command(&what, args.config.as_deref()),
        Some(cli::Cmd::List) => cli::list(),
        Some(cli::Cmd::Show { scenario }) => cli::show(&scenario),
        Some(cli::Cmd::Malfunctions) => cli::malfunctions(),
        Some(cli::Cmd::AudioCheck { out, say }) => audio::check::run(out, &say),
        Some(cli::Cmd::Run { scenario, pulses, flattop, tritium, max_time, interval, csv, seed, quiet, no_archive, malfunction, save_state }) => {
            cli::run(&scenario, pulses, flattop, tritium, max_time, interval, csv, seed, quiet, no_archive, &malfunction, save_state)
        }
    }
}

fn gui(scenario: Option<String>, fresh: bool, mute: bool, speed: f64, host: Option<(String, String)>, op: toksim_core::site::Operator) -> i32 {
    let name = scenario.unwrap_or_else(|| "large-sc-tokamak".into());
    match toksim_core::config::resolve(&name) {
        Ok(cfg) => app::run(app::Launch::Local { cfg, fresh, speed, host }, op, mute),
        Err(e) => {
            eprintln!("toksim: {e}");
            2
        }
    }
}
