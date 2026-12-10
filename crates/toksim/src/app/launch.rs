//! Starting the workstation: window options, signal handling and the launch paths.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

/// Install the signal handler once: save the local site (if any) and exit.
pub(super) fn install_signal_handler() {
    let _ = ctrlc::set_handler(|| {
        if let Some(site) = menu::CURRENT_SITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone() {
            let s = site.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if s.scenario.is_none() {
                match persist::save_site(&s) {
                    Ok(p) => eprintln!("toksim: site saved ({})", p.display()),
                    Err(err) => eprintln!("toksim: {err}"),
                }
            }
        }
        std::process::exit(0);
    });
}

pub(super) fn native_options(title: String) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([1680.0, 1020.0])
            .with_min_inner_size([960.0, 640.0])
            .with_app_id("toksim"),
        ..Default::default()
    }
}

/// Start with the main menu.
pub fn run_menu(mute: bool) -> i32 {
    install_signal_handler();
    let mut set = menu::Settings::load();
    if mute {
        set.mute = true;
    }
    match eframe::run_native("toksim", native_options("TOKSIM".into()), Box::new(move |cc| Ok(Box::new(menu::Shell::new(&cc.egui_ctx, set, None))))) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("toksim: cannot open the workstation: {e}");
            1
        }
    }
}

pub fn run(launch: Launch, op: Operator, mute: bool) -> i32 {
    let (link, msg) = match launch {
        Launch::Local { cfg, fresh, speed, host } => {
            let (mut site, msg) = persist::load_site(cfg, fresh);
            // developer aid (screenshots, demos): TOKSIM_EXERCISE=<scenario id> starts that
            // scenario, TOKSIM_ADVANCE=<seconds> runs it on before the window opens
            if let Ok(id) = std::env::var("TOKSIM_EXERCISE")
                && let Ok(s) = toksim_core::scenario::start(&id, 7)
            {
                site = s;
            }
            if let Some(secs) = std::env::var("TOKSIM_ADVANCE").ok().and_then(|v| v.parse::<f64>().ok()) {
                site.advance(secs);
            }
            let sim = match Sim::start(site) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("toksim: cannot start the simulation thread: {e}");
                    return 2;
                }
            };
            sim.ctrl().speed = speed;
            let mut link = Link::Local { sim, server: None };
            let mut msg = msg;
            if let Some((bind, pw)) = host {
                match link.host(&bind, &pw, &op) {
                    Ok(m) => msg = m,
                    Err(e) => {
                        eprintln!("toksim: {e}");
                        return 1;
                    }
                }
            }
            (link, msg)
        }
        Launch::Join { server, password } => match Client::connect(&server, &op, &password) {
            Ok(c) => {
                let m = format!("joined the site at {} as {} ({})", c.server, op.desk.label(), op.role.label());
                (Link::Remote { client: c }, m)
            }
            Err(e) => {
                eprintln!("toksim: {e}");
                return 1;
            }
        },
    };
    install_signal_handler();
    let title = format!("TOKSIM site control - {}", op.desk.label());
    let mut set = menu::Settings::load();
    set.name.clone_from(&op.name);
    set.desk = op.desk;
    set.role = op.role;
    set.team.clone_from(&op.team);
    match eframe::run_native(
        "toksim",
        native_options(title),
        Box::new(move |cc| {
            let app = TokApp::new(&cc.egui_ctx, link, op, mute, msg, &set);
            Ok(Box::new(menu::Shell::new(&cc.egui_ctx, set, Some(app))))
        }),
    ) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("toksim: cannot open the workstation: {e}");
            1
        }
    }
}
