//! TOKSIM: research site simulator (tokamak, hadron collider, SMR, site utilities).
// On Windows the workstation is a GUI program (no console window when it is
// double-clicked); the command-line tools attach to the parent console.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod app;
mod audio;
mod cli;
mod i18n;
#[cfg(test)]
mod i18n_keys;
mod net;
mod persist;

use clap::Parser;

fn main() {
    #[cfg(windows)]
    if std::env::args().len() > 1 {
        // SAFETY: plain Win32 call without pointers
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS);
        }
    }
    let args = cli::Cli::parse();
    let code = match args.cmd {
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
        Some(cli::Cmd::Server { scenario, port, bind, password, fresh, speed }) => cli::server(scenario, &bind, port, &password, fresh, speed),
        Some(cli::Cmd::List) => cli::list(),
        Some(cli::Cmd::Show { scenario }) => cli::show(&scenario),
        Some(cli::Cmd::Malfunctions) => cli::malfunctions(),
        Some(cli::Cmd::AudioCheck { out, say }) => audio::check::run(out, &say),
        Some(cli::Cmd::Run { scenario, pulses, flattop, tritium, max_time, interval, csv, seed, quiet, no_archive, malfunction, save_state }) => {
            cli::run(&scenario, pulses, flattop, tritium, max_time, interval, csv, seed, quiet, no_archive, &malfunction, save_state)
        }
    };
    std::process::exit(code);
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
