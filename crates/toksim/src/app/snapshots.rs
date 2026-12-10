//! Headless display snapshots: every display is laid out by egui without a GPU
//! and the text it draws, with its position, is compared with the recorded
//! snapshot in `crates/toksim/tests/snapshots/`.
//!
//! A difference means a display changed: a label, a value's format or the
//! layout. If that is intended, re-record with
//! `UPDATE_SNAPSHOTS=1 cargo test -p toksim display_snapshots` and review the
//! diff of the snapshot files.

use super::*;
use eframe::egui::epaint::Shape;
use toksim_core::engine::Engine;

fn texts(shape: &Shape, out: &mut Vec<String>) {
    match shape {
        Shape::Text(t) => {
            let s = t.galley.text().trim();
            if !s.is_empty() {
                out.push(format!("{:5.0} {:5.0}  {}", t.pos.x, t.pos.y, s.replace('\n', " / ")));
            }
        }
        Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

/// A deterministic site an hour into a shift, with every plant running.
fn site() -> Site {
    let cfg = toksim_core::config::resolve("large-sc-tokamak").unwrap();
    let mut s = Site::new(Engine::new(cfg, 11, false), 11);
    s.advance(120.0);
    s
}

fn render(app: &mut TokApp, ctx: &egui::Context, s: &Site, d: Disp) -> String {
    app.st.disp = d;
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
        time: Some(100.0),
        ..Default::default()
    };
    // a second frame lets egui settle sizes it measured in the first
    let mut first = ctx.run_ui(input(), |ui| app.central(ui, s));
    first.textures_delta.clear();
    let mut out = ctx.run_ui(input(), |ui| app.central(ui, s));
    out.textures_delta.clear();
    let mut lines = Vec::new();
    for c in &out.shapes {
        texts(&c.shape, &mut lines);
    }
    format!("# {}\n{}\n", d.title(), lines.join("\n"))
}

#[test]
fn display_snapshots() {
    crate::i18n::set_lang(crate::i18n::Lang::En);
    let ctx = egui::Context::default();
    let s = site();
    let sim = Sim::start(site()).unwrap();
    sim.ctrl().frozen = true;
    let link = Link::Local { sim, server: None };
    let op = Operator { name: "snap".into(), role: Role::Supervisor, desk: Desk::Supervisor, team: String::new() };
    let mut app = TokApp::new(&ctx, link, op, true, String::new(), &menu::Settings::default());
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let update = std::env::var_os("UPDATE_SNAPSHOTS").is_some();
    let mut changed = Vec::new();
    for d in Disp::all() {
        // the manual, the 3D map, settings and diagnostics (host paths, installed
        // voices, timings) are not stable across machines
        if matches!(d, Disp::Manual | Disp::Map3d | Disp::Diagnostics | Disp::Settings) {
            continue;
        }
        let got = render(&mut app, &ctx, &s, d);
        let again = render(&mut app, &ctx, &s, d);
        assert_eq!(got, again, "{d:?} does not render the same twice");
        let path = dir.join(format!("{d:?}.txt"));
        if update {
            std::fs::write(&path, &got).unwrap();
        } else if std::fs::read_to_string(&path).ok().as_deref() != Some(got.as_str()) {
            changed.push(format!("{d:?}"));
        }
    }
    app.shutdown();
    assert!(changed.is_empty(), "displays changed: {changed:?} (re-record with UPDATE_SNAPSHOTS=1 if intended)");
}
