//! Headless command-line interface: list, show, run.
use std::time::Instant;

use clap::{Parser, Subcommand};
use toksim_core::config::{builtin_scenarios, dump_toml, from_toml_str, resolve};
use toksim_core::engine::{Command, Engine, Phase};
use toksim_core::plant::magnets::TfState;

#[derive(Parser)]
#[command(name = "toksim", version = toksim_core::VERSION, about = "TOKSIM research site simulator: tokamak, hadron collider, SBR-1 and SRR-1 reactors")]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Option<Cmd>,
    /// Log detail: error, warn, info, debug or trace (or a tracing filter such
    /// as "toksim_app::net=debug"). TOKSIM_LOG overrides it.
    #[arg(long, global = true)]
    pub log_level: Option<String>,
    /// Configuration file (default: toksim.toml in the data directory)
    #[arg(long, global = true)]
    pub config: Option<std::path::PathBuf>,
}

#[derive(Subcommand)]
pub enum ConfigCmd {
    /// Validate the configuration (file and environment) and report problems
    Check,
    /// Print the effective configuration (password hidden)
    Show,
    /// Print the JSON Schema of the configuration file
    Schema,
    /// Print where the configuration file is looked for
    Path,
}

#[derive(Subcommand)]
pub enum ServiceCmd {
    /// Register `toksim server` as a Windows service (run as administrator)
    Install,
    /// Remove the Windows service
    Uninstall,
    /// Run under the Windows service manager (not for interactive use)
    Run,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Start the operator workstation (default)
    Gui {
        /// Built-in scenario name or path to a .toml file
        scenario: Option<String>,
        /// Start with a fresh plant instead of the saved plant state
        #[arg(long)]
        fresh: bool,
        /// Disable all audio output
        #[arg(long)]
        mute: bool,
        /// Initial simulation speed (instructor setting; 0 = maximum)
        #[arg(long, default_value_t = 1.0)]
        speed: f64,
        /// Also serve the site to other workstations on the network
        #[arg(long)]
        host: bool,
        /// TCP port when hosting
        #[arg(long, default_value_t = crate::net::DEFAULT_PORT)]
        port: u16,
        /// Session password for joining stations (empty = none)
        #[arg(long, default_value = "")]
        password: String,
        /// Operator name shown to other stations
        #[arg(long, default_value = "op1")]
        name: String,
        /// Desk: supervisor, tokamak, collider, experiments, smr, utilities, instructor
        #[arg(long, default_value = "supervisor")]
        desk: String,
        /// Role: operator, supervisor, engineer, instructor
        #[arg(long, default_value = "operator")]
        role: String,
        /// Team / crew name shown in multiplayer
        #[arg(long, default_value = "")]
        team: String,
    },
    /// Join a site hosted by another workstation or a dedicated server
    Join {
        /// host[:port]
        server: String,
        #[arg(long, default_value = "op")]
        name: String,
        /// Desk: supervisor, tokamak, collider, experiments, smr, utilities, instructor
        #[arg(long, default_value = "supervisor")]
        desk: String,
        /// Role: operator, supervisor, engineer, instructor
        #[arg(long, default_value = "operator")]
        role: String,
        /// Team / crew name
        #[arg(long, default_value = "")]
        team: String,
        #[arg(long, default_value = "")]
        password: String,
        #[arg(long)]
        mute: bool,
    },
    /// Run the site headless and serve it to workstations (dedicated server).
    /// Settings come from the configuration file (see `toksim config`); these
    /// options override it.
    Server {
        /// Tokamak scenario (the collider and the reactors are always part of the site)
        scenario: Option<String>,
        #[arg(long)]
        port: Option<u16>,
        /// Address to listen on
        #[arg(long)]
        bind: Option<String>,
        #[arg(long)]
        password: Option<String>,
        /// Start a new site instead of the saved one (the old one is kept as a backup)
        #[arg(long)]
        fresh: bool,
        #[arg(long)]
        speed: Option<f64>,
    },
    /// Check, show or describe the configuration file
    Config {
        #[command(subcommand)]
        what: ConfigCmd,
    },
    /// Query a server's health endpoint (exit 0 = healthy); for container health checks
    Health {
        /// host:port of the health endpoint
        #[arg(default_value = "127.0.0.1:47032")]
        addr: String,
    },
    /// Windows service control (install, uninstall; `run` is what the service manager starts)
    Service {
        #[command(subcommand)]
        what: ServiceCmd,
    },
    /// List built-in scenarios
    List,
    /// Print the fully resolved scenario configuration as TOML
    Show { scenario: String },
    /// Run pulses headless
    Run {
        scenario: String,
        #[arg(long, default_value_t = 1)]
        pulses: u32,
        /// Override flat-top duration [s]
        #[arg(long)]
        flattop: Option<f64>,
        /// Override tritium fraction
        #[arg(long)]
        tritium: Option<f64>,
        /// Simulated time limit [s]
        #[arg(long = "max-time", default_value_t = 1.0e5)]
        max_time: f64,
        /// Status print interval [s]
        #[arg(long, default_value_t = 10.0)]
        interval: f64,
        /// Write trend data to CSV
        #[arg(long)]
        csv: Option<String>,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long)]
        quiet: bool,
        /// Do not write the pulse archive
        #[arg(long = "no-archive")]
        no_archive: bool,
        /// Instructor malfunction to insert at flat-top (key, see `toksim malfunctions`)
        #[arg(long)]
        malfunction: Vec<String>,
        /// Save the final plant state (loadable as an initial condition)
        #[arg(long = "save-state")]
        save_state: Option<String>,
    },
    /// List instructor malfunctions
    Malfunctions,
    /// Audio system check: render alarm signals, ambience and a PA test call
    AudioCheck {
        /// Write the rendered sequence to a WAV file
        #[arg(long)]
        out: Option<String>,
        /// Text of the PA test announcement
        #[arg(long, default_value = "This is a test of the public address system. This is a test.")]
        say: String,
    },
}

pub fn list() -> i32 {
    for (name, text) in builtin_scenarios() {
        match from_toml_str(text, name) {
            Ok(c) => {
                let m = &c.machine;
                println!("{:20} {:36} R0={:4.2} a={:4.2} B0={:5.2} T  Ip={:5.2} MA", name, m.name, m.r0, m.a, m.b0, c.pulse.ip_flattop);
            }
            Err(e) => eprintln!("toksim: {e}"),
        }
    }
    0
}

pub fn show(scenario: &str) -> i32 {
    match resolve(scenario) {
        Ok(c) => {
            print!("{}", dump_toml(&c));
            0
        }
        Err(e) => {
            eprintln!("toksim: {e}");
            2
        }
    }
}

fn status(e: &Engine) -> String {
    let v = &e.v;
    format!(
        "t={:9.2}s  {:<20} Ip={:6.2}MA  ne={:5.2}  Te0={:5.1}keV  W={:6.0}MJ  Pfus={:7.1}MW  Q={:5.2}  {}  bN={:4.2}  qdiv={:5.1}  Pnet={:7.1}MW",
        e.t,
        e.phase.label(),
        v.ip,
        v.nbar,
        v.te0,
        v.w_th,
        v.p_fus,
        v.q_plasma,
        v.mode,
        v.beta_n,
        v.q_div,
        v.p_net
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run(
    scenario: &str,
    pulses: u32,
    flattop: Option<f64>,
    tritium: Option<f64>,
    max_time: f64,
    interval: f64,
    csv: Option<String>,
    seed: u64,
    quiet: bool,
    no_archive: bool,
    malfunctions: &[String],
    save_state: Option<String>,
) -> i32 {
    let mut cfg = match resolve(scenario) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("toksim: {e}");
            return 2;
        }
    };
    if let Some(f) = flattop {
        cfg.pulse.flattop = f;
    }
    if let Some(t) = tritium {
        cfg.pulse.tritium_frac = t;
    }
    if let Err(e) = cfg.validate() {
        eprintln!("toksim: {e}");
        return 2;
    }
    let mut mfs = Vec::new();
    for k in malfunctions {
        if let Some(m) = toksim_core::engine::Malfunction::from_key(k) {
            mfs.push(m);
        } else {
            eprintln!("toksim: unknown malfunction '{k}' (see `toksim malfunctions`)");
            return 2;
        }
    }
    let mut e = Engine::new(cfg, seed, !no_archive);
    e.auto_cycle = pulses > 1;
    let _ = e.command(Command::TfEnergise);
    let wall = Instant::now();
    let mut last_print = -1e9;
    let mut n_log = e.log.serial;
    let mut started = false;
    let mut injected = false;
    while e.t < max_time {
        e.step();
        if e.mag.tf_state == TfState::AtField && e.phase == Phase::Idle && !started {
            if let Err(m) = e.start_pulse() {
                eprintln!("toksim: {m}");
            }
            started = true;
        }
        if !injected && e.phase == Phase::FlatTop && e.phase_t > 5.0 && !mfs.is_empty() {
            e.info.role = toksim_core::engine::Role::Instructor;
            for m in &mfs {
                let _ = e.command(Command::InjectMalfunction(*m));
            }
            injected = true;
        }
        if !quiet {
            for le in e.log.since(n_log) {
                println!("{:10.2}  {:5}  {:11} {}", le.t, le.severity.label(), le.source, le.text);
            }
            n_log = e.log.serial;
            if e.t - last_print >= interval {
                last_print = e.t;
                println!("   {}", status(&e));
            }
        }
        if e.pulses.len() as u32 >= pulses && matches!(e.phase, Phase::Idle | Phase::Dwell | Phase::PostDisruption) {
            if mfs.is_empty() {
                break;
            }
            if e.t > e.pulses.last().map_or(0.0, |p| p.t_end) + 120.0 {
                break;
            }
        }
    }
    let wall = wall.elapsed().as_secs_f64();
    if let Some(path) = save_state {
        match e.save_json(std::path::Path::new(&path)) {
            Ok(()) => println!("plant state written to {path}"),
            Err(err) => eprintln!("toksim: state save failed: {err}"),
        }
        // historian next to the state (restored with it by the workstation)
        let hist = std::path::Path::new(&path).with_extension("hist");
        if let Err(err) = e.trend.save_bin(&hist, 40_000) {
            eprintln!("toksim: historian save failed: {err}");
        }
    }
    if let Some(path) = csv {
        match e.export_csv(std::path::Path::new(&path), None) {
            Ok(()) => println!("trend data written to {path}"),
            Err(err) => eprintln!("toksim: CSV export failed: {err}"),
        }
    }
    println!();
    println!(
        "{:>5} {:>8} {:>8} {:>7} {:>9} {:>6} {:>7} {:>9} {:>6}  termination",
        "pulse", "dur[s]", "flat[s]", "Ip[MA]", "Pfus[MW]", "Q", "W[MJ]", "Efus[GJ]", "ELMs"
    );
    for p in &e.pulses {
        println!(
            "{:5} {:8.1} {:8.1} {:7.2} {:9.1} {:6.2} {:7.0} {:9.2} {:6}  {}",
            p.pulse, p.duration, p.t_flattop, p.max_ip, p.max_pfus, p.max_q, p.max_w, p.e_fus, p.elms, p.reason
        );
    }
    for r in &e.info.reports {
        println!("\n{} {}  {}", r.id, r.title, r.initiating);
        for c in r.causes.iter().skip(1) {
            println!("    cause: {c}");
        }
        for c in &r.consequences {
            println!("    consequence: {c}");
        }
        for a in &r.actions {
            println!("    action: {a}");
        }
    }
    println!("\nsimulated {:.1} s in {:.1} s wall-clock ({:.1}x real time)", e.t, wall, e.t / wall.max(1e-9));
    0
}

pub fn malfunctions() -> i32 {
    for m in toksim_core::engine::Malfunction::ALL {
        println!("{:14} {:12} {}", m.key(), m.category(), m.description());
    }
    println!();
    println!("collider (HCR-18):");
    for m in toksim_core::collider::ColMalfunction::ALL {
        println!("{:14} {:12} {}", m.key(), m.category(), m.description());
    }
    println!();
    println!("SBR-1:");
    for m in toksim_core::smr::SmrMalfunction::ALL {
        println!("{:14} {:12} {}", m.key(), m.category(), m.description());
    }
    0
}

pub fn parse_role(s: &str) -> Result<toksim_core::engine::Role, String> {
    use toksim_core::engine::Role;
    match s.to_ascii_lowercase().as_str() {
        "operator" | "op" => Ok(Role::Operator),
        "supervisor" | "ss" => Ok(Role::Supervisor),
        "engineer" | "eng" => Ok(Role::Engineer),
        "instructor" | "inst" => Ok(Role::Instructor),
        other => Err(format!("unknown role {other} (operator, supervisor, engineer, instructor)")),
    }
}

pub fn parse_operator(name: &str, desk: &str, role: &str, team: &str) -> Result<toksim_core::site::Operator, String> {
    let desk = toksim_core::site::Desk::parse(desk)
        .ok_or_else(|| format!("unknown desk {desk} (supervisor, tokamak, collider, experiments, smr, utilities, instructor)"))?;
    Ok(toksim_core::site::Operator { name: name.to_string(), role: parse_role(role)?, desk, team: team.trim().chars().take(16).collect() })
}

/// Dedicated server: the site runs here, workstations join it.
/// `toksim server`: the configuration file, then the command-line overrides.
pub fn server(
    config: Option<&std::path::Path>,
    scenario: Option<String>,
    bind: Option<String>,
    port: Option<u16>,
    password: Option<String>,
    fresh: bool,
    speed: Option<f64>,
) -> i32 {
    let mut cfg = match crate::appconfig::AppConfig::load(config) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("toksim: {e}");
            return 2;
        }
    };
    if let Some(v) = scenario {
        cfg.server.scenario = v;
    }
    if let Some(v) = bind {
        cfg.server.bind = v;
    }
    if let Some(v) = port {
        cfg.server.port = v;
    }
    if let Some(v) = password {
        cfg.server.password = v;
        cfg.server.password_file = None;
    }
    if let Some(v) = speed {
        cfg.server.speed = v;
    }
    if let Err(e) = cfg.validate() {
        eprintln!("toksim: {e}");
        return 2;
    }
    let quit = crate::service::quit_on_signal();
    crate::service::run(&cfg, fresh, &quit)
}

/// `toksim config ...`
pub fn config(path: Option<&std::path::Path>, what: &ConfigCmd) -> i32 {
    match what {
        ConfigCmd::Schema => {
            println!("{}", crate::appconfig::schema());
            0
        }
        ConfigCmd::Path => {
            println!("{}", path.map_or_else(crate::appconfig::default_path, std::path::Path::to_path_buf).display());
            0
        }
        ConfigCmd::Check | ConfigCmd::Show => match crate::appconfig::AppConfig::load(path) {
            Ok(c) => {
                if matches!(what, ConfigCmd::Show) {
                    print!("{}", c.to_toml_redacted());
                } else {
                    println!("configuration OK");
                }
                0
            }
            Err(e) => {
                eprintln!("toksim: {e}");
                2
            }
        },
    }
}
