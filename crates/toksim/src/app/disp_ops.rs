//! Site organisation displays: the emergency control centre, operations
//! (maintenance plan, experiment schedule, budget, shift handover), the
//! SBR-1 fuel cycle and refuelling outage, and the training/scenario panel.
use eframe::egui::{self, RichText, Ui};
use toksim_core::plant::maintenance::WoState;
use toksim_core::scenario::{self, Kind, ObjKind};
use toksim_core::site::ecc::{ASSEMBLY, CLASSES};
use toksim_core::site::ops::{BlockKind, TEMPLATES};
use toksim_core::site::{Site, SiteCommand, UtilCommand};
use toksim_core::smr::SmrCommand;
use toksim_core::smr::fuel::OutageStep;

use super::sim::SimControl;
use super::style;
use super::widgets::{self, Lvl, grade, state_tag};
use super::{Action, St};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

fn u(st: &mut St, c: UtilCommand) {
    st.site(SiteCommand::Util(c));
}

fn class_lvl(c: u8) -> Lvl {
    match c {
        0 => Lvl::Normal,
        1 => Lvl::Med,
        2 => Lvl::High,
        _ => Lvl::Emerg,
    }
}

// ======================================================================== ECC

pub fn ecc(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let e = &s.u.ecc;
    let t = s.t();
    ui.horizontal(|ui| {
        ui.label(RichText::new(t!("DECLARED")).color(p.ink2));
        state_tag(ui, &p, CLASSES[e.declared as usize], class_lvl(e.declared), 220.0);
        ui.label(RichText::new(t!("CONDITIONS")).color(p.ink2));
        state_tag(ui, &p, CLASSES[e.recommended as usize], class_lvl(e.recommended), 220.0);
        if e.declared > 0 {
            ui.label(RichText::new(tf!("since {} by {}", s.tok.plant_clock(e.declared_t).get(11..).unwrap_or(""), e.declared_by)).font(style::mono(11.5)));
        }
    });
    ui.horizontal(|ui| {
        for c in 0..4u8 {
            if ui.button(if c == 0 { "STAND DOWN".to_string() } else { format!("DECLARE {}", CLASSES[c as usize]) }).clicked() {
                u(st, UtilCommand::Declare(c));
            }
        }
    });
    ui.columns(2, |cols| {
        let (a, b) = cols.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "NOTIFICATION CHECKLIST");
        if e.checklist.is_empty() {
            a.label(RichText::new(t!("No emergency declared.")).color(p.ink2));
        }
        egui::Grid::new("check").num_columns(4).striped(true).show(a, |ui| {
            for i in &e.checklist {
                let due = e.declared_t + i.deadline_min * 60.0;
                let (txt, lvl) = match &i.done {
                    Some((td, who)) => (format!("done {} {who}", s.tok.plant_clock(*td).get(11..16).unwrap_or("")), Lvl::Normal),
                    None if e.declared >= i.class && t > due => ("OVERDUE".into(), Lvl::High),
                    None => (format!("due {}", s.tok.plant_clock(due).get(11..16).unwrap_or("")), Lvl::Normal),
                };
                ui.label(RichText::new(t!(i.text)).font(style::prop(11.5)));
                ui.label(RichText::new(CLASSES[i.class as usize]).font(style::mono(9.5)).color(p.ink2));
                state_tag(ui, &p, &txt, lvl, 150.0);
                if i.done.is_none() && ui.small_button(t!("DONE")).clicked() {
                    u(st, UtilCommand::Check(i.key.clone()));
                }
                ui.end_row();
            }
        });
        widgets::header(a, &p, "WHY: CONDITIONS MET");
        let base = s.emergency_base();
        a.label(RichText::new(tf!("plants: {}", base.0)).font(style::mono(11.0)));
        a.label(RichText::new(tf!("fence-line gamma {:.2} uSv/h, max dose {:.4} mSv", s.u.env.max_gamma, s.u.env.max_dose)).font(style::mono(11.0)));
        a.label(
            RichText::new(tf!(
                "tritium facility {:.1} DAC, site fires {}, cryo hall O2 {:.1} %",
                s.u.trit.room_dac(),
                s.u.svc.active_fires(),
                s.u.cryo.hall_o2
            ))
            .font(style::mono(11.0)),
        );
        if let Some((t0, g)) = s.u.events.seismic {
            a.label(
                RichText::new(tf!("seismic event {:.2} g at {}", g, s.tok.plant_clock(t0).get(11..).unwrap_or(""))).font(style::mono(11.0)).color(style::HIGH),
            );
        }
        widgets::header(b, &p, "SITE MUSTER");
        let m = &e.muster;
        widgets::kv_table(
            b,
            &p,
            "muster",
            &[
                ("Status".into(), (if m.ordered.is_some() { "ORDERED" } else { "not ordered" }).into(), "", Lvl::Normal),
                ("Assembly point".into(), ASSEMBLY[m.point].0.into(), "", Lvl::Normal),
                ("On site".into(), format!("{}", m.on_site), "persons", Lvl::Normal),
                ("Accounted".into(), format!("{}", m.accounted), "persons", Lvl::Normal),
                ("Missing".into(), format!("{}", m.missing), "persons", if m.missing > 0 { Lvl::High } else { Lvl::Normal }),
                ("Injured".into(), format!("{}", m.injured), "persons", if m.injured > 0 { Lvl::Med } else { Lvl::Normal }),
                ("Dose at assembly point".into(), format!("{:.5}", m.dose_msv), "mSv", grade(m.dose_msv, 0.0005, 0.005, false)),
            ],
        );
        for (k, (name, x, y)) in ASSEMBLY.iter().enumerate() {
            b.horizontal(|ui| {
                let rate = s.u.env.dose_rate_at(*x, *y);
                if ui.button(tf!("MUSTER AT {name}")).clicked() {
                    u(st, UtilCommand::Muster(k));
                }
                ui.label(RichText::new(tf!("{rate:.3} uSv/h now")).font(style::mono(11.0)).color(if rate > 0.05 { style::HIGH } else { p.ink2 }));
            });
        }
        widgets::header(b, &p, "SITE EVENT LOG");
        egui::ScrollArea::vertical().id_salt("ecclog").max_height(200.0).stick_to_bottom(true).show(b, |ui| {
            for l in s.u.log.entries.iter().rev().filter(|l| matches!(l.source.as_str(), "ECC" | "SITE EVENT" | "FIRE" | "ENVIRONMENT" | "SITE ELEC")).take(60)
            {
                ui.label(RichText::new(tf!("{} {:10} {}", s.tok.plant_clock(l.t).get(11..).unwrap_or(""), l.source, t!(l.text))).font(style::mono(10.5)));
            }
        });
    });
}

// ======================================================================== operations

pub fn operations(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let o = &s.u.ops;
    let t = s.t();
    ui.columns(2, |cols| {
        let (a, b) = cols.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "MAINTENANCE PLAN (ALL FACILITIES)");
        egui::ScrollArea::vertical().id_salt("jobs").max_height(240.0).show(a, |ui| {
            egui::Grid::new("jobsg").num_columns(5).striped(true).show(ui, |ui| {
                for j in o.jobs.iter().rev().take(40) {
                    ui.label(RichText::new(tf!("PJ-{:04} {}", j.id, t!(j.facility.label()))).font(style::mono(10.5)));
                    ui.label(RichText::new(t!(j.title)).font(style::prop(11.0)));
                    let ok = s.job_cond(j.cond);
                    ui.label(RichText::new(t!(j.cond.label())).font(style::prop(10.0)).color(if ok { p.ink2 } else { style::MED }));
                    widgets::bar(ui, &p, j.progress(), &format!("{} {:.0} %", j.state.label(), j.progress() * 100.0), 140.0);
                    ui.horizontal(|ui| match j.state {
                        WoState::Open => {
                            if j.ky.is_none() {
                                if ui
                                    .small_button(crate::i18n::t!("KY"))
                                    .on_hover_text(crate::i18n::t!("hold the KY (danger prediction) check first"))
                                    .clicked()
                                {
                                    st.ky_job = Some(j.id);
                                }
                            } else if ui.small_button(t!("RELEASE")).clicked() {
                                u(st, UtilCommand::ReleaseJob(j.id));
                            }
                            if ui.small_button(t!("CANCEL")).clicked() {
                                u(st, UtilCommand::CancelJob(j.id));
                            }
                        }
                        WoState::Released | WoState::InProgress if ui.small_button(t!("HOLD")).clicked() => {
                            u(st, UtilCommand::HoldJob(j.id));
                        }
                        _ => {}
                    });
                    ui.end_row();
                }
            });
        });
        a.horizontal(|ui| {
            egui::ComboBox::from_id_salt("jobtpl").width(330.0).selected_text(TEMPLATES[st.job_tpl.min(TEMPLATES.len() - 1)].0).show_ui(ui, |ui| {
                for (k, tpl) in TEMPLATES.iter().enumerate() {
                    ui.selectable_value(&mut st.job_tpl, k, tf!("{} [{}] {:.0} h", tpl.0, t!(tpl.1.label()), tpl.3));
                }
            });
            if ui.button(t!("PLAN JOB")).clicked() {
                let k = st.job_tpl;
                u(st, UtilCommand::PlanJob(k));
            }
        });
        super::practice::ky_panel(a, s, st);
        widgets::header(a, &p, "EXPERIMENT SCHEDULE");
        egui::ScrollArea::vertical().id_salt("blocks").max_height(220.0).show(a, |ui| {
            for b in o.blocks.iter().filter(|b| b.end > t - 86400.0).take(24) {
                let frac = if b.target > 0.0 { b.achieved / b.target } else { 0.0 };
                let state = if b.closed {
                    if b.achieved >= b.target { "MET" } else { "MISSED" }
                } else if t >= b.start {
                    "RUNNING"
                } else {
                    "PLANNED"
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tf!("{} {:34}", s.tok.plant_clock(b.start).get(5..16).unwrap_or(""), t!(b.title))).font(style::mono(10.5)));
                    let unit = match b.kind {
                        BlockKind::Pulses => "pulses",
                        _ => b.kind.unit(),
                    };
                    widgets::bar(ui, &p, frac, &format!("{:.1}/{:.0} {unit} {state}", b.achieved, b.target), 200.0);
                });
            }
        });
        a.label(RichText::new(tf!("closed blocks delivered: {:.0} %", o.delivery() * 100.0)).font(style::mono(11.0)));
        // budget
        widgets::header(b, &p, "SITE BUDGET");
        let bd = &o.budget;
        let elapsed_y = ((t - bd.started) / (365.0 * 86400.0)).max(1e-6);
        let elec = s.u.elec.cost_eur;
        let he = s.u.cryo.helium_cost;
        let waste = s.u.trit.waste.cost_eur;
        let rev = s.u.iso.revenue;
        let spent = elec + he + waste + bd.staff + bd.maintenance - rev;
        let plan = bd.annual * elapsed_y;
        widgets::kv_table(
            b,
            &p,
            "budget",
            &[
                ("Electricity (net of export)".into(), format!("{elec:.0}"), "EUR", Lvl::Normal),
                ("Helium".into(), format!("{he:.0}"), "EUR", Lvl::Normal),
                ("Waste disposal".into(), format!("{waste:.0}"), "EUR", Lvl::Normal),
                ("Staff".into(), format!("{:.0}", bd.staff), "EUR", Lvl::Normal),
                ("Maintenance".into(), format!("{:.0}", bd.maintenance), "EUR", Lvl::Normal),
                ("Isotope revenue".into(), format!("-{rev:.0}"), "EUR", Lvl::Normal),
                ("Total spent".into(), format!("{spent:.0}"), "EUR", if spent > plan * 1.1 { Lvl::Med } else { Lvl::Normal }),
                ("Budget to date".into(), format!("{plan:.0}"), "EUR", Lvl::Normal),
            ],
        );
        widgets::bar(b, &p, spent / plan.max(1.0), &format!("{:.0} % of budget to date", spent / plan.max(1.0) * 100.0), 320.0);
        // handover
        super::practice::handover_panel(b, s, st);
        widgets::header(b, &p, "SHIFT HANDOVER");
        let due = t - o.last_handover > o.shift_len;
        if due {
            state_tag(b, &p, "HANDOVER DUE", Lvl::Low, 140.0);
        }
        b.add(egui::TextEdit::multiline(&mut st.handover_note).desired_rows(2).desired_width(f32::INFINITY).hint_text(t!("notes for the next shift")));
        if b.button(t!("FILE HANDOVER REPORT")).clicked() {
            let n = std::mem::take(&mut st.handover_note);
            u(st, UtilCommand::Handover(n));
        }
        egui::ScrollArea::vertical().id_salt("ho").max_height(220.0).show(b, |ui| {
            for h in o.handovers.iter().rev().take(5) {
                egui::CollapsingHeader::new(
                    RichText::new(tf!("{} {}{}", h.clock, h.author, if h.team.is_empty() { String::new() } else { format!(" [{}]", h.team) }))
                        .font(style::mono(11.0)),
                )
                .id_salt(h.t.to_bits())
                .show(ui, |ui| {
                    ui.label(RichText::new(t!(h.text)).font(style::mono(10.5)));
                });
            }
        });
    });
}

// ======================================================================== SBR-1 fuel cycle

pub fn smr_fuel(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let f = &s.smr.fuel;
    ui.columns(2, |cols| {
        let (a, b) = cols.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "FUEL CYCLE");
        widgets::bar(a, &p, f.burnup / f.cycle_len, &format!("cycle {}: {:.0} / {:.0} EFPD", f.cycle, f.burnup, f.cycle_len), 340.0);
        widgets::kv_table(
            a,
            &p,
            "fuel",
            &[
                ("Remaining".into(), format!("{:.0}", f.left()), "EFPD", grade(f.left(), 60.0, 30.0, true)),
                ("Rod pattern withdrawn".into(), format!("{:.0}", s.smr.rods.mean_out() * 100.0), "%", Lvl::Normal),
                ("Burn-up reactivity".into(), format!("{:.0}", f.rho() - s.smr.fuel_ref), "pcm", Lvl::Normal),
                ("Outages completed".into(), format!("{}", f.outages), "", Lvl::Normal),
            ],
        );
        widgets::header(a, &p, "SHUTDOWN COOLING / COOLDOWN");
        let sdc = s.smr.eccs.rhr.iter().any(|r| r.running && r.mode == toksim_core::smr::RhrMode::Sdc);
        widgets::kv_table(
            a,
            &p,
            "rhr",
            &[
                ("Shutdown cooling".into(), (if sdc { "IN SERVICE" } else { "standby" }).into(), "", Lvl::Normal),
                ("Shutdown cooling duty".into(), format!("{:.1}", s.smr.eccs.q_sdc / 1e6), "MW", Lvl::Normal),
                ("RPV water temperature".into(), format!("{:.0}", s.smr.t_w), "C", Lvl::Normal),
                ("RPV pressure".into(), format!("{:.2}", s.smr.p), "MPa", Lvl::Normal),
                ("Cooldown rate target".into(), s.smr.cooldown_target.map_or("-".into(), |x| format!("{x:.0}")), "C/h", Lvl::Normal),
            ],
        );
        a.horizontal_wrapped(|ui| {
            if ui.button(if sdc { "STOP SHUTDOWN COOLING" } else { "SHUTDOWN COOLING ON RHR-A" }).clicked() {
                if sdc {
                    st.smr(SmrCommand::RhrPump(0, false));
                    st.smr(SmrCommand::RhrLineup(0, toksim_core::smr::RhrMode::Standby));
                } else {
                    st.smr(SmrCommand::RhrLineup(0, toksim_core::smr::RhrMode::Sdc));
                    st.smr(SmrCommand::RhrPump(0, true));
                }
            }
            if ui.button(if s.smr.cooldown_target.is_some() { "STOP COOLDOWN" } else { "COOLDOWN 50 C/h ON THE BYPASS" }).clicked() {
                st.smr(SmrCommand::Cooldown(if s.smr.cooldown_target.is_some() { None } else { Some(50.0) }));
            }
        });
        widgets::header(b, &p, "REFUELLING OUTAGE");
        match &f.outage {
            None => {
                b.label(RichText::new(t!("No outage in progress.")).color(p.ink2));
                if b.button(t!("START REFUELLING OUTAGE")).clicked() {
                    st.smr(SmrCommand::OutageStart);
                }
            }
            Some(o) => {
                let (ok, why) = s.smr.outage_condition();
                for step in OutageStep::ALL {
                    let idx = OutageStep::ALL.iter().position(|x| *x == step).unwrap_or(0);
                    let cur = OutageStep::ALL.iter().position(|x| *x == o.step).unwrap_or(0);
                    let (tag, lvl) = match idx.cmp(&cur) {
                        std::cmp::Ordering::Less => ("DONE", Lvl::Normal),
                        std::cmp::Ordering::Equal => (if ok { "READY" } else { "IN PROGRESS" }, if ok { Lvl::Low } else { Lvl::Med }),
                        std::cmp::Ordering::Greater => ("", Lvl::Normal),
                    };
                    b.horizontal(|ui| {
                        state_tag(ui, &p, tag, lvl, 100.0);
                        ui.label(RichText::new(t!(step.label())).font(style::prop(11.5)));
                    });
                }
                b.label(RichText::new(tf!("condition: {why}")).font(style::mono(11.0)));
                b.label(RichText::new(tf!("outage day {:.1}", (s.t() - o.started) / 86400.0)).font(style::mono(11.0)).color(p.ink2));
                if b.add_enabled(ok, egui::Button::new(t!("SIGN OFF STEP"))).clicked() {
                    st.smr(SmrCommand::OutageAdvance);
                }
            }
        }
    });
}

// ======================================================================== training / scenarios

pub fn training(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    if let Some(r) = &s.scenario
        && let Some(d) = r.def()
    {
        let e = r.elapsed(s.t());
        let sc = r.score();
        ui.horizontal(|ui| {
            state_tag(ui, &p, d.kind.label(), Lvl::Normal, 100.0);
            ui.label(RichText::new(t!(d.title)).font(style::prop(15.0)).strong());
            ui.label(
                RichText::new(tf!(
                    "{:02}:{:02} / {:02}:{:02}",
                    (e / 60.0) as u32,
                    (e % 60.0) as u32,
                    (d.time_limit / 60.0) as u32,
                    (d.time_limit % 60.0) as u32
                ))
                .font(style::mono(13.0)),
            );
            if r.is_finished() {
                state_tag(ui, &p, &format!("SCORE {} / {}  GRADE {}", sc.points, sc.max, sc.grade), if sc.grade <= 'B' { Lvl::Low } else { Lvl::Med }, 220.0);
            }
        });
        ui.label(RichText::new(t!(d.brief)).font(style::prop(12.0)));
        ui.columns(2, |cols| {
            let (a, b) = cols.split_at_mut(1);
            let a = &mut a[0];
            let b = &mut b[0];
            if !d.steps.is_empty() {
                widgets::header(a, &p, "STEPS");
                for (i, stp) in d.steps.iter().enumerate() {
                    let done = i < r.step;
                    let cur = i == r.step && !r.is_finished();
                    a.horizontal(|ui| {
                        state_tag(
                            ui,
                            &p,
                            if done {
                                "DONE"
                            } else if cur {
                                "NOW"
                            } else {
                                ""
                            },
                            if cur { Lvl::Low } else { Lvl::Normal },
                            50.0,
                        );
                        ui.label(RichText::new(tf!("{}. {}", i + 1, t!(stp.text))).font(style::prop(12.0)).strong());
                    });
                    if cur {
                        a.label(RichText::new(tf!("   hint: {}", t!(stp.hint))).font(style::prop(11.0)).color(p.ink2));
                    }
                }
            }
            widgets::header(a, &p, "OBJECTIVES");
            for (i, o) in d.objectives.iter().enumerate() {
                let (tag, lvl) = match r.objective_ok(i) {
                    Some(true) => ("MET", Lvl::Normal),
                    Some(false) => ("LOST", Lvl::High),
                    None => (
                        match o.kind {
                            ObjKind::Achieve => "OPEN",
                            ObjKind::Avoid => "HOLDING",
                            ObjKind::AtEnd => "AT END",
                        },
                        Lvl::Normal,
                    ),
                };
                a.horizontal(|ui| {
                    state_tag(ui, &p, tag, lvl, 70.0);
                    ui.label(RichText::new(tf!("{:3} pts  {}", o.points, t!(o.text))).font(style::prop(11.5)));
                });
            }
            if let Some((_, why)) = &r.failed {
                a.label(RichText::new(tf!("FAILED: {why}")).color(style::HIGH).strong());
            }
            widgets::header(b, &p, "RUN LOG");
            egui::ScrollArea::vertical().id_salt("runlog").max_height(300.0).stick_to_bottom(true).show(b, |ui| {
                for (t, text) in &r.events {
                    ui.label(RichText::new(tf!("{:02}:{:02}  {text}", (*t / 60.0) as u32, (*t % 60.0) as u32)).font(style::mono(10.5)));
                }
            });
            b.horizontal(|ui| {
                if !r.is_finished() && ui.button(t!("END RUN NOW")).clicked() {
                    st.actions.push(Action::Sim(SimControl::EndScenario));
                }
                if st.local && ui.button(t!("BACK TO THE SITE")).clicked() {
                    st.actions.push(Action::Sim(SimControl::ReturnToSite));
                }
            });
        });
        ui.separator();
    }
    widgets::header(ui, &p, "TRAINING EXERCISES AND SCENARIOS");
    if !st.local {
        ui.label(RichText::new(t!("Scenarios are started by the hosting station.")).color(p.ink2));
    }
    egui::ScrollArea::vertical().id_salt("scen").auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("scg").num_columns(5).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            for d in scenario::scenarios() {
                state_tag(ui, &p, d.kind.label(), if d.kind == Kind::Training { Lvl::Normal } else { Lvl::Low }, 90.0);
                ui.label(RichText::new(t!(d.title)).font(style::prop(12.0)).strong()).on_hover_text(t!(d.brief));
                ui.label(
                    RichText::new(tf!("{}  {:.0} min  {}", "*".repeat(d.difficulty as usize), d.time_limit / 60.0, t!(d.desk.label())))
                        .font(style::mono(10.5))
                        .color(p.ink2),
                );
                let best = st.best_scores.get(d.id).cloned().unwrap_or_default();
                ui.label(RichText::new(if best.is_empty() { "-".into() } else { format!("best {best}") }).font(style::mono(10.5)));
                if st.local && ui.button(t!("START")).clicked() {
                    st.actions.push(Action::Sim(SimControl::StartScenario(d.id.into())));
                }
                ui.end_row();
            }
        });
    });
}

// ======================================================================== SBR-1 procedures

pub fn smr_procedures(ui: &mut Ui, s: &Site, st: &mut St) {
    use toksim_core::smr::procedures::SMR_PROCEDURES;
    let find = |id: &str| SMR_PROCEDURES.iter().find(|p| p.id == id);
    let p = st.pal;
    if find(&st.smr_proc_sel).is_none() {
        st.smr_proc_sel = SMR_PROCEDURES[0].id.into();
    }
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        for kind in ["NORMAL", "ABNORMAL", "EMERGENCY", "SEVERE ACCIDENT"] {
            widgets::header(a, &p, &format!("SBR-1 {kind} PROCEDURES"));
            for pr in SMR_PROCEDURES.iter().filter(|x| x.kind == kind) {
                if a.selectable_label(st.smr_proc_sel == pr.id, RichText::new(tf!("{}  {}", pr.id, t!(pr.title))).font(style::prop(12.0))).clicked() {
                    st.smr_proc_sel = pr.id.into();
                }
            }
        }
        if let Some(pr) = find(&st.smr_proc_sel) {
            b.label(RichText::new(tf!("{}  {}", pr.id, t!(pr.title))).font(style::prop(15.0)).strong());
            b.label(RichText::new(tf!("Entry conditions: {}", pr.entry)).color(p.ink2));
            b.add_space(6.0);
            let prog = s.smr.info.procedures.get(pr.id);
            for (i, step) in pr.steps.iter().enumerate() {
                let done = prog.is_some_and(|x| x.done.contains(&i));
                let mut d = done;
                b.horizontal_wrapped(|ui| {
                    if ui.checkbox(&mut d, "").changed() {
                        st.smr(SmrCommand::ProcedureStep(pr.id.into(), i, d));
                    }
                    ui.label(RichText::new(tf!("{:2}. {step}", i + 1)).color(if done { p.ink2 } else { p.ink }));
                });
            }
            b.add_space(4.0);
            b.label(RichText::new(t!("Step sign-offs are recorded in the SBR-1 log.")).color(p.ink2).font(style::prop(11.0)));
        }
    });
}
