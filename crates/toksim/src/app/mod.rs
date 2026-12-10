//! TOKSIM site workstation (egui): the tokamak, the collider and the SMR on
//! one research site, run locally or shared between several stations.
mod aar;
mod bcast;
pub mod chart;
mod diag;
mod disp_col;
mod disp_common;
mod disp_info;
mod disp_ops;
mod disp_plant;
mod disp_plasma;
mod disp_site;
mod disp_util;
mod help;
mod launch;
mod sbr;
#[allow(unused_imports)]
pub use launch::*;
mod confirm;
#[allow(unused_imports)]
pub use confirm::*;
#[cfg(test)]
pub use help::context as help_context;
mod faceplate;
mod instructor;
pub mod link;
mod map3d;
pub mod menu;
pub mod mimic;
mod offsite;
mod practice;
mod rr;
pub mod sim;
#[cfg(test)]
mod snapshots;
pub mod style;
pub mod widgets;

use std::time::Instant;

use eframe::egui::{self, Align2, Key, RichText, Stroke, Ui, Vec2};
use toksim_core::collider::ColCommand;
use toksim_core::config::Config;
use toksim_core::control::alarms::Priority;
use toksim_core::engine::{Command, Engine, Role};
use toksim_core::site::{Desk, Operator, Site, SiteCommand};
use toksim_core::smr::SmrCommand;

use crate::audio::{Audio, Place};
#[allow(unused_imports)]
use crate::i18n::{t, tf};
use crate::net::{Client, Peer};
use crate::persist;
use instructor::Action;
use link::Link;
use sim::{Sim, SimControl, SimCtrl};
use style::{Pal, Theme};
use widgets::{Lvl, fmt, grade, state_tag};
mod tok_params;
#[allow(unused_imports)]
pub use tok_params::*;
mod central;
mod nav;
mod panels;
#[allow(unused_imports)]
pub use nav::*;

pub(crate) fn disp_site_lvl(p: Priority) -> Lvl {
    match p {
        Priority::Emergency => Lvl::Emerg,
        Priority::High => Lvl::High,
        Priority::Medium => Lvl::Med,
        Priority::Low => Lvl::Low,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Faceplate {
    Pump(usize, usize),
    Diesel(usize),
    DsTrain(usize),
    Hcd(toksim_core::engine::commands::Hcd),
    Loop(toksim_core::control::pcs::LoopTag),
    CoolingLoop(usize),
    Tf,
    GasValve,
    Pellet,
    Vessel,
}

/// UI state shared by the displays.
pub struct St {
    pub theme: Theme,
    pub pal: Pal,
    pub disp: Disp,
    last: [Disp; 6],
    pub window: Option<f64>,
    pub cmds: Vec<SiteCommand>,
    pub faceplates: Vec<Faceplate>,
    pub confirm: Option<SiteCommand>,
    pub status: Option<(Instant, String, bool)>,
    pub shift_text: String,
    pub shelve: Option<(String, String, f64)>,
    pub selected_alarm: Option<String>,
    pub proc_sel: String,
    pub smr_proc_sel: String,
    pub report_sel: usize,
    pub hist_pens: Vec<usize>,
    pub col_hist_pens: Vec<usize>,
    pub smr_hist_pens: Vec<usize>,
    pub rr_hist_pens: Vec<usize>,
    /// point-and-call prompt waiting for the operator: the command and its phrase
    pub pc: Option<(SiteCommand, String)>,
    /// show point-and-call prompts before critical operations
    pub pc_prompts: bool,
    /// research reactor: power demand being edited, product for loading
    pub rr_demand: f64,
    pub rr_product: usize,
    /// off-site display: selected community, INES level to report
    pub off_sel: usize,
    pub ines_sel: u8,
    /// 3D map camera
    pub cam: map3d::Cam,
    /// after-action review
    pub aar: aar::AarState,
    /// F1 help open for this display
    pub help: Option<Disp>,
    /// manual viewer: section shown
    pub manual_sec: usize,
    /// KY form: job, hazards ticked, countermeasure
    pub ky_job: Option<u32>,
    pub ky_hazards: Vec<toksim_core::site::practice::Hazard>,
    pub ky_text: String,
    /// broadcast bar: map zoom animation start and last chime serial
    pub bcast: bcast::BarState,
    pub hist_window: Option<f64>,
    pub log_filter: usize,
    pub bottom_tab: usize,
    pub instructor_open: bool,
    pub inst_tab: usize,
    pub mal_filter: String,
    pub fast_hours: f64,
    pub ic_name: String,
    pub audio_volume: [f32; 3],
    pub audio_mute: bool,
    pub announcer_narrator: bool,
    pub voice: String,
    pub ts_sample: Option<(f64, Vec<f64>, Vec<f64>)>,
    // site / multi-station
    pub op: Operator,
    pub local: bool,
    pub roster: Vec<Peer>,
    pub link_status: String,
    pub chat_text: String,
    pub chat_to: Option<Desk>,
    pub chat_team: Option<String>,
    pub pa_text: String,
    pub host_port: u16,
    pub host_password: String,
    pub hosting: bool,
    pub host_request: Option<bool>,
    pub sim_info: SimCtrl,
    // facility display state
    pub ann_sel: Option<usize>,
    pub col_fill: (u32, f64),
    pub col_blm: f64,
    pub col_phys: usize,
    // site utilities and organisation
    pub util_hist_pens: Vec<usize>,
    pub env_map: Option<(f64, Vec<f32>)>,
    pub sample_kind: toksim_core::site::env::SampleKind,
    pub sample_mon: usize,
    pub job_tpl: usize,
    pub handover_note: String,
    pub best_scores: std::collections::BTreeMap<String, String>,
    pub scored: Option<String>,
    pub actions: Vec<Action>,
    /// return to the main menu
    pub leave: bool,
}

impl St {
    /// Tokamak command.
    pub fn cmd(&mut self, c: Command) {
        self.cmds.push(SiteCommand::Tok(c));
    }
    pub fn col(&mut self, c: ColCommand) {
        self.cmds.push(SiteCommand::Col(c));
    }
    pub fn smr(&mut self, c: SmrCommand) {
        self.cmds.push(SiteCommand::Smr(c));
    }
    pub fn site(&mut self, c: SiteCommand) {
        self.cmds.push(c);
    }
    pub fn goto(&mut self, d: Disp) {
        self.disp = d;
    }
    pub fn open(&mut self, f: Faceplate) {
        if !self.faceplates.contains(&f) {
            self.faceplates.push(f);
        }
    }
    pub fn msg(&mut self, s: impl Into<String>, err: bool) {
        self.status = Some((Instant::now(), s.into(), err));
    }
    pub fn fac(&self) -> Fac {
        self.disp.fac()
    }
}

pub struct TokApp {
    link: Link,
    st: St,
    audio: Option<Audio>,
    last_autosave_t: f64,
    last_autosave_wall: Instant,
    last_pulses: usize,
    pending_inst: Vec<instructor::Action>,
}

/// How the workstation starts.
#[allow(clippy::large_enum_variant)]
pub enum Launch {
    Local { cfg: Config, fresh: bool, speed: f64, host: Option<(String, String)> },
    Join { server: String, password: String },
}

impl TokApp {
    pub fn new(ctx: &egui::Context, link: Link, op: Operator, mute: bool, msg: String, set: &menu::Settings) -> Self {
        let theme = set.theme();
        style::apply(ctx, theme);
        let (t, pulses) = {
            let s = link.site();
            let s = s.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            (s.tok.t, s.tok.pulses.len())
        };
        let audio = if mute { None } else { Audio::start() };
        let home = Fac::of_desk(op.desk).home();
        let local = link.is_local();
        let mut st = St {
            theme,
            pal: style::pal(theme),
            disp: home,
            last: [Disp::SiteOverview, Disp::Overview, Disp::ColOverview, Disp::SmrOverview, Disp::UtilElectrical, Disp::RrOverview],
            window: Some(120.0),
            cmds: Vec::new(),
            faceplates: Vec::new(),
            confirm: None,
            status: None,
            shift_text: String::new(),
            shelve: None,
            selected_alarm: None,
            proc_sel: "NOP-01".into(),
            smr_proc_sel: String::new(),
            report_sel: 0,
            hist_pens: vec![0, 9, 8],
            col_hist_pens: vec![0, 1, 4],
            smr_hist_pens: vec![0, 13, 14],
            rr_hist_pens: vec![0, 4, 5],
            pc: None,
            pc_prompts: set.pc_prompts,
            rr_demand: 2000.0,
            rr_product: 0,
            off_sel: 0,
            ines_sel: 0,
            cam: map3d::Cam::default(),
            aar: aar::AarState::default(),
            help: None,
            manual_sec: 0,
            ky_job: None,
            ky_hazards: Vec::new(),
            ky_text: String::new(),
            bcast: bcast::BarState::default(),
            hist_window: Some(600.0),
            log_filter: 0,
            bottom_tab: 0,
            instructor_open: false,
            inst_tab: 0,
            mal_filter: String::new(),
            fast_hours: 24.0,
            ic_name: "ic-1".into(),
            audio_volume: set.volumes,
            audio_mute: mute || set.mute,
            announcer_narrator: set.narrator,
            voice: String::new(),
            ts_sample: None,
            op,
            local,
            roster: Vec::new(),
            link_status: link.status(),
            chat_text: String::new(),
            chat_to: None,
            chat_team: None,
            pa_text: String::new(),
            host_port: set.host_port,
            host_password: String::new(),
            hosting: false,
            host_request: None,
            sim_info: SimCtrl::default(),
            ann_sel: None,
            col_fill: (2016, 1.15),
            col_blm: 1.0,
            col_phys: 0,
            util_hist_pens: vec![0, 1, 3],
            env_map: None,
            sample_kind: toksim_core::site::env::SampleKind::AirFilter,
            sample_mon: 0,
            job_tpl: 0,
            handover_note: String::new(),
            best_scores: persist::load_scores(),
            scored: None,
            actions: Vec::new(),
            leave: false,
        };
        st.msg(msg, false);
        // developer aid (screenshots): TOKSIM_SHOW="SITE ELECTRICAL" opens that display;
        // "LSC-1 TOKAMAK/EVENT REPORTS" picks the facility when titles repeat
        if let Ok(spec) = std::env::var("TOKSIM_SHOW") {
            let (fac, want) = spec.rsplit_once('/').map_or((None, spec.as_str()), |(f, w)| (Some(f.trim()), w.trim()));
            for f in Fac::ALL.into_iter().filter(|f| fac.is_none_or(|x| f.label().eq_ignore_ascii_case(x))) {
                for (_, ds) in Disp::groups(f) {
                    if let Some(d) = ds.iter().find(|d| d.title().eq_ignore_ascii_case(want)) {
                        st.disp = *d;
                    }
                }
            }
        }
        if let Some(a) = audio.as_ref() {
            st.voice = a.voice_status();
        }
        // developer aid: TOKSIM_AAR_LOAD=<recording.json> opens it in the after-action review
        if let Ok(path) = std::env::var("TOKSIM_AAR_LOAD")
            && let Ok(text) = std::fs::read_to_string(path)
            && let Ok(r) = toksim_core::aar::Recording::from_json(&text)
        {
            st.aar.scrub = r.duration() * 0.3;
            st.aar.loaded = Some(r);
        }
        // SIGINT / SIGTERM / SIGHUP: the shell's handler saves this site
        if let Link::Local { sim, .. } = &link {
            *menu::CURRENT_SITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sim.site.clone());
        }
        Self { link, st, audio, last_autosave_t: t, last_autosave_wall: Instant::now(), last_pulses: pulses, pending_inst: Vec::new() }
    }

    pub fn wants_menu(&self) -> bool {
        self.st.leave
    }

    /// Copy the operator's display and audio choices back to the settings.
    pub fn export_settings(&self, set: &mut menu::Settings) {
        set.night = self.st.theme == Theme::Night;
        set.contrast = self.st.theme == Theme::Contrast;
        set.cvd = style::cvd();
        set.compact = style::compact();
        set.pc_prompts = self.st.pc_prompts;
        set.volumes = self.st.audio_volume;
        set.narrator = self.st.announcer_narrator;
    }

    /// Leave the station: save the local site or say goodbye to the host.
    pub fn shutdown(&mut self) {
        match &self.link {
            Link::Local { sim, .. } => {
                let s = sim.lock();
                if s.scenario.is_none() {
                    let _ = persist::save_site(&s);
                }
            }
            Link::Remote { .. } => self.link.bye(),
        }
        *menu::CURRENT_SITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    fn exec(&mut self, c: SiteCommand) {
        if self.link.connection_lost() {
            self.st.msg("not connected to the site host", true);
            return;
        }
        match self.link.send(c, &self.st.op) {
            Some(Ok(m)) => {
                if !m.is_empty() {
                    self.st.msg(m, false);
                }
            }
            Some(Err(err)) => self.st.msg(err, true),
            None => {}
        }
    }
}

impl eframe::App for TokApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.hotkeys(&ctx);
        for (m, err) in self.link.notices() {
            self.st.msg(m, err);
        }
        self.st.roster = self.link.roster();
        self.st.link_status = self.link.status();
        self.st.sim_info = self.link.sim_info();
        self.st.hosting = matches!(&self.link, Link::Local { server: Some(_), .. });
        if let Some(on) = self.st.host_request.take() {
            if on {
                let bind = format!("0.0.0.0:{}", self.st.host_port);
                match self.link.host(&bind, &self.st.host_password.clone(), &self.st.op.clone()) {
                    Ok(m) => self.st.msg(m, false),
                    Err(e) => self.st.msg(e, true),
                }
            } else {
                self.link.stop_host();
                self.st.msg("stopped hosting", false);
            }
        }
        self.link.update_identity(&self.st.op);
        let site_arc = self.link.site();
        let guard = site_arc.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let s: &Site = &guard;
        let rows = disp_site::site_alarms(s);
        aar::tick(s, &mut self.st);
        let fi = self.st.fac().idx();
        self.st.last[fi] = self.st.disp;

        egui::Panel::top("top").show(ui, |ui| {
            if self.link.connection_lost() {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 0.0, style::EMERG);
                ui.painter().text(
                    rect.left_center() + Vec2::new(6.0, 0.0),
                    Align2::LEFT_CENTER,
                    "CONNECTION TO THE SITE HOST LOST - displays frozen",
                    style::mono(12.5),
                    egui::Color32::WHITE,
                );
            }
            if s.bc.active {
                bcast::bar(ui, s, &mut self.st.bcast);
            }
            self.top_bar(ui, s, &rows);
            self.command_bar(ui, s);
        });
        egui::Panel::bottom("statusbar").exact_size(20.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                let c = &self.st.sim_info;
                let p = self.st.pal;
                ui.label(
                    RichText::new(if c.frozen { "SIMULATOR FROZEN".to_string() } else { format!("sim {:5.1}x", c.rtf) })
                        .font(style::mono(10.5))
                        .color(if c.frozen { style::HIGH } else { p.ink2 }),
                );
                ui.label(RichText::new(tf!("step {:5.1} us", c.step_us)).font(style::mono(10.5)).color(p.ink2));
                ui.label(RichText::new(&self.st.link_status).font(style::mono(10.5)).color(if self.link.connection_lost() { style::EMERG } else { p.ink2 }));
                if let Some(a) = self.audio.as_ref() {
                    ui.label(RichText::new(a.status_line()).font(style::mono(10.5)).color(p.ink2));
                } else {
                    ui.label(RichText::new(t!("audio off")).font(style::mono(10.5)).color(p.ink2));
                }
                if let Some((t, m, err)) = self.st.status.as_ref()
                    && t.elapsed().as_secs_f32() < 8.0
                {
                    ui.label(RichText::new(crate::i18n::tr(m)).font(style::mono(11.0)).color(if *err { style::HIGH } else { p.ink }));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(t!(self.st.op.desk.label())).font(style::mono(10.0)).color(p.ink2));
                    if ui.small_button(t!("MAIN MENU")).on_hover_text(t!("save and leave the station")).clicked() {
                        self.st.leave = true;
                    }
                    if ui.small_button(t!("INSTRUCTOR STATION")).on_hover_text(t!("Ctrl+Shift+I")).clicked() {
                        self.st.instructor_open = true;
                    }
                    if ui.small_button(t!("INTERCOM")).clicked() {
                        self.st.disp = Disp::Comms;
                    }
                });
            });
        });
        egui::Panel::bottom("alarms").resizable(true).default_size(190.0).min_size(90.0).show(ui, |ui| {
            self.bottom(ui, s, &rows);
        });
        egui::Panel::right("keyparams").resizable(true).default_size(320.0).show(ui, |ui| {
            ui.label(RichText::new(tf!("KEY PARAMETERS - {}", t!(self.st.fac().label()))).font(style::prop(11.0)).color(self.st.pal.ink2));
            self.key_params(ui, s);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            self.central(ui, s);
        });

        // faceplates (tokamak equipment)
        let fps = self.st.faceplates.clone();
        let mut keep = Vec::new();
        for f in fps {
            let mut open = true;
            egui::Window::new(faceplate::title(f, &s.tok))
                .id(egui::Id::unique(format!("faceplate-{f:?}")))
                .open(&mut open)
                .resizable(false)
                .default_width(330.0)
                .show(&ctx, |ui| {
                    faceplate::show(ui, &s.tok, &mut self.st, f);
                });
            if open {
                keep.push(f);
            }
        }
        self.st.faceplates = keep;

        // audio follows the site
        if let Some(a) = self.audio.as_mut() {
            a.set_volumes(self.st.audio_volume, self.st.audio_mute);
            a.set_narrator(self.st.announcer_narrator);
            // the sound follows the facility on display: its own alarms in full,
            // the others muffled through the walls
            let place = match self.st.fac() {
                Fac::Site => Place::Site,
                Fac::Tok => Place::Tok,
                Fac::Col => Place::Col,
                Fac::Smr => Place::Smr,
                Fac::Util => Place::Util,
                Fac::Rr => Place::Rr,
            };
            a.update(s, place);
            // subtitles: Japanese for every spoken call and bulletin (the voices speak English)
            let (pa, news) = a.subtitles();
            let mut lines: Vec<(String, String)> = Vec::new();
            if let Some(t) = pa {
                lines.push((crate::i18n::tr_ja(&t), t));
            }
            if let Some(t) = news {
                let ja = if t == s.bc.bulletin_en { s.bc.bulletin_ja.clone() } else { crate::i18n::tr_ja(&t) };
                lines.push((ja, t));
            }
            if !lines.is_empty() {
                egui::Area::new(egui::Id::unique("subtitles")).anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -230.0)).interactable(false).show(&ctx, |ui| {
                    egui::Frame::new().fill(egui::Color32::from_black_alpha(190)).inner_margin(8.0).show(ui, |ui| {
                        ui.set_max_width(900.0);
                        for (ja, en) in &lines {
                            ui.label(RichText::new(ja).font(style::prop(17.0)).color(egui::Color32::WHITE));
                            if crate::i18n::lang() != crate::i18n::Lang::Ja || ja == en {
                                ui.label(RichText::new(en).font(style::prop(12.0)).color(egui::Color32::from_gray(200)));
                            }
                        }
                    });
                });
            }
        }

        // instructor station (separate window)
        if self.st.instructor_open {
            let mut open = true;
            let mut actions = Vec::new();
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("instructor"),
                egui::ViewportBuilder::default().with_title("TOKSIM - Instructor Station").with_inner_size([820.0, 860.0]),
                |ui, _class| {
                    actions = instructor::show(ui, s, &mut self.st);
                    if ui.ctx().input(|i| i.viewport().close_requested()) {
                        open = false;
                    }
                },
            );
            self.st.instructor_open = open;
            self.pending_inst.extend(actions);
        }

        // record the best score of a finished run (this station)
        if let Some(r) = &s.scenario
            && r.is_finished()
        {
            let key = format!("{}@{}", r.id, r.t0);
            if self.st.scored.as_deref() != Some(&key) {
                self.st.scored = Some(key);
                let sc = r.score();
                let cur = self
                    .st
                    .best_scores
                    .get(&r.id)
                    .and_then(|v| v.split_whitespace().nth(1))
                    .and_then(|v| v.split('/').next())
                    .and_then(|v| v.parse::<u32>().ok());
                if cur.is_none_or(|c| sc.points > c) {
                    self.st.best_scores.insert(r.id.clone(), format!("{} {}/{}", sc.grade, sc.points, sc.max));
                    persist::save_scores(&self.st.best_scores);
                }
                self.st.msg(format!("run ended: {} / {} points, grade {}", sc.points, sc.max, sc.grade), sc.grade > 'C');
                self.st.disp = Disp::Training;
            }
        }

        // autosave (the station that runs the site)
        let mut save_due = false;
        if self.link.is_local() {
            let pulses = s.tok.pulses.len();
            let wall_due = self.last_autosave_wall.elapsed().as_secs() >= 120 && s.t() > self.last_autosave_t;
            if s.t() - self.last_autosave_t > 300.0 || pulses != self.last_pulses || wall_due {
                self.last_autosave_t = s.t();
                self.last_autosave_wall = Instant::now();
                self.last_pulses = pulses;
                save_due = true;
            }
        }
        drop(guard);
        if save_due && let Some(Err(e)) = self.link.sim_control(SimControl::Save) {
            self.st.msg(e, true);
        }

        // commands issued this frame: confirm safety-relevant ones (select, then execute)
        let cmds = std::mem::take(&mut self.st.cmds);
        for c in cmds {
            if let Some(ph) = practice::phrase(&c).filter(|_| self.st.pc_prompts) {
                self.st.pc = Some((c, ph));
            } else if needs_confirm(&c) {
                self.st.confirm = Some(c);
            } else {
                self.exec(c);
            }
        }
        let mut acts = std::mem::take(&mut self.st.actions);
        acts.extend(std::mem::take(&mut self.pending_inst));
        for a in acts {
            let r = match a {
                instructor::Action::Sim(c) => self.link.sim_control(c),
                instructor::Action::Cmd(c) => {
                    let inst = Operator { name: self.st.op.name.clone(), role: Role::Instructor, desk: Desk::Instructor, team: self.st.op.team.clone() };
                    if self.link.is_local() {
                        self.link.send(c, &inst)
                    } else if self.st.op.role == Role::Instructor {
                        self.link.send(c, &self.st.op)
                    } else {
                        Some(Err("instructor functions need a station joined with --role instructor".into()))
                    }
                }
            };
            match r {
                Some(Ok(m)) if !m.is_empty() => self.st.msg(m, false),
                Some(Err(e)) => self.st.msg(e, true),
                _ => {}
            }
        }
        self.confirm_window(&ctx);
        help::window(&ctx, &mut self.st);
        if let Some((c, ph)) = self.st.pc.clone() {
            match practice::prompt(&ctx, &describe(&c), &ph) {
                Some(true) => {
                    self.exec(SiteCommand::PointCall(ph));
                    self.exec(c);
                    self.st.pc = None;
                }
                Some(false) => self.st.pc = None,
                None => {}
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }
}
