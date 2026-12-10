//! After-action review on the workstation: record a session (every scenario
//! run is recorded automatically), replay it with a timeline scrubber,
//! compare it with the scenario's ideal response and export the Markdown
//! shift report in the display language.
use std::path::PathBuf;

use eframe::egui::{self, RichText, Ui};
use toksim_core::aar::{CHANNELS, MarkKind, Recorder, Recording, report};
use toksim_core::site::Site;

use super::St;
use super::chart::{self, Curve, XyOpts};
use super::style;
use super::widgets::{self, Lvl, state_tag};
use crate::i18n::{t, tf, tr};

/// Recorder and replay state.
#[derive(Default)]
pub struct AarState {
    /// recording in progress
    pub rec: Option<Recorder>,
    /// the scenario run being recorded (id and start)
    pub run_key: Option<String>,
    /// recording under review
    pub loaded: Option<Recording>,
    /// replay position [s after the start]
    pub scrub: f64,
    /// replay running
    pub playing: bool,
    /// channels on the replay chart
    pub chans: Vec<usize>,
    /// last message
    pub msg: String,
    /// saved recordings found on disk
    pub files: Vec<PathBuf>,
}

fn dir() -> PathBuf {
    toksim_core::engine::archive::data_dir().join("recordings")
}

fn save(r: &Recording) -> Result<PathBuf, String> {
    let d = dir();
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let name = format!("{}-{}.json", r.scenario.as_deref().unwrap_or("session"), r.started.replace([' ', ':'], "-"));
    let path = d.join(name);
    let js = r.to_json().map_err(|e| e.to_string())?;
    // write to a temporary file, then rename: a crash never leaves half a file
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, js).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

fn list() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir())
        .map(|d| d.filter_map(std::result::Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect())
        .unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

/// Every frame: feed the recorder; start and stop with scenario runs.
pub fn tick(s: &Site, st: &mut St) {
    let a = &mut st.aar;
    let key = s.scenario.as_ref().map(|r| format!("{}@{}", r.id, r.t0));
    if key.is_some() && key != a.run_key && s.scenario.as_ref().is_some_and(|r| !r.is_finished()) {
        a.rec = Some(Recorder::new(s, 5.0));
        a.run_key.clone_from(&key);
        a.msg = t!("recording the scenario run");
    }
    if let Some(r) = a.rec.as_mut() {
        r.observe(s);
    }
    let finished = s.scenario.as_ref().is_some_and(toksim_core::scenario::ScenarioRun::is_finished) && a.run_key == key && a.rec.is_some();
    if finished && let Some(r) = a.rec.take() {
        let rec = r.finish(s);
        a.msg = match save(&rec) {
            Ok(p) => tf!("run recorded: {}", p.display()),
            Err(e) => tf!("could not save the recording: {}", e),
        };
        a.loaded = Some(rec);
        a.scrub = 0.0;
    }
}

/// The after-action review display.
pub fn show(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    ui.horizontal_wrapped(|ui| {
        if st.aar.rec.is_some() {
            state_tag(ui, &p, &t!("● RECORDING"), Lvl::High, 110.0);
            if ui.button(t!("STOP AND REVIEW")).clicked()
                && let Some(r) = st.aar.rec.take()
            {
                let rec = r.finish(s);
                st.aar.msg = match save(&rec) {
                    Ok(p) => tf!("saved {}", p.display()),
                    Err(e) => e,
                };
                st.aar.loaded = Some(rec);
                st.aar.scrub = 0.0;
            }
        } else if ui.button(t!("START RECORDING")).clicked() {
            st.aar.rec = Some(Recorder::new(s, 5.0));
            st.aar.run_key = None;
            st.aar.msg = t!("recording");
        }
        if ui.button(t!("LIST SAVED RECORDINGS")).clicked() {
            st.aar.files = list();
        }
        ui.label(RichText::new(&st.aar.msg).color(p.ink2));
    });
    if !st.aar.files.is_empty() {
        egui::ScrollArea::vertical().id_salt("aarfiles").max_height(110.0).show(ui, |ui| {
            for f in st.aar.files.clone() {
                if ui.link(f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).clicked() {
                    match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| Recording::from_json(&t).map_err(|e| e.to_string())) {
                        Ok(r) => {
                            st.aar.loaded = Some(r);
                            st.aar.scrub = 0.0;
                            st.aar.files.clear();
                        }
                        Err(e) => st.aar.msg = e,
                    }
                }
            }
        });
    }
    let Some(rec) = st.aar.loaded.clone() else {
        ui.add_space(20.0);
        ui.label(
            RichText::new(t!(
                "Every scenario run is recorded automatically. Free play can be recorded with START RECORDING. Stop a recording to review it here."
            ))
            .color(p.ink2),
        );
        return;
    };
    let dur = rec.duration().max(1.0);
    if st.aar.chans.is_empty() {
        st.aar.chans = vec![0, 1, 2];
    }
    widgets::header(ui, &p, &tf!("{}  ({}, {})", tr(&rec.title), rec.started, report::elapsed(dur)));
    // timeline scrubber
    ui.horizontal(|ui| {
        if ui.button(if st.aar.playing { "⏸" } else { "▶" }).clicked() {
            st.aar.playing = !st.aar.playing;
        }
        if st.aar.playing {
            st.aar.scrub = (st.aar.scrub + 10.0).min(dur);
            if st.aar.scrub >= dur {
                st.aar.playing = false;
            }
            ui.ctx().request_repaint();
        }
        let w = ui.available_width() - 120.0;
        ui.spacing_mut().slider_width = w.max(200.0);
        ui.add(egui::Slider::new(&mut st.aar.scrub, 0.0..=dur).show_value(false));
        ui.label(RichText::new(report::elapsed(st.aar.scrub)).font(style::mono(12.0)).strong());
    });
    if let Some((pts, max, g)) = rec.score {
        ui.label(RichText::new(tf!("score {} / {} grade {}", pts, max, g)).strong());
    }
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        // charts with the cursor
        let cursor = st.aar.scrub;
        for &ch in st.aar.chans.clone().iter().take(4) {
            let ser = rec.series(ch);
            let (x, y): (Vec<f64>, Vec<f64>) = ser.iter().map(|q| (q.0 / 60.0, q.1)).unzip();
            let ymin = y.iter().copied().fold(f64::INFINITY, f64::min);
            let ymax = y.iter().copied().fold(f64::NEG_INFINITY, f64::max).max(ymin + 1e-6);
            let label = rec.channels.get(ch).map_or(String::new(), |c| format!("{} [{}]", tr(&c.1), c.2));
            let curves =
                vec![Curve::line(&label, x, y, ch % 8), Curve::refline(&report::elapsed(cursor), vec![cursor / 60.0, cursor / 60.0], vec![ymin, ymax])];
            chart::xy(
                a,
                &p,
                &curves,
                &XyOpts { title: &label, xlabel: "min", ylabel: "", xrange: Some((0.0, dur / 60.0)), yrange: (None, None), height: 120.0, nearest: true },
            );
        }
        a.horizontal_wrapped(|ui| {
            for (i, (_, label, _)) in rec.channels.iter().enumerate() {
                let mut on = st.aar.chans.contains(&i);
                if ui.checkbox(&mut on, RichText::new(tr(label)).font(style::prop(10.0))).changed() {
                    if on {
                        st.aar.chans.push(i);
                        if st.aar.chans.len() > 4 {
                            st.aar.chans.remove(0);
                        }
                    } else {
                        st.aar.chans.retain(|x| *x != i);
                    }
                }
            }
        });
        // values at the cursor
        if let Some(i) = rec.frame_at(rec.t0 + cursor) {
            widgets::header(a, &p, &tf!("AT {}", report::elapsed(cursor)));
            egui::Grid::new("aar_vals").num_columns(2).show(a, |ui| {
                for (k, (_, label, unit)) in rec.channels.iter().enumerate() {
                    if let Some(v) = rec.frames[i].v.get(k) {
                        ui.label(tr(label));
                        ui.label(RichText::new(tf!("{v:.3} {unit}")).font(style::mono(10.5)));
                        ui.end_row();
                    }
                }
            });
        }
        // ideal response
        widgets::header(b, &p, &t!("IDEAL RESPONSE"));
        egui::Grid::new("aar_ideal").num_columns(4).striped(true).show(b, |ui| {
            for h in ["action", "ideal by", "done at", ""] {
                ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(10.0)));
            }
            ui.end_row();
            for r in &rec.ideal {
                ui.label(tr(&r.label));
                ui.label(r.by.map_or_else(|| "-".into(), report::elapsed));
                ui.label(r.met.map_or_else(|| "-".into(), report::elapsed));
                let (txt, lvl) = if r.on_time() {
                    ("on time", Lvl::Normal)
                } else if r.met.is_some() {
                    ("late", Lvl::Med)
                } else {
                    ("not done", Lvl::High)
                };
                state_tag(ui, &p, &t!(txt), lvl, 80.0);
                ui.end_row();
            }
        });
        // timeline around the cursor
        widgets::header(b, &p, &t!("TIMELINE (click to jump)"));
        egui::ScrollArea::vertical().id_salt("aar_marks").max_height(360.0).show(b, |ui| {
            let t_abs = rec.t0 + cursor;
            for m in rec.marks.iter().filter(|m| (m.t - t_abs).abs() < 1800.0 && (m.kind != MarkKind::Log || m.severity != toksim_core::Severity::Info)) {
                let tag = match m.kind {
                    MarkKind::Command => "▶",
                    MarkKind::Scenario => "★",
                    MarkKind::Log => "!",
                };
                let col = if m.t <= t_abs { p.ink } else { p.ink2 };
                if ui
                    .link(RichText::new(tf!("{} {tag} {}  {}", report::elapsed(m.t - rec.t0), m.source, tr(&m.text))).font(style::mono(10.5)).color(col))
                    .clicked()
                {
                    st.aar.scrub = m.t - rec.t0;
                }
            }
        });
        widgets::header(b, &p, &t!("SUMMARY"));
        for l in &rec.summary {
            b.label(RichText::new(tr(l)).font(style::mono(10.5)));
        }
        b.horizontal(|ui| {
            for (lab, major) in [("EXPORT SHIFT REPORT (Markdown)", true), ("EXPORT FULL LOG (Markdown)", false)] {
                if ui.button(t!(lab)).clicked() {
                    let md = report::markdown(&rec, &|x| tr(x), major);
                    let d = toksim_core::engine::archive::data_dir().join("exports");
                    let suffix = if crate::i18n::lang() == crate::i18n::Lang::Ja { "ja" } else { "en" };
                    let path =
                        d.join(format!("shift-report-{}-{}.{suffix}.md", rec.scenario.as_deref().unwrap_or("session"), rec.started.replace([' ', ':'], "-")));
                    st.aar.msg = match std::fs::create_dir_all(&d).and_then(|()| std::fs::write(&path, md)) {
                        Ok(()) => tf!("report written to {}", path.display()),
                        Err(e) => e.to_string(),
                    };
                }
            }
        });
    });
    let _ = CHANNELS;
}
