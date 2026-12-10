//! Instructor Station: simulator controls and malfunctions for the whole
//! site, kept off the operator displays.
use eframe::egui::{self, RichText, Ui};
use toksim_core::collider::{ColCommand, ColMalfunction};
use toksim_core::engine::{Command, Malfunction, Role};
use toksim_core::site::{Site, SiteCommand};
use toksim_core::smr::{SmrCommand, SmrMalfunction};

use super::St;
use super::sim::SimControl;
use super::style;
#[allow(unused_imports)]
use crate::i18n::{t, tf};
use crate::persist::{self, Facility};

pub enum Action {
    Sim(SimControl),
    Cmd(SiteCommand),
}

pub fn show(ui: &mut Ui, s: &Site, st: &mut St) -> Vec<Action> {
    let mut out = Vec::new();
    let p = st.pal;
    egui::CentralPanel::default().show(ui, |ui| {
        ui.label(RichText::new(t!("INSTRUCTOR STATION")).font(style::prop(15.0)).strong());
        ui.label(RichText::new(t!("Simulator functions for the whole site. Nothing on this window is visible to the operator displays.")).color(p.ink2));
        if !st.local && st.op.role != Role::Instructor {
            ui.label(RichText::new(t!("This station joined without the instructor role: controls here will be refused by the host.")).color(style::HIGH));
        }
        ui.horizontal(|ui| {
            for (i, t) in ["SIMULATION", "TOKAMAK", "COLLIDER", "SBR-1", "SITE"].iter().enumerate() {
                if ui.selectable_label(st.inst_tab == i, t!(t)).clicked() {
                    st.inst_tab = i;
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| match st.inst_tab {
            0 => simulation(ui, s, st, &mut out),
            1 => tokamak(ui, s, st, &mut out),
            2 => collider(ui, s, st, &mut out),
            3 => smr(ui, s, st, &mut out),
            _ => site(ui, s, st, &mut out),
        });
    });
    out
}

fn simulation(ui: &mut Ui, s: &Site, st: &mut St, out: &mut Vec<Action>) {
    let p = st.pal;
    super::widgets::header(ui, &p, "SIMULATION");
    let c = st.sim_info.clone();
    ui.horizontal(|ui| {
        if ui.selectable_label(c.frozen, t!("FREEZE")).clicked() {
            out.push(Action::Sim(SimControl::Freeze(!c.frozen)));
        }
        for (lab, v) in [("0.5x", 0.5), ("1x", 1.0), ("2x", 2.0), ("5x", 5.0), ("10x", 10.0), ("50x", 50.0), ("MAX", 0.0)] {
            if ui.selectable_label(c.speed == v && !c.frozen, t!(lab)).clicked() {
                out.push(Action::Sim(SimControl::Speed(v)));
            }
        }
        ui.label(RichText::new(tf!("running {:.1}x real time", c.rtf)).font(style::mono(11.0)));
    });
    ui.horizontal(|ui| {
        ui.label(t!("fast time"));
        ui.add(egui::DragValue::new(&mut st.fast_hours).range(0.1..=8760.0).suffix(" h"));
        if ui.button(t!("ADVANCE")).on_hover_text(t!("run the site at maximum speed for this much plant time")).clicked() {
            out.push(Action::Sim(SimControl::FastTime(st.fast_hours * 3600.0)));
        }
        if c.fast_time > 0.0 {
            ui.label(RichText::new(tf!("fast time remaining {:.1} h", c.fast_time / 3600.0)).color(style::HIGH));
        }
    });
    ui.label(RichText::new(tf!("site time {}   session {:.0} s", s.clock(), s.t())).font(style::mono(11.0)));

    super::widgets::header(ui, &p, "INITIAL CONDITIONS");
    ui.horizontal(|ui| {
        ui.label(t!("IC-0 (as built):"));
        for (lab, f) in [
            ("TOKAMAK", Facility::Tokamak),
            ("COLLIDER", Facility::Collider),
            ("SBR-1", Facility::Smr),
            ("UTILITIES", Facility::Utilities),
            ("WHOLE SITE", Facility::All),
        ] {
            if ui.button(t!(lab)).on_hover_text(t!("factory-fresh; the current state is kept as a backup")).clicked() {
                out.push(Action::Sim(SimControl::Reset(f)));
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(t!("save site as"));
        ui.text_edit_singleline(&mut st.ic_name);
        if ui.button(t!("SAVE IC")).clicked() {
            out.push(Action::Sim(SimControl::SaveIc(st.ic_name.clone())));
        }
    });
    if st.local {
        for f in persist::list_ics() {
            let name = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(RichText::new(&name).font(style::mono(11.0)));
                if ui.small_button(t!("load")).clicked() {
                    out.push(Action::Sim(SimControl::LoadIc(name.clone())));
                }
            });
        }
    } else {
        ui.horizontal(|ui| {
            ui.label(t!("load IC on the host"));
            ui.text_edit_singleline(&mut st.ic_name);
            if ui.button(t!("LOAD")).clicked() {
                out.push(Action::Sim(SimControl::LoadIc(st.ic_name.clone())));
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label(t!("tokamak plant (scenario)"));
        for (n, _) in toksim_core::config::builtin_scenarios() {
            if ui.small_button(t!(n)).clicked() {
                out.push(Action::Sim(SimControl::LoadScenario(n.to_string())));
            }
        }
    });
    super::widgets::header(ui, &p, "SESSION LOG (instructor actions)");
    for a in s.tok.info.audit.iter().rev().filter(|a| a.role == Role::Instructor).take(12) {
        ui.label(RichText::new(tf!("TOK {}  {}", s.tok.plant_clock(a.t).get(11..).unwrap_or(""), a.action)).font(style::mono(10.5)));
    }
    for a in s.smr.info.audit.iter().rev().filter(|a| a.role == Role::Instructor).take(8) {
        ui.label(RichText::new(tf!("SMR {}  {}", s.smr.clock(a.t).get(11..).unwrap_or(""), a.action)).font(style::mono(10.5)));
    }
    for a in s.col.info.audit.iter().rev().filter(|a| a.role == Role::Instructor).take(8) {
        ui.label(RichText::new(tf!("HCR {}  {}", s.col.clock(a.t).get(11..).unwrap_or(""), a.action)).font(style::mono(10.5)));
    }
}

fn filter_row(ui: &mut Ui, st: &mut St, clear: impl FnOnce() -> Action, out: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(t!("filter"));
        ui.text_edit_singleline(&mut st.mal_filter);
        if ui.button(t!("CLEAR ACTIVE MALFUNCTIONS")).clicked() {
            out.push(clear());
        }
    });
}

fn tokamak(ui: &mut Ui, s: &Site, st: &mut St, out: &mut Vec<Action>) {
    let p = st.pal;
    let e = &s.tok;
    super::widgets::header(ui, &p, "RELIABILITY");
    let mut m = e.rel.multiplier;
    ui.horizontal(|ui| {
        ui.label(t!("random failure rate multiplier"));
        let r = ui.add(egui::Slider::new(&mut m, 0.0..=100.0).logarithmic(true));
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            out.push(Action::Cmd(SiteCommand::Tok(Command::SetReliability(m))));
        }
    });
    if ui.button(t!("COMPLETE ALL OPEN WORK NOW")).clicked() {
        out.push(Action::Cmd(SiteCommand::Tok(Command::CompleteAllWork)));
    }
    super::widgets::header(ui, &p, "TOKAMAK MALFUNCTIONS");
    filter_row(ui, st, || Action::Cmd(SiteCommand::Tok(Command::ClearMalfunctions)), out);
    if !e.faults.is_empty() {
        ui.label(RichText::new(tf!("active: {}", e.faults.iter().map(|m| m.key()).collect::<Vec<_>>().join(", "))).color(style::HIGH));
    }
    let f = st.mal_filter.to_lowercase();
    egui::Grid::new("tmals").num_columns(3).striped(true).show(ui, |ui| {
        for m in Malfunction::ALL {
            if !f.is_empty() && !m.description().to_lowercase().contains(&f) && !m.category().to_lowercase().contains(&f) {
                continue;
            }
            ui.label(RichText::new(m.category()).font(style::mono(10.5)).color(p.ink2));
            ui.label(t!(m.description()));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(Action::Cmd(SiteCommand::Tok(Command::InjectMalfunction(m))));
            }
            ui.end_row();
        }
    });
}

fn collider(ui: &mut Ui, s: &Site, st: &mut St, out: &mut Vec<Action>) {
    let p = st.pal;
    super::widgets::header(ui, &p, "COLLIDER MALFUNCTIONS");
    filter_row(ui, st, || Action::Cmd(SiteCommand::Col(ColCommand::ClearMalfunctions)), out);
    if !s.col.faults.is_empty() {
        ui.label(RichText::new(tf!("active: {}", s.col.faults.iter().map(|m| m.key()).collect::<Vec<_>>().join(", "))).color(style::HIGH));
    }
    let f = st.mal_filter.to_lowercase();
    egui::Grid::new("cmals").num_columns(3).striped(true).show(ui, |ui| {
        for m in ColMalfunction::ALL {
            if !f.is_empty() && !m.description().to_lowercase().contains(&f) && !m.category().to_lowercase().contains(&f) {
                continue;
            }
            ui.label(RichText::new(m.category()).font(style::mono(10.5)).color(p.ink2));
            ui.label(t!(m.description()));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(Action::Cmd(SiteCommand::Col(ColCommand::Inject_(m))));
            }
            ui.end_row();
        }
    });
}

fn smr(ui: &mut Ui, s: &Site, st: &mut St, out: &mut Vec<Action>) {
    let p = st.pal;
    super::widgets::header(ui, &p, "SBR-1 MALFUNCTIONS");
    filter_row(ui, st, || Action::Cmd(SiteCommand::Smr(SmrCommand::ClearMalfunctions)), out);
    if !s.smr.faults.is_empty() {
        ui.label(RichText::new(tf!("active: {}", s.smr.faults.iter().map(|m| m.key()).collect::<Vec<_>>().join(", "))).color(style::HIGH));
    }
    ui.horizontal(|ui| {
        ui.label(tf!("fuel cycle {}: {:.0} EFPD", s.smr.fuel.cycle, s.smr.fuel.burnup));
        for d in [30.0, 100.0, 300.0] {
            if ui.button(tf!("+{d:.0} EFPD")).on_hover_text(t!("jump the fuel cycle (boron let down to stay critical)")).clicked() {
                out.push(Action::Cmd(SiteCommand::Smr(SmrCommand::AdvanceFuel(d))));
            }
        }
        if s.smr.fuel.outage.is_some() && ui.button(t!("COMPLETE OUTAGE STEP")).clicked() {
            out.push(Action::Cmd(SiteCommand::Smr(SmrCommand::OutageSkip)));
        }
    });
    let f = st.mal_filter.to_lowercase();
    egui::Grid::new("smals").num_columns(3).striped(true).show(ui, |ui| {
        for m in SmrMalfunction::ALL {
            if !f.is_empty() && !m.description().to_lowercase().contains(&f) && !m.category().to_lowercase().contains(&f) {
                continue;
            }
            ui.label(RichText::new(m.category()).font(style::mono(10.5)).color(p.ink2));
            ui.label(t!(m.description()));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(Action::Cmd(SiteCommand::Smr(SmrCommand::Inject(m))));
            }
            ui.end_row();
        }
    });
}

fn site(ui: &mut Ui, s: &Site, st: &mut St, out: &mut Vec<Action>) {
    let p = st.pal;
    super::widgets::header(ui, &p, "SITE");
    ui.horizontal(|ui| {
        if ui.button(t!("LOSS OF OFF-SITE POWER (whole site)")).clicked() {
            out.push(Action::Cmd(SiteCommand::SiteGridLoss));
        }
        if ui.button(t!("RESTORE OFF-SITE POWER")).clicked() {
            out.push(Action::Cmd(SiteCommand::SiteGridRestore));
        }
    });
    let (class, _) = s.emergency();
    ui.label(RichText::new(tf!("emergency classification: {class}   boundary dose {:.4} mSv", s.boundary_dose())).font(style::mono(11.5)));
    use toksim_core::site::UtilCommand as U;
    let cmd = |c: U| Action::Cmd(SiteCommand::Util(c));
    super::widgets::header(ui, &p, "SITE EVENTS");
    ui.horizontal_wrapped(|ui| {
        for ev in toksim_core::site::events::SiteEvent::menu() {
            if ui.button(t!(ev.label())).clicked() {
                out.push(cmd(U::Event(ev)));
            }
        }
    });
    super::widgets::header(ui, &p, "SITE UTILITY MALFUNCTIONS");
    if ui.button(t!("CLEAR SITE MALFUNCTIONS")).clicked() {
        out.push(cmd(U::ClearSiteFaults));
    }
    egui::Grid::new("umals").num_columns(2).striped(true).show(ui, |ui| {
        for f in toksim_core::site::cryo::CryoFault::ALL {
            ui.label(t!(f.label()));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(cmd(U::CryoFault(f)));
            }
            ui.end_row();
        }
        for f in toksim_core::site::tritium::TritFault::ALL {
            ui.label(t!(f.label()));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(cmd(U::TritFault(f)));
            }
            ui.end_row();
        }
        for f in toksim_core::site::isotopes::IsoFault::ALL {
            ui.label(t!(f.label()));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(cmd(U::IsoFault(f)));
            }
            ui.end_row();
        }
        for f in toksim_core::site::sns::SnsFault::ALL {
            ui.label(t!(f.label()));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(cmd(U::SnsFault(f)));
            }
            ui.end_row();
        }
        ui.label(t!("flywheel motor-generator trip (bearing vibration)"));
        if ui.small_button(t!("INSERT")).clicked() {
            out.push(cmd(U::FlywheelFail));
        }
        ui.end_row();
        for i in 0..4 {
            ui.label(tf!("cooling tower CT-{} gearbox failure", i + 1));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(cmd(U::TowerFail(i)));
            }
            ui.end_row();
        }
        for a in toksim_core::site::services::Area::ALL {
            ui.label(tf!("sump pumps failed: {}", t!(a.label())));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(cmd(U::PumpFail(a)));
            }
            ui.end_row();
        }
        for l in toksim_core::site::services::SiteFireLoc::ALL {
            ui.label(tf!("fire: {}", t!(l.label())));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(cmd(U::SiteFire(l)));
            }
            ui.end_row();
        }
        for i in [0usize, 3, 6, 9] {
            ui.label(tf!("fence monitor FM-{:02} failure", i + 1));
            if ui.small_button(t!("INSERT")).clicked() {
                out.push(cmd(U::MonitorFail(i)));
            }
            ui.end_row();
        }
    });
    super::widgets::header(ui, &p, "SCENARIOS");
    egui::Grid::new("iscen").num_columns(2).striped(true).show(ui, |ui| {
        for d in toksim_core::scenario::scenarios() {
            ui.label(tf!("{} {}", t!(d.kind.label()), t!(d.title)));
            if ui.small_button(t!("START")).clicked() {
                out.push(Action::Sim(SimControl::StartScenario(d.id.into())));
            }
            ui.end_row();
        }
    });
    if s.scenario.is_some() && ui.button(t!("END SCENARIO RUN")).clicked() {
        out.push(Action::Sim(SimControl::EndScenario));
    }
    super::widgets::header(ui, &p, "STATIONS");
    for pr in &st.roster {
        ui.label(
            RichText::new(tf!("{:5} {:14} {:16} {:8} {}", pr.desk.short(), pr.name, t!(pr.role.label()), pr.team, if pr.host { "host" } else { &pr.addr }))
                .font(style::mono(11.0)),
        );
    }
}
