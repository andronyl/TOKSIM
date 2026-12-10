//! The crash handler writes a report and saves the running site when a thread
//! panics. Runs in its own process because the panic hook is process-wide.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

#[test]
fn a_panic_leaves_a_report_and_a_saved_site() {
    let dir = std::env::temp_dir().join(format!("toksim-crash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    toksim_core::engine::archive::set_data_dir(dir.clone());
    toksim_app::crash::install();
    let cfg = toksim_core::config::resolve("compact-hts").unwrap();
    let site = Arc::new(Mutex::new(toksim_core::site::Site::new(toksim_core::engine::Engine::new(cfg, 2, false), 2)));
    toksim_app::crash::watch(&site);
    let r = std::thread::Builder::new().name("doomed".into()).spawn(|| panic!("simulated fault for the crash test")).unwrap().join();
    assert!(r.is_err());
    let files: Vec<_> = std::fs::read_dir(dir.join("crash")).unwrap().filter_map(Result::ok).map(|e| e.path()).collect();
    let report = files.iter().find(|p| p.file_name().unwrap().to_string_lossy().starts_with("crash-")).expect("no crash report");
    let text = std::fs::read_to_string(report).unwrap();
    assert!(text.contains("simulated fault for the crash test"), "{text}");
    assert!(text.contains("thread: doomed"));
    assert!(text.contains(toksim_core::VERSION));
    let saved = files.iter().find(|p| p.extension().is_some_and(|e| e == "site")).expect("no emergency save");
    let site_back = toksim_app::persist::load_ic(saved).unwrap();
    assert_eq!(site_back.tok.cfg.machine.name, site.lock().unwrap().tok.cfg.machine.name);
    let _ = std::fs::remove_dir_all(&dir);
}
