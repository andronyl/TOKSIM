//! TOKSIM site workstation (egui): the tokamak, the collider and the SMR on
//! one research site, run locally or shared between several stations.
mod aar;
mod bcast;
pub mod chart;
mod disp_col;
mod disp_common;
mod disp_info;
mod disp_ops;
mod disp_plant;
mod disp_plasma;
mod disp_site;
mod disp_util;
mod help;
mod sbr;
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fac {
    Site,
    Tok,
    Col,
    Smr,
    Util,
    Rr,
}

impl Fac {
    pub const ALL: [Fac; 6] = [Fac::Site, Fac::Tok, Fac::Col, Fac::Smr, Fac::Rr, Fac::Util];
    pub fn label(self) -> &'static str {
        match self {
            Fac::Site => "SITE",
            Fac::Tok => "LSC-1 TOKAMAK",
            Fac::Col => "HCR-18 COLLIDER",
            Fac::Smr => "SBR-1 REACTOR",
            Fac::Util => "SITE UTILITIES",
            Fac::Rr => "SRR-1 RESEARCH REACTOR",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Fac::Site => "SITE",
            Fac::Tok => "TOK",
            Fac::Col => "HCR",
            Fac::Smr => "SBR",
            Fac::Util => "UTIL",
            Fac::Rr => "SRR",
        }
    }
    fn idx(self) -> usize {
        self as usize
    }
    fn home(self) -> Disp {
        match self {
            Fac::Site => Disp::SiteOverview,
            Fac::Tok => Disp::Overview,
            Fac::Col => Disp::ColOverview,
            Fac::Smr => Disp::SmrOverview,
            Fac::Util => Disp::UtilElectrical,
            Fac::Rr => Disp::RrOverview,
        }
    }
    fn of_desk(d: Desk) -> Fac {
        match d {
            Desk::Tokamak => Fac::Tok,
            Desk::Collider | Desk::Experiments => Fac::Col,
            Desk::Smr => Fac::Smr,
            Desk::Utilities => Fac::Util,
            Desk::ResearchReactor => Fac::Rr,
            _ => Fac::Site,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Disp {
    SiteOverview,
    Comms,
    Ecc,
    Ops,
    Training,
    UtilElectrical,
    UtilCryo,
    UtilTritium,
    UtilIsotopes,
    UtilServices,
    UtilEnvironment,
    UtilAlarms,
    UtilLog,
    UtilHistorian,
    SmrFuel,
    SmrProcedures,
    ColSns,
    Overview,
    Plasma,
    Profiles,
    Equilibrium,
    Stability,
    Pcs,
    Hcd,
    Fuel,
    Magnets,
    Vacuum,
    Cooling,
    Electrical,
    Safety,
    Power,
    Protection,
    Maintenance,
    TechSpecs,
    Procedures,
    Logs,
    Reports,
    Historian,
    Alarms,
    Settings,
    ColOverview,
    ColBeam,
    ColMagnets,
    ColProtection,
    ColExperiments,
    ColPhysics,
    ColAlarms,
    ColLog,
    ColReports,
    ColHistorian,
    SmrOverview,
    SmrAnnunciator,
    SmrReactor,
    SmrRcs,
    SmrSecondary,
    SmrEccs,
    SmrElectrical,
    SmrSamg,
    SmrLog,
    SmrReports,
    SmrHistorian,
    RrOverview,
    RrExperiments,
    RrAlarms,
    RrLog,
    RrHistorian,
    Offsite,
    Map3d,
    Aar,
    Manual,
}

impl Disp {
    pub fn title(self) -> &'static str {
        use Disp::{
            Aar, Alarms, ColAlarms, ColBeam, ColExperiments, ColHistorian, ColLog, ColMagnets, ColOverview, ColPhysics, ColProtection, ColReports, ColSns,
            Comms, Cooling, Ecc, Electrical, Equilibrium, Fuel, Hcd, Historian, Logs, Magnets, Maintenance, Manual, Map3d, Offsite, Ops, Overview, Pcs, Plasma,
            Power, Procedures, Profiles, Protection, Reports, RrAlarms, RrExperiments, RrHistorian, RrLog, RrOverview, Safety, Settings, SiteOverview,
            SmrAnnunciator, SmrEccs, SmrElectrical, SmrFuel, SmrHistorian, SmrLog, SmrOverview, SmrProcedures, SmrRcs, SmrReactor, SmrReports, SmrSamg,
            SmrSecondary, Stability, TechSpecs, Training, UtilAlarms, UtilCryo, UtilElectrical, UtilEnvironment, UtilHistorian, UtilIsotopes, UtilLog,
            UtilServices, UtilTritium, Vacuum,
        };
        match self {
            SiteOverview => "SITE OVERVIEW",
            Comms => "INTERCOM / STATIONS",
            Ecc => "EMERGENCY CONTROL",
            Ops => "OPERATIONS",
            Training => "TRAINING / SCENARIOS",
            UtilElectrical => "SITE ELECTRICAL",
            UtilCryo => "CRYOPLANT",
            UtilTritium => "TRITIUM & WASTE",
            UtilIsotopes => "ISOTOPES",
            UtilServices => "WATER / FIRE / FLOOD",
            UtilEnvironment => "ENVIRONMENT",
            UtilAlarms => "ALARMS",
            UtilLog => "LOG",
            UtilHistorian => "HISTORIAN",
            SmrFuel => "FUEL CYCLE / OUTAGE",
            SmrProcedures => "PROCEDURES",
            ColSns => "HSN-1 NEUTRONS",
            Overview => "PLANT OVERVIEW",
            Plasma => "PLASMA",
            Profiles => "PROFILES",
            Equilibrium => "EQUILIBRIUM",
            Stability => "STABILITY",
            Pcs => "PULSE / PCS",
            Hcd => "H&CD",
            Fuel => "FUEL & EXHAUST",
            Magnets => "MAGNETS & CRYO",
            Vacuum => "VACUUM",
            Cooling => "COOLING",
            Electrical => "ELECTRICAL",
            Safety => "CONFINEMENT",
            Power => "POWER PLANT",
            Protection => "PROTECTION",
            Maintenance => "MAINTENANCE",
            TechSpecs => "TECH SPECS",
            Procedures => "PROCEDURES",
            Logs => "SHIFT LOG",
            Reports => "EVENT REPORTS",
            Historian => "HISTORIAN",
            Alarms => "ALARMS",
            Settings => "SETTINGS",
            ColOverview => "RING OVERVIEW",
            ColBeam => "BEAM",
            ColMagnets => "MAGNETS & CRYO",
            ColProtection => "MACHINE PROTECTION",
            ColExperiments => "EXPERIMENTS",
            ColPhysics => "PHYSICS",
            ColAlarms => "ALARMS",
            ColLog => "LOGBOOK",
            ColReports => "EVENT REPORTS",
            ColHistorian => "HISTORIAN",
            SmrOverview => "PLANT MIMIC",
            SmrAnnunciator => "ANNUNCIATOR",
            SmrReactor => "REACTOR",
            SmrRcs => "RPV / RECIRC / FEED",
            SmrSecondary => "STEAM / TURBINE",
            SmrSamg => "SAMG / PORTABLE",
            SmrEccs => "ECCS / CONTAINMENT",
            SmrElectrical => "ELECTRICAL / RPS",
            SmrLog => "LOG",
            SmrReports => "EVENT REPORTS",
            SmrHistorian => "HISTORIAN",
            RrOverview => "REACTOR / POOL",
            RrExperiments => "BEAMS / IRRADIATION",
            RrAlarms => "ALARMS",
            RrLog => "LOG",
            RrHistorian => "HISTORIAN",
            Offsite => "OFF-SITE RESPONSE",
            Map3d => "ISLAND MAP 3D",
            Aar => "AFTER-ACTION REVIEW",
            Manual => "MANUAL",
        }
    }

    /// Every display reachable from the facility menus.
    #[cfg(test)]
    pub fn all() -> Vec<Disp> {
        let mut v = Vec::new();
        for f in Fac::ALL {
            for (_, ds) in Disp::groups(f) {
                v.extend(ds.iter().copied());
            }
        }
        v
    }

    pub fn fac(self) -> Fac {
        use Disp::{
            Aar, ColAlarms, ColBeam, ColExperiments, ColHistorian, ColLog, ColMagnets, ColOverview, ColPhysics, ColProtection, ColReports, ColSns, Comms, Ecc,
            Manual, Map3d, Offsite, Ops, RrAlarms, RrExperiments, RrHistorian, RrLog, RrOverview, SiteOverview, SmrAnnunciator, SmrEccs, SmrElectrical,
            SmrFuel, SmrHistorian, SmrLog, SmrOverview, SmrProcedures, SmrRcs, SmrReactor, SmrReports, SmrSamg, SmrSecondary, Training, UtilAlarms, UtilCryo,
            UtilElectrical, UtilEnvironment, UtilHistorian, UtilIsotopes, UtilLog, UtilServices, UtilTritium,
        };
        match self {
            SiteOverview | Comms | Ecc | Ops | Training | Offsite | Map3d | Aar | Manual => Fac::Site,
            RrOverview | RrExperiments | RrAlarms | RrLog | RrHistorian => Fac::Rr,
            UtilElectrical | UtilCryo | UtilTritium | UtilIsotopes | UtilServices | UtilEnvironment | UtilAlarms | UtilLog | UtilHistorian => Fac::Util,
            ColSns | ColOverview | ColBeam | ColMagnets | ColProtection | ColExperiments | ColPhysics | ColAlarms | ColLog | ColReports | ColHistorian => {
                Fac::Col
            }
            SmrFuel | SmrProcedures | SmrOverview | SmrAnnunciator | SmrReactor | SmrRcs | SmrSecondary | SmrEccs | SmrElectrical | SmrSamg | SmrLog
            | SmrReports | SmrHistorian => Fac::Smr,
            _ => Fac::Tok,
        }
    }

    pub(crate) fn groups(f: Fac) -> &'static [(&'static str, &'static [Disp])] {
        use Disp::{
            Aar, Alarms, ColAlarms, ColBeam, ColExperiments, ColHistorian, ColLog, ColMagnets, ColOverview, ColPhysics, ColProtection, ColReports, ColSns,
            Comms, Cooling, Ecc, Electrical, Equilibrium, Fuel, Hcd, Historian, Logs, Magnets, Maintenance, Manual, Map3d, Offsite, Ops, Overview, Pcs, Plasma,
            Power, Procedures, Profiles, Protection, Reports, RrAlarms, RrExperiments, RrHistorian, RrLog, RrOverview, Safety, Settings, SiteOverview,
            SmrAnnunciator, SmrEccs, SmrElectrical, SmrFuel, SmrHistorian, SmrLog, SmrOverview, SmrProcedures, SmrRcs, SmrReactor, SmrReports, SmrSamg,
            SmrSecondary, Stability, TechSpecs, Training, UtilAlarms, UtilCryo, UtilElectrical, UtilEnvironment, UtilHistorian, UtilIsotopes, UtilLog,
            UtilServices, UtilTritium, Vacuum,
        };
        match f {
            Fac::Site => &[("SITE", &[SiteOverview, Comms]), ("EMERGENCY", &[Ecc, Offsite, Map3d]), ("ORGANISATION", &[Ops, Training, Aar, Manual])],
            Fac::Rr => &[("BOARD", &[RrOverview]), ("EXPERIMENTS", &[RrExperiments]), ("INFO", &[RrAlarms, RrLog, RrHistorian])],
            Fac::Util => &[
                ("POWER", &[UtilElectrical]),
                ("PLANT", &[UtilCryo, UtilTritium, UtilIsotopes, UtilServices]),
                ("OUTSIDE", &[UtilEnvironment]),
                ("INFO", &[UtilAlarms, UtilLog, UtilHistorian]),
            ],
            Fac::Tok => &[
                ("L1", &[Overview]),
                ("PLASMA", &[Plasma, Profiles, Equilibrium, Stability, Pcs]),
                ("SYSTEMS", &[Hcd, Fuel, Magnets, Vacuum, Cooling, Electrical, Safety, Power]),
                ("SAFETY", &[Protection, TechSpecs, Procedures]),
                ("PLANT INFO", &[Maintenance, Logs, Reports, Historian, Alarms, Settings]),
            ],
            Fac::Col => &[
                ("L1", &[ColOverview]),
                ("MACHINE", &[ColBeam, ColMagnets, ColProtection]),
                ("RESEARCH", &[ColExperiments, ColPhysics, ColSns]),
                ("INFO", &[ColAlarms, ColLog, ColReports, ColHistorian]),
            ],
            Fac::Smr => &[
                ("BOARD", &[SmrOverview, SmrAnnunciator]),
                ("SYSTEMS", &[SmrReactor, SmrRcs, SmrSecondary, SmrEccs, SmrElectrical, SmrSamg, SmrFuel]),
                ("INFO", &[SmrProcedures, SmrLog, SmrReports, SmrHistorian]),
            ],
        }
    }

    fn has_window(self) -> bool {
        use Disp::{
            ColBeam, ColExperiments, ColMagnets, ColProtection, Cooling, Electrical, Fuel, Hcd, Magnets, Plasma, Power, RrOverview, Safety, SmrEccs, SmrRcs,
            SmrReactor, SmrSecondary, Stability, Vacuum,
        };
        matches!(
            self,
            Plasma
                | Hcd
                | Fuel
                | Magnets
                | Cooling
                | Power
                | Vacuum
                | Stability
                | Electrical
                | Safety
                | ColBeam
                | ColMagnets
                | ColProtection
                | ColExperiments
                | SmrReactor
                | SmrRcs
                | SmrSecondary
                | SmrEccs
                | RrOverview
        )
    }
}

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

fn tok_needs_confirm(c: &Command) -> bool {
    use Command::{
        Bypass, DieselStop, DmsFire, DsTrainStop, FastShutdown, LoopIsolate, PumpDownVessel, PumpStop, StartPulse, TfDeenergise, VentVessel, WorkCancel,
    };
    matches!(
        c,
        StartPulse
            | FastShutdown
            | DmsFire
            | TfDeenergise
            | VentVessel
            | PumpDownVessel
            | LoopIsolate(_, true)
            | PumpStop(..)
            | DieselStop(_)
            | Bypass(_, true)
            | WorkCancel(_)
            | DsTrainStop(_)
    )
}

fn needs_confirm(c: &SiteCommand) -> bool {
    match c {
        SiteCommand::Tok(c) => tok_needs_confirm(c),
        SiteCommand::Col(c) => c.needs_confirm(),
        SiteCommand::Smr(c) => c.needs_confirm(),
        SiteCommand::Util(c) => c.needs_confirm(),
        SiteCommand::SiteGridLoss => true,
        _ => false,
    }
}

pub fn describe_tok(c: &Command) -> String {
    use Command::{
        Bypass, DieselStop, DmsFire, DsTrainStop, FastShutdown, LoopIsolate, PumpDownVessel, PumpStop, StartPulse, TfDeenergise, VentVessel, WorkCancel,
    };
    match c {
        StartPulse => "START PULSE".into(),
        FastShutdown => "FAST SHUTDOWN".into(),
        DmsFire => "FIRE DISRUPTION MITIGATION SYSTEM".into(),
        TfDeenergise => "DE-ENERGISE TF COILS".into(),
        VentVessel => "VENT VACUUM VESSEL TO ATMOSPHERE".into(),
        PumpDownVessel => "START VACUUM VESSEL PUMP-DOWN".into(),
        LoopIsolate(l, _) => format!("ISOLATE {} COOLING LOOP", if *l == 0 { "FIRST WALL" } else { "DIVERTOR" }),
        PumpStop(l, i) => format!("STOP {}-P-{}", if *l == 0 { "FW" } else { "DIV" }, if *i == 0 { "A" } else { "B" }),
        DieselStop(i) => format!("STOP EDG-{}", if *i == 0 { "A" } else { "B" }),
        DsTrainStop(i) => format!("STOP DETRITIATION TRAIN {}", if *i == 0 { "A" } else { "B" }),
        Bypass(f, _) => format!("BYPASS {}", f.tag()),
        WorkCancel(id) => format!("CANCEL WO-{id:06}"),
        other => format!("{other:?}"),
    }
}

fn describe(c: &SiteCommand) -> String {
    match c {
        SiteCommand::Tok(c) => format!("TOKAMAK: {}", describe_tok(c)),
        SiteCommand::Col(c) => format!("COLLIDER: {}", c.describe()),
        SiteCommand::Smr(c) => format!("SBR-1: {}", c.describe()),
        SiteCommand::Util(c) => format!("SITE: {}", c.describe()),
        SiteCommand::Rr(c) => format!("SRR-1: {}", c.describe()),
        other => other.describe(),
    }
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
        // developer aid (screenshots): TOKSIM_SHOW="SITE ELECTRICAL" opens that display
        if let Ok(want) = std::env::var("TOKSIM_SHOW") {
            for f in Fac::ALL {
                for (_, ds) in Disp::groups(f) {
                    if let Some(d) = ds.iter().find(|d| d.title().eq_ignore_ascii_case(&want)) {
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

    // ------------------------------------------------------------- top bar
    fn top_bar(&mut self, ui: &mut Ui, s: &Site, rows: &[disp_site::AlarmRow]) {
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

    fn ack_all(&mut self) {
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

    fn silence(&mut self) {
        if let Some(a) = self.audio.as_mut() {
            a.silence();
        }
        // the SMR bell is a relay on the annunciator: silence it there
        if matches!(self.st.op.desk, Desk::Smr | Desk::Supervisor | Desk::Instructor) {
            self.st.smr(SmrCommand::AnnSilence);
        }
    }

    fn command_bar(&mut self, ui: &mut Ui, s: &Site) {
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
    fn key_params(&mut self, ui: &mut Ui, s: &Site) {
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
    fn bottom(&mut self, ui: &mut Ui, s: &Site, rows: &[disp_site::AlarmRow]) {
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

    fn hotkeys(&mut self, ctx: &egui::Context) {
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

    fn confirm_window(&mut self, ctx: &egui::Context) {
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

    fn central(&mut self, ui: &mut Ui, s: &Site) {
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

fn tok_key_params(e: &Engine) -> Vec<(String, String, &'static str, Lvl)> {
    let v = &e.v;
    let alive = v.plasma;
    let m = &e.cfg.machine;
    let ql = e.cfg.blanket.divertor_q_limit;
    let g = |x: f64, w: f64, t: f64, low: bool| if alive { grade(x, w, t, low) } else { Lvl::Normal };
    let pv = |x: f64| if alive { fmt(x) } else { "---".into() };
    vec![
        ("PLASMA".into(), String::new(), "", Lvl::Normal),
        ("Plasma current".into(), fmt(v.ip), "MA", Lvl::Normal),
        ("Line-avg density".into(), pv(v.nbar), "1e20/m3", Lvl::Normal),
        ("Greenwald fraction".into(), pv(v.fg), "-", g(v.fg, 0.95, 1.05, false)),
        ("Te(0) / Ti(0)".into(), if alive { format!("{:.1} / {:.1}", v.te0, v.ti0) } else { "---".into() }, "keV", Lvl::Normal),
        ("Stored energy".into(), pv(v.w_th), "MJ", Lvl::Normal),
        ("H98(y,2)".into(), pv(v.h98), "-", Lvl::Normal),
        ("Fusion power".into(), pv(v.p_fus), "MW", Lvl::Normal),
        ("Q".into(), pv(v.q_plasma), "-", Lvl::Normal),
        ("Aux heating".into(), fmt(v.p_aux), "MW", Lvl::Normal),
        ("Radiated power".into(), pv(v.p_rad), "MW", Lvl::Normal),
        ("Psep / P_LH".into(), if alive { format!("{:.1} / {:.1}", v.p_sep, v.p_lh) } else { "---".into() }, "MW", Lvl::Normal),
        ("beta_N".into(), pv(v.beta_n), "-", g(v.beta_n, 0.9 * m.beta_n_limit, m.beta_n_limit, false)),
        ("q95".into(), pv(v.q95), "-", g(v.q95, 2.5, 2.0, true)),
        ("Disruption predictor".into(), pv(v.risk), "-", g(v.risk, 0.5, e.pcs.dms_threshold, false)),
        ("EXHAUST".into(), String::new(), "", Lvl::Normal),
        ("Divertor peak q".into(), fmt(v.q_div), "MW/m2", grade(v.q_div, 0.8 * ql, ql, false)),
        ("Target surface".into(), format!("{:.0}", v.t_surf), "C", grade(v.t_surf, 1300.0, 3420.0, false)),
        ("PLANT".into(), String::new(), "", Lvl::Normal),
        ("Toroidal field".into(), fmt(v.b0), "T", Lvl::Normal),
        ("TF margin".into(), fmt(v.tf_margin), "K", if v.tf_on { grade(v.tf_margin, 1.0, 0.3, true) } else { Lvl::Normal }),
        ("CS flux".into(), format!("{:.1}", v.cs_frac * 100.0), "%", Lvl::Normal),
        ("Vessel pressure".into(), format!("{:.2e}", v.vv_pressure), "Pa", grade(v.vv_pressure, 1e-3, 1.0, false)),
        ("FW flow / temp".into(), format!("{:.0} / {:.0}", v.fw_flow * 100.0, v.fw_temp), "% / C", grade(v.fw_flow, 0.9, 0.6, true)),
        ("Thermal power".into(), format!("{:.0}", v.p_th), "MWth", Lvl::Normal),
        ("Net electric".into(), format!("{:.1}", v.p_net), "MWe", Lvl::Normal),
        (
            "Class IV / III".into(),
            format!("{} / {}{}", if v.class4 { "ON" } else { "OFF" }, if v.class3a { "A" } else { "-" }, if v.class3b { "B" } else { "-" }),
            "",
            if v.sbo {
                Lvl::Emerg
            } else if !v.class4 {
                Lvl::High
            } else {
                Lvl::Normal
            },
        ),
        ("Vault tritium".into(), format!("{:.2}", v.vault_dac), "DAC", grade(v.vault_dac, 1.0, 10.0, false)),
        ("Stack release".into(), format!("{:.4}", v.stack_release), "g", grade(v.stack_release, 0.01, 0.1, false)),
        ("Open work orders".into(), format!("{}", v.open_work_orders), "", Lvl::Normal),
        (
            "LCOs entered".into(),
            format!("{}", v.lco_entered),
            "",
            if v.lco_overdue > 0 {
                Lvl::High
            } else if v.lco_entered > 0 {
                Lvl::Med
            } else {
                Lvl::Normal
            },
        ),
    ]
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

/// Install the signal handler once: save the local site (if any) and exit.
fn install_signal_handler() {
    let _ = ctrlc::set_handler(|| {
        if let Some(site) = menu::CURRENT_SITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone() {
            let s = site.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if s.scenario.is_none() {
                match persist::save_site(&s) {
                    Ok(p) => eprintln!("toksim: site saved ({})", p.display()),
                    Err(err) => eprintln!("toksim: {err}"),
                }
            }
        }
        std::process::exit(0);
    });
}

fn native_options(title: String) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([1680.0, 1020.0])
            .with_min_inner_size([960.0, 640.0])
            .with_app_id("toksim"),
        ..Default::default()
    }
}

/// Start with the main menu.
pub fn run_menu(mute: bool) -> i32 {
    install_signal_handler();
    let mut set = menu::Settings::load();
    if mute {
        set.mute = true;
    }
    match eframe::run_native("toksim", native_options("TOKSIM".into()), Box::new(move |cc| Ok(Box::new(menu::Shell::new(&cc.egui_ctx, set, None))))) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("toksim: cannot open the workstation: {e}");
            1
        }
    }
}

pub fn run(launch: Launch, op: Operator, mute: bool) -> i32 {
    let (link, msg) = match launch {
        Launch::Local { cfg, fresh, speed, host } => {
            let (mut site, msg) = persist::load_site(cfg, fresh);
            // developer aid (screenshots, demos): TOKSIM_EXERCISE=<scenario id> starts that
            // scenario, TOKSIM_ADVANCE=<seconds> runs it on before the window opens
            if let Ok(id) = std::env::var("TOKSIM_EXERCISE")
                && let Ok(s) = toksim_core::scenario::start(&id, 7)
            {
                site = s;
            }
            if let Some(secs) = std::env::var("TOKSIM_ADVANCE").ok().and_then(|v| v.parse::<f64>().ok()) {
                site.advance(secs);
            }
            let sim = match Sim::start(site) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("toksim: cannot start the simulation thread: {e}");
                    return 2;
                }
            };
            sim.ctrl().speed = speed;
            let mut link = Link::Local { sim, server: None };
            let mut msg = msg;
            if let Some((bind, pw)) = host {
                match link.host(&bind, &pw, &op) {
                    Ok(m) => msg = m,
                    Err(e) => {
                        eprintln!("toksim: {e}");
                        return 1;
                    }
                }
            }
            (link, msg)
        }
        Launch::Join { server, password } => match Client::connect(&server, &op, &password) {
            Ok(c) => {
                let m = format!("joined the site at {} as {} ({})", c.server, op.desk.label(), op.role.label());
                (Link::Remote { client: c }, m)
            }
            Err(e) => {
                eprintln!("toksim: {e}");
                return 1;
            }
        },
    };
    install_signal_handler();
    let title = format!("TOKSIM site control - {}", op.desk.label());
    let mut set = menu::Settings::load();
    set.name.clone_from(&op.name);
    set.desk = op.desk;
    set.role = op.role;
    set.team.clone_from(&op.team);
    match eframe::run_native(
        "toksim",
        native_options(title),
        Box::new(move |cc| {
            let app = TokApp::new(&cc.egui_ctx, link, op, mute, msg, &set);
            Ok(Box::new(menu::Shell::new(&cc.egui_ctx, set, Some(app))))
        }),
    ) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("toksim: cannot open the workstation: {e}");
            1
        }
    }
}
