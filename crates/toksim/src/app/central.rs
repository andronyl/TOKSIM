//! Hotkeys, the command confirmation window and the central display area.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl TokApp {
    pub(super) fn hotkeys(&mut self, ctx: &egui::Context) {
        let mut silence = false;
        let mut ack = false;
        let fac = self.st.fac();
        ctx.input(|i| {
            if fac == Fac::Tok {
                if i.key_pressed(Key::F5) {
                    self.st.cmd(Command::StartPulse);
                }
                if i.key_pressed(Key::F6) {
                    self.st.cmd(Command::SoftStop);
                }
                if i.key_pressed(Key::F7) {
                    self.st.cmd(Command::FastShutdown);
                }
                if i.key_pressed(Key::F8) {
                    self.st.cmd(Command::DmsFire);
                }
            }
            if i.key_pressed(Key::F1) {
                self.st.help = if self.st.help.is_some() { None } else { Some(self.st.disp) };
            }
            if i.modifiers.ctrl && i.key_pressed(Key::F7) {
                self.st.disp = self.st.last[Fac::Rr.idx()];
            }
            if i.key_pressed(Key::F9) {
                if i.modifiers.shift {
                    ack = true;
                } else {
                    silence = true;
                }
            }
            if i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(Key::I) {
                self.st.instructor_open = !self.st.instructor_open;
            }
            for (k, f) in [(Key::F2, Fac::Site), (Key::F3, Fac::Tok), (Key::F4, Fac::Col)] {
                if i.modifiers.ctrl && i.key_pressed(k) {
                    self.st.disp = self.st.last[f.idx()];
                }
            }
            if i.modifiers.ctrl && i.key_pressed(Key::F5) {
                self.st.disp = self.st.last[Fac::Smr.idx()];
            }
            if i.modifiers.ctrl && i.key_pressed(Key::F6) {
                self.st.disp = self.st.last[Fac::Util.idx()];
            }
        });
        if silence {
            self.silence();
        }
        if ack {
            self.ack_all();
        }
    }

    pub(super) fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(c) = self.st.confirm.clone() else { return };
        let mut close = false;
        let mut run = false;
        egui::Window::new(t!("COMMAND CONFIRMATION")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.label(t!("Selected command:"));
            ui.label(RichText::new(describe(&c)).font(style::mono(15.0)).strong());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new(RichText::new(t!("EXECUTE")).strong()).stroke(Stroke::new(1.5, style::HIGH)).min_size(Vec2::new(110.0, 26.0)))
                    .clicked()
                {
                    run = true;
                }
                if ui.add(egui::Button::new(t!("CANCEL")).min_size(Vec2::new(110.0, 26.0))).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    close = true;
                }
            });
        });
        if run {
            self.exec(c);
            close = true;
        }
        if close {
            self.st.confirm = None;
        }
    }

    pub(super) fn central(&mut self, ui: &mut Ui, s: &Site) {
        let p = self.st.pal;
        ui.painter().rect_filled(ui.max_rect(), 0.0, p.bg);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tf!("{}  /  {}", t!(self.st.fac().label()), t!(self.st.disp.title()))).font(style::prop(14.0)).strong());
            if self.st.disp.has_window() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (lab, w) in [
                        ("ALL", None),
                        ("1 h", Some(3600.0)),
                        ("30 min", Some(1800.0)),
                        ("10 min", Some(600.0)),
                        ("5 min", Some(300.0)),
                        ("2 min", Some(120.0)),
                        ("1 min", Some(60.0)),
                    ] {
                        if ui.selectable_label(self.st.window == w, t!(lab)).clicked() {
                            self.st.window = w;
                        }
                    }
                    ui.label(RichText::new(t!("TREND WINDOW")).font(style::prop(10.0)).color(p.ink2));
                });
            }
        });
        ui.separator();
        let st = &mut self.st;
        let e: &Engine = &s.tok;
        // SCADA (cyber) outage: this desk's process displays are blank; the
        // hard-wired SMR annunciator, the intercom and the ECC still work
        let scada_lost = s.u.events.scada_lost(st.op.desk) && st.op.role != Role::Instructor;
        if scada_lost && !matches!(st.disp, Disp::SmrAnnunciator | Disp::Comms | Disp::Ecc | Disp::Training) {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t!("SCADA LINK LOST")).font(style::prop(28.0)).color(style::EMERG).strong());
                ui.label(
                    RichText::new(t!("No data from the process network at this desk. Use hard-wired indications and the intercom.")).font(style::prop(13.0)),
                );
                ui.label(
                    RichText::new(t!("An engineer can restore the link from the Site Utilities desk after network forensics (10 min)."))
                        .font(style::prop(12.0))
                        .color(p.ink2),
                );
                if ui.button(t!("REQUEST SCADA RESTORE")).clicked() {
                    let d = st.op.desk;
                    st.site(SiteCommand::Util(toksim_core::site::UtilCommand::ScadaRestore(d)));
                }
            });
            return;
        }
        egui::ScrollArea::vertical().id_salt("central").auto_shrink([false, false]).show(ui, |ui| match st.disp {
            Disp::SiteOverview => disp_site::overview(ui, s, st),
            Disp::Comms => disp_site::comms(ui, s, st),
            Disp::Ecc => disp_ops::ecc(ui, s, st),
            Disp::Ops => disp_ops::operations(ui, s, st),
            Disp::Training => disp_ops::training(ui, s, st),
            Disp::UtilElectrical => disp_util::electrical(ui, s, st),
            Disp::UtilCryo => disp_util::cryo(ui, s, st),
            Disp::UtilTritium => disp_util::tritium(ui, s, st),
            Disp::UtilIsotopes => disp_util::isotopes(ui, s, st),
            Disp::UtilServices => disp_util::services(ui, s, st),
            Disp::UtilEnvironment => disp_util::environment(ui, s, st),
            Disp::UtilAlarms => {
                let clock = |t: f64| s.tok.plant_clock(t);
                disp_common::alarm_page(
                    ui,
                    &s.u.alarms,
                    &clock,
                    st,
                    &|t| SiteCommand::Util(toksim_core::site::UtilCommand::AckAlarm(t.into())),
                    SiteCommand::Util(toksim_core::site::UtilCommand::AckAll),
                );
            }
            Disp::UtilLog => {
                let clock = |t: f64| s.tok.plant_clock(t);
                disp_common::event_log(ui, &s.u.log, &clock, st, &|t| SiteCommand::Util(toksim_core::site::UtilCommand::Note(t)));
            }
            Disp::UtilHistorian => {
                let clock = |t: f64| s.tok.plant_clock(t);
                let names: Vec<(&'static str, &'static str)> = toksim_core::site::uview::UTIL_CHANNELS.iter().map(|c| (c.0, c.1)).collect();
                let mut sel = std::mem::take(&mut st.util_hist_pens);
                disp_common::historian(ui, s.u.trend.as_ref(), s.t(), &clock, &names, &mut sel, st);
                st.util_hist_pens = sel;
            }
            Disp::SmrFuel => disp_ops::smr_fuel(ui, s, st),
            Disp::SmrProcedures => disp_ops::smr_procedures(ui, s, st),
            Disp::ColSns => disp_util::sns(ui, s, st),
            Disp::Overview => mimic::overview(ui, e, st),
            Disp::Plasma => disp_plasma::plasma(ui, e, st),
            Disp::Profiles => disp_plasma::profiles(ui, e, st),
            Disp::Equilibrium => disp_plasma::equilibrium(ui, e, st),
            Disp::Stability => disp_plasma::stability(ui, e, st),
            Disp::Pcs => disp_plasma::pcs(ui, e, st),
            Disp::Hcd => disp_plant::hcd(ui, e, st),
            Disp::Fuel => disp_plant::fuel(ui, e, st),
            Disp::Magnets => disp_plant::magnets(ui, e, st),
            Disp::Vacuum => disp_plant::vacuum(ui, e, st),
            Disp::Cooling => disp_plant::cooling(ui, e, st),
            Disp::Electrical => disp_plant::electrical(ui, e, st),
            Disp::Safety => disp_plant::safety(ui, e, st),
            Disp::Power => disp_plant::power(ui, e, st),
            Disp::Protection => disp_info::protection(ui, e, st),
            Disp::Maintenance => disp_info::maintenance(ui, e, st),
            Disp::TechSpecs => disp_info::techspecs(ui, e, st),
            Disp::Procedures => disp_info::procedures(ui, e, st),
            Disp::Logs => disp_info::logs(ui, e, st),
            Disp::Reports => disp_info::reports(ui, e, st),
            Disp::Historian => disp_info::historian(ui, e, st),
            Disp::Alarms => disp_info::alarms(ui, e, st),
            Disp::Settings => disp_info::settings(ui, e, st),
            Disp::ColOverview => disp_col::overview(ui, &s.col, st),
            Disp::ColBeam => disp_col::beam(ui, &s.col, st),
            Disp::ColMagnets => disp_col::magnets(ui, &s.col, st),
            Disp::ColProtection => disp_col::protection(ui, &s.col, st),
            Disp::ColExperiments => disp_col::experiments(ui, &s.col, st),
            Disp::ColPhysics => disp_col::physics(ui, &s.col, st),
            Disp::ColAlarms => {
                let clock = |t: f64| s.col.clock(t);
                disp_common::alarm_page(
                    ui,
                    &s.col.alarms,
                    &clock,
                    st,
                    &|t| SiteCommand::Col(ColCommand::AckAlarm(t.into())),
                    SiteCommand::Col(ColCommand::AckAll),
                );
            }
            Disp::ColLog => {
                let clock = |t: f64| s.col.clock(t);
                disp_common::event_log(ui, &s.col.log, &clock, st, &|t| SiteCommand::Col(ColCommand::ShiftNote(t)));
            }
            Disp::ColReports => {
                let clock = |t: f64| s.col.clock(t);
                disp_info::report_list(ui, &s.col.info.reports, &clock, st);
            }
            Disp::ColHistorian => {
                let clock = |t: f64| s.col.clock(t);
                let names: Vec<(&'static str, &'static str)> = toksim_core::collider::COL_CHANNELS.iter().map(|c| (c.0, c.1)).collect();
                let mut sel = std::mem::take(&mut st.col_hist_pens);
                disp_common::historian(ui, s.col.trend.as_ref(), s.col.t, &clock, &names, &mut sel, st);
                st.col_hist_pens = sel;
            }
            Disp::RrOverview => rr::overview(ui, s, st),
            Disp::RrExperiments => rr::experiments(ui, s, st),
            Disp::RrAlarms => {
                let clock = |t: f64| s.tok.plant_clock(t);
                disp_common::alarm_page(
                    ui,
                    &s.rr.alarms,
                    &clock,
                    st,
                    &|t| SiteCommand::Rr(toksim_core::rr::RrCommand::AckAlarm(t.into())),
                    SiteCommand::Rr(toksim_core::rr::RrCommand::AckAll),
                );
            }
            Disp::RrLog => {
                let clock = |t: f64| s.tok.plant_clock(t);
                disp_common::event_log(ui, &s.rr.log, &clock, st, &|t| SiteCommand::Util(toksim_core::site::UtilCommand::Note(format!("SRR-1: {t}"))));
            }
            Disp::RrHistorian => {
                let clock = |t: f64| s.tok.plant_clock(t);
                let names: Vec<(&'static str, &'static str)> = toksim_core::rr::RR_CHANNELS.iter().map(|c| (c.0, c.1)).collect();
                let mut sel = std::mem::take(&mut st.rr_hist_pens);
                disp_common::historian(ui, s.rr.trend.as_ref(), s.rr.t, &clock, &names, &mut sel, st);
                st.rr_hist_pens = sel;
            }
            Disp::Offsite => offsite::offsite(ui, s, st),
            Disp::Map3d => map3d::show(ui, s, st),
            Disp::Aar => aar::show(ui, s, st),
            Disp::Manual => help::manual(ui, st),
            Disp::Diagnostics => diag::show(ui, s, st, &self.link),
            Disp::SmrOverview => sbr::overview(ui, &s.smr, st),
            Disp::SmrAnnunciator => sbr::annunciator(ui, &s.smr, st),
            Disp::SmrReactor => sbr::reactor(ui, &s.smr, st),
            Disp::SmrRcs => sbr::rpv(ui, &s.smr, st),
            Disp::SmrSecondary => sbr::steam(ui, &s.smr, st),
            Disp::SmrEccs => sbr::eccs(ui, &s.smr, st),
            Disp::SmrElectrical => sbr::electrical(ui, &s.smr, st),
            Disp::SmrSamg => sbr::samg(ui, &s.smr, st),
            Disp::SmrLog => {
                let clock = |t: f64| s.smr.clock(t);
                disp_common::event_log(ui, &s.smr.log, &clock, st, &|t| SiteCommand::Smr(SmrCommand::ShiftNote(t)));
            }
            Disp::SmrReports => {
                let clock = |t: f64| s.smr.clock(t);
                disp_info::report_list(ui, &s.smr.info.reports, &clock, st);
            }
            Disp::SmrHistorian => {
                let clock = |t: f64| s.smr.clock(t);
                let names: Vec<(&'static str, &'static str)> = toksim_core::smr::SMR_CHANNELS.iter().map(|c| (c.0, c.1)).collect();
                let mut sel = std::mem::take(&mut st.smr_hist_pens);
                disp_common::historian(ui, s.smr.trend.as_ref(), s.smr.t, &clock, &names, &mut sel, st);
                st.smr_hist_pens = sel;
            }
        });
    }
}
