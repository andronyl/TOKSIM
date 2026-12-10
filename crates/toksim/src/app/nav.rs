//! Facilities and displays: the navigation model of the workstation.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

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
    pub(super) fn idx(self) -> usize {
        self as usize
    }
    pub(super) fn home(self) -> Disp {
        match self {
            Fac::Site => Disp::SiteOverview,
            Fac::Tok => Disp::Overview,
            Fac::Col => Disp::ColOverview,
            Fac::Smr => Disp::SmrOverview,
            Fac::Util => Disp::UtilElectrical,
            Fac::Rr => Disp::RrOverview,
        }
    }
    pub(super) fn of_desk(d: Desk) -> Fac {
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
    Diagnostics,
}

impl Disp {
    pub fn title(self) -> &'static str {
        use Disp::{
            Aar, Alarms, ColAlarms, ColBeam, ColExperiments, ColHistorian, ColLog, ColMagnets, ColOverview, ColPhysics, ColProtection, ColReports, ColSns,
            Comms, Cooling, Diagnostics, Ecc, Electrical, Equilibrium, Fuel, Hcd, Historian, Logs, Magnets, Maintenance, Manual, Map3d, Offsite, Ops, Overview,
            Pcs, Plasma, Power, Procedures, Profiles, Protection, Reports, RrAlarms, RrExperiments, RrHistorian, RrLog, RrOverview, Safety, Settings,
            SiteOverview, SmrAnnunciator, SmrEccs, SmrElectrical, SmrFuel, SmrHistorian, SmrLog, SmrOverview, SmrProcedures, SmrRcs, SmrReactor, SmrReports,
            SmrSamg, SmrSecondary, Stability, TechSpecs, Training, UtilAlarms, UtilCryo, UtilElectrical, UtilEnvironment, UtilHistorian, UtilIsotopes, UtilLog,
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
            Diagnostics => "DIAGNOSTICS",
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
            Aar, ColAlarms, ColBeam, ColExperiments, ColHistorian, ColLog, ColMagnets, ColOverview, ColPhysics, ColProtection, ColReports, ColSns, Comms,
            Diagnostics, Ecc, Manual, Map3d, Offsite, Ops, RrAlarms, RrExperiments, RrHistorian, RrLog, RrOverview, SiteOverview, SmrAnnunciator, SmrEccs,
            SmrElectrical, SmrFuel, SmrHistorian, SmrLog, SmrOverview, SmrProcedures, SmrRcs, SmrReactor, SmrReports, SmrSamg, SmrSecondary, Training,
            UtilAlarms, UtilCryo, UtilElectrical, UtilEnvironment, UtilHistorian, UtilIsotopes, UtilLog, UtilServices, UtilTritium,
        };
        match self {
            SiteOverview | Comms | Ecc | Ops | Training | Offsite | Map3d | Aar | Manual | Diagnostics => Fac::Site,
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
            Comms, Cooling, Diagnostics, Ecc, Electrical, Equilibrium, Fuel, Hcd, Historian, Logs, Magnets, Maintenance, Manual, Map3d, Offsite, Ops, Overview,
            Pcs, Plasma, Power, Procedures, Profiles, Protection, Reports, RrAlarms, RrExperiments, RrHistorian, RrLog, RrOverview, Safety, Settings,
            SiteOverview, SmrAnnunciator, SmrEccs, SmrElectrical, SmrFuel, SmrHistorian, SmrLog, SmrOverview, SmrProcedures, SmrRcs, SmrReactor, SmrReports,
            SmrSamg, SmrSecondary, Stability, TechSpecs, Training, UtilAlarms, UtilCryo, UtilElectrical, UtilEnvironment, UtilHistorian, UtilIsotopes, UtilLog,
            UtilServices, UtilTritium, Vacuum,
        };
        match f {
            Fac::Site => {
                &[("SITE", &[SiteOverview, Comms]), ("EMERGENCY", &[Ecc, Offsite, Map3d]), ("ORGANISATION", &[Ops, Training, Aar, Manual, Diagnostics])]
            }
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

    pub(super) fn has_window(self) -> bool {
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
