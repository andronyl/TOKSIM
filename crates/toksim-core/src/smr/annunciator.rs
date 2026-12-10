//! SBR-1 annunciator panels in the Japanese convention: red windows for major
//! faults (重故障), amber for minor faults (軽故障) and white for status, with
//! an electronic chime instead of a bell; the operator finds the response in
//! the alarm response procedure (警報処置手順). A first-out panel latches the
//! first scram signal.
//!
//! Sequence per window:
//!   NORMAL --condition--> ALERT (fast flash, bell)
//!   ALERT --ACK--> ACK (steady) ; ALERT that clears before ACK stays flashing
//!   ACK --condition clears--> RINGBACK (slow flash, ringback buzzer)
//!   RINGBACK --RESET--> NORMAL
use serde::{Deserialize, Serialize};

use super::view::SmrView;
use super::{DW_HI_P, EdgState, L1_5, L2, L3, L4, L7, L8, ModeSwitch, RhrMode, TurbineState};

/// Window sequence state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WinState {
    /// dark
    Normal,
    /// fast flash, chime
    Alert,
    /// steady
    Ack,
    /// slow flash after the condition clears
    Ringback,
}

/// Lens colour class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinKind {
    /// major fault (red lens, 重故障)
    Major,
    /// minor fault (amber lens, 軽故障)
    Minor,
    /// status (white lens)
    Status,
    /// first-out panel window
    FirstOut,
}

/// An annunciator window.
pub struct Window {
    /// window id
    pub id: &'static str,
    /// lens engraving, lines separated by '|'
    pub text: &'static str,
    /// panel index
    pub panel: usize,
    /// lens class
    pub kind: WinKind,
    /// alarm condition
    pub cond: fn(&SmrView) -> bool,
    /// alarm response procedure entry
    pub arp: &'static str,
    /// relay pick-up delay [s]
    pub delay: f64,
}

/// Panel names.
pub const PANELS: [&str; 5] = ["A  REACTOR / NMS / RODS", "B  RPV / RECIRC / FEEDWATER", "C  STEAM / TURBINE", "D  ECCS / CONTAINMENT / ELEC", "FIRST OUT"];

/// The annunciator.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Annunciator {
    /// window states
    pub state: Vec<WinState>,
    pending: Vec<f64>,
    /// windows that alerted since the last ack (the chime sounds)
    pub bell: bool,
    /// ringback buzzer
    pub buzzer: bool,
    /// seconds of ringback buzzer left (a short burst per cleared window)
    #[serde(default)]
    pub buzz_left: f64,
    /// first-out window index once a trip has occurred
    pub first_out: Option<usize>,
    /// lamp test time left [s]
    pub lamp_test: f64,
    /// alerts counted
    pub alerts_total: u64,
    /// change serial
    pub serial: u64,
}

impl Annunciator {
    /// All windows dark.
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
    /// Advance; returns windows that newly alerted.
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

    /// Silence the chime.
    pub fn silence(&mut self) {
        self.bell = false;
        self.buzzer = false;
        self.buzz_left = 0.0;
    }

    /// Acknowledge flashing windows.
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

    /// Lamp test.
    pub fn test(&mut self) {
        self.lamp_test = 5.0;
    }

    /// (lit, unacknowledged)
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

/// The window layout. Order within a panel is the engraving order on the board.
pub fn windows() -> &'static [Window] {
    &WINDOWS
}

fn mode(v: &SmrView) -> ModeSwitch {
    v.mode.unwrap_or(ModeSwitch::Run)
}

static WINDOWS: [Window; 74] = [
    // ---------------------------------------------------------------- panel A: reactor, NMS, rods
    win!(
        "A-1",
        0,
        Major,
        "APRM|UPSCALE TRIP",
        0.0,
        |v| v.rps.aprm_hi || v.rps.aprm_setdown,
        "ARP-A1: APRM high flux trip. Verify scram (all rods in, APRM downscale). If not: ATWS, EOP RC/Q."
    ),
    win!(
        "A-2",
        0,
        Minor,
        "APRM|UPSCALE ALARM",
        1.0,
        |v| v.aprm > v.aprm_block,
        "ARP-A2: APRM above the flow-biased rod block line. Reduce power with recirculation flow; stay off the high rod lines."
    ),
    win!(
        "A-3",
        0,
        Minor,
        "APRM|DOWNSCALE",
        2.0,
        |v| mode(v) == ModeSwitch::Run && v.aprm < 5.0 && !v.tripped,
        "ARP-A3: APRM downscale in RUN. Rod block. Place the mode switch in STARTUP if power is intentionally low."
    ),
    win!("A-4", 0, Major, "IRM|HI-HI TRIP", 0.0, |v| v.rps.irm_hihi, "ARP-A4: IRM high-high. Range up the IRMs earlier; verify scram."),
    win!(
        "A-5",
        0,
        Minor,
        "IRM|UPSCALE",
        0.5,
        |v| mode(v) != ModeSwitch::Run && v.irm.iter().any(|r| *r > 108.0),
        "ARP-A5: IRM upscale rod block. Range up the affected IRM channel."
    ),
    win!(
        "A-6",
        0,
        Minor,
        "IRM|DOWNSCALE",
        1.0,
        |v| mode(v) != ModeSwitch::Run && v.irm.iter().zip(v.irm_range.iter()).any(|(r, g)| *r < 5.0 && *g > 1),
        "ARP-A6: IRM downscale rod block. Range down the IRM."
    ),
    win!("A-7", 0, Minor, "SRM|UPSCALE", 0.5, |v| v.srm > 1e5, "ARP-A7: SRM above 1E5 cps. Rod block. Retract the SRMs once the IRMs are on range 3 or above."),
    win!(
        "A-8",
        0,
        Status,
        "SRM|PERIOD SHORT",
        1.0,
        |v| v.sur > 1.0 && v.aprm < 5.0,
        "ARP-A8: startup rate above 1 decade per minute. Stop rod withdrawal; insert the last notch if the period keeps shortening."
    ),
    win!("A-9", 0, Major, "OPRM|TRIP", 0.0, |v| v.rps.oprm, "ARP-A9: OPRM trip: core-wide power oscillation. Verify scram. Exit the exclusion region."),
    win!(
        "A-10",
        0,
        Minor,
        "OPRM|ENABLED",
        2.0,
        |v| v.oprm_armed,
        "ARP-A10: OPRM armed (power above 25 %, flow below 60 %). Operating close to the exclusion region: raise flow or insert rods."
    ),
    win!(
        "A-11",
        0,
        Major,
        "POWER|OSCILLATION",
        3.0,
        |v| v.osc_pp > 15.0,
        "ARP-A11: LPRM oscillations above 15 % peak to peak. IMMEDIATELY insert control rods per the stability procedure or scram."
    ),
    win!(
        "A-12",
        0,
        Minor,
        "ROD|BLOCK",
        0.5,
        |v| !v.rod_blocks.is_empty() && !v.tripped && mode(v) != ModeSwitch::Shutdown,
        "ARP-A12: rod withdrawal block. See the rod block list on the REACTOR display."
    ),
    win!(
        "A-13",
        0,
        Minor,
        "RWM|INSERT ERROR",
        0.5,
        |v| v.rwm_active && v.rwm_errors > 0,
        "ARP-A13: rod worth minimiser insert error. Return the group to the sequence before withdrawing further."
    ),
    win!(
        "A-14",
        0,
        Minor,
        "MCPR|LIMIT",
        2.0,
        |v| v.mflcpr > 1.0 && v.aprm > 20.0,
        "ARP-A14: MFLCPR above 1.0. Reduce power with recirculation flow; core engineer to review the rod pattern."
    ),
    win!(
        "A-15",
        0,
        Minor,
        "LHGR|MAPLHGR LIMIT",
        2.0,
        |v| (v.mflpd > 1.0 || v.maprat > 1.0) && v.aprm > 20.0,
        "ARP-A15: LHGR or MAPLHGR above the limit. Reduce power; insert the deep rods one notch."
    ),
    win!(
        "A-16",
        0,
        Major,
        "SCRAM DISCH VOL|LEVEL HIGH",
        1.0,
        |v| v.sdv > 0.6 && !v.tripped,
        "ARP-A16: scram discharge volume high: scram. Check the SDV vent and drain valves."
    ),
    win!(
        "A-17",
        0,
        Major,
        "ATWS|ARI / RPT",
        0.0,
        |v| v.ari,
        "ARP-A17: alternate rod insertion and ATWS recirculation pump trip actuated. EOP RC/Q: inhibit ADS, inject SLC before the pool reaches the HCTL, lower level."
    ),
    win!("A-18", 0, Major, "SLC|INJECTING", 0.0, |v| v.slc_on, "ARP-A18: standby liquid control injecting. RWCU isolates. Monitor boron and power."),
    win!(
        "A-19",
        0,
        Status,
        "LPRM|DOWNSCALE",
        5.0,
        |v| v.lprm.iter().flatten().any(|x| *x < 3.0) && v.aprm > 20.0,
        "ARP-A19: an LPRM is downscale. Bypass the detector; check APRM operability."
    ),
    // ---------------------------------------------------------------- panel B: RPV, recirculation, feedwater
    win!(
        "B-1",
        1,
        Major,
        "RPV LEVEL|LOW L3",
        0.5,
        |v| v.level_fz < L3,
        "ARP-B1: RPV level L3: scram. Verify feedwater recovers level; FW level set-down after scram."
    ),
    win!(
        "B-2",
        1,
        Major,
        "RPV LEVEL|LOW-LOW L2",
        0.5,
        |v| v.level_fz < L2,
        "ARP-B2: RPV level L2: RCIC start, recirculation pump trip, RWCU isolation. Verify RCIC injecting."
    ),
    win!(
        "B-3",
        1,
        Major,
        "RPV LEVEL|L1.5 / L1",
        0.5,
        |v| v.level_fz < L1_5,
        "ARP-B3: RPV level L1.5 / L1: MSIVs close, HPCF, LPCI and core spray start, ADS timer. EOP RC/L."
    ),
    win!(
        "B-4",
        1,
        Minor,
        "RPV LEVEL|HIGH L7",
        2.0,
        |v| v.level_fz > L7,
        "ARP-B4: RPV level high. Check feedwater control. Turbine, feed pumps and RCIC trip at L8."
    ),
    win!("B-5", 1, Major, "RPV LEVEL|HIGH L8 TRIP", 0.0, |v| v.level_fz > L8, "ARP-B5: RPV level L8: turbine and feed pumps tripped."),
    win!("B-6", 1, Minor, "RPV LEVEL|LOW L4", 2.0, |v| v.level_fz < L4 && v.level_fz > L3, "ARP-B6: RPV level low. Check feedwater flow against steam flow."),
    win!(
        "B-7",
        1,
        Major,
        "RPV PRESS|HIGH",
        0.5,
        |v| v.p > 7.3,
        "ARP-B7: reactor pressure high. Check the pressure regulator and the bypass valves. Scram at 7.48 MPa."
    ),
    win!(
        "B-8",
        1,
        Minor,
        "RECIRC PUMP|TRIP",
        0.0,
        |v| v.recirc_trip.iter().any(|t| *t),
        "ARP-B8: recirculation pump trip. Check the power-flow map: if in the exclusion region, insert rods IMMEDIATELY."
    ),
    win!("B-9", 1, Status, "RECIRC|FLOW AUTO", 1.0, |v| v.flow_auto, "ARP-B9: master flow controller in automatic (load following)."),
    win!(
        "B-10",
        1,
        Minor,
        "FEED PUMP|TRIP",
        0.0,
        |v| v.fw_trip.iter().any(|t| *t),
        "ARP-B10: feed pump trip. Recirculation runs back to 60 %. Start the standby pump if available."
    ),
    win!("B-11", 1, Minor, "FW CONTROL|MANUAL", 5.0, |v| !v.fw_auto && v.aprm > 5.0, "ARP-B11: feedwater level control in manual."),
    win!(
        "B-12",
        1,
        Minor,
        "FW TEMP|LOW",
        10.0,
        |v| v.t_fw < 170.0 && v.aprm > 70.0,
        "ARP-B12: feedwater temperature low at power: loss of heating raises power. Reduce power 10 %."
    ),
    win!(
        "B-13",
        1,
        Minor,
        "HEATUP RATE|HIGH",
        30.0,
        |v| v.heat_rate.abs() > 55.0 && v.p < 7.2,
        "ARP-B13: heat-up or cooldown rate above 55 C/h (vessel thermal stress limit)."
    ),
    win!("B-14", 1, Status, "RWCU|ISOLATED", 5.0, |v| v.p > 0.5 && !v.tripped && v.boron == 0.0 && v.level < L2, "ARP-B14: reactor water cleanup isolated."),
    win!(
        "B-15",
        1,
        Minor,
        "CRD PUMP|OFF",
        5.0,
        |v| v.crd < 0.5 && v.bus_n,
        "ARP-B15: CRD hydraulic pump not running: no rod motion, scram accumulators not recharged."
    ),
    // ---------------------------------------------------------------- panel C: steam, turbine
    win!(
        "C-1",
        2,
        Major,
        "MSIV|CLOSURE",
        0.0,
        |v| v.msiv.iter().any(|m| *m < 0.9) && v.p > 1.0,
        "ARP-C1: MSIV closure. Pressure control on SRVs; start RCIC. Scram on MSIV closure in RUN."
    ),
    win!(
        "C-2",
        2,
        Major,
        "SRV|OPEN",
        0.5,
        |v| v.srv_open.iter().any(|s| *s),
        "ARP-C2: safety relief valve open. If pressure is below the reset point and the valve stays open: stuck-open SRV procedure; start pool cooling; scram before the pool reaches 43 C."
    ),
    win!("C-3", 2, Major, "ADS|ACTUATED", 0.0, |v| v.ads, "ARP-C3: automatic depressurisation. Low-pressure ECCS injection expected below 1.5 MPa."),
    win!(
        "C-4",
        2,
        Minor,
        "ADS|TIMER RUNNING",
        0.0,
        |v| v.ads_timer > 0.0 && !v.ads,
        "ARP-C4: ADS 120 s timer running. Inhibit only per EOP (ATWS) or if level is recovering."
    ),
    win!(
        "C-5",
        2,
        Major,
        "TURBINE|TRIP",
        0.0,
        |v| v.turbine == Some(TurbineState::Tripped) && v.was_online,
        "ARP-C5: turbine trip. Scram above 30 % power. Verify bypass valves controlling pressure."
    ),
    win!("C-6", 2, Minor, "BYPASS VALVE|OPEN", 3.0, |v| v.bpv > 0.05 && v.gen_online, "ARP-C6: turbine bypass open with the generator on line."),
    win!(
        "C-7",
        2,
        Major,
        "CONDENSER|VACUUM LOW",
        2.0,
        |v| !v.cond_avail && v.p > 1.0,
        "ARP-C7: condenser vacuum low: turbine trip, bypass unavailable, MSIV closure."
    ),
    win!("C-8", 2, Status, "GENERATOR|BREAKER OPEN", 0.0, |v| !v.gen_online && v.was_online, "ARP-C8: generator breaker open."),
    win!("C-9", 2, Minor, "MSL|RADIATION HIGH", 1.0, |v| v.msl_rad, "ARP-C9: main steam line radiation high: fuel failure. MSIVs close."),
    win!("C-10", 2, Minor, "HOTWELL|LEVEL LOW", 5.0, |v| v.hotwell < 0.3, "ARP-C10: condenser hotwell low: feed pumps will lose suction. Align CST makeup."),
    win!(
        "C-11",
        2,
        Status,
        "TURBINE|ROLLING",
        1.0,
        |v| v.turbine == Some(TurbineState::Latched),
        "ARP-C11: turbine latched and rolling. Synchronise at 1500 rpm."
    ),
    // ---------------------------------------------------------------- panel D: ECCS, containment, electrical
    win!("D-1", 3, Major, "ECCS|INITIATION", 0.0, |v| v.eccs_init, "ARP-D1: ECCS initiation (L1 or drywell pressure high). EOP RC and PC."),
    win!(
        "D-2",
        3,
        Minor,
        "RCIC|RUNNING",
        1.0,
        |v| v.rcic_run,
        "ARP-D2: RCIC running. Trips at L8 and restarts at L2. Suction transfers to the pool on CST low."
    ),
    win!("D-3", 3, Major, "RCIC|TRIP", 0.0, |v| v.rcic_trip, "ARP-D3: RCIC tripped. Reset the trip throttle valve locally; check exhaust pressure."),
    win!("D-4", 3, Minor, "HPCF|RUNNING", 1.0, |v| v.hpcf_run, "ARP-D4: high-pressure core flooder running."),
    win!(
        "D-5",
        3,
        Minor,
        "LPCI / CS|INJECTING",
        1.0,
        |v| v.cs > 1.0 || v.rhr_flow.iter().zip(v.rhr_mode.iter()).any(|(f, m)| *f > 1.0 && *m == Some(RhrMode::Lpci)),
        "ARP-D5: low-pressure injection in progress."
    ),
    win!(
        "D-6",
        3,
        Major,
        "DRYWELL|PRESSURE HIGH",
        0.5,
        |v| v.p_dw > DW_HI_P,
        "ARP-D6: drywell pressure high: scram, ECCS initiation, containment isolation. EOP PC."
    ),
    win!(
        "D-7",
        3,
        Minor,
        "DRYWELL|TEMP HIGH",
        5.0,
        |v| v.t_dw > 80.0,
        "ARP-D7: drywell temperature high. Check coolers; drywell spray per EOP PC above 0.11 MPa."
    ),
    win!("D-8", 3, Minor, "SUPP POOL|TEMP HIGH 35 C", 5.0, |v| v.pool_t > 35.0, "ARP-D8: suppression pool above 35 C. Start pool cooling (RHR)."),
    win!(
        "D-9",
        3,
        Major,
        "SUPP POOL|TEMP 43 C SCRAM",
        5.0,
        |v| v.pool_t > 43.0 && !v.tripped && v.aprm > 1.0,
        "ARP-D9: suppression pool above 43 C at power: SCRAM (technical specification)."
    ),
    win!(
        "D-10",
        3,
        Major,
        "SUPP POOL|HCTL",
        5.0,
        |v| v.hctl,
        "ARP-D10: pool temperature above the heat capacity temperature limit: emergency depressurisation (ATWS: lower level, inject SLC first)."
    ),
    win!(
        "D-11",
        3,
        Major,
        "CONT H2/O2|HIGH",
        10.0,
        |v| v.h2_dw > 0.04 || v.h2_ww > 0.04 || v.o2_dw > 0.035,
        "ARP-D11: containment hydrogen above 4 % or oxygen above 3.5 %. SAMG hydrogen control."
    ),
    win!(
        "D-12",
        3,
        Major,
        "R/B HYDROGEN|HIGH",
        10.0,
        |v| v.h2_rb > 0.02,
        "ARP-D12: hydrogen in the reactor building. Open the top vent; verify recombiners; evacuate the building."
    ),
    win!(
        "D-13",
        3,
        Major,
        "FILTERED VENT|FLOW",
        1.0,
        |v| v.fcvs_flow > 0.1,
        "ARP-D13: filtered containment vent in service. Notify the prefecture and the regulator."
    ),
    win!("D-14", 3, Major, "CORE EXIT|TEMP > 650 C", 1.0, |v| v.t_cet > 650.0, "ARP-D14: core exit temperature above 650 C: transition to SAMG."),
    win!("D-15", 3, Status, "EDG|RUNNING", 1.0, |v| v.edg.contains(&Some(EdgState::Running)), "ARP-D15: emergency diesel running."),
    win!(
        "D-16",
        3,
        Major,
        "EDG|FAIL",
        0.0,
        |v| v.edg.contains(&Some(EdgState::Failed)),
        "ARP-D16: emergency diesel failed. Attempt restart; request a power supply truck."
    ),
    win!(
        "D-17",
        3,
        Major,
        "DIV I / II|BUS LOST",
        1.0,
        |v| !v.bus_1e[0] || !v.bus_1e[1],
        "ARP-D17: emergency bus de-energised. Both lost: STATION BLACKOUT procedure."
    ),
    win!("D-18", 3, Minor, "6.9 kV NORMAL|BUS LOST", 1.0, |v| !v.bus_n, "ARP-D18: normal buses lost: recirculation, feedwater and CRD pumps."),
    win!(
        "D-19",
        3,
        Minor,
        "BATTERY|DISCHARGING",
        5.0,
        |v| !v.bus_1e[0] && !v.bus_1e[1] && v.battery < 0.999,
        "ARP-D19: station battery discharging. Shed DC loads to extend to 8 h."
    ),
    win!("D-20", 3, Major, "CONTAINMENT|PRESS > 2 Pd", 2.0, |v| v.p_dw > 0.62, "ARP-D20: containment above twice design pressure: filtered venting (SAMG)."),
    // ---------------------------------------------------------------- first out
    win!("F-1", 4, FirstOut, "APRM|HI", 0.0, |v| v.rps.aprm_hi || v.rps.aprm_setdown, "First out: APRM high flux."),
    win!("F-2", 4, FirstOut, "IRM|HI-HI", 0.0, |v| v.rps.irm_hihi, "First out: IRM high-high."),
    win!("F-3", 4, FirstOut, "RPV PRESS|HI", 0.0, |v| v.rps.p_hi, "First out: reactor pressure high."),
    win!("F-4", 4, FirstOut, "RPV LEVEL|LOW L3", 0.0, |v| v.rps.level_lo, "First out: reactor water level low (L3)."),
    win!("F-5", 4, FirstOut, "MSIV|CLOSURE", 0.0, |v| v.rps.msiv, "First out: MSIV closure."),
    win!("F-6", 4, FirstOut, "TURBINE|STOP VALVE", 0.0, |v| v.rps.tsv, "First out: turbine stop valve closure."),
    win!("F-7", 4, FirstOut, "DRYWELL|PRESS HI", 0.0, |v| v.rps.dw_p, "First out: drywell pressure high."),
    win!("F-8", 4, FirstOut, "OPRM|TRIP", 0.0, |v| v.rps.oprm, "First out: OPRM."),
    win!(
        "F-9",
        4,
        FirstOut,
        "MANUAL /|MODE SW",
        0.0,
        |v| v.rps.manual || v.rps.mode_sd || v.rps.sdv || v.rps.seismic,
        "First out: manual, mode switch, SDV or seismic."
    ),
];
