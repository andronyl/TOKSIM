//! Workstation frame: top bar, command bar, key parameters and the bottom panel.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl TokApp {
    // ------------------------------------------------------------- top bar
    pub(super) fn top_bar(&mut self, ui: &mut Ui, s: &Site, rows: &[disp_site::AlarmRow]) {
        let p = self.st.pal;
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("TOKSIM")).strong().font(style::prop(14.0)));
            ui.label(RichText::new(t!("RESEARCH SITE")).font(style::prop(11.5)).color(p.ink2));
            ui.separator();
            for f in Fac::ALL {
                let unack = rows.iter().filter(|r| !r.acked && (f == Fac::Site || r.fac == f)).map(|r| r.prio).min();
                let mut text = RichText::new(t!(f.label())).font(style::prop(12.5));
                if self.st.fac() == f {
                    text = text.strong();
                }
                let resp = ui.selectable_label(self.st.fac() == f, text);
                if let Some(pr) = unack
                    && f != Fac::Site
                {
                    let r = resp.rect;
                    ui.painter().rect_filled(egui::Rect::from_min_size(r.right_top() + Vec2::new(1.0, 2.0), Vec2::splat(6.0)), 1.0, style::prio_color(pr));
                }
                if resp.clicked() {
                    self.st.disp = self.st.last[f.idx()];
                }
            }
            ui.separator();
            let (class, lvl) = s.emergency();
            if lvl > 0 {
                state_tag(
                    ui,
                    &p,
                    class,
                    if lvl >= 3 {
                        Lvl::Emerg
                    } else if lvl == 2 {
                        Lvl::High
                    } else {
                        Lvl::Med
                    },
                    170.0,
                );
            }
            ui.label(RichText::new(tf!("{} JST", crate::i18n::datetime(s.tok.plant_time))).font(style::mono(12.5)).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.st.local {
                    let mut role = self.st.op.role;
                    egui::ComboBox::from_id_salt("role").width(150.0).selected_text(tf!("{} ({})", t!(role.label()), self.st.op.name)).show_ui(ui, |ui| {
                        for r in Role::ALL {
                            ui.selectable_value(&mut role, r, t!(r.label()));
                        }
                    });
                    if role != self.st.op.role {
                        self.st.op.role = role;
                        self.link.update_identity(&self.st.op);
                    }
                } else {
                    ui.label(RichText::new(tf!("{} ({})", t!(self.st.op.role.label()), self.st.op.name)).font(style::mono(11.5)));
                }
                ui.label(RichText::new(self.st.op.desk.short()).color(p.ink2).font(style::prop(10.5)));
                if ui.button(t!("ACK ALL")).on_hover_text(t!("Shift+F9: acknowledge every alarm of the facility on display")).clicked() {
                    self.ack_all();
                }
                if ui.button(t!("SILENCE")).on_hover_text(t!("F9 - silences horns and bells without acknowledging")).clicked() {
                    self.silence();
                }
            });
        });
        // alarm banner (site-wide)
        let top = rows.iter().find(|r| !r.acked);
        let n = rows.len();
        let unack = rows.iter().filter(|r| !r.acked).count();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), egui::Sense::click());
        let painter = ui.painter_at(rect);
        if let Some(r) = top {
            let c = style::prio_color(r.prio);
            painter.rect_filled(rect, 0.0, c);
            let t = r.t.map_or_else(|| "--:--:--".into(), |t| s.tok.plant_clock(t).get(11..).unwrap_or("").to_string());
            painter.text(
                rect.left_center() + Vec2::new(6.0, 0.0),
                Align2::LEFT_CENTER,
                format!("{:5}  {:4}  {:13}  {}   [{t}]", t!(r.prio.label()), r.fac.short(), r.tag, t!(r.text)),
                style::mono(12.5),
                style::on_color(c),
            );
        } else {
            painter.rect_filled(rect, 0.0, p.surface);
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
            painter.text(rect.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, t!("NO UNACKNOWLEDGED ALARMS ON THE SITE"), style::mono(12.0), p.ink2);
        }
        painter.text(
            rect.right_center() - Vec2::new(6.0, 0.0),
            Align2::RIGHT_CENTER,
            format!("SITE ALARMS {n}  UNACK {unack}{}", if s.tok.alarms.flood || s.col.alarms.flood { "  FLOOD" } else { "" }),
            style::mono(11.5),
            if top.is_some() { style::on_color(style::prio_color(top.map_or(Priority::Low, |x| x.prio))) } else { p.ink2 },
        );
        if resp.clicked()
            && let Some(r) = top
        {
            self.st.disp = match r.fac {
                Fac::Tok => Disp::Alarms,
                Fac::Col => Disp::ColAlarms,
                Fac::Smr => Disp::SmrAnnunciator,
                Fac::Util => Disp::UtilAlarms,
                Fac::Rr => Disp::RrAlarms,
                Fac::Site => Disp::SiteOverview,
            };
        }
    }

    pub(super) fn ack_all(&mut self) {
        match self.st.fac() {
            Fac::Tok => self.st.cmd(Command::AckAll),
            Fac::Col => self.st.col(ColCommand::AckAll),
            Fac::Smr => self.st.smr(SmrCommand::AnnAck),
            Fac::Util => self.st.site(SiteCommand::Util(toksim_core::site::UtilCommand::AckAll)),
            Fac::Rr => self.st.site(SiteCommand::Rr(toksim_core::rr::RrCommand::AckAll)),
            Fac::Site => {
                self.st.cmd(Command::AckAll);
                self.st.col(ColCommand::AckAll);
                self.st.smr(SmrCommand::AnnAck);
                if matches!(self.st.op.desk, Desk::Supervisor | Desk::Instructor) {
                    self.st.site(SiteCommand::Util(toksim_core::site::UtilCommand::AckAll));
                }
            }
        }
    }

    pub(super) fn silence(&mut self) {
        if let Some(a) = self.audio.as_mut() {
            a.silence();
        }
        // the SMR bell is a relay on the annunciator: silence it there
        if matches!(self.st.op.desk, Desk::Smr | Desk::Supervisor | Desk::Instructor) {
            self.st.smr(SmrCommand::AnnSilence);
        }
    }

    pub(super) fn command_bar(&mut self, ui: &mut Ui, s: &Site) {
        let f = self.st.fac();
        ui.horizontal_wrapped(|ui| {
            match f {
                Fac::Tok => {
                    for (txt, c, key) in [
                        ("TF ENERGISE", Command::TfEnergise, ""),
                        ("TF DE-ENERGISE", Command::TfDeenergise, ""),
                        ("START PULSE", Command::StartPulse, "F5"),
                        ("SOFT STOP", Command::SoftStop, "F6"),
                        ("FAST SHUTDOWN", Command::FastShutdown, "F7"),
                        ("FIRE DMS", Command::DmsFire, "F8"),
                    ] {
                        let danger = matches!(c, Command::FastShutdown | Command::DmsFire);
                        let mut b = egui::Button::new(RichText::new(t!(txt)).font(style::prop(12.0)));
                        if danger {
                            b = b.stroke(Stroke::new(1.5, style::EMERG));
                        }
                        let r = ui.add(b);
                        let r = if key.is_empty() { r } else { r.on_hover_text(key) };
                        if r.clicked() {
                            self.st.cmd(c);
                        }
                    }
                    let mut auto = s.tok.auto_cycle;
                    if ui.checkbox(&mut auto, t!("auto pulse cycling")).changed() {
                        self.st.cmd(Command::SetAutoCycle(auto));
                    }
                    ui.separator();
                }
                Fac::Col => {
                    for (txt, c, danger) in [
                        ("INJECT", ColCommand::Inject, false),
                        ("RAMP", ColCommand::StartRamp, false),
                        ("STABLE BEAMS", ColCommand::DeclareStableBeams, false),
                        ("DUMP", ColCommand::Dump, true),
                    ] {
                        let mut b = egui::Button::new(RichText::new(t!(txt)).font(style::prop(12.0)));
                        if danger {
                            b = b.stroke(Stroke::new(1.5, style::EMERG));
                        }
                        if ui.add(b).clicked() {
                            self.st.col(c);
                        }
                    }
                    ui.label(RichText::new(t!(s.col.mode.label())).font(style::mono(12.0)).strong());
                    ui.separator();
                }
                Fac::Smr => {
                    if ui
                        .add(egui::Button::new(RichText::new(crate::i18n::t!("MANUAL SCRAM")).font(style::prop(12.0))).stroke(Stroke::new(1.5, style::EMERG)))
                        .clicked()
                    {
                        self.st.smr(SmrCommand::ManualScram);
                    }
                    for (txt, c) in [("ANN SILENCE", SmrCommand::AnnSilence), ("ANN ACK", SmrCommand::AnnAck), ("ANN RESET", SmrCommand::AnnReset)] {
                        if ui.button(RichText::new(t!(txt)).font(style::prop(12.0))).clicked() {
                            self.st.smr(c);
                        }
                    }
                    ui.separator();
                }
                Fac::Util => {
                    let e = &s.u.elec;
                    ui.label(
                        RichText::new(tf!("{:.2} Hz  load {:.0} MW  SBR-1 {:.1} MWe  import {:+.0} MW", e.f_filt, e.p_load, e.p_smr, e.p_import))
                            .font(style::mono(12.0))
                            .strong(),
                    );
                    ui.separator();
                }
                Fac::Rr => {
                    if ui
                        .add(egui::Button::new(RichText::new(crate::i18n::t!("SCRAM")).font(style::prop(12.0))).stroke(Stroke::new(1.5, style::EMERG)))
                        .clicked()
                    {
                        self.st.site(SiteCommand::Rr(toksim_core::rr::RrCommand::Scram));
                    }
                    ui.label(
                        RichText::new(crate::i18n::tf!("{}  {:.1} kW", crate::i18n::t!(s.rr.mode.label()), s.rr.indicated_kw()))
                            .font(style::mono(12.0))
                            .strong(),
                    );
                    ui.separator();
                }
                Fac::Site => {
                    if let Some(r) = &s.scenario
                        && let Some(d) = r.def()
                    {
                        let e = r.elapsed(s.t());
                        let lbl = if r.is_finished() {
                            let sc = r.score();
                            tf!("{}  {} / {}  GRADE {}", t!(d.title), sc.points, sc.max, sc.grade)
                        } else {
                            format!("{}  {:02}:{:02}", t!(d.title), (e / 60.0) as u32, (e % 60.0) as u32)
                        };
                        if ui.button(RichText::new(lbl).font(style::mono(12.0))).clicked() {
                            self.st.disp = Disp::Training;
                        }
                        ui.separator();
                    }
                }
            }
            for (g, ds) in Disp::groups(f) {
                ui.label(RichText::new(t!(g)).font(style::prop(9.5)).color(self.st.pal.ink2));
                for d in *ds {
                    if ui.selectable_label(self.st.disp == *d, RichText::new(t!(d.title())).font(style::prop(11.5))).clicked() {
                        self.st.disp = *d;
                    }
                }
            }
        });
    }

    // ------------------------------------------------------------- key parameters
    pub(super) fn key_params(&mut self, ui: &mut Ui, s: &Site) {
        let p = self.st.pal;
        let rows = match self.st.fac() {
            Fac::Tok | Fac::Site if self.st.fac() == Fac::Tok => tok_key_params(&s.tok),
            Fac::Col => {
                let v = &s.col.v;
                vec![
                    ("BEAM".into(), String::new(), "", Lvl::Normal),
                    ("Mode".into(), s.col.mode.label().into(), "", Lvl::Normal),
                    ("Energy".into(), format!("{:.0}", v.energy), "GeV", Lvl::Normal),
                    ("Beam 1 / 2".into(), format!("{:.2} / {:.2}", v.i_b1, v.i_b2), "e14 p", Lvl::Normal),
                    ("Stored energy".into(), format!("{:.0}", v.stored_mj), "MJ", Lvl::Normal),
                    ("beta*".into(), format!("{:.2}", v.beta_star), "m", Lvl::Normal),
                    ("Luminosity GPD-A".into(), format!("{:.2}", v.lumi[0]), "e34", Lvl::Normal),
                    ("Luminosity GPD-B".into(), format!("{:.2}", v.lumi[2]), "e34", Lvl::Normal),
                    ("Pile-up".into(), format!("{:.1}", v.pileup), "", Lvl::Normal),
                    ("Losses".into(), format!("{:.3}", v.loss), "x thr", grade(v.loss, 0.5 * v.blm_factor, v.blm_factor, false)),
                    ("Orbit RMS".into(), format!("{:.0}", v.orbit), "um", grade(v.orbit, 100.0, 300.0, false)),
                    ("PROTECTION".into(), String::new(), "", Lvl::Normal),
                    ("Beam permit".into(), if v.permit { "TRUE".into() } else { "FALSE".into() }, "", if v.permit { Lvl::Normal } else { Lvl::Med }),
                    ("Masked inputs".into(), format!("{}", v.masked), "", if v.masked > 0 { Lvl::Med } else { Lvl::Normal }),
                    ("BLM thresholds".into(), format!("x{:.2}", v.blm_factor), "", if v.blm_factor > 1.05 { Lvl::High } else { Lvl::Normal }),
                    ("Warmest sector".into(), format!("{:.2}", v.sector_temp_max), "K", grade(v.sector_temp_max, 2.0, 2.15, false)),
                    ("Sectors damaged".into(), format!("{}", v.sectors_damaged), "", if v.sectors_damaged > 0 { Lvl::Emerg } else { Lvl::Normal }),
                    ("Tunnel oxygen".into(), format!("{:.1}", v.o2_min), "%", grade(v.o2_min, 19.5, 18.0, true)),
                    ("RESEARCH".into(), String::new(), "", Lvl::Normal),
                    ("GPD-A recorded".into(), format!("{:.1}", v.recorded), "pb-1", Lvl::Normal),
                    ("H->gg significance".into(), format!("{:.1}", v.significance), "sigma", Lvl::Normal),
                    ("Supply".into(), format!("{:.0}", v.power_mw), "MW", if v.grid { Lvl::Normal } else { Lvl::Emerg }),
                ]
            }
            Fac::Smr => {
                let r = &s.smr;
                let v = &r.v;
                let all_ac_lost = !v.bus_1e[0] && !v.bus_1e[1];
                vec![
                    ("REACTOR".into(), String::new(), "", Lvl::Normal),
                    ("Mode switch".into(), r.mode.label().into(), "", Lvl::Normal),
                    ("State".into(), if r.tripped { "SCRAMMED".into() } else { "CRITICAL".into() }, "", if r.tripped { Lvl::Med } else { Lvl::Normal }),
                    ("APRM".into(), format!("{:.1}", v.aprm), "%", grade(v.aprm, 100.5, 118.0, false)),
                    ("Core flow".into(), format!("{:.0}", v.flow * 100.0), "%", Lvl::Normal),
                    ("MFLCPR".into(), format!("{:.3}", v.mflcpr), "", grade(v.mflcpr, 0.95, 1.0, false)),
                    (
                        "Stability".into(),
                        if v.stability >= 1.0 { "EXCLUSION REGION".into() } else { format!("{:.2}", v.stability) },
                        "",
                        grade(v.stability, 0.8, 1.0, false),
                    ),
                    ("RPV".into(), String::new(), "", Lvl::Normal),
                    ("Pressure".into(), format!("{:.2}", v.p), "MPa", grade(v.p, 7.3, 7.48, false)),
                    ("Level (fuel zone)".into(), format!("{:+.2}", v.level_fz), "m", grade(v.level_fz, 4.15, 2.9, true)),
                    ("Core exit TC".into(), format!("{:.0}", v.t_cet), "C", grade(v.t_cet, 350.0, 650.0, false)),
                    ("Generator".into(), format!("{:.1}", v.p_e), "MWe", Lvl::Normal),
                    ("SAFETY".into(), String::new(), "", Lvl::Normal),
                    ("ECCS".into(), if v.eccs_init { "INITIATED".into() } else { "-".into() }, "", if v.eccs_init { Lvl::High } else { Lvl::Normal }),
                    ("Drywell".into(), format!("{:.3}", v.p_dw), "MPa", grade(v.p_dw, 0.119, 0.42, false)),
                    ("Suppression pool".into(), format!("{:.1}", v.pool_t), "C", grade(v.pool_t, 35.0, 43.0, false)),
                    ("Core damage".into(), format!("{:.1}", v.core_damage * 100.0), "%", if v.core_damage > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
                    (
                        "Div I / II / battery".into(),
                        format!("{} / {} / {:.0} %", if v.bus_1e[0] { "ON" } else { "OFF" }, if v.bus_1e[1] { "ON" } else { "OFF" }, v.battery * 100.0),
                        "",
                        if all_ac_lost { Lvl::Emerg } else { Lvl::Normal },
                    ),
                    ("Boundary dose".into(), format!("{:.4}", v.dose_msv), "mSv", grade(v.dose_msv, 0.1, 1.0, false)),
                ]
            }
            Fac::Rr => rr::key_params(s),
            Fac::Util => {
                let u = &s.u;
                let e = &u.elec;
                let c = &u.cryo;
                vec![
                    ("ELECTRICAL".into(), String::new(), "", Lvl::Normal),
                    ("Frequency".into(), format!("{:.3}", e.f_filt), "Hz", if e.dead { Lvl::Emerg } else { grade((e.f_filt - 50.0).abs(), 0.2, 0.5, false) }),
                    (
                        "Mode".into(),
                        (if e.dead {
                            "DEAD BUS"
                        } else if e.island {
                            "ISLAND"
                        } else {
                            "GRID"
                        })
                        .into(),
                        "",
                        if e.dead {
                            Lvl::Emerg
                        } else if e.island {
                            Lvl::Med
                        } else {
                            Lvl::Normal
                        },
                    ),
                    ("Site load".into(), format!("{:.1}", e.p_load), "MW", Lvl::Normal),
                    ("SBR-1".into(), format!("{:.1}", e.p_smr), "MWe", Lvl::Normal),
                    ("Import".into(), format!("{:+.1}", e.p_import), "MW", Lvl::Normal),
                    (
                        "Flywheel".into(),
                        format!("{:.0} %", e.flywheel.energy / e.flywheel.e_max * 100.0),
                        "",
                        if e.flywheel.available() { Lvl::Normal } else { Lvl::Med },
                    ),
                    ("CRYOPLANT".into(), String::new(), "", Lvl::Normal),
                    ("Compressors".into(), format!("{} / 4", c.running()), "", grade(c.running() as f64, 2.5, 1.5, true)),
                    (
                        "Capacity / demand".into(),
                        format!("{:.0} / {:.0}", c.capacity, c.demand_col + c.demand_tok),
                        "kW",
                        if c.capacity + c.dewar_kw < c.demand_col + c.demand_tok { Lvl::High } else { Lvl::Normal },
                    ),
                    (
                        "Dewar".into(),
                        format!("{:.0}", c.dewar_l / toksim_core::site::cryo::DEWAR_MAX * 100.0),
                        "%",
                        grade(c.dewar_l / toksim_core::site::cryo::DEWAR_MAX, 0.2, 0.05, true),
                    ),
                    ("Hall oxygen".into(), format!("{:.1}", c.hall_o2), "%", grade(c.hall_o2, 19.5, 18.0, true)),
                    ("TRITIUM".into(), String::new(), "", Lvl::Normal),
                    ("Site inventory (beds)".into(), format!("{:.0}", u.trit.bed_total()), "g", Lvl::Normal),
                    ("MUF".into(), format!("{:+.2}", u.trit.muf_g), "g", grade(u.trit.muf_g.abs(), 5.0, 20.0, false)),
                    ("Facility air".into(), format!("{:.2}", u.trit.room_dac()), "DAC", grade(u.trit.room_dac(), 1.0, 10.0, false)),
                    ("SERVICES".into(), String::new(), "", Lvl::Normal),
                    ("Ambient".into(), format!("{:.1}", u.svc.weather.temp), "C", Lvl::Normal),
                    ("Cold water".into(), format!("{:.1}", u.svc.cw_temp), "C", grade(u.svc.cw_temp, 28.0, 36.0, false)),
                    ("Fires".into(), format!("{}", u.svc.active_fires()), "", if u.svc.active_fires() > 0 { Lvl::High } else { Lvl::Normal }),
                    ("ENVIRONMENT".into(), String::new(), "", Lvl::Normal),
                    (
                        "Wind".into(),
                        format!("{:.0} deg {:.1} m/s {}", u.env.met.dir, u.env.met.speed, toksim_core::site::env::STAB[u.env.met.stability]),
                        "",
                        Lvl::Normal,
                    ),
                    ("Fence-line max".into(), format!("{:.3}", u.env.max_gamma), "uSv/h", grade(u.env.max_gamma, 0.5, 1.0, false)),
                    ("Isotopes delivered".into(), format!("{:.0}", u.iso.delivered_gbq), "GBq", Lvl::Normal),
                ]
            }
            _ => {
                let (class, lvl) = s.emergency();
                let mut rows: Vec<(String, String, &str, Lvl)> = vec![
                    ("SITE".into(), String::new(), "", Lvl::Normal),
                    ("Emergency class".into(), class.into(), "", if lvl > 0 { Lvl::High } else { Lvl::Normal }),
                    ("Boundary dose".into(), format!("{:.4}", s.boundary_dose()), "mSv", grade(s.boundary_dose(), 0.1, 1.0, false)),
                    (
                        "154 kV grid".into(),
                        if s.tok.elec.offsite() { "CONNECTED".into() } else { "LOST".into() },
                        "",
                        if s.tok.elec.offsite() { Lvl::Normal } else { Lvl::Emerg },
                    ),
                    ("TOKAMAK".into(), String::new(), "", Lvl::Normal),
                    ("Phase".into(), s.tok.phase.label().into(), "", Lvl::Normal),
                    ("Fusion power".into(), format!("{:.0}", s.tok.v.p_fus), "MW", Lvl::Normal),
                    ("COLLIDER".into(), String::new(), "", Lvl::Normal),
                    ("Mode".into(), s.col.mode.label().into(), "", Lvl::Normal),
                    ("Luminosity".into(), format!("{:.2}", s.col.v.lumi[0]), "e34", Lvl::Normal),
                    ("SBR-1".into(), String::new(), "", Lvl::Normal),
                    ("Power".into(), format!("{:.1}", s.smr.v.n * 100.0), "%", Lvl::Normal),
                    ("Generator".into(), format!("{:.1}", s.smr.v.p_e), "MWe", Lvl::Normal),
                    ("UTILITIES".into(), String::new(), "", Lvl::Normal),
                    ("Site frequency".into(), format!("{:.2}", s.u.elec.f_filt), "Hz", grade((s.u.elec.f_filt - 50.0).abs(), 0.2, 0.5, false)),
                    ("Cryoplant".into(), format!("{:.0} / {:.0}", s.u.cryo.capacity, s.u.cryo.demand_col + s.u.cryo.demand_tok), "kW", Lvl::Normal),
                    ("Fence-line max".into(), format!("{:.3}", s.u.env.max_gamma), "uSv/h", grade(s.u.env.max_gamma, 0.5, 1.0, false)),
                ];
                rows.push(("STATIONS".into(), String::new(), "", Lvl::Normal));
                for pr in &self.st.roster {
                    let team = if pr.team.is_empty() { String::new() } else { format!(" [{}]", pr.team) };
                    rows.push((format!("{} {}{}", pr.desk.short(), pr.name, team), pr.role.label().into(), "", Lvl::Normal));
                }
                rows
            }
        };
        egui::ScrollArea::vertical().id_salt("kp").show(ui, |ui| {
            widgets::kv_table(ui, &p, "keyparams", &rows);
        });
    }

    // ------------------------------------------------------------- bottom dock
    pub(super) fn bottom(&mut self, ui: &mut Ui, s: &Site, rows: &[disp_site::AlarmRow]) {
        let p = self.st.pal;
        ui.horizontal(|ui| {
            let new_chat = s.comms.chat.back().is_some_and(|m| m.from != self.st.op.name && s.t() - m.t < 30.0);
            for (i, t) in ["SITE ALARM SUMMARY", "EVENT LOG", "SEQUENCE OF EVENTS", if new_chat { "INTERCOM *" } else { "INTERCOM" }].iter().enumerate() {
                if ui.selectable_label(self.st.bottom_tab == i, t!(t)).clicked() {
                    self.st.bottom_tab = i;
                }
            }
            if self.st.bottom_tab == 1 {
                ui.separator();
                for (i, t) in ["ALL", "WARN+", "ALARM"].iter().enumerate() {
                    if ui.selectable_label(self.st.log_filter == i, t!(t)).clicked() {
                        self.st.log_filter = i;
                    }
                }
            }
        });
        let fac = self.st.fac();
        type Clock<'a> = Box<dyn Fn(f64) -> String + 'a>;
        let (log, info_soe, clock): (&toksim_core::control::eventlog::EventLog, &Vec<toksim_core::engine::info::SoeEntry>, Clock) = match fac {
            Fac::Col => (&s.col.log, &s.col.info.soe, Box::new(|t| s.col.clock(t))),
            Fac::Smr => (&s.smr.log, &s.smr.info.soe, Box::new(|t| s.smr.clock(t))),
            Fac::Util => (&s.u.log, &s.tok.info.soe, Box::new(|t| s.tok.plant_clock(t))),
            _ => (&s.tok.log, &s.tok.info.soe, Box::new(|t| s.tok.plant_clock(t))),
        };
        match self.st.bottom_tab {
            0 => disp_site::alarm_table(ui, s, &mut self.st, rows),
            1 => {
                egui::ScrollArea::vertical().id_salt("evlog").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    let min = [toksim_core::Severity::Info, toksim_core::Severity::Warn, toksim_core::Severity::Alarm][self.st.log_filter];
                    let entries: Vec<_> = log.entries.iter().filter(|l| l.severity >= min).collect();
                    let start = entries.len().saturating_sub(400);
                    for l in &entries[start..] {
                        let c = match l.severity {
                            toksim_core::Severity::Alarm => style::HIGH,
                            toksim_core::Severity::Warn => p.ink,
                            toksim_core::Severity::Info => p.ink2,
                        };
                        ui.label(
                            RichText::new(tf!(
                                "{}  {:4} {:5}  {:12} {}",
                                clock(l.t).get(11..).unwrap_or(""),
                                fac.short(),
                                t!(l.severity.label()),
                                l.source,
                                t!(l.text)
                            ))
                            .font(style::mono(11.5))
                            .color(c),
                        );
                    }
                });
            }
            2 => {
                egui::ScrollArea::vertical().id_salt("soe").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    for e in info_soe.iter().rev().take(200).collect::<Vec<_>>().into_iter().rev() {
                        let txt = format!(
                            "{}.{:03}  {}{:10} {}",
                            clock(e.t),
                            ((e.t.fract()) * 1000.0) as u32,
                            if e.first_out { "FIRST OUT  " } else { "           " },
                            e.tag,
                            e.text
                        );
                        ui.label(RichText::new(t!(txt)).font(style::mono(11.5)).color(if e.first_out { style::HIGH } else { p.ink }));
                    }
                });
            }
            _ => {
                let h = ui.available_height() - 28.0;
                egui::ScrollArea::vertical().id_salt("chatdock").max_height(h).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    for m in s.comms.chat.iter().rev().take(60).collect::<Vec<_>>().into_iter().rev() {
                        if m.to.is_some() && m.to != Some(self.st.op.desk) && m.from != self.st.op.name && self.st.op.desk != Desk::Supervisor {
                            continue;
                        }
                        if let Some(team) = &m.team
                            && *team != self.st.op.team
                            && m.from != self.st.op.name
                        {
                            continue;
                        }
                        let to = m.to.map(|d| format!(" -> {}", d.short())).unwrap_or_default();
                        ui.label(
                            RichText::new(tf!("{}  {:5} {:10}{}: {}", s.tok.plant_clock(m.t).get(11..).unwrap_or(""), m.desk.short(), m.from, to, t!(m.text)))
                                .font(style::mono(11.5)),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.st.chat_text)
                            .desired_width(ui.available_width() - 70.0)
                            .hint_text(t!("intercom message to all desks")),
                    );
                    if (ui.button(t!("SEND")).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))) && !self.st.chat_text.trim().is_empty()
                    {
                        let text = std::mem::take(&mut self.st.chat_text);
                        self.st.site(SiteCommand::Chat { to: None, text, team: None });
                    }
                });
            }
        }
    }
}
