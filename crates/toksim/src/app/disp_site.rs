//! Site displays: site overview (all facilities, the switchyard, radiation and
//! emergency classification), the site-wide alarm summary and the intercom.
use eframe::egui::{self, Align2, RichText, Ui, Vec2};
use toksim_core::collider::ColCommand;
use toksim_core::control::alarms::Priority;
use toksim_core::engine::Command;
use toksim_core::site::{Desk, Site, SiteCommand};
use toksim_core::smr::SmrCommand;
use toksim_core::smr::annunciator::{WinKind, WinState, windows};

use super::mimic::Canvas;
use super::style;
use super::widgets::{self, Lvl, grade, state_tag};
use super::{Disp, Fac, St};
#[allow(unused_imports)]
use crate::i18n::{t, tf};

pub struct AlarmRow {
    pub fac: Fac,
    pub tag: String,
    pub prio: Priority,
    pub text: String,
    pub state: &'static str,
    pub active: bool,
    pub acked: bool,
    pub t: Option<f64>,
    pub ack: SiteCommand,
}

/// Every alarm on the site.  The SMR's hard-wired annunciator has no
/// priorities or time stamps: its windows are re-transmitted with a crude
/// priority (red lens = HIGH, white lens = MED).
pub fn site_alarms(s: &Site) -> Vec<AlarmRow> {
    let mut v = Vec::new();
    for (d, a) in s.tok.alarms.sorted() {
        v.push(AlarmRow {
            fac: Fac::Tok,
            tag: d.tag.into(),
            prio: d.priority,
            text: d.text.into(),
            state: a.state().label(),
            active: a.active,
            acked: a.acked || a.shelved,
            t: Some(a.t_raised),
            ack: SiteCommand::Tok(Command::AckAlarm(d.tag.into())),
        });
    }
    for (d, a) in s.col.alarms.sorted() {
        v.push(AlarmRow {
            fac: Fac::Col,
            tag: d.tag.into(),
            prio: d.priority,
            text: d.text.into(),
            state: a.state().label(),
            active: a.active,
            acked: a.acked || a.shelved,
            t: Some(a.t_raised),
            ack: SiteCommand::Col(ColCommand::AckAlarm(d.tag.into())),
        });
    }
    for (d, a) in s.rr.alarms.sorted() {
        v.push(AlarmRow {
            fac: Fac::Rr,
            tag: d.tag.into(),
            prio: d.priority,
            text: d.text.into(),
            state: a.state().label(),
            active: a.active,
            acked: a.acked || a.shelved,
            t: Some(a.t_raised),
            ack: SiteCommand::Rr(toksim_core::rr::RrCommand::AckAlarm(d.tag.into())),
        });
    }
    for (d, a) in s.u.alarms.sorted() {
        v.push(AlarmRow {
            fac: Fac::Util,
            tag: d.tag.into(),
            prio: d.priority,
            text: d.text.into(),
            state: a.state().label(),
            active: a.active,
            acked: a.acked || a.shelved,
            t: Some(a.t_raised),
            ack: SiteCommand::Util(toksim_core::site::UtilCommand::AckAlarm(d.tag.into())),
        });
    }
    let ws = windows();
    for (i, st) in s.smr.ann.state.iter().enumerate() {
        if *st == WinState::Normal || i >= ws.len() {
            continue;
        }
        let w = &ws[i];
        v.push(AlarmRow {
            fac: Fac::Smr,
            tag: format!("ANN {}", w.id),
            prio: match w.kind {
                WinKind::Status => Priority::Low,
                WinKind::Minor => Priority::Medium,
                _ => Priority::High,
            },
            text: w.text.replace('|', " "),
            state: match st {
                WinState::Alert => "ALERT",
                WinState::Ack => "LIT",
                WinState::Ringback => "RINGBACK",
                WinState::Normal => "",
            },
            active: *st != WinState::Ringback,
            acked: *st != WinState::Alert,
            t: None,
            ack: SiteCommand::Smr(SmrCommand::AnnAck),
        });
    }
    v.sort_by(|a, b| {
        a.acked.cmp(&b.acked).then(a.prio.cmp(&b.prio)).then(b.t.unwrap_or(0.0).partial_cmp(&a.t.unwrap_or(0.0)).unwrap_or(std::cmp::Ordering::Equal))
    });
    v
}

fn prio_lvl(p: Priority) -> Lvl {
    match p {
        Priority::Emergency => Lvl::Emerg,
        Priority::High => Lvl::High,
        Priority::Medium => Lvl::Med,
        Priority::Low => Lvl::Low,
    }
}

/// Site alarm summary (bottom dock).
pub fn alarm_table(ui: &mut Ui, s: &Site, st: &mut St, rows: &[AlarmRow]) {
    let p = st.pal;
    egui::ScrollArea::vertical().id_salt("sitealarms").auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("sitealgrid").num_columns(7).striped(true).spacing([8.0, 2.0]).show(ui, |ui| {
            for h in ["Prio", "Facility", "Time", "Tag", "Description", "State", ""] {
                ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(10.5)));
            }
            ui.end_row();
            for r in rows.iter().take(300) {
                let lvl = if r.acked { Lvl::Normal } else { prio_lvl(r.prio) };
                let blink = lvl != Lvl::Normal && (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0;
                state_tag(ui, &p, r.prio.label(), if blink || !r.active { lvl } else { Lvl::Normal }, 52.0);
                ui.label(RichText::new(r.fac.short()).font(style::mono(11.0)).color(p.ink2));
                let t = match r.t {
                    Some(t) => s.tok.plant_clock(t).get(11..).unwrap_or("").to_string(),
                    None => "--:--:--".into(),
                };
                ui.label(RichText::new(t!(t)).font(style::mono(11.0)));
                if ui.link(RichText::new(&r.tag).font(style::mono(11.5))).clicked() {
                    st.goto(match r.fac {
                        Fac::Tok => Disp::Alarms,
                        Fac::Col => Disp::ColAlarms,
                        Fac::Smr => Disp::SmrAnnunciator,
                        Fac::Util => Disp::UtilAlarms,
                        Fac::Rr => Disp::RrAlarms,
                        Fac::Site => Disp::SiteOverview,
                    });
                    if r.fac == Fac::Tok {
                        st.selected_alarm = Some(r.tag.clone());
                    }
                }
                ui.label(RichText::new(t!(r.text)).font(style::prop(11.5)));
                ui.label(RichText::new(r.state).font(style::mono(10.5)).color(if r.active { p.ink } else { p.ink2 }));
                if !r.acked && ui.small_button(t!("ACK")).clicked() {
                    st.site(r.ack.clone());
                }
                ui.end_row();
            }
        });
        if rows.is_empty() {
            ui.label(RichText::new(t!("No alarms on the site.")).color(p.ink2));
        }
    });
}

/// Level 0: the whole site.
pub fn overview(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let (class, lvl) = s.emergency();
    ui.horizontal(|ui| {
        state_tag(
            ui,
            &p,
            class,
            match lvl {
                0 => Lvl::Normal,
                1 => Lvl::Med,
                2 => Lvl::High,
                _ => Lvl::Emerg,
            },
            220.0,
        );
        ui.label(RichText::new(tf!("site boundary dose {:.4} mSv", s.boundary_dose())).font(style::mono(12.0)));
        ui.separator();
        let e = &s.u.elec;
        let (txt, l) = if e.dead {
            ("SITE BUS DEAD", Lvl::Emerg)
        } else if e.island {
            ("ISLANDED ON SBR-1", Lvl::High)
        } else if e.grid_avail {
            ("154 kV GRID CONNECTED", Lvl::Normal)
        } else {
            ("154 kV GRID LOST", Lvl::Emerg)
        };
        state_tag(ui, &p, txt, l, 190.0);
        ui.label(
            RichText::new(tf!("{:.2} Hz   site load {:.0} MW   SBR-1 {:.1} MWe   import {:+.0} MW", e.f_filt, e.p_load, e.p_smr, e.p_import))
                .font(style::mono(12.0)),
        );
    });
    ui.add_space(4.0);
    let h = (ui.available_height() - 8.0).max(460.0);
    let mut c = Canvas::with_height(ui, &p, Vec2::new(ui.available_width(), h), 620.0);
    let tok = &s.tok;
    let col = &s.col;
    let smr = &s.smr;
    let tv = &tok.v;
    let cv = &col.v;
    let sv = &smr.v;
    let (_, tu, _) = tok.alarms.counts();
    let (_, cu, _) = col.alarms.counts();
    let (sl, su) = smr.ann.count();
    // switchyard
    let grid = !s.u.elec.dead;
    c.text(80.0, 30.0, "33 kV SITE BUS", 12.0, p.ink, Align2::LEFT_BOTTOM);
    c.pipe(&[(80.0, 40.0), (920.0, 40.0)], grid);
    c.pipe(&[(920.0, 10.0), (920.0, 40.0)], grid);
    let g400 = s.u.elec.connected();
    c.text(
        912.0,
        12.0,
        if g400 {
            "154 kV GRID"
        } else if s.u.elec.island {
            "ISLAND (SBR-1)"
        } else {
            "GRID LOST"
        },
        10.0,
        if g400 { p.ink2 } else { style::EMERG },
        Align2::RIGHT_TOP,
    );
    let load_tok = s.u.elec.feeder(toksim_core::site::elec::FeederId::TokAux).load + s.u.elec.feeder(toksim_core::site::elec::FeederId::TokPulse).load;
    let load_col = s.u.elec.feeder(toksim_core::site::elec::FeederId::ColMagnets).load + s.u.elec.feeder(toksim_core::site::elec::FeederId::ColExp).load;
    let gen_smr = smr.p_e;
    for (x, lab, val, on) in [
        (180.0, "LSC-1 TOKAMAK", format!("load {load_tok:.0} MWe"), tv.class4),
        (500.0, "HCR-18 COLLIDER", format!("load {load_col:.0} MW"), cv.grid),
        (820.0, "SBR-1", format!("gen {gen_smr:.1} MWe"), sv.gen_online),
    ] {
        c.pipe(&[(x, 40.0), (x, 78.0)], on);
        c.breaker(x, 86.0, on, "");
        c.text(x + 10.0, 58.0, lab, 9.5, p.ink2, Align2::LEFT_CENTER);
        c.text(x + 10.0, 72.0, &val, 10.0, p.ink2, Align2::LEFT_CENTER);
    }
    // facility blocks
    let g = |x: f64, w: f64, t: f64, low: bool| grade(x, w, t, low);
    c.block(
        40.0,
        110.0,
        280.0,
        260.0,
        "LSC-1 TOKAMAK",
        &[
            (format!("mode   {}", tok.op_mode().label()), Lvl::Normal),
            (format!("phase  {}", tok.phase.label()), if tok.phase == toksim_core::engine::Phase::PostDisruption { Lvl::High } else { Lvl::Normal }),
            (format!("Ip     {:6.2} MA", tv.ip), Lvl::Normal),
            (format!("Pfus   {:6.0} MW", tv.p_fus), Lvl::Normal),
            (format!("Q      {:6.2}", tv.q_plasma), Lvl::Normal),
            (format!("Pnet   {:6.0} MWe", tv.p_net), Lvl::Normal),
            (format!("vault  {:6.2} DAC", tv.vault_dac), g(tv.vault_dac, 1.0, 10.0, false)),
            (format!("stack  {:8.4} g", tv.stack_release), g(tv.stack_release, 0.01, 0.1, false)),
            (format!("alarms unack {tu}"), if tu > 0 { Lvl::Med } else { Lvl::Normal }),
        ],
        Some(Disp::Overview),
    );
    c.block(
        360.0,
        110.0,
        280.0,
        260.0,
        "HCR-18 COLLIDER",
        &[
            (format!("mode   {}", col.mode.label()), Lvl::Normal),
            (format!("energy {:5.2} TeV", cv.energy / 1000.0), Lvl::Normal),
            (format!("beams  {:5.2} / {:5.2} e14", cv.i_b1, cv.i_b2), Lvl::Normal),
            (format!("stored {:5.0} MJ", cv.stored_mj), Lvl::Normal),
            (format!("lumi   {:5.2} e34", cv.lumi[0]), Lvl::Normal),
            (format!("sectors damaged {}", cv.sectors_damaged), if cv.sectors_damaged > 0 { Lvl::Emerg } else { Lvl::Normal }),
            (format!("tunnel O2 {:5.1} %", cv.o2_min), g(cv.o2_min, 19.5, 18.0, true)),
            (format!("permit {}", if cv.permit { "TRUE" } else { "FALSE" }), Lvl::Normal),
            (format!("alarms unack {cu}"), if cu > 0 { Lvl::Med } else { Lvl::Normal }),
        ],
        Some(Disp::ColOverview),
    );
    c.block(
        680.0,
        110.0,
        280.0,
        260.0,
        "SBR-1 (BWR)",
        &[
            (format!("reactor {}", if smr.tripped { "SCRAMMED" } else { "CRITICAL" }), if smr.tripped { Lvl::Med } else { Lvl::Normal }),
            (format!("APRM   {:6.1} %", sv.aprm), Lvl::Normal),
            (format!("gen    {:6.1} MWe", sv.p_e), Lvl::Normal),
            (format!("RPV    {:5.2} MPa {:+5.2} m", sv.p, sv.level_fz), g(sv.p, 7.3, 7.48, false)),
            (format!("mode   {}", sv.mode.map_or("-", toksim_core::smr::ModeSwitch::label)), Lvl::Normal),
            (format!("ECCS   {}", if sv.eccs_init { "INITIATED" } else { "-" }), if sv.eccs_init { Lvl::High } else { Lvl::Normal }),
            (format!("core damage {:4.1} %", sv.core_damage * 100.0), if sv.core_damage > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
            (format!("drywell {:5.3} MPa", sv.p_dw), g(sv.p_dw, 0.115, 0.42, false)),
            (format!("annunc lit {sl}  alert {su}"), if su > 0 { Lvl::Med } else { Lvl::Normal }),
        ],
        Some(Disp::SmrOverview),
    );
    // radiation and emergency
    c.block(
        40.0,
        400.0,
        300.0,
        200.0,
        "RADIATION / SITE BOUNDARY",
        &[
            (format!("LSC off-site     {:8.5} mSv", tv.offsite_dose), g(tv.offsite_dose, 0.1, 1.0, false)),
            (format!("SMR boundary     {:8.5} mSv", sv.dose_msv), g(sv.dose_msv, 0.1, 1.0, false)),
            (format!("fence max {:6.3} uSv/h", s.u.env.max_gamma), g(s.u.env.max_gamma, 0.5, 1.0, false)),
            (
                format!("SMR INES estimate {}", sv.ines),
                if sv.ines >= 4 {
                    Lvl::Emerg
                } else if sv.ines >= 2 {
                    Lvl::Med
                } else {
                    Lvl::Normal
                },
            ),
            (format!("HCR person dose {:7.3} mSv", cv.person_dose), g(cv.person_dose, 1.0, 20.0, false)),
            (
                format!("class {class}"),
                match lvl {
                    0 => Lvl::Normal,
                    1 => Lvl::Med,
                    2 => Lvl::High,
                    _ => Lvl::Emerg,
                },
            ),
        ],
        None,
    );
    let roster = &st.roster;
    let mut lines: Vec<(String, Lvl)> = roster.iter().map(|pr| (format!("{:4} {:10} {}", pr.desk.short(), pr.name, pr.team), Lvl::Normal)).collect();
    if lines.is_empty() {
        lines.push((format!("single station ({})", st.op.desk.label()), Lvl::Normal));
    }
    let u = &s.u;
    let cry = &u.cryo;
    c.block(
        360.0,
        400.0,
        300.0,
        200.0,
        "SITE UTILITIES",
        &[
            (
                format!("cryo {}/4  {:.0}/{:.0} kW", cry.running(), cry.capacity, cry.demand_col + cry.demand_tok),
                if cry.capacity + cry.dewar_kw < cry.demand_col + cry.demand_tok { Lvl::High } else { Lvl::Normal },
            ),
            (
                format!("flywheel MG {}", if u.elec.flywheel.available() { "available" } else { "UNAVAILABLE" }),
                if u.elec.flywheel.available() { Lvl::Normal } else { Lvl::Med },
            ),
            (format!("tritium MUF {:+.2} g  air {:.1} DAC", u.trit.muf_g, u.trit.room_dac()), g(u.trit.room_dac(), 1.0, 10.0, false)),
            (format!("cold water {:.1} C  amb {:.1} C", u.svc.cw_temp, u.svc.weather.temp), g(u.svc.cw_temp, 28.0, 36.0, false)),
            (format!("fires {}  floods {:.2} m", u.svc.active_fires(), u.v.flood_max), if u.svc.active_fires() > 0 { Lvl::High } else { Lvl::Normal }),
            (format!("isotopes {:.0} GBq delivered", u.iso.delivered_gbq), Lvl::Normal),
            (format!("site alarms {}", u.alarms.alarms.len()), if u.alarms.alarms.is_empty() { Lvl::Normal } else { Lvl::Low }),
        ],
        Some(Disp::UtilElectrical),
    );
    c.block(680.0, 400.0, 280.0, 200.0, "CONTROL CENTRE STATIONS", &lines, Some(Disp::Comms));
    c.finish(st);
}

/// Intercom, site PA and stations.
pub fn comms(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    ui.columns(2, |cols| {
        let (a, b) = cols.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "INTERCOM");
        let h = (a.available_height() - 90.0).max(200.0);
        egui::ScrollArea::vertical().id_salt("chat").max_height(h).stick_to_bottom(true).auto_shrink([false, false]).show(a, |ui| {
            for m in &s.comms.chat {
                let mine = m.from == st.op.name;
                let for_me = m.to.is_none() || m.to == Some(st.op.desk) || mine || st.op.desk == Desk::Supervisor;
                let team_ok = m.team.as_ref().is_none_or(|t| *t == st.op.team) || mine;
                if !for_me || !team_ok {
                    continue;
                }
                let to = match (&m.to, &m.team) {
                    (_, Some(t)) => format!(" -> team {t}"),
                    (Some(d), None) => format!(" -> {}", d.short()),
                    _ => String::new(),
                };
                ui.label(
                    RichText::new(tf!("{}  {:5} {:10}{}: {}", s.tok.plant_clock(m.t).get(11..).unwrap_or(""), m.desk.short(), m.from, to, t!(m.text)))
                        .font(style::mono(11.5))
                        .color(if m.from == "SYSTEM" { p.ink2 } else { p.ink }),
                );
            }
        });
        a.horizontal(|ui| {
            let sel = match (&st.chat_team, st.chat_to) {
                (Some(_), _) => "MY TEAM".to_string(),
                (None, Some(d)) => d.label().to_string(),
                _ => "ALL DESKS".to_string(),
            };
            egui::ComboBox::from_id_salt("chatto").width(130.0).selected_text(sel).show_ui(ui, |ui| {
                if ui.selectable_label(st.chat_to.is_none() && st.chat_team.is_none(), t!("ALL DESKS")).clicked() {
                    st.chat_to = None;
                    st.chat_team = None;
                }
                if !st.op.team.is_empty() && ui.selectable_label(st.chat_team.is_some(), tf!("MY TEAM ({})", st.op.team)).clicked() {
                    st.chat_to = None;
                    st.chat_team = Some(st.op.team.clone());
                }
                for d in Desk::ALL {
                    if ui.selectable_label(st.chat_to == Some(d) && st.chat_team.is_none(), t!(d.label())).clicked() {
                        st.chat_to = Some(d);
                        st.chat_team = None;
                    }
                }
            });
            let r = ui.add(egui::TextEdit::singleline(&mut st.chat_text).desired_width(ui.available_width() - 60.0).hint_text(t!("message")));
            let send = ui.button(t!("SEND")).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if send && !st.chat_text.trim().is_empty() {
                let text = std::mem::take(&mut st.chat_text);
                st.site(SiteCommand::Chat { to: st.chat_to, text, team: st.chat_team.clone() });
                r.request_focus();
            }
        });
        widgets::header(a, &p, "SITE PA ANNOUNCEMENT (shift supervisor)");
        a.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.pa_text).desired_width(ui.available_width() - 90.0).hint_text(t!("Attention all personnel ...")));
            if ui.button(t!("ANNOUNCE")).clicked() && !st.pa_text.trim().is_empty() {
                let text = std::mem::take(&mut st.pa_text);
                st.site(SiteCommand::Announce(text));
            }
        });

        widgets::header(b, &p, "STATIONS");
        b.label(RichText::new(&st.link_status).font(style::mono(11.5)));
        egui::Grid::new("roster").num_columns(4).striped(true).show(b, |ui| {
            for h in ["Desk", "Name", "Role", "From"] {
                ui.label(RichText::new(t!(h)).color(p.ink2));
            }
            ui.end_row();
            for pr in &st.roster {
                ui.label(RichText::new(t!(pr.desk.label())).font(style::mono(11.0)));
                ui.label(&pr.name);
                ui.label(t!(pr.role.label()));
                ui.label(RichText::new(if pr.host { "host".into() } else { pr.addr.clone() }).font(style::mono(10.5)).color(p.ink2));
                ui.end_row();
            }
        });
        if st.roster.is_empty() {
            b.label(RichText::new(t!("This station runs the site alone. Host the site to let other stations join.")).color(p.ink2));
        }
        widgets::header(b, &p, "THIS STATION");
        b.horizontal(|ui| {
            ui.label(t!("name"));
            ui.add(egui::TextEdit::singleline(&mut st.op.name).desired_width(120.0));
        });
        b.horizontal(|ui| {
            ui.label(t!("desk"));
            if !st.local {
                ui.label(RichText::new(t!(st.op.desk.label())).font(style::mono(12.0)));
                ui.label(RichText::new(t!("(set when joining: toksim join ... --desk)")).color(p.ink2));
                return;
            }
            egui::ComboBox::from_id_salt("mydesk").selected_text(t!(st.op.desk.label())).show_ui(ui, |ui| {
                for d in Desk::ALL {
                    ui.selectable_value(&mut st.op.desk, d, t!(d.label()));
                }
            });
        });
        if st.local {
            widgets::header(b, &p, "HOST THIS SITE");
            b.horizontal(|ui| {
                ui.label(t!("port"));
                ui.add(egui::DragValue::new(&mut st.host_port).range(1024..=65535));
                ui.label(t!("password"));
                ui.add(egui::TextEdit::singleline(&mut st.host_password).password(true).desired_width(110.0));
            });
            b.horizontal(|ui| {
                if !st.hosting {
                    if ui.button(t!("START HOSTING")).clicked() {
                        st.host_request = Some(true);
                    }
                } else if ui.button(t!("STOP HOSTING")).clicked() {
                    st.host_request = Some(false);
                }
            });
            b.label(
                RichText::new(
                    t!("Other stations: toksim join <this-machine>[:port] --desk smr --name alice. On NixOS open the port in the firewall (networking.firewall.allowedTCPPorts)."),
                )
                .color(p.ink2),
            );
        }
    });
}
