//! Main menu, persisted settings and the application shell that switches
//! between the menu and a workstation.
use std::sync::{Arc, Mutex};

use eframe::egui::{self, RichText, Ui, Vec2};
use serde::{Deserialize, Serialize};
use toksim_core::engine::Role;
use toksim_core::scenario::{self, Kind};
use toksim_core::site::{Desk, Operator, Site};

use super::link::Link;
use super::sim::{Sim, SimControl};
use super::style::{self, Theme};
use super::{TokApp, widgets};
#[allow(unused_imports)]
use crate::i18n::{t, tf};
use crate::net::Client;
use crate::persist;

/// The local site the signal handler saves on SIGINT / SIGTERM.
pub static CURRENT_SITE: Mutex<Option<Arc<Mutex<Site>>>> = Mutex::new(None);

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub ui_scale: f32,
    pub night: bool,
    pub volumes: [f32; 3],
    pub mute: bool,
    pub narrator: bool,
    pub name: String,
    pub team: String,
    pub desk: Desk,
    pub role: Role,
    pub last_server: String,
    pub host_port: u16,
    pub speed: f64,
    pub scenario: String,
    /// display language code (en, ja, pseudo)
    pub lang: String,
    /// point-and-call prompts before critical operations
    pub pc_prompts: bool,
    /// colour-blind-safe alarm and trend colours
    pub cvd: bool,
    /// high-contrast theme
    pub contrast: bool,
    /// compact controls (smaller than the WCAG minimum target size)
    pub compact: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ui_scale: 1.0,
            night: false,
            volumes: [0.6, 0.9, 0.9],
            mute: false,
            narrator: false,
            name: "op1".into(),
            team: String::new(),
            desk: Desk::Supervisor,
            role: Role::Operator,
            last_server: "localhost".into(),
            host_port: crate::net::DEFAULT_PORT,
            speed: 1.0,
            scenario: toksim_core::scenario::SCENARIO_TOKAMAK.into(),
            lang: "en".into(),
            pc_prompts: true,
            cvd: false,
            compact: false,
            contrast: false,
        }
    }
}

fn settings_path() -> std::path::PathBuf {
    toksim_core::engine::archive::data_dir().join("settings.json")
}

impl Settings {
    /// Load the settings (or a backup of them); defaults if there are none.
    pub fn load() -> Self {
        use crate::persist::format::{self, kind};
        let decode =
            |b: &[u8]| format::open(kind::SETTINGS, b).and_then(|(v, _)| serde_json::from_value(v).map_err(|e| format::SaveError::Damaged(e.to_string())));
        let p = settings_path();
        if !p.exists() {
            return Self::default();
        }
        match crate::persist::load_with_backups(&p, decode) {
            Ok((s, _)) => s,
            Err(e) => {
                tracing::warn!(file = %p.display(), error = %e, "settings unreadable; using defaults");
                Self::default()
            }
        }
    }

    /// Save the settings atomically.
    pub fn save(&self) {
        use crate::persist::format::{self, kind};
        let p = settings_path();
        match format::encode(kind::SETTINGS, self) {
            Ok(b) => {
                if let Err(e) = crate::persist::atomic::write(&p, &b) {
                    tracing::warn!(file = %p.display(), error = %e, "settings not saved");
                }
            }
            Err(e) => tracing::warn!(error = %e, "settings not saved"),
        }
    }
    pub fn theme(&self) -> Theme {
        style::set_cvd(self.cvd);
        style::set_compact(self.compact);
        if self.contrast {
            Theme::Contrast
        } else if self.night {
            Theme::Night
        } else {
            Theme::Day
        }
    }
    pub fn operator(&self) -> Operator {
        Operator { name: self.name.clone(), role: self.role, desk: self.desk, team: self.team.clone() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    Scenarios,
    Host,
    Join,
    Settings,
    ConfirmNew,
}

pub struct MenuState {
    page: Page,
    password: String,
    error: Option<String>,
    best: std::collections::BTreeMap<String, String>,
}

impl MenuState {
    fn new() -> Self {
        Self { page: Page::Main, password: String::new(), error: None, best: persist::load_scores() }
    }
}

/// What the menu asked for.
enum Go {
    Local { fresh: bool, host: bool, scenario: Option<String> },
    Join,
    Quit,
}

pub enum Screen {
    Menu(MenuState),
    Station(Box<TokApp>),
}

pub struct Shell {
    pub screen: Screen,
    pub settings: Settings,
}

impl Shell {
    pub fn new(ctx: &egui::Context, settings: Settings, station: Option<TokApp>) -> Self {
        crate::i18n::install_fonts(ctx);
        crate::i18n::set_lang(crate::i18n::Lang::parse(&settings.lang).unwrap_or_default());
        style::apply(ctx, settings.theme());
        ctx.set_zoom_factor(settings.ui_scale);
        let screen = match station {
            Some(s) => Screen::Station(Box::new(s)),
            None => Screen::Menu(MenuState::new()),
        };
        Self { screen, settings }
    }

    fn start(&mut self, ctx: &egui::Context, go: Go) -> Result<(), String> {
        let st = &self.settings;
        let op = st.operator();
        let (link, msg) = match go {
            Go::Quit => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return Ok(());
            }
            Go::Join => {
                let c = Client::connect(
                    &st.last_server,
                    &op,
                    &match &self.screen {
                        Screen::Menu(m) => m.password.clone(),
                        Screen::Station(_) => String::new(),
                    },
                )?;
                let m = format!("joined the site at {} as {} ({})", c.server, op.desk.label(), op.role.label());
                (Link::Remote { client: c }, m)
            }
            Go::Local { fresh, host, scenario } => {
                let cfg = toksim_core::config::resolve(&st.scenario).map_err(|e| e.to_string())?;
                let (site, mut msg) = persist::load_site(cfg, fresh);
                let sim = Sim::start(site).map_err(|e| e.to_string())?;
                sim.ctrl().speed = st.speed;
                let mut link = Link::Local { sim, server: None };
                if host {
                    let pw = match &self.screen {
                        Screen::Menu(m) => m.password.clone(),
                        Screen::Station(_) => String::new(),
                    };
                    msg = link.host(&format!("0.0.0.0:{}", st.host_port), &pw, &op)?;
                }
                if let Some(id) = scenario {
                    match link.sim_control(SimControl::StartScenario(id)) {
                        Some(Ok(m)) => msg = m,
                        Some(Err(e)) => return Err(e),
                        None => {}
                    }
                }
                (link, msg)
            }
        };
        let app = TokApp::new(ctx, link, op, self.settings.mute, msg, &self.settings);
        self.screen = Screen::Station(Box::new(app));
        Ok(())
    }

    fn menu(&mut self, ui: &mut Ui) -> Option<Go> {
        let Screen::Menu(m) = &mut self.screen else { return None };
        let set = &mut self.settings;
        let p = style::pal(set.theme());
        let mut go = None;
        egui::CentralPanel::default().show(ui, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, p.bg);
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t!("TOKSIM")).font(style::prop(40.0)).strong());
                ui.label(RichText::new(t!("RESEARCH SITE SIMULATOR")).font(style::prop(15.0)).color(p.ink2));
                ui.label(
                    RichText::new(t!("LSC-1 tokamak   HCR-18 collider   SBR-1 reactor   SRR-1 research reactor   site utilities"))
                        .font(style::mono(12.0))
                        .color(p.ink2),
                );
                ui.label(RichText::new(tf!("version {}", toksim_core::VERSION)).font(style::mono(10.5)).color(p.ink2));
                ui.add_space(20.0);
            });
            if let Some(e) = &m.error {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(e).color(style::HIGH).font(style::prop(13.0)));
                });
                ui.add_space(8.0);
            }
            let w = 440.0f32.min(ui.available_width());
            let btn = |ui: &mut Ui, t: &str| ui.add_sized(Vec2::new(w, 34.0), egui::Button::new(RichText::new(t!(t)).font(style::prop(15.0))));
            match m.page {
                Page::Main => {
                    ui.vertical_centered(|ui| {
                        let saved = persist::site_path().exists();
                        if btn(ui, if saved { "CONTINUE THE SITE" } else { "START THE SITE" }).clicked() {
                            go = Some(Go::Local { fresh: false, host: false, scenario: None });
                        }
                        if btn(ui, "NEW SITE (FRESH PLANT)").clicked() {
                            m.page = Page::ConfirmNew;
                        }
                        if btn(ui, "TRAINING AND SCENARIOS").clicked() {
                            m.page = Page::Scenarios;
                        }
                        if btn(ui, "HOST A MULTIPLAYER SESSION").clicked() {
                            m.page = Page::Host;
                        }
                        if btn(ui, "JOIN A SESSION").clicked() {
                            m.page = Page::Join;
                        }
                        if btn(ui, "SETTINGS").clicked() {
                            m.page = Page::Settings;
                        }
                        if btn(ui, "QUIT").clicked() {
                            go = Some(Go::Quit);
                        }
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(tf!(
                                "{} at the {} as {}{}",
                                set.name,
                                t!(set.desk.label()),
                                t!(set.role.label()),
                                if set.team.is_empty() { String::new() } else { format!(", team {}", set.team) }
                            ))
                            .font(style::mono(11.0))
                            .color(p.ink2),
                        );
                        ui.label(RichText::new(tf!("data: {}", toksim_core::engine::archive::data_dir().display())).font(style::mono(10.0)).color(p.ink2));
                    });
                }
                Page::ConfirmNew => {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(t!("Start a fresh site? The saved site is kept as a backup.")).font(style::prop(14.0)));
                        ui.add_space(8.0);
                        if btn(ui, "YES, NEW SITE").clicked() {
                            go = Some(Go::Local { fresh: true, host: false, scenario: None });
                        }
                        if btn(ui, "BACK").clicked() {
                            m.page = Page::Main;
                        }
                    });
                }
                Page::Scenarios => {
                    ui.vertical_centered(|ui| {
                        if btn(ui, "BACK").clicked() {
                            m.page = Page::Main;
                        }
                    });
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        for d in scenario::scenarios() {
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    widgets::state_tag(
                                        ui,
                                        &p,
                                        d.kind.label(),
                                        if d.kind == Kind::Training { widgets::Lvl::Normal } else { widgets::Lvl::Low },
                                        90.0,
                                    );
                                    ui.label(RichText::new(t!(d.title)).font(style::prop(15.0)).strong());
                                    ui.label(
                                        RichText::new(tf!("{}  {:.0} min  {}", "*".repeat(d.difficulty as usize), d.time_limit / 60.0, t!(d.desk.label())))
                                            .font(style::mono(11.0))
                                            .color(p.ink2),
                                    );
                                    if let Some(b) = m.best.get(d.id) {
                                        ui.label(RichText::new(tf!("best {b}")).font(style::mono(11.0)));
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button(RichText::new(t!("START")).font(style::prop(13.0))).clicked() {
                                            set.desk = d.desk;
                                            if set.role.rank() < Role::Supervisor.rank() {
                                                set.role = Role::Supervisor;
                                            }
                                            go = Some(Go::Local { fresh: false, host: false, scenario: Some(d.id.into()) });
                                        }
                                    });
                                });
                                ui.label(RichText::new(t!(d.brief)).font(style::prop(12.0)).color(p.ink2));
                            });
                        }
                    });
                }
                Page::Host => {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(t!("Host the site: other stations join with JOIN A SESSION")).font(style::prop(13.0)));
                    });
                    ui.add_space(8.0);
                    egui::Grid::new("host").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(t!("TCP port"));
                        ui.add(egui::DragValue::new(&mut set.host_port).range(1024..=65535));
                        ui.end_row();
                        ui.label(t!("session password"));
                        ui.add(egui::TextEdit::singleline(&mut m.password).password(true));
                        ui.end_row();
                        identity(ui, set);
                    });
                    ui.add_space(8.0);
                    ui.vertical_centered(|ui| {
                        if btn(ui, "START HOSTING").clicked() {
                            go = Some(Go::Local { fresh: false, host: true, scenario: None });
                        }
                        if btn(ui, "BACK").clicked() {
                            m.page = Page::Main;
                        }
                    });
                }
                Page::Join => {
                    egui::Grid::new("join").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(t!("server (host[:port])"));
                        ui.text_edit_singleline(&mut set.last_server);
                        ui.end_row();
                        ui.label(t!("session password"));
                        ui.add(egui::TextEdit::singleline(&mut m.password).password(true));
                        ui.end_row();
                        identity(ui, set);
                    });
                    ui.add_space(8.0);
                    ui.vertical_centered(|ui| {
                        if btn(ui, "JOIN").clicked() {
                            go = Some(Go::Join);
                        }
                        if btn(ui, "BACK").clicked() {
                            m.page = Page::Main;
                        }
                    });
                }
                Page::Settings => {
                    egui::Grid::new("settings").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(t!("language / 言語"));
                        ui.horizontal(|ui| {
                            for l in crate::i18n::Lang::ALL {
                                if ui.selectable_label(crate::i18n::lang() == l, t!(l.label())).clicked() {
                                    crate::i18n::set_lang(l);
                                    set.lang = l.code().into();
                                }
                            }
                        });
                        ui.end_row();
                        ui.label(t!("interface scale"));
                        if ui.add(egui::Slider::new(&mut set.ui_scale, 0.7..=2.0).step_by(0.05)).changed() {
                            ui.ctx().set_zoom_factor(set.ui_scale);
                        }
                        ui.end_row();
                        ui.label(t!("theme"));
                        ui.horizontal(|ui| {
                            if ui.selectable_label(!set.night, t!("Day (ISA-101 grey)")).clicked() {
                                set.night = false;
                                style::apply(ui.ctx(), Theme::Day);
                            }
                            if ui.selectable_label(set.night, t!("Night")).clicked() {
                                set.night = true;
                                style::apply(ui.ctx(), Theme::Night);
                            }
                        });
                        ui.end_row();
                        ui.label(t!("accessibility"));
                        ui.vertical(|ui| {
                            if ui.checkbox(&mut set.contrast, t!("high-contrast theme")).changed() {
                                style::apply(ui.ctx(), set.theme());
                            }
                            if ui.checkbox(&mut set.cvd, t!("colour-blind-safe alarm and trend colours")).changed() {
                                style::set_cvd(set.cvd);
                            }
                            if ui.checkbox(&mut set.compact, t!("compact controls (smaller than the accessible minimum)")).changed() {
                                style::apply(ui.ctx(), set.theme());
                            }
                            ui.checkbox(&mut set.pc_prompts, t!("point-and-call prompts before critical operations"));
                        });
                        ui.end_row();
                        for (i, n) in ["plant ambience", "alarms and sirens", "plant announcer"].iter().enumerate() {
                            ui.label(t!(n));
                            ui.add(egui::Slider::new(&mut set.volumes[i], 0.0..=1.0));
                            ui.end_row();
                        }
                        ui.label(t!("audio"));
                        ui.checkbox(&mut set.mute, t!("mute everything"));
                        ui.end_row();
                        ui.label(t!("announcer"));
                        ui.checkbox(&mut set.narrator, t!("explanatory narrator instead of plant PA calls"));
                        ui.end_row();
                        ui.label(t!("simulation speed at start"));
                        ui.add(egui::DragValue::new(&mut set.speed).range(0.1..=50.0).speed(0.1).suffix(" x"));
                        ui.end_row();
                        ui.label(t!("tokamak configuration"));
                        egui::ComboBox::from_id_salt("tokcfg").selected_text(set.scenario.clone()).show_ui(ui, |ui| {
                            for (name, _) in toksim_core::config::builtin_scenarios() {
                                ui.selectable_value(&mut set.scenario, name.to_string(), t!(name));
                            }
                        });
                        ui.end_row();
                        identity(ui, set);
                    });
                    ui.add_space(8.0);
                    ui.vertical_centered(|ui| {
                        if btn(ui, "SAVE AND BACK").clicked() {
                            set.save();
                            m.page = Page::Main;
                        }
                    });
                }
            }
        });
        go
    }
}

fn identity(ui: &mut Ui, set: &mut Settings) {
    ui.label(t!("operator name"));
    ui.text_edit_singleline(&mut set.name);
    ui.end_row();
    ui.label(t!("team / crew"));
    ui.text_edit_singleline(&mut set.team);
    ui.end_row();
    ui.label(t!("desk"));
    egui::ComboBox::from_id_salt("desk").selected_text(t!(set.desk.label())).show_ui(ui, |ui| {
        for d in Desk::ALL {
            ui.selectable_value(&mut set.desk, d, t!(d.label()));
        }
    });
    ui.end_row();
    ui.label(t!("role"));
    egui::ComboBox::from_id_salt("role").selected_text(t!(set.role.label())).show_ui(ui, |ui| {
        for r in Role::ALL {
            ui.selectable_value(&mut set.role, r, t!(r.label()));
        }
    });
    ui.end_row();
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        match &mut self.screen {
            Screen::Station(app) => {
                app.ui(ui, frame);
                if app.wants_menu() {
                    // keep what the operator changed in the station
                    app.export_settings(&mut self.settings);
                    self.settings.save();
                    app.shutdown();
                    self.screen = Screen::Menu(MenuState::new());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title("TOKSIM".into()));
                }
            }
            Screen::Menu(_) => {
                if let Some(go) = self.menu(ui) {
                    self.settings.save();
                    let label = self.settings.desk.label();
                    match self.start(&ctx, go) {
                        Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("TOKSIM site control - {label}"))),
                        Err(e) => {
                            if let Screen::Menu(m) = &mut self.screen {
                                m.error = Some(e);
                            }
                        }
                    }
                }
            }
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Screen::Station(app) = &mut self.screen {
            app.export_settings(&mut self.settings);
            app.on_exit(gl);
        }
        self.settings.save();
    }
}
