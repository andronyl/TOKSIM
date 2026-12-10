//! Plant information displays: alarms, protection, maintenance, technical
//! specifications, procedures, shift log, event reports, historian, settings.
use eframe::egui::{self, RichText, Ui};
use toksim_core::engine::procedures::{self, PROCEDURES};
use toksim_core::engine::safety::ProtFn;
use toksim_core::engine::techspec::LCOS;
use toksim_core::engine::{CHANNELS, Command, Engine};
use toksim_core::plant::maintenance::WoState;

use super::St;
use super::chart::{self, Pen, PenKind, StripOpts};
use super::style::{self, Theme};
use super::widgets::{self, Lvl, state_tag};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

pub fn alarm_table(ui: &mut Ui, e: &Engine, st: &mut St, max_rows: usize) {
    let p = st.pal;
    let list = e.alarms.sorted();
    egui::ScrollArea::vertical().id_salt(format!("alarms{max_rows}")).auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new(format!("algrid{max_rows}")).num_columns(6).striped(true).spacing([8.0, 2.0]).show(ui, |ui| {
            for h in ["Prio", "Time", "Tag", "Description", "State", ""] {
                ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(10.5)));
            }
            ui.end_row();
            for (d, a) in list.iter().take(if max_rows == 0 { 1000 } else { max_rows * 4 }) {
                let c = style::prio_color(d.priority);
                let lvl = if a.active && !a.acked && !a.shelved {
                    match d.priority {
                        toksim_core::control::alarms::Priority::Emergency => Lvl::Emerg,
                        toksim_core::control::alarms::Priority::High => Lvl::High,
                        toksim_core::control::alarms::Priority::Medium => Lvl::Med,
                        toksim_core::control::alarms::Priority::Low => Lvl::Low,
                    }
                } else {
                    Lvl::Normal
                };
                // flashing for unacknowledged alarms
                let blink = lvl != Lvl::Normal && (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0;
                state_tag(ui, &p, d.priority.label(), if blink || !a.active { lvl } else { Lvl::Normal }, 52.0);
                let _ = c;
                ui.label(RichText::new(e.plant_clock(a.t_raised).get(11..).unwrap_or("").to_string()).font(style::mono(11.0)));
                if ui.link(RichText::new(d.tag).font(style::mono(11.5))).clicked() {
                    st.selected_alarm = Some(d.tag.to_string());
                    st.disp = super::Disp::Alarms;
                }
                ui.label(RichText::new(t!(d.text)).font(style::prop(11.5)));
                ui.label(RichText::new(t!(a.state().label())).font(style::mono(10.5)).color(if a.active { p.ink } else { p.ink2 }));
                ui.horizontal(|ui| {
                    if !a.acked && ui.small_button(t!("ACK")).clicked() {
                        st.cmd(Command::AckAlarm(d.tag.into()));
                    }
                });
                ui.end_row();
            }
        });
        if list.is_empty() {
            ui.label(RichText::new(t!("No alarms.")).color(p.ink2));
        }
    });
}

pub fn alarms(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tf!(
                "alarms raised in the last 10 min: {}   (EEMUA 191 target: < 10 per 10 min){}",
                e.alarms.rate_10min(),
                if e.alarms.flood { "   ALARM FLOOD" } else { "" }
            ))
            .font(style::mono(11.5)),
        );
        if ui.button(t!("ACKNOWLEDGE ALL")).clicked() {
            st.cmd(Command::AckAll);
        }
    });
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "ALARM SUMMARY");
        alarm_table(a, e, st, 0);
        widgets::header(b, &p, "ALARM DETAIL (rationalisation)");
        let tag = st.selected_alarm.clone().or_else(|| e.alarms.sorted().first().map(|x| x.0.tag.to_string()));
        if let Some(tag) = tag
            && let Some(d) = e.alarms.def(&tag)
        {
            let a = e.alarms.alarms.get(&tag);
            b.label(RichText::new(tf!("{}   {}", d.tag, t!(d.text))).font(style::mono(13.0)).strong());
            b.label(tf!("priority {}   group {}   delay {:.1} s   procedure {}", t!(d.priority.label()), d.group, d.delay, d.procedure));
            for (h, t) in [("Cause", d.cause), ("Consequence", d.consequence), ("Operator response", d.response)] {
                b.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(11.0)));
                b.label(t!(t));
            }
            if let Some(a) = a {
                b.label(tf!("state {}   raised {}   occurrences {}", t!(a.state().label()), e.plant_clock(a.t_raised), a.count));
                if a.shelved {
                    b.label(tf!(
                        "shelved: {} (until {})",
                        a.shelve_reason,
                        if a.shelve_until > 0.0 { e.plant_clock(a.shelve_until) } else { "unshelved".into() }
                    ));
                }
            }
            b.horizontal(|ui| {
                if ui.button(t!("ACK")).clicked() {
                    st.cmd(Command::AckAlarm(tag.as_str().into()));
                }
                if ui.button(t!("OPEN PROCEDURE")).clicked() && procedures::find(d.procedure).is_some() {
                    st.proc_sel = d.procedure.into();
                    st.disp = super::Disp::Procedures;
                }
                if a.is_some_and(|x| x.shelved) && ui.button(t!("UNSHELVE")).clicked() {
                    st.cmd(Command::Unshelve(tag.as_str().into()));
                }
            });
            if a.is_some_and(|x| !x.shelved) {
                widgets::header(b, &p, "SHELVE (shift supervisor)");
                let mut sh = st.shelve.take().filter(|x| x.0 == tag).unwrap_or_else(|| (tag.clone(), String::new(), 60.0));
                b.horizontal(|ui| {
                    ui.label(t!("reason"));
                    ui.text_edit_singleline(&mut sh.1);
                });
                let mut go = false;
                b.horizontal(|ui| {
                    ui.label(t!("duration"));
                    ui.add(egui::DragValue::new(&mut sh.2).range(5.0..=1440.0).suffix(" min"));
                    go = ui.button(t!("SHELVE")).clicked();
                });
                if go {
                    st.cmd(Command::Shelve { tag: sh.0.as_str().into(), minutes: sh.2, reason: sh.1.clone() });
                }
                st.shelve = Some(sh);
            }
        }
        widgets::header(b, &p, "ALARM DATABASE");
        egui::ScrollArea::vertical().id_salt("aldb").max_height(260.0).show(b, |ui| {
            for d in &e.alarms.defs {
                if ui
                    .selectable_label(
                        st.selected_alarm.as_deref() == Some(d.tag),
                        RichText::new(tf!("{:5} {:14} {}", t!(d.priority.label()), d.tag, t!(d.text))).font(style::mono(11.0)),
                    )
                    .clicked()
                {
                    st.selected_alarm = Some(d.tag.to_string());
                }
            }
        });
    });
}

pub fn protection(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    ui.horizontal(|ui| {
        let (txt, lvl) = if e.protection.trip_latched { ("PROTECTION TRIP LATCHED", Lvl::High) } else { ("NO TRIP LATCHED", Lvl::Normal) };
        state_tag(ui, &p, txt, lvl, 220.0);
        if let Some((t, fo)) = &e.protection.first_out {
            ui.label(RichText::new(tf!("FIRST OUT {}  {}", e.plant_clock(*t), fo)).font(style::mono(12.0)).color(style::HIGH));
        }
        if ui.button(t!("RESET PROTECTION / FIRST-OUT")).clicked() {
            st.cmd(Command::ResetProtection);
        }
    });
    widgets::header(ui, &p, "PROTECTION AND SAFETY INTERLOCK FUNCTIONS");
    egui::Grid::new("prot").num_columns(6).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
        for h in ["Function", "Condition", "Action", "Demand", "Bypass", ""] {
            ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(11.0)));
        }
        ui.end_row();
        for f in ProtFn::ALL {
            let (tag, what, act, byp) = f.data();
            ui.label(RichText::new(tag).font(style::mono(12.0)));
            ui.label(what);
            ui.label(RichText::new(act).color(p.ink2));
            let dem = e.protection.demand.get(&f).copied().unwrap_or(false);
            state_tag(ui, &p, if dem { "DEMAND" } else { "normal" }, if dem { Lvl::High } else { Lvl::Normal }, 70.0);
            let b = e.protection.is_bypassed(f);
            state_tag(ui, &p, if b { "BYPASSED" } else { "in service" }, if b { Lvl::Low } else { Lvl::Normal }, 90.0);
            if byp {
                if ui.small_button(if b { "remove bypass" } else { "bypass (eng)" }).clicked() {
                    st.cmd(Command::Bypass(f, !b));
                }
            } else {
                ui.label(RichText::new(t!("not bypassable")).color(p.ink2).font(style::prop(10.5)));
            }
            ui.end_row();
        }
    });
    widgets::header(ui, &p, "INTERLOCKS AND PERMISSIVES: PULSE START");
    for (name, ok) in e.precheck() {
        ui.horizontal(|ui| {
            state_tag(ui, &p, if ok { "SATISFIED" } else { "BLOCKING" }, if ok { Lvl::Normal } else { Lvl::Med }, 80.0);
            ui.label(t!(name));
        });
    }
    widgets::header(ui, &p, "PROTECTION HISTORY");
    for (t, f, acted) in e.protection.history.iter().rev().take(30) {
        let (tag, what, act, _) = f.data();
        ui.label(
            RichText::new(tf!("{}  {:7} {}  -> {}{}", e.plant_clock(*t), tag, what, act, if *acted { "" } else { "  (BYPASSED - no action)" }))
                .font(style::mono(11.0)),
        );
    }
}

pub fn maintenance(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    widgets::header(ui, &p, "WORK ORDERS");
    egui::Grid::new("wo").num_columns(8).striped(true).spacing([8.0, 3.0]).show(ui, |ui| {
        for h in ["WO", "Title", "State", "Requires", "Progress", "Created", "", ""] {
            ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(11.0)));
        }
        ui.end_row();
        let mut orders: Vec<_> = e.work.orders.iter().collect();
        orders.sort_by_key(|o| (matches!(o.state, WoState::Completed | WoState::Cancelled), o.priority, o.id));
        for o in orders.iter().take(60) {
            ui.label(RichText::new(o.tag()).font(style::mono(11.5)));
            ui.label(t!(o.title));
            let lvl = match o.state {
                WoState::Open => Lvl::Low,
                _ => Lvl::Normal,
            };
            state_tag(ui, &p, o.state.label(), lvl, 92.0);
            ui.label(RichText::new(t!(o.condition.label())).font(style::prop(11.0)));
            widgets::bar(ui, &p, o.progress(), &format!("{:.0}/{:.0} h", o.done_hours, o.hours), 120.0);
            ui.label(RichText::new(e.plant_clock(o.created).get(..16).unwrap_or("").to_string()).font(style::mono(10.5)));
            match o.state {
                WoState::Open => {
                    if ui.small_button(t!("release")).clicked() {
                        st.cmd(Command::WorkRelease(o.id));
                    }
                    if ui.small_button(t!("cancel")).clicked() {
                        st.cmd(Command::WorkCancel(o.id));
                    }
                }
                WoState::Released | WoState::InProgress => {
                    if ui.small_button(t!("hold")).clicked() {
                        st.cmd(Command::WorkHold(o.id));
                    }
                    ui.label("");
                }
                _ => {
                    ui.label("");
                    ui.label("");
                }
            }
            ui.end_row();
        }
    });
    if e.work.orders.is_empty() {
        ui.label(RichText::new(t!("No work orders.")).color(p.ink2));
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(t!("In-vessel work requires the vessel vented (VACUUM display) with TF off; work progresses in plant time.")).color(p.ink2));
    });
    widgets::header(ui, &p, "SURVEILLANCE TESTS");
    ui.horizontal_wrapped(|ui| {
        for k in toksim_core::engine::safety::SurvTest::ALL {
            if ui.button(t!(k.label())).clicked() {
                st.cmd(Command::Surveillance(k));
            }
        }
    });
    for (t, n, ok) in e.techspec.surveillance.iter().rev().take(8) {
        ui.label(
            RichText::new(tf!("{}  {}  {}", e.plant_clock(*t), n, if *ok { "SATISFACTORY" } else { "UNSATISFACTORY" })).font(style::mono(11.0)).color(if *ok {
                p.ink
            } else {
                style::HIGH
            }),
        );
    }
    widgets::header(ui, &p, "EQUIPMENT RELIABILITY");
    egui::Grid::new("rel").num_columns(6).striped(true).spacing([10.0, 2.0]).show(ui, |ui| {
        for h in ["Tag", "Equipment", "System", "Status", "Service h", "Failures"] {
            ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(11.0)));
        }
        ui.end_row();
        for r in &e.rel.records {
            let (tag, desc, sys, _, _, _) = r.comp.data();
            ui.label(RichText::new(tag).font(style::mono(11.0)));
            ui.label(RichText::new(desc).font(style::prop(11.0)));
            ui.label(RichText::new(sys).font(style::prop(10.5)).color(p.ink2));
            // latent failures are not shown: they are unknown until revealed
            let (txt, lvl) = if r.failed { ("FAILED", Lvl::High) } else { ("available", Lvl::Normal) };
            state_tag(ui, &p, txt, lvl, 70.0);
            ui.label(RichText::new(tf!("{:.1}", r.service_hours)).font(style::mono(11.0)));
            ui.label(RichText::new(tf!("{}", r.failures)).font(style::mono(11.0)));
            ui.end_row();
        }
    });
}

pub fn techspecs(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    ui.label(RichText::new(tf!("Current operating mode: {}", t!(e.op_mode().label()))).font(style::mono(13.0)).strong());
    if e.techspec.safe_state_required() {
        ui.label(RichText::new(t!("LCO COMPLETION TIME EXCEEDED - PLASMA OPERATION NOT PERMITTED")).color(style::EMERG).strong());
    }
    egui::Grid::new("lco").num_columns(6).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
        for h in ["LCO", "Title", "Modes", "Status", "Time remaining", "Required action"] {
            ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(11.0)));
        }
        ui.end_row();
        for (i, l) in LCOS.iter().enumerate() {
            let s = &e.techspec.status[i];
            ui.label(RichText::new(l.id).font(style::mono(12.0)));
            ui.label(t!(l.title)).on_hover_text(t!(l.requirement));
            ui.label(RichText::new(tf!("{:?}", l.modes)).font(style::mono(10.5)));
            let (txt, lvl) = if !s.applicable {
                ("not applicable", Lvl::Normal)
            } else if s.overdue {
                ("OVERDUE", Lvl::High)
            } else if s.entered.is_some() {
                ("ENTERED", Lvl::Med)
            } else {
                ("met", Lvl::Normal)
            };
            state_tag(ui, &p, txt, lvl, 100.0);
            let rem = s.entered.map(|t0| l.hours * 3600.0 - (e.t - t0));
            ui.label(RichText::new(rem.map(|r| format!("{:.1} h", r / 3600.0)).unwrap_or_default()).font(style::mono(11.5)));
            ui.label(RichText::new(l.action).font(style::prop(11.0)));
            ui.end_row();
        }
    });
}

pub fn procedures(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        for kind in ["NORMAL", "EMERGENCY"] {
            widgets::header(a, &p, &format!("{kind} OPERATING PROCEDURES"));
            for pr in PROCEDURES.iter().filter(|x| x.kind == kind) {
                if a.selectable_label(st.proc_sel == pr.id, RichText::new(tf!("{}  {}", pr.id, t!(pr.title))).font(style::prop(12.0))).clicked() {
                    st.proc_sel = pr.id.into();
                }
            }
        }
        if let Some(pr) = procedures::find(&st.proc_sel) {
            b.label(RichText::new(tf!("{}  {}", pr.id, t!(pr.title))).font(style::prop(15.0)).strong());
            b.label(RichText::new(tf!("Entry conditions: {}", pr.entry)).color(p.ink2));
            b.add_space(6.0);
            let prog = e.info.procedures.get(pr.id);
            for (i, step) in pr.steps.iter().enumerate() {
                let done = prog.is_some_and(|x| x.done.contains(&i));
                let mut d = done;
                b.horizontal_wrapped(|ui| {
                    if ui.checkbox(&mut d, "").changed() {
                        st.cmd(Command::ProcedureStep(pr.id.into(), i, d));
                    }
                    ui.label(RichText::new(tf!("{:2}. {step}", i + 1)).color(if done { p.ink2 } else { p.ink }));
                });
            }
            b.add_space(4.0);
            b.label(RichText::new(t!("Step sign-offs are recorded in the shift log.")).color(p.ink2).font(style::prop(11.0)));
        }
    });
}

pub fn logs(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "SHIFT LOG");
        a.horizontal(|ui| {
            ui.text_edit_singleline(&mut st.shift_text);
            if ui.button(t!("ADD ENTRY")).clicked() && !st.shift_text.trim().is_empty() {
                let t = std::mem::take(&mut st.shift_text);
                st.cmd(Command::ShiftNote(t));
            }
        });
        egui::ScrollArea::vertical().id_salt("shiftlog").max_height(520.0).stick_to_bottom(true).show(a, |ui| {
            for s in e.info.shift_log.iter().rev().take(300).collect::<Vec<_>>().into_iter().rev() {
                ui.label(
                    RichText::new(tf!("{}  {:8} {}", e.plant_clock(s.t).get(5..16).unwrap_or(""), s.author, t!(s.text)))
                        .font(style::mono(11.0))
                        .color(if s.auto { p.ink2 } else { p.ink }),
                );
            }
        });
        widgets::header(b, &p, "SHIFT HANDOVER SUMMARY");
        let t0 = e.info.shift_start;
        let pulses: Vec<_> = e.pulses.iter().filter(|x| x.t_start >= t0).collect();
        let disr = pulses.iter().filter(|x| x.reason.contains("disruption")).count();
        let efus: f64 = pulses.iter().map(|x| x.e_fus).sum();
        let lines = [
            format!("Plant state: {} / {}", e.op_mode().label(), e.phase.label()),
            format!("Pulses this shift: {} ({} disrupted), fusion energy {:.2} GJ", pulses.len(), disr, efus),
            format!("Active alarms: {}   LCOs entered: {}   open work orders: {}", e.alarms.alarms.len(), e.techspec.entered_count(), e.work.open().count()),
            format!("Protection: {}   bypasses: {}", if e.protection.trip_latched { "trip latched" } else { "normal" }, e.protection.bypass_count()),
            format!("Event reports: {}", e.info.reports.len()),
            format!("Tritium storage {:.1} g, in-vessel {:.2} g, stack release {:.4} g", e.trit.storage, e.trit.in_vessel, e.conf.stack_release),
        ];
        for l in lines {
            b.label(RichText::new(l).font(style::mono(11.5)));
        }
        widgets::header(b, &p, "AUDIT TRAIL (operator actions)");
        egui::ScrollArea::vertical().id_salt("audit").max_height(360.0).stick_to_bottom(true).show(b, |ui| {
            for x in e.info.audit.iter().rev().take(300).collect::<Vec<_>>().into_iter().rev() {
                ui.label(
                    RichText::new(tf!("{}  {:5} {:16} {}", e.plant_clock(x.t).get(5..19).unwrap_or(""), x.user, t!(x.role.label()), x.action))
                        .font(style::mono(10.5)),
                );
            }
        });
    });
}

pub fn reports(ui: &mut Ui, e: &Engine, st: &mut St) {
    let clock = |t: f64| e.plant_clock(t);
    report_list(ui, &e.info.reports, &clock, st);
}

/// Event report browser for any facility.
pub fn report_list(ui: &mut Ui, reports: &[toksim_core::engine::info::EventReport], clock: &dyn Fn(f64) -> String, st: &mut St) {
    let p = st.pal;
    if reports.is_empty() {
        ui.label(RichText::new(t!("No event reports. Reports are drafted automatically after trips, disruptions and plant events.")).color(p.ink2));
        return;
    }
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        for (i, r) in reports.iter().enumerate().rev() {
            if a.selectable_label(
                st.report_sel == i,
                RichText::new(tf!("{}  {}  {}", r.id, r.clock.get(..16).unwrap_or(""), t!(r.title))).font(style::mono(11.5)),
            )
            .clicked()
            {
                st.report_sel = i;
            }
        }
        let i = st.report_sel.min(reports.len() - 1);
        let r = &reports[i];
        b.label(RichText::new(tf!("EVENT REPORT {}", r.id)).font(style::prop(15.0)).strong());
        b.label(tf!("{} - {}", r.clock, t!(r.title)));
        b.label(RichText::new(tf!("Plant state: {}", r.plant_state)).color(p.ink2));
        for (h, items) in [
            ("Initiating event", vec![r.initiating.clone()]),
            ("Causes", r.causes.clone()),
            ("Equipment affected", r.equipment.clone()),
            ("Consequences", r.consequences.clone()),
            ("Required actions", r.actions.clone()),
        ] {
            widgets::header(b, &p, h);
            if items.is_empty() {
                b.label(RichText::new(t!("none recorded")).color(p.ink2));
            }
            for it in items {
                b.label(tf!("- {it}"));
            }
        }
        widgets::header(b, &p, "Sequence of events");
        egui::ScrollArea::vertical().id_salt("rseq").max_height(320.0).show(b, |ui| {
            for (t, src, txt) in &r.sequence {
                ui.label(RichText::new(tf!("{}  {:12} {}", clock(*t).get(11..).unwrap_or(""), src, txt)).font(style::mono(10.5)));
            }
        });
    });
}

pub fn historian(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    ui.horizontal(|ui| {
        ui.label(t!("window"));
        for (lab, w) in [("10 min", Some(600.0)), ("1 h", Some(3600.0)), ("8 h", Some(28800.0)), ("session", None)] {
            if ui.selectable_label(st.hist_window == w, t!(lab)).clicked() {
                st.hist_window = w;
            }
        }
        ui.separator();
        if ui.button(t!("export session CSV")).clicked() {
            let dir = toksim_core::engine::archive::data_dir().join("exports");
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join(format!("historian_{}.csv", jiff::Zoned::now().strftime("%Y%m%dT%H%M%S")));
            match e.export_csv(&path, None) {
                Ok(()) => st.msg(format!("historian exported to {}", path.display()), false),
                Err(err) => st.msg(format!("export failed: {err}"), true),
            }
        }
        ui.label(RichText::new(tf!("{} samples, resolution {:.1} s", e.trend.len(), e.trend.stride as f64 * 0.1)).color(p.ink2));
    });
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        let pens: Vec<Pen> =
            st.hist_pens.iter().take(8).enumerate().map(|(i, &ch)| Pen { ch, label: CHANNELS[ch].0, kind: PenKind::Series(i), scale: 1.0 }).collect();
        if !pens.is_empty() {
            for (i, pn) in pens.iter().enumerate() {
                chart::strip(
                    a,
                    &p,
                    e,
                    std::slice::from_ref(pn),
                    st.hist_window,
                    &StripOpts { title: CHANNELS[pn.ch].0, unit: CHANNELS[pn.ch].1, height: 130.0, ..Default::default() },
                );
                let _ = i;
            }
        }
        widgets::header(b, &p, "TREND GROUP (select up to 8 tags)");
        egui::ScrollArea::vertical().id_salt("histtags").max_height(620.0).show(b, |ui| {
            for (i, c) in CHANNELS.iter().enumerate() {
                let mut on = st.hist_pens.contains(&i);
                if ui.checkbox(&mut on, RichText::new(tf!("{:18} [{}]", c.0, c.1)).font(style::mono(11.0))).changed() {
                    if on && st.hist_pens.len() < 8 {
                        st.hist_pens.push(i);
                    } else {
                        st.hist_pens.retain(|&x| x != i);
                    }
                }
            }
        });
    });
}

pub fn settings(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    widgets::header(ui, &p, "DISPLAY");
    ui.horizontal(|ui| {
        for (t, n) in [(Theme::Day, "Day (ISA-101 grey)"), (Theme::Night, "Night"), (Theme::Contrast, "High contrast")] {
            if ui.selectable_label(st.theme == t, t!(n)).clicked() {
                st.theme = t;
                st.pal = style::pal(t);
                style::apply(ui.ctx(), t);
            }
        }
    });
    let mut cvd = style::cvd();
    if ui.checkbox(&mut cvd, t!("colour-blind-safe alarm and trend colours (Okabe-Ito)")).changed() {
        style::set_cvd(cvd);
        st.pal = style::pal(st.theme);
    }
    let mut compact = style::compact();
    if ui.checkbox(&mut compact, t!("compact controls (smaller than the accessible minimum)")).changed() {
        style::set_compact(compact);
        style::apply(ui.ctx(), st.theme);
    }
    ui.checkbox(&mut st.pc_prompts, t!("point-and-call (指差呼称) prompts before critical operations"));
    let miss = crate::i18n::missing();
    if crate::i18n::lang() != crate::i18n::Lang::En {
        ui.label(
            RichText::new(tf!("translation diagnostics: {} untranslated on screen this session", crate::i18n::plural(miss.len() as u64, "text", "texts")))
                .font(style::mono(10.5))
                .color(p.ink2),
        );
        for m in miss.iter().take(8) {
            ui.label(RichText::new(m).font(style::mono(10.0)).color(p.ink2));
        }
    }
    widgets::header(ui, &p, "AUDIO");
    ui.checkbox(&mut st.audio_mute, t!("mute all audio"));
    for (i, n) in ["plant ambience", "alarms and sirens", "plant announcer"].iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(tf!("{n:20}"));
            ui.add(egui::Slider::new(&mut st.audio_volume[i], 0.0..=1.0));
        });
    }
    ui.checkbox(&mut st.announcer_narrator, t!("announcer: explanatory narrator mode (instead of plant PA calls)"));
    ui.label(RichText::new(tf!("voice: {}", st.voice)).font(style::mono(11.0)));
    widgets::header(ui, &p, "DATA");
    let d = toksim_core::engine::archive::data_dir();
    for (n, x) in [
        ("plant state", crate::persist::plant_path(&e.cfg)),
        ("pulse archive", d.join("pulses")),
        ("IC library", d.join("ics")),
        ("exports", d.join("exports")),
    ] {
        ui.label(RichText::new(tf!("{n:14} {}", x.display())).font(style::mono(11.0)));
    }
    ui.label(RichText::new(tf!("scenario: {}", e.cfg.source)).font(style::mono(11.0)));
}
