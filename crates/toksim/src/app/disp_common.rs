//! Information displays shared by the collider and the SMR: alarm list
//! (ISA-18.2, collider only), event log and historian.
use eframe::egui::{self, RichText, Ui};
use toksim_core::control::alarms::AlarmManager;
use toksim_core::control::eventlog::EventLog;
use toksim_core::engine::Trend;
use toksim_core::site::SiteCommand;

use super::St;
use super::chart::{self, Pen, PenKind, Src, StripOpts};
use super::style;
use super::widgets::{self, Lvl, state_tag};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

/// ISA-18.2 alarm page for any facility with a rationalised alarm list.
pub fn alarm_page<S>(ui: &mut Ui, m: &AlarmManager<S>, clock: &dyn Fn(f64) -> String, st: &mut St, ack: &dyn Fn(String) -> SiteCommand, ack_all: SiteCommand) {
    let p = st.pal;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tf!("alarms raised in the last 10 min: {}{}", m.rate_10min(), if m.flood { "   ALARM FLOOD" } else { "" })).font(style::mono(11.5)),
        );
        if ui.button(t!("ACKNOWLEDGE ALL")).clicked() {
            st.site(ack_all.clone());
        }
    });
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "ALARM SUMMARY");
        egui::Grid::new("galarms").num_columns(5).striped(true).show(a, |ui| {
            for (d, al) in m.sorted() {
                let lvl = if al.active && !al.acked { super::disp_site_lvl(d.priority) } else { Lvl::Normal };
                state_tag(ui, &p, d.priority.label(), lvl, 52.0);
                ui.label(RichText::new(clock(al.t_raised).get(11..).unwrap_or("").to_string()).font(style::mono(11.0)));
                if ui.link(RichText::new(d.tag).font(style::mono(11.5))).clicked() {
                    st.selected_alarm = Some(d.tag.to_string());
                }
                ui.label(t!(d.text));
                if !al.acked && ui.small_button(t!("ACK")).clicked() {
                    st.site(ack(d.tag.to_string()));
                }
                ui.end_row();
            }
        });
        if m.alarms.is_empty() {
            a.label(RichText::new(t!("No alarms.")).color(p.ink2));
        }
        widgets::header(b, &p, "ALARM DETAIL (rationalisation)");
        let tag = st.selected_alarm.clone().filter(|t| m.def(t).is_some()).or_else(|| m.sorted().first().map(|x| x.0.tag.to_string()));
        if let Some(tag) = tag
            && let Some(d) = m.def(&tag)
        {
            b.label(RichText::new(tf!("{}   {}", d.tag, t!(d.text))).font(style::mono(13.0)).strong());
            b.label(tf!("priority {}   group {}   delay {:.1} s   procedure {}", t!(d.priority.label()), d.group, d.delay, d.procedure));
            for (h, t) in [("Cause", d.cause), ("Consequence", d.consequence), ("Operator response", d.response)] {
                b.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(11.0)));
                b.label(t!(t));
            }
        }
        widgets::header(b, &p, "ALARM DATABASE");
        egui::ScrollArea::vertical().id_salt("galdb").max_height(300.0).show(b, |ui| {
            for d in &m.defs {
                if ui
                    .selectable_label(
                        st.selected_alarm.as_deref() == Some(d.tag),
                        RichText::new(tf!("{:5} {:16} {}", t!(d.priority.label()), d.tag, t!(d.text))).font(style::mono(11.0)),
                    )
                    .clicked()
                {
                    st.selected_alarm = Some(d.tag.to_string());
                }
            }
        });
    });
}

/// Event log with severity filter and shift-log entry.
pub fn event_log(ui: &mut Ui, log: &EventLog, clock: &dyn Fn(f64) -> String, st: &mut St, note: &dyn Fn(String) -> SiteCommand) {
    let p = st.pal;
    ui.horizontal(|ui| {
        for (i, t) in ["ALL", "WARN+", "ALARM"].iter().enumerate() {
            if ui.selectable_label(st.log_filter == i, t!(t)).clicked() {
                st.log_filter = i;
            }
        }
        ui.separator();
        ui.label(t!("shift log entry"));
        ui.add(egui::TextEdit::singleline(&mut st.shift_text).desired_width(400.0));
        if ui.button(t!("ADD ENTRY")).clicked() && !st.shift_text.trim().is_empty() {
            let t = std::mem::take(&mut st.shift_text);
            st.site(note(t));
        }
    });
    let min = [toksim_core::Severity::Info, toksim_core::Severity::Warn, toksim_core::Severity::Alarm][st.log_filter];
    egui::ScrollArea::vertical().id_salt("glog").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
        let entries: Vec<_> = log.entries.iter().filter(|l| l.severity >= min).collect();
        for l in &entries[entries.len().saturating_sub(1500)..] {
            let c = match l.severity {
                toksim_core::Severity::Alarm => style::HIGH,
                toksim_core::Severity::Warn => p.ink,
                toksim_core::Severity::Info => p.ink2,
            };
            ui.label(RichText::new(tf!("{}  {:5}  {:14} {}", clock(l.t), t!(l.severity.label()), l.source, t!(l.text))).font(style::mono(11.5)).color(c));
        }
    });
}

/// Historian: pick up to eight tags and trend them.
pub fn historian(
    ui: &mut Ui,
    tr: Option<&Trend>,
    t_now: f64,
    clock: &dyn Fn(f64) -> String,
    names: &[(&'static str, &'static str)],
    sel: &mut Vec<usize>,
    st: &mut St,
) {
    let p = st.pal;
    let Some(tr) = tr else {
        ui.label(t!("no historian"));
        return;
    };
    ui.horizontal(|ui| {
        ui.label(t!("window"));
        for (lab, w) in [("10 min", Some(600.0)), ("1 h", Some(3600.0)), ("8 h", Some(28800.0)), ("session", None)] {
            if ui.selectable_label(st.hist_window == w, t!(lab)).clicked() {
                st.hist_window = w;
            }
        }
        ui.label(RichText::new(tf!("{} samples, resolution {:.1} s", tr.len(), tr.stride as f64 * 0.1)).color(p.ink2));
    });
    let win = st.hist_window;
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        let src = Src { tr, t: t_now, clock };
        for (i, &ch) in sel.iter().take(8).enumerate() {
            if let Some(n) = names.get(ch) {
                let pen = Pen { ch, label: n.0, kind: PenKind::Series(i), scale: 1.0 };
                chart::strip_src(a, &p, &src, &[pen], win, &StripOpts { title: n.0, unit: n.1, height: 130.0, ..Default::default() });
            }
        }
        widgets::header(b, &p, "TREND GROUP (select up to 8 tags)");
        egui::ScrollArea::vertical().id_salt("ghist").max_height(620.0).show(b, |ui| {
            for (i, n) in names.iter().enumerate() {
                let mut on = sel.contains(&i);
                if ui.checkbox(&mut on, RichText::new(tf!("{:18} [{}]", n.0, n.1)).font(style::mono(11.0))).changed() {
                    if on && sel.len() < 8 {
                        sel.push(i);
                    } else {
                        sel.retain(|&x| x != i);
                    }
                }
            }
        });
    });
}
