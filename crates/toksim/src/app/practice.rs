//! Japanese operating practice on the workstation: the point-and-call
//! (指差呼称) prompt before critical operations, the KY (危険予知) form that
//! must be completed before a maintenance job is released, and the shift
//! handover meeting (引継ぎ).
use eframe::egui::{self, Align2, RichText, Stroke, Ui, Vec2};
use toksim_core::plant::maintenance::WoState;
use toksim_core::site::practice::{Hazard, job_hazards};
use toksim_core::site::{Site, SiteCommand, UtilCommand};

use super::St;
use super::style;
use super::widgets;
use crate::i18n::{t, tf};

/// The phrase an operator calls before this command, if any.
pub fn phrase(c: &SiteCommand) -> Option<String> {
    match c {
        SiteCommand::Smr(x) => x.point_and_call(),
        SiteCommand::Rr(x) => x.point_and_call(),
        _ => None,
    }
}

/// The point-and-call prompt. Returns Some(true) when the operator has
/// pointed, called and confirmed, Some(false) when cancelled.
pub fn prompt(ctx: &egui::Context, what: &str, phrase: &str) -> Option<bool> {
    let mut out = None;
    egui::Window::new(t!("POINT AND CALL"))
        .id(egui::Id::unique("pc_prompt"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(RichText::new("指差呼称").font(style::prop(22.0)).strong());
            ui.label(t!("Point at the control and the indication, call the operation aloud, then confirm."));
            ui.add_space(6.0);
            ui.label(RichText::new(what).font(style::mono(14.0)).strong());
            ui.add_space(4.0);
            ui.label(RichText::new(tf!("「{phrase}」")).font(style::prop(16.0)));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let ok = ui.add(
                    egui::Button::new(RichText::new(t!("YOSHI! (CONFIRM)")).strong()).stroke(Stroke::new(1.5, style::HIGH)).min_size(Vec2::new(150.0, 28.0)),
                );
                ok.request_focus();
                if ok.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    out = Some(true);
                }
                if ui.add(egui::Button::new(t!("CANCEL")).min_size(Vec2::new(110.0, 28.0))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    out = Some(false);
                }
            });
        });
    out
}

/// KY form and job release for the maintenance plan.
pub fn ky_panel(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    widgets::header(ui, &p, &t!("KY (DANGER PREDICTION) BEFORE RELEASE"));
    let open: Vec<_> = s.u.ops.jobs.iter().filter(|j| matches!(j.state, WoState::Open)).collect();
    if open.is_empty() {
        ui.label(RichText::new(t!("No open jobs. Plan a job, then hold its KY here before releasing it.")).color(p.ink2));
        return;
    }
    let sel = st.ky_job.filter(|id| open.iter().any(|j| j.id == *id)).unwrap_or(open[0].id);
    st.ky_job = Some(sel);
    egui::ComboBox::from_id_salt("ky_job")
        .selected_text(open.iter().find(|j| j.id == sel).map_or(String::new(), |j| format!("PJ-{:04} {}", j.id, t!(&j.title))))
        .show_ui(ui, |ui| {
            for j in &open {
                if ui.selectable_label(sel == j.id, tf!("PJ-{:04} {}", j.id, t!(&j.title))).clicked() {
                    st.ky_job = Some(j.id);
                    st.ky_hazards.clear();
                }
            }
        });
    let Some(job) = open.iter().find(|j| j.id == sel) else { return };
    if let Some(ky) = &job.ky {
        ui.label(RichText::new(tf!("KY held by {}: {} hazards named, {} missed", ky.leader, ky.named.len(), ky.missed.len())).color(if ky.missed.is_empty() {
            p.ink
        } else {
            style::HIGH
        }));
        ui.label(RichText::new(tf!("「{}、ヨシ！」", ky.countermeasure)).font(style::prop(12.0)));
        if ui.button(t!("RELEASE JOB")).clicked() {
            st.site(SiteCommand::Util(UtilCommand::ReleaseJob(job.id)));
        }
        return;
    }
    ui.label(RichText::new(t!("1. What hazards are there in this work? (tick every one)")).strong());
    egui::Grid::new("ky_grid").num_columns(3).show(ui, |ui| {
        for (k, h) in Hazard::ALL.iter().enumerate() {
            let mut on = st.ky_hazards.contains(h);
            let txt = if crate::i18n::lang() == crate::i18n::Lang::Ja { h.label_ja().to_string() } else { format!("{} ({})", h.label(), h.label_ja()) };
            if ui.checkbox(&mut on, t!(txt)).changed() {
                if on {
                    st.ky_hazards.push(*h);
                } else {
                    st.ky_hazards.retain(|x| x != h);
                }
            }
            if k % 3 == 2 {
                ui.end_row();
            }
        }
    });
    ui.label(RichText::new(t!("2. What will we do about them? (the team's countermeasure, called with 'yoshi!')")).strong());
    ui.text_edit_singleline(&mut st.ky_text);
    let ready = !st.ky_hazards.is_empty() && !st.ky_text.trim().is_empty();
    ui.horizontal(|ui| {
        if ui.add_enabled(ready, egui::Button::new(t!("RECORD KY"))).clicked() {
            st.site(SiteCommand::Util(UtilCommand::Ky(job.id, st.ky_hazards.clone(), st.ky_text.clone())));
            st.ky_hazards.clear();
            st.ky_text.clear();
        }
        ui.label(RichText::new(tf!("snow on the ground: {:.0} cm", s.u.svc.weather.snow_cm)).color(p.ink2));
    });
    let _ = job_hazards;
}

/// The shift handover meeting.
pub fn handover_panel(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    widgets::header(ui, &p, &t!("SHIFT HANDOVER MEETING (引継ぎ)"));
    let pr = &s.u.practice;
    let since = s.t() - pr.last_handover.max(s.u.ops.last_handover);
    ui.label(
        RichText::new(tf!("last handover {:.1} h ago (shift length {:.0} h)", since / 3600.0, s.u.ops.shift_len / 3600.0))
            .color(if since > s.u.ops.shift_len + 1800.0 { style::HIGH } else { p.ink2 }),
    );
    match &pr.meeting {
        None => {
            if ui.button(t!("OPEN HANDOVER MEETING")).clicked() {
                st.site(SiteCommand::Util(UtilCommand::HandoverStart));
            }
        }
        Some(m) => {
            ui.label(tf!("opened by {} (outgoing)", m.outgoing));
            egui::Grid::new("ho_items").num_columns(3).striped(true).show(ui, |ui| {
                for (i, it) in m.items.iter().enumerate() {
                    let topic = if crate::i18n::lang() == crate::i18n::Lang::Ja { it.topic.label_ja().to_string() } else { it.topic.label().to_string() };
                    ui.label(RichText::new(topic).strong());
                    ui.label(RichText::new(crate::i18n::tr(&it.text)).font(style::mono(11.0)));
                    match &it.ack {
                        Some(who) => {
                            ui.label(RichText::new(tf!("confirmed by {}", who)).color(p.ink2));
                        }
                        None => {
                            if ui.button(t!("CONFIRM")).clicked() {
                                st.site(SiteCommand::Util(UtilCommand::HandoverAck(i)));
                            }
                        }
                    }
                    ui.end_row();
                }
            });
            let ok = m.all_acked();
            if ui.add_enabled(ok, egui::Button::new(t!("TAKE THE WATCH (incoming supervisor)"))).clicked() {
                st.site(SiteCommand::Util(UtilCommand::HandoverComplete));
            }
        }
    }
    ui.label(
        RichText::new(tf!(
            "point-and-call: {} confirmed, {} skipped  |  KY: {} held, {} hazards missed  |  near misses {}, injuries {}",
            pr.pc_done,
            pr.pc_skipped,
            pr.ky_held,
            pr.ky_missed,
            pr.near_misses,
            pr.injuries
        ))
        .font(style::mono(10.5))
        .color(p.ink2),
    );
}
