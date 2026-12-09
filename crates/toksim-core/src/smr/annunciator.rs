//! Hard-wired lightbox annunciator of the 1990s SMR control room (ISA-18.1
//! ringback sequence): every window is equal, there are no priorities, no
//! shelving and no cause/response text on the board; the operator looks the
//! window up in the alarm response procedure (ARP) binder.  A separate
//! first-out panel latches the first reactor trip signal.
//!
//! Sequence per window:
//!   NORMAL --condition--> ALERT (fast flash, bell)
//!   ALERT --ACK--> ACK (steady) ; ALERT that clears before ACK stays flashing
//!   ACK --condition clears--> RINGBACK (slow flash, ringback buzzer)
//!   RINGBACK --RESET--> NORMAL
use serde::{Deserialize, Serialize};

use super::view::SmrView;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WinState {
    Normal,
    Alert,
    Ack,
    Ringback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinKind {
    /// ordinary window (white lens)
    Plain,
    /// reactor trip / ESF actuation (red lens)
    Trip,
    /// first-out panel window
    FirstOut,
}

pub struct Window {
    pub id: &'static str,
    /// lens engraving, lines separated by '|'
    pub text: &'static str,
    pub panel: usize,
    pub kind: WinKind,
    pub cond: fn(&SmrView) -> bool,
    /// alarm response procedure entry
    pub arp: &'static str,
    /// relay pick-up delay [s]
    pub delay: f64,
}

pub const PANELS: [&str; 5] = ["A  REACTOR / RCS", "B  PRZR / CVCS / RCP", "C  STEAM / FEED / TURBINE", "D  ECCS / CONTAINMENT / ELEC", "FIRST OUT"];

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Annunciator {
    pub state: Vec<WinState>,
    pending: Vec<f64>,
    /// windows that alerted since the last ack (for the bell)
    pub bell: bool,
    pub buzzer: bool,
    /// seconds of ringback buzzer left (a short burst per cleared window)
    #[serde(default)]
    pub buzz_left: f64,
    /// first-out window index once a trip has occurred
    pub first_out: Option<usize>,
    pub lamp_test: f64,
    pub alerts_total: u64,
    pub serial: u64,
}

impl Annunciator {
    pub fn new() -> Self {
        let n = windows().len();
        Self { state: vec![WinState::Normal; n], pending: vec![0.0; n], ..Default::default() }
    }

    fn fit(&mut self) {
        let n = windows().len();
        if self.state.len() != n {
            self.state.resize(n, WinState::Normal);
        }
        if self.pending.len() != n {
            self.pending.resize(n, 0.0);
        }
    }

    /// Evaluate all windows; returns the windows that went into ALERT.
    pub fn step(&mut self, v: &SmrView, dt: f64) -> Vec<usize> {
        self.fit();
        let mut new = Vec::new();
        if self.lamp_test > 0.0 {
            self.lamp_test -= dt;
        }
        self.buzz_left = (self.buzz_left - dt).max(0.0);
        for (i, w) in windows().iter().enumerate() {
            let on = (w.cond)(v);
            if on {
                self.pending[i] += dt;
            } else {
                self.pending[i] = 0.0;
            }
            let active = on && self.pending[i] >= w.delay;
            let st = self.state[i];
            self.state[i] = match (st, active) {
                (WinState::Normal, true) | (WinState::Ringback, true) => {
                    new.push(i);
                    WinState::Alert
                }
                (WinState::Ack, false) => {
                    self.buzz_left = 4.0;
                    WinState::Ringback
                }
                (s, _) => s,
            };
        }
        self.buzzer = self.buzz_left > 0.0;
        if !new.is_empty() {
            self.bell = true;
            self.alerts_total += new.len() as u64;
            self.serial += 1;
            if self.first_out.is_none() {
                let ws = windows();
                let pick = new
                    .iter()
                    .copied()
                    .find(|&i| ws[i].kind == WinKind::FirstOut && ws[i].id == v.first_out)
                    .or_else(|| new.iter().copied().find(|&i| ws[i].kind == WinKind::FirstOut));
                self.first_out = pick;
            }
        }
        new
    }

    pub fn silence(&mut self) {
        self.bell = false;
        self.buzzer = false;
        self.buzz_left = 0.0;
    }

    pub fn acknowledge(&mut self) {
        self.bell = false;
        for i in 0..self.state.len() {
            if self.state[i] == WinState::Alert {
                self.state[i] = WinState::Ack;
            }
        }
        self.serial += 1;
    }

    /// Reset clears ringback windows (and the first-out memory if its window is clear).
    pub fn reset(&mut self, v: &SmrView) {
        self.buzzer = false;
        self.buzz_left = 0.0;
        let ws = windows();
        for i in 0..self.state.len() {
            if self.state[i] == WinState::Ringback {
                self.state[i] = WinState::Normal;
            }
            // a window acknowledged while active stays lit until the condition clears
            if self.state[i] == WinState::Ack && !(ws[i].cond)(v) {
                self.state[i] = WinState::Normal;
            }
        }
        if let Some(f) = self.first_out
            && self.state[f] == WinState::Normal
        {
            self.first_out = None;
        }
        self.serial += 1;
    }

    pub fn test(&mut self) {
        self.lamp_test = 5.0;
    }

    pub fn count(&self) -> (usize, usize) {
        let lit = self.state.iter().filter(|s| **s != WinState::Normal).count();
        let unack = self.state.iter().filter(|s| **s == WinState::Alert).count();
        (lit, unack)
    }
}

macro_rules! win {
    ($id:literal, $panel:expr, $kind:ident, $text:literal, $delay:expr, $cond:expr, $arp:literal) => {
        Window { id: $id, text: $text, panel: $panel, kind: WinKind::$kind, cond: $cond, arp: $arp, delay: $delay }
    };
}

/// The window layout.  Order within a panel is the engraving order on the board.
pub fn windows() -> &'static [Window] {
    &WINDOWS
}

static WINDOWS: [Window; 75] = [
    // ---------------------------------------------------------------- panel A
    win!(
        "A-1",
        0,
        Plain,
        "PR HI FLUX|ALERT",
        0.5,
        |v| v.n > 1.03,
        "ARP-A1: power range above 103 %. Check turbine load and Tavg; reduce load or insert rods. Trip setpoint 109 %."
    ),
    win!(
        "A-2",
        0,
        Plain,
        "PR CHANNEL|DEVIATION",
        2.0,
        |v| v.qptr > 1.05,
        "ARP-A2: quadrant power tilt above 1.05. Check rod positions for a misaligned or dropped rod."
    ),
    win!(
        "A-3",
        0,
        Plain,
        "ROD BANK|LO LIMIT",
        1.0,
        |v| v.rod_ril,
        "ARP-A3: control bank below the rod insertion limit. Borate to restore rod position; shutdown margin may be reduced."
    ),
    win!(
        "A-4",
        0,
        Plain,
        "ROD BANK|LO-LO LIMIT",
        1.0,
        |v| v.rods_cb < 0.10 && v.n > 0.05,
        "ARP-A4: control bank at bottom with reactor critical. Emergency borate."
    ),
    win!(
        "A-5",
        0,
        Plain,
        "ROD CONTROL|URGENT FAILURE",
        0.2,
        |v| v.rod_fail,
        "ARP-A5: rod control logic cabinet failure; rods will not move in auto. Place rod control in manual."
    ),
    win!(
        "A-6",
        0,
        Plain,
        "TAVG/TREF|DEVIATION",
        3.0,
        |v| (v.t_avg - v.t_ref).abs() > 2.5 && v.n > 0.15,
        "ARP-A6: Tavg more than 2.5 C from programme. Check rod control and turbine load."
    ),
    win!("A-7", 0, Plain, "RCS TAVG|HI", 2.0, |v| v.t_avg > 312.0, "ARP-A7: Tavg above 312 C. Reduce power; check steam dumps."),
    win!("A-8", 0, Plain, "RCS LOOP|FLOW LO", 1.0, |v| v.flow < 0.90 && v.n > 0.1, "ARP-A8: RCS flow low. Check RCP breakers and amps. Reactor trip at 87 %."),
    win!(
        "A-9",
        0,
        Plain,
        "SUBCOOLING|MARGIN LO",
        2.0,
        |v| v.subcool < 15.0,
        "ARP-A9: core exit subcooling below 15 C (installed 1981 after industry event). Do NOT stop HPI on pressuriser level alone."
    ),
    win!(
        "A-10",
        0,
        Plain,
        "CORE EXIT TC|HI",
        2.0,
        |v| v.t_cet > 345.0,
        "ARP-A10: core exit thermocouples above 345 C. Verify RCS inventory and heat sink. Inadequate core cooling above 650 C."
    ),
    win!(
        "A-11",
        0,
        Plain,
        "SR HI FLUX|AT SHUTDOWN",
        1.0,
        |v| v.shutdown && v.n > 1e-6 && v.sur > 0.05,
        "ARP-A11: flux rising with reactor shut down. Possible boron dilution: stop all dilution, emergency borate."
    ),
    win!("A-12", 0, Plain, "RCS ACTIVITY|HI", 5.0, |v| v.rcs_activity > 30.0, "ARP-A12: letdown monitor high. Fuel failure suspected; sample RCS."),
    win!("A-13", 0, Plain, "RCS LEAKAGE|HI", 10.0, |v| v.leak_unid > 0.06, "ARP-A13: unidentified leakage above 1 gpm. Perform RCS water inventory balance."),
    win!("A-14", 0, Plain, "RX TRIP|BREAKER OPEN", 0.0, |v| v.tripped, "ARP-A14: reactor trip breakers open. Perform EOP-0 immediate actions."),
    win!(
        "A-15",
        0,
        Plain,
        "RX TRIP|DEMAND NOT MET",
        1.0,
        |v| v.trip_demand && !v.tripped,
        "ARP-A15: trip demand present, breakers closed. MANUAL TRIP. Then emergency borate (ATWS)."
    ),
    win!("A-16", 0, Plain, "XENON|OSC MONITOR", 30.0, |v| v.xe_rate.abs() > 0.05, "ARP-A16: axial offset trending. Informational."),
    // ---------------------------------------------------------------- panel B
    win!("B-1", 1, Plain, "PRZR PRESS|HI", 1.0, |v| v.p > 15.9, "ARP-B1: pressuriser pressure above 15.9 MPa. Check sprays; PORV lifts at 15.9."),
    win!("B-2", 1, Plain, "PRZR PRESS|LO", 1.0, |v| v.p < 15.0, "ARP-B2: pressuriser pressure below 15.0 MPa. Check heaters, spray valves, PORV."),
    win!(
        "B-3",
        1,
        Plain,
        "PRZR LEVEL|HI",
        2.0,
        |v| v.pzr_level > 0.70,
        "ARP-B3: pressuriser level high. Reduce charging. CAUTION: level may be high due to steam voids in the RCS."
    ),
    win!("B-4", 1, Plain, "PRZR LEVEL|LO", 2.0, |v| v.pzr_level < 0.20, "ARP-B4: pressuriser level below 20 %. Increase charging; heaters cut out at 14 %."),
    win!(
        "B-5",
        1,
        Plain,
        "PRZR HTRS|OFF / TRIPPED",
        2.0,
        |v| !v.heaters_on && v.pzr_level > 0.15 && v.p < 15.3,
        "ARP-B5: heaters off with pressure low. Check heater breakers."
    ),
    win!(
        "B-6",
        1,
        Plain,
        "PORV|OPEN",
        0.0,
        |v| v.porv_demand,
        "ARP-B6: PORV OPEN DEMAND. NOTE: light shows solenoid demand, not valve position. Check discharge temperature and PRT."
    ),
    win!(
        "B-7",
        1,
        Plain,
        "PORV / SV|DISCH TEMP HI",
        1.0,
        |v| v.tailpipe > 90.0,
        "ARP-B7: relief line temperature above 90 C. Known seat leakage gives 80-90 C. Check PRT pressure and level trend."
    ),
    win!("B-8", 1, Plain, "PRT PRESS|HI", 1.0, |v| v.prt_p > 0.3, "ARP-B8: relief tank pressure high. A relief valve is passing. Rupture disk 0.85 MPa."),
    win!("B-9", 1, Plain, "PRT|LEVEL HI", 2.0, |v| v.prt_level > 0.80, "ARP-B9: relief tank level high."),
    win!("B-10", 1, Plain, "CHARGING|FLOW LO", 3.0, |v| v.charging < 1.0 && !v.si, "ARP-B10: charging flow low. Check charging pumps and VCT level."),
    win!("B-11", 1, Plain, "LETDOWN|ISOLATED", 2.0, |v| !v.letdown, "ARP-B11: letdown isolated."),
    win!(
        "B-12",
        1,
        Plain,
        "BORIC ACID|HEAT TRACE TRBL",
        0.0,
        |v| v.heat_trace_trouble,
        "ARP-B12: boric acid heat trace circuit trouble. Known nuisance alarm (WO open since 2017). Check BA line temperature locally."
    ),
    win!("B-13", 1, Plain, "BORON|DILUTION IN PROG", 0.5, |v| v.diluting, "ARP-B13: primary water addition in progress. Verify the batch is intended."),
    win!("B-14", 1, Plain, "RCP A|TROUBLE", 1.0, |v| v.rcp_trouble[0], "ARP-B14: RCP A vibration, seal or breaker trouble. Stop the pump above 20 mils."),
    win!("B-15", 1, Plain, "RCP B|TROUBLE", 1.0, |v| v.rcp_trouble[1], "ARP-B15: RCP B vibration, seal or breaker trouble."),
    win!(
        "B-16",
        1,
        Plain,
        "RCP SEAL|LEAKOFF HI",
        2.0,
        |v| v.seal_leak > 0.3,
        "ARP-B16: RCP seal leakoff high. Restore seal injection or CCW to thermal barrier."
    ),
    win!("B-17", 1, Plain, "CCW HX|DP HI", 0.0, |v| v.ccw_dp_hi, "ARP-B17: CCW heat exchanger fouling. Standing alarm (HX cleaning deferred to outage)."),
    // ---------------------------------------------------------------- panel C
    win!(
        "C-1",
        2,
        Plain,
        "SG A LEVEL|HI / LO",
        2.0,
        |v| v.sg_level[0] > 0.70 || v.sg_level[0] < 0.35,
        "ARP-C1: SG A level deviation. Below 15 % power feedwater control is unstable in AUTO: take MANUAL."
    ),
    win!(
        "C-2",
        2,
        Plain,
        "SG B LEVEL|HI / LO",
        2.0,
        |v| v.sg_level[1] > 0.70 || v.sg_level[1] < 0.35,
        "ARP-C2: SG B level deviation. Below 15 % power feedwater control is unstable in AUTO: take MANUAL."
    ),
    win!("C-3", 2, Plain, "SG A STM/FW|MISMATCH", 3.0, |v| (v.steam_flow[0] - v.fw_flow[0]).abs() > 0.15, "ARP-C3: steam/feed mismatch SG A."),
    win!("C-4", 2, Plain, "SG B STM/FW|MISMATCH", 3.0, |v| (v.steam_flow[1] - v.fw_flow[1]).abs() > 0.15, "ARP-C4: steam/feed mismatch SG B."),
    win!(
        "C-5",
        2,
        Plain,
        "MAIN STEAM|LINE RAD HI",
        2.0,
        |v| v.msl_rad,
        "ARP-C5: main steam line radiation high. STEAM GENERATOR TUBE LEAK. Identify and isolate the ruptured SG (EOP-3)."
    ),
    win!("C-6", 2, Plain, "COND AIR EJ|RAD HI", 2.0, |v| v.air_ej_rad, "ARP-C6: condenser air ejector radiation high. Primary-to-secondary leakage."),
    win!(
        "C-7",
        2,
        Plain,
        "STEAM HDR|PRESS LO",
        2.0,
        |v| v.p_steam_min < 5.0,
        "ARP-C7: steam header pressure low. Check for steam line break; MSIV closure at 4.0 MPa."
    ),
    win!("C-8", 2, Plain, "SG PORV|OPEN", 0.5, |v| v.sg_porv_open, "ARP-C8: SG atmospheric relief open."),
    win!("C-9", 2, Plain, "MSIV|CLOSED", 0.5, |v| v.msiv_closed, "ARP-C9: one or more MSIVs closed."),
    win!("C-10", 2, Plain, "MFW PUMP|TRIP", 0.5, |v| v.mfw_trip, "ARP-C10: main feedwater pump trip. Reduce load to 60 % on one pump."),
    win!("C-11", 2, Plain, "AFW|PUMP RUNNING", 0.5, |v| v.afw_running, "ARP-C11: auxiliary feedwater running."),
    win!(
        "C-12",
        2,
        Plain,
        "TD AFW|OVERSPEED TRIP",
        0.0,
        |v| v.tdafw_trip,
        "ARP-C12: turbine-driven AFW tripped on overspeed. Known governor problem; reset locally (trip throttle valve)."
    ),
    win!(
        "C-13",
        2,
        Plain,
        "TURBINE|TRIP",
        0.0,
        |v| v.turb_tripped && v.was_online,
        "ARP-C13: turbine trip. Reactor trips above 10 % power. Verify steam dumps."
    ),
    win!("C-14", 2, Plain, "CONDENSER|VACUUM LO", 2.0, |v| !v.cond_avail, "ARP-C14: condenser unavailable. Steam dumps blocked."),
    win!("C-15", 2, Plain, "GEN|BREAKER OPEN", 0.0, |v| !v.gen_online && v.was_online, "ARP-C15: generator breaker open."),
    win!("C-16", 2, Plain, "CST|LEVEL LO", 5.0, |v| v.cst < 0.25, "ARP-C16: condensate storage tank low. AFW suction: align service water (manual)."),
    // ---------------------------------------------------------------- panel D
    win!(
        "D-1",
        3,
        Trip,
        "SAFETY|INJECTION",
        0.0,
        |v| v.si,
        "ARP-D1: safety injection actuated. EOP-0. Do not terminate SI unless the termination criteria are met (subcooling > 15 C)."
    ),
    win!("D-2", 3, Plain, "HPI PUMP|RUNNING", 0.0, |v| v.hpi_running, "ARP-D2: high pressure injection running."),
    win!("D-3", 3, Plain, "ACCUM|DISCHARGING", 0.5, |v| v.acc_flow > 1.0, "ARP-D3: accumulator injection. RCS below 4.2 MPa."),
    win!(
        "D-4",
        3,
        Plain,
        "RWST|LEVEL LO",
        2.0,
        |v| v.rwst < 0.25,
        "ARP-D4: RWST low. SWITCH ECCS SUCTION TO SUMP (manual, ES-1.3). Pumps lose suction when empty."
    ),
    win!("D-5", 3, Plain, "CONT PRESS|HI", 1.0, |v| v.cont_p > 0.115, "ARP-D5: containment pressure high."),
    win!("D-6", 3, Trip, "CONT SPRAY|ACTUATED", 0.0, |v| v.cs_running, "ARP-D6: containment spray running."),
    win!("D-7", 3, Plain, "CONT SUMP|LEVEL HI", 5.0, |v| v.sump > 0.02, "ARP-D7: containment sump level rising. Leakage inside containment."),
    win!("D-8", 3, Plain, "CONT RAD|HI", 2.0, |v| v.cont_rad > 1.0, "ARP-D8: containment area radiation high. Evacuate containment."),
    win!("D-9", 3, Plain, "CONT H2|ANALYSER HI", 10.0, |v| v.h2_frac > 0.04, "ARP-D9: containment hydrogen above 4 %. No recombiners installed. Notify TSC."),
    win!("D-10", 3, Plain, "CONT ISOL|VALVE OPEN", 3.0, |v| v.cont_isol_open && v.si, "ARP-D10: containment isolation valve not closed after phase A."),
    win!("D-11", 3, Plain, "EDG|RUNNING", 1.0, |v| v.edg_running, "ARP-D11: emergency diesel running."),
    win!("D-12", 3, Plain, "EDG|FAIL TO START", 0.0, |v| v.edg_failed, "ARP-D12: EDG failed to start. Single train: 1E bus has no backup. Attempt restart."),
    win!(
        "D-13",
        3,
        Plain,
        "4KV BUS 1E|UNDERVOLTAGE",
        1.0,
        |v| !v.bus_1e,
        "ARP-D13: 1E bus de-energised. ECCS unavailable. STATION BLACKOUT if EDG unavailable (EOP-7)."
    ),
    win!("D-14", 3, Plain, "6.9KV BUS N|UNDERVOLTAGE", 1.0, |v| !v.bus_n, "ARP-D14: non-1E bus lost: RCPs, MFW, condenser lost."),
    win!(
        "D-15",
        3,
        Plain,
        "125V DC|BATT DISCHARGE",
        5.0,
        |v| v.battery_discharging,
        "ARP-D15: station battery discharging. Approx. 2 h at design load. Shed non-essential DC loads."
    ),
    win!("D-16", 3, Plain, "RAD MON|CH 4 FAILURE", 0.0, |v| v.rm4_failed, "ARP-D16: area radiation monitor channel 4 failed. Standing (spare parts on order)."),
    // ---------------------------------------------------------------- first out
    win!("F-1", 4, FirstOut, "PR HI|FLUX", 0.0, |v| v.rps.hi_flux, "First out: power range high flux 109 %."),
    win!("F-2", 4, FirstOut, "PR FLUX|RATE", 0.0, |v| v.rps.flux_rate, "First out: power range positive rate."),
    win!("F-3", 4, FirstOut, "PRZR|PRESS HI", 0.0, |v| v.rps.p_hi, "First out: pressuriser pressure high 16.6 MPa."),
    win!("F-4", 4, FirstOut, "PRZR|PRESS LO", 0.0, |v| v.rps.p_lo, "First out: pressuriser pressure low 12.9 MPa."),
    win!("F-5", 4, FirstOut, "RCS|FLOW LO", 0.0, |v| v.rps.flow_lo, "First out: RCS flow low 87 %."),
    win!("F-6", 4, FirstOut, "SG LEVEL|LO-LO", 0.0, |v| v.rps.sg_lo, "First out: steam generator level low-low 15 %."),
    win!("F-7", 4, FirstOut, "OT DELTA T|(DNB)", 0.0, |v| v.rps.ot_dt, "First out: overtemperature delta-T."),
    win!("F-8", 4, FirstOut, "TURBINE|TRIP", 0.0, |v| v.rps.turb, "First out: turbine trip above P-7."),
    win!("F-9", 4, FirstOut, "SAFETY|INJECTION", 0.0, |v| v.rps.si, "First out: SI actuation."),
    win!("F-10", 4, FirstOut, "MANUAL|TRIP", 0.0, |v| v.rps.manual, "First out: manual reactor trip."),
];
