//! The diagnostics display: build, files, simulation timing, network health and
//! the recent log, for operators and for bug reports.
use eframe::egui::{self, RichText, Ui};
use toksim_core::site::Site;

use super::link::Link;
use super::widgets::{self, Lvl};
use super::{St, style};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

fn file_row(label: &str, path: &std::path::Path) -> (String, String, &'static str, Lvl) {
    let v = match std::fs::metadata(path) {
        Ok(m) => {
            let age = m.modified().ok().and_then(|t| t.elapsed().ok()).map_or_else(String::new, |d| format!(", saved {} s ago", d.as_secs()));
            let backups = crate::persist::atomic::backups(path).len();
            format!("{} kB{age}, {backups} backups", m.len() / 1024)
        }
        Err(_) => "not saved yet".into(),
    };
    (label.into(), v, "", Lvl::Normal)
}

/// Draw the diagnostics display.
pub fn show(ui: &mut Ui, s: &Site, st: &mut St, link: &Link) {
    let p = st.pal;
    egui::ScrollArea::vertical().id_salt("diag").show(ui, |ui| {
        widgets::header(ui, &p, "BUILD");
        let data = toksim_core::engine::archive::data_dir();
        widgets::kv_table(
            ui,
            &p,
            "diag-build",
            &[
                ("TOKSIM".into(), toksim_core::VERSION.into(), "", Lvl::Normal),
                ("Platform".into(), format!("{} {}", std::env::consts::OS, std::env::consts::ARCH), "", Lvl::Normal),
                ("Protocol".into(), format!("{}-{}", crate::net::proto::PROTOCOL_MIN, crate::net::proto::PROTOCOL_MAX), "", Lvl::Normal),
                ("Save format".into(), crate::persist::format::VERSION.to_string(), "", Lvl::Normal),
                ("Data directory".into(), data.display().to_string(), "", Lvl::Normal),
                ("Log directory".into(), crate::logging::log_dir().display().to_string(), "", Lvl::Normal),
            ],
        );
        widgets::header(ui, &p, "FILES");
        widgets::kv_table(
            ui,
            &p,
            "diag-files",
            &[file_row("Tokamak plant", &crate::persist::plant_path(&s.tok.cfg)), file_row("Site", &crate::persist::site_path())],
        );
        let crashes = std::fs::read_dir(crate::crash::crash_dir())
            .map_or(0, |d| d.filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().starts_with("crash-")).count());
        widgets::kv_table(ui, &p, "diag-crash", &[("Crash reports".into(), crashes.to_string(), "", if crashes > 0 { Lvl::Med } else { Lvl::Normal })]);

        widgets::header(ui, &p, "SIMULATION");
        let c = link.sim_info();
        widgets::kv_table(
            ui,
            &p,
            "diag-sim",
            &[
                ("Plant time".into(), format!("{:.1}", s.t()), "s", Lvl::Normal),
                ("Speed".into(), if c.speed > 0.0 { format!("{:.1}x", c.speed) } else { "max".into() }, "", Lvl::Normal),
                ("Frozen".into(), (if c.frozen { "yes" } else { "no" }).into(), "", if c.frozen { Lvl::Low } else { Lvl::Normal }),
                ("Real-time factor".into(), format!("{:.2}", c.rtf), "", if c.speed > 0.0 && c.rtf < 0.8 * c.speed { Lvl::Med } else { Lvl::Normal }),
                ("Step cost".into(), format!("{:.0}", c.step_us), "us", Lvl::Normal),
            ],
        );

        widgets::header(ui, &p, "NETWORK");
        let rows: Vec<(String, String, &str, Lvl)> = match link {
            Link::Local { server: None, .. } => vec![("Mode".into(), "standalone".into(), "", Lvl::Normal)],
            Link::Local { server: Some(sv), .. } => vec![
                ("Mode".into(), "hosting".into(), "", Lvl::Normal),
                ("Address".into(), sv.addr.to_string(), "", Lvl::Normal),
                ("Stations".into(), sv.clients().to_string(), "", Lvl::Normal),
            ],
            Link::Remote { client } => vec![
                ("Mode".into(), "joined".into(), "", Lvl::Normal),
                ("Host".into(), client.server.clone(), "", Lvl::Normal),
                (
                    "Connected".into(),
                    (if client.connected() { "yes" } else { "reconnecting" }).into(),
                    "",
                    if client.connected() { Lvl::Normal } else { Lvl::High },
                ),
                ("Reconnects".into(), client.reconnects().to_string(), "", Lvl::Normal),
                ("State age".into(), format!("{:.1}", client.staleness()), "s", if client.staleness() > 3.0 { Lvl::Med } else { Lvl::Normal }),
            ],
        };
        widgets::kv_table(ui, &p, "diag-net", &rows);

        widgets::header(ui, &p, "RECENT LOG");
        for l in crate::logging::recent(60) {
            ui.label(RichText::new(l).font(style::mono(10.5)).color(p.ink2));
        }
    });
}
