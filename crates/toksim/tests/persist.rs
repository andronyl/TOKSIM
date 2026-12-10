//! Saving and loading the whole site through the files, as the workstation and
//! the server do: round trips, backups, damaged files, initial conditions.
//! Runs in its own process with its own data directory.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use toksim_app::persist::{self, atomic};
use toksim_core::config::resolve;
use toksim_core::site::{Desk, Operator, SiteCommand};

fn data() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("toksim-persist-{}", std::process::id()));
    toksim_core::engine::archive::set_data_dir(d.clone());
    d
}

#[test]
fn the_site_survives_save_load_damage_and_reset() {
    let dir = data();
    let _ = std::fs::remove_dir_all(&dir);
    // a new site, moved on and changed by an operator
    let (mut s, msg) = persist::load_site(resolve("compact-hts").unwrap(), false);
    assert!(msg.contains("new plant"), "{msg}");
    s.advance(30.0);
    let sup = Operator { name: "sup".into(), role: toksim_core::engine::Role::Supervisor, desk: Desk::Supervisor, team: String::new() };
    s.command(SiteCommand::Chat { to: None, text: "persist me".into(), team: None }, &sup).unwrap();
    let t = s.t();
    persist::save_site(&s).unwrap();
    // load it back
    let (back, msg) = persist::load_site(resolve("compact-hts").unwrap(), false);
    assert!(msg.contains("restored"), "{msg}");
    assert!((back.t() - t).abs() < 1e-9);
    assert!(back.comms.chat.iter().any(|m| m.text == "persist me"));
    assert!(back.tok.trend.len() > 10, "historian not restored");

    // save twice more: backups rotate
    persist::save_site(&back).unwrap();
    persist::save_site(&back).unwrap();
    let site_file = persist::site_path();
    assert!(atomic::backups(&site_file).len() >= 2);

    // damage the live file: the newest backup is used and the user is told
    std::fs::write(&site_file, b"{ this is not a site").unwrap();
    let (again, msg) = persist::load_site(resolve("compact-hts").unwrap(), false);
    assert!(msg.contains("restored"), "{msg}");
    assert!(again.comms.chat.iter().any(|m| m.text == "persist me"));

    // a plant file damaged with no backup is moved aside and a new plant starts
    let plant = persist::plant_path(&again.tok.cfg);
    for b in atomic::backups(&plant) {
        std::fs::remove_file(b).unwrap();
    }
    std::fs::write(&plant, b"garbage").unwrap();
    let (fresh, msg) = persist::load_site(resolve("compact-hts").unwrap(), false);
    assert!(msg.contains("unreadable"), "{msg}");
    assert!(fresh.tok.t < 1.0);
    assert!(plant.with_extension("unreadable").exists());

    // initial conditions
    let ic = persist::save_ic(&again, "before the storm").unwrap();
    assert!(persist::list_ics().contains(&ic));
    let loaded = persist::load_ic(&ic).unwrap();
    assert!((loaded.t() - again.t()).abs() < 1e-9);

    // reset to as-built keeps a backup of the site
    let mut r = loaded;
    persist::reset_site(&mut r, persist::Facility::All);
    assert!(r.tok.t < 1.0);

    // best scores
    let mut sc = persist::load_scores();
    sc.insert("T1".into(), "A 100/100".into());
    persist::save_scores(&sc);
    assert_eq!(persist::load_scores().get("T1").map(String::as_str), Some("A 100/100"));

    // --fresh keeps the previous plant as a timestamped backup
    let (_, msg) = persist::load_site(resolve("compact-hts").unwrap(), true);
    assert!(msg.contains("new plant"), "{msg}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_command_line_tools_answer() {
    let _ = data();
    use toksim_app::cli;
    assert_eq!(cli::list(), 0);
    assert_eq!(cli::show("compact-hts"), 0);
    assert_eq!(cli::show("no-such-scenario"), 2);
    assert_eq!(cli::malfunctions(), 0);
    assert!(cli::parse_role("instructor").is_ok());
    assert!(cli::parse_role("emperor").is_err());
    assert!(cli::parse_operator("a", "smr", "operator", "").is_ok());
    assert!(cli::parse_operator("a", "bridge", "operator", "").is_err());
    assert_eq!(cli::config(None, &cli::ConfigCmd::Check), 0);
    assert_eq!(cli::config(None, &cli::ConfigCmd::Show), 0);
    assert_eq!(cli::config(None, &cli::ConfigCmd::Schema), 0);
    assert_eq!(cli::config(None, &cli::ConfigCmd::Path), 0);
    assert_eq!(cli::config(Some(std::path::Path::new("/nonexistent/toksim.toml")), &cli::ConfigCmd::Check), 2);
    // a short headless pulse run with a CSV export and a saved state
    let dir = std::env::temp_dir().join(format!("toksim-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let csv = dir.join("run.csv").display().to_string();
    let state = dir.join("state.json").display().to_string();
    assert_eq!(cli::run("compact-hts", 1, Some(5.0), None, 900.0, 60.0, Some(csv.clone()), 4, true, true, &[], Some(state.clone())), 0);
    assert!(std::fs::metadata(&csv).unwrap().len() > 100);
    assert!(std::path::Path::new(&state).exists());
    assert_eq!(cli::run("compact-hts", 1, None, None, 30.0, 10.0, None, 4, true, true, &["nbi_trip".into()], None), 0);
    let _ = std::fs::remove_dir_all(&dir);
}
