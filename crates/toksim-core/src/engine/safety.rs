//! Protection functions, accident progression, equipment failure effects,
//! instructor malfunctions and corrective work.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Engine;
use super::info::EventReport;
use crate::Severity;
use crate::control::alarms::Priority;
use crate::physics::plasma::DisruptionInfo;
use crate::plant::confinement::{TrainState, ZoneId};
use crate::plant::cooling::PumpState;
use crate::plant::electrical::DieselState;
use crate::plant::fire::{FireState, FireZone};
use crate::plant::health::DisruptionDamage;
use crate::plant::heating::HcdState;
use crate::plant::magnets::TfState;
use crate::plant::maintenance::{WorkCondition, WorkOrder, WorkTarget};
use crate::plant::pht::TurbineState;
use crate::plant::reliability::Comp;

// ===================================================================== protection
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProtFn {
    FwFlowLow,
    DivFlowLow,
    VesselPressure,
    LossOfPower,
    CoolantTemp,
    TfMargin,
    CryostatVacuum,
    VaultPressure,
    LocaIsolation,
    FireHcd,
}

impl ProtFn {
    pub const ALL: [ProtFn; 10] = [
        ProtFn::FwFlowLow,
        ProtFn::DivFlowLow,
        ProtFn::VesselPressure,
        ProtFn::LossOfPower,
        ProtFn::CoolantTemp,
        ProtFn::TfMargin,
        ProtFn::CryostatVacuum,
        ProtFn::VaultPressure,
        ProtFn::LocaIsolation,
        ProtFn::FireHcd,
    ];
    /// (tag, condition, action, bypassable)
    pub fn data(self) -> (&'static str, &'static str, &'static str, bool) {
        match self {
            ProtFn::FwFlowLow => ("PPS-01", "first wall coolant flow < 60 % with plasma", "fire DMS, fast shutdown", true),
            ProtFn::DivFlowLow => ("PPS-02", "divertor coolant flow < 60 % with plasma", "fast shutdown (DMS below 30 %)", true),
            ProtFn::VesselPressure => ("PPS-03", "vessel pressure > 1e-2 Pa with plasma", "fire DMS", false),
            ProtFn::LossOfPower => ("PPS-04", "class IV power lost with plasma", "fast shutdown", false),
            ProtFn::CoolantTemp => ("PPS-05", "primary outlet temperature above limit", "fast shutdown", true),
            ProtFn::TfMargin => ("PPS-06", "TF margin < 0.6 K with cryo capacity reduced", "soft stop", true),
            ProtFn::CryostatVacuum => ("SIC-01", "cryostat pressure > 1 Pa with TF energised", "TF fast discharge", false),
            ProtFn::VaultPressure => ("SIC-02", "vault pressure > 2 kPa (ex-vessel break)", "isolate cooling loops", false),
            ProtFn::LocaIsolation => ("SIC-03", "vessel pressure > 5 kPa with in-vessel break", "isolate affected loop", false),
            ProtFn::FireHcd => ("PPS-07", "fire in H&CD power supply hall with plasma", "fast shutdown", true),
        }
    }
    pub fn tag(self) -> &'static str {
        self.data().0
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Protection {
    pub bypass: BTreeMap<ProtFn, bool>,
    pub demand: BTreeMap<ProtFn, bool>,
    timers: BTreeMap<ProtFn, f64>,
    pub trip_latched: bool,
    pub first_out: Option<(f64, String)>,
    pub history: Vec<(f64, ProtFn, bool)>,
}

impl Protection {
    pub fn bypass_count(&self) -> usize {
        self.bypass.values().filter(|b| **b).count()
    }
    pub fn is_bypassed(&self, f: ProtFn) -> bool {
        self.bypass.get(&f).copied().unwrap_or(false)
    }
}

// ===================================================================== malfunctions
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Malfunction {
    NbiSource,
    NbiTrip,
    Gyrotrons,
    IcrhArc,
    VsPs,
    Fringe,
    ValveOpen,
    PelletJam,
    CryoCompressor,
    FwPumpTrip,
    FwPumpsBoth,
    TfQuench,
    TfQuenchUndetected,
    Grid,
    Sbo,
    DieselFailStart,
    TritProc,
    TritLeak,
    WFlake,
    LocaInSmall,
    LocaInLarge,
    LocaEx,
    AirIngress,
    DivCassetteLeak,
    CryostatHe,
    DsFail,
    FireTransformer,
    FireCableA,
    FireHcd,
    HeatSinkLoss,
    TurbineTrip,
    RunawayDisruption,
    Pressuriser,
}

impl Malfunction {
    pub const ALL: [Malfunction; 33] = [
        Malfunction::NbiSource,
        Malfunction::NbiTrip,
        Malfunction::Gyrotrons,
        Malfunction::IcrhArc,
        Malfunction::VsPs,
        Malfunction::Fringe,
        Malfunction::ValveOpen,
        Malfunction::PelletJam,
        Malfunction::CryoCompressor,
        Malfunction::FwPumpTrip,
        Malfunction::FwPumpsBoth,
        Malfunction::TfQuench,
        Malfunction::TfQuenchUndetected,
        Malfunction::Grid,
        Malfunction::Sbo,
        Malfunction::DieselFailStart,
        Malfunction::TritProc,
        Malfunction::TritLeak,
        Malfunction::WFlake,
        Malfunction::LocaInSmall,
        Malfunction::LocaInLarge,
        Malfunction::LocaEx,
        Malfunction::AirIngress,
        Malfunction::DivCassetteLeak,
        Malfunction::CryostatHe,
        Malfunction::DsFail,
        Malfunction::FireTransformer,
        Malfunction::FireCableA,
        Malfunction::FireHcd,
        Malfunction::HeatSinkLoss,
        Malfunction::TurbineTrip,
        Malfunction::RunawayDisruption,
        Malfunction::Pressuriser,
    ];
    /// (key, category, description)
    pub fn data(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Malfunction::NbiSource => ("nbi_source", "H&CD", "NBI: ion source failure (one injector out of service)"),
            Malfunction::NbiTrip => ("nbi_trip", "H&CD", "NBI: high-voltage breakdown trip"),
            Malfunction::Gyrotrons => ("gyrotron", "H&CD", "ECRH: four gyrotrons fail"),
            Malfunction::IcrhArc => ("icrh_arc", "H&CD", "ICRH: antenna arc trip"),
            Malfunction::VsPs => ("vs_ps", "MAGNETS", "PF: vertical stability converter fault"),
            Malfunction::Fringe => ("fringe", "DIAGNOSTICS", "interferometer fringe jump"),
            Malfunction::ValveOpen => ("valve", "FUELLING", "D2 gas valve fails open"),
            Malfunction::PelletJam => ("pellet", "FUELLING", "pellet injector jam"),
            Malfunction::CryoCompressor => ("cryo", "CRYO", "cryoplant main compressor trip (capacity 30 %)"),
            Malfunction::FwPumpTrip => ("pump", "COOLING", "first wall coolant pump B trip"),
            Malfunction::FwPumpsBoth => ("pumps_both", "COOLING", "both first wall coolant pumps trip (loss of flow)"),
            Malfunction::TfQuench => ("quench", "MAGNETS", "TF coil quench"),
            Malfunction::TfQuenchUndetected => ("quench_qds", "MAGNETS", "TF quench with quench detection failed (arc)"),
            Malfunction::Grid => ("grid", "ELECTRICAL", "loss of off-site power"),
            Malfunction::Sbo => ("sbo", "ELECTRICAL", "station blackout: grid loss + both diesels fail to start"),
            Malfunction::DieselFailStart => ("edg_fts", "ELECTRICAL", "diesel A latent fail-to-start"),
            Malfunction::TritProc => ("trit_proc", "TRITIUM", "exhaust processing unavailable"),
            Malfunction::TritLeak => ("trit_leak", "TRITIUM", "tritium plant process leak into tritium building"),
            Malfunction::WFlake => ("w_flake", "PFC", "tungsten flake falls into plasma"),
            Malfunction::LocaInSmall => ("loca_in_s", "IN-VESSEL", "in-vessel coolant leak, small (first wall)"),
            Malfunction::LocaInLarge => ("loca_in_l", "IN-VESSEL", "in-vessel coolant leak, large break (first wall)"),
            Malfunction::LocaEx => ("loca_ex", "COOLING", "ex-vessel coolant pipe break in the vault"),
            Malfunction::AirIngress => ("air", "VACUUM", "air ingress through a cracked port window"),
            Malfunction::DivCassetteLeak => ("div_leak", "IN-VESSEL", "divertor cassette cooling pipe leak"),
            Malfunction::CryostatHe => ("cryostat_he", "CRYO", "TF quench with quench-line relief failed (He into cryostat)"),
            Malfunction::DsFail => ("ds_fail", "CONFINEMENT", "both detritiation trains latent fail-to-start"),
            Malfunction::FireTransformer => ("fire_mt", "FIRE", "fire: main transformer"),
            Malfunction::FireCableA => ("fire_cable", "FIRE", "fire: cable gallery train A"),
            Malfunction::FireHcd => ("fire_hcd", "FIRE", "fire: H&CD power supply hall"),
            Malfunction::HeatSinkLoss => ("heat_sink", "BOP", "loss of ultimate heat sink (cooling towers)"),
            Malfunction::TurbineTrip => ("turbine", "BOP", "turbine-generator trip"),
            Malfunction::RunawayDisruption => ("re_disr", "PLASMA", "unmitigated disruption with runaway beam"),
            Malfunction::Pressuriser => ("pzr", "COOLING", "first wall loop pressuriser heater failure"),
        }
    }
    pub fn key(self) -> &'static str {
        self.data().0
    }
    pub fn category(self) -> &'static str {
        self.data().1
    }
    pub fn description(self) -> &'static str {
        self.data().2
    }
    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.key() == k)
    }
}

impl Engine {
    // ================================================================= main safety step
    pub(crate) fn safety_step(&mut self, dt: f64) {
        if !self.elec.class4 && self.v_cs > 0.0 {
            self.v_cs = 0.0;
        }
        // off-site grid restoration after a grid event
        if !self.elec.grid && self.x.grid_restore > 0.0 && !self.faults.contains(&Malfunction::Grid) && !self.faults.contains(&Malfunction::Sbo) {
            self.x.grid_restore -= dt;
            if self.x.grid_restore <= 0.0 {
                self.elec.grid = true;
                self.rel.restore(Comp::OffsiteGrid);
                self.log.add(self.t, Severity::Info, "ELECTRICAL", "off-site grid restored by the transmission operator");
            }
        }
        self.protection_step(dt);

        self.x.rel_acc += dt;
        if self.x.rel_acc >= 1.0 {
            self.x.rel_acc = 0.0;
            self.reliability_step();
            self.progression_checks();
            self.techspec_step();
        }
        // work management
        let tf_off = self.mag.tf_state == TfState::DeEnergised && self.mag.tf_frac <= 0.0;
        let no_plasma = !self.phase.in_pulse() && !self.plasma_alive();
        let vented = self.vessel.vented;
        let warm = tf_off && (self.mag.tf_temp > 250.0 || !self.mag.coil_ok);
        let done = self.work.step(dt, self.t, |c| match c {
            WorkCondition::Any => true,
            WorkCondition::NoPlasma => no_plasma,
            WorkCondition::TfOff => no_plasma && tf_off,
            WorkCondition::VesselVented => no_plasma && tf_off && vented,
            WorkCondition::MagnetsWarm => warm,
        });
        for wo in done {
            self.complete_work(&wo);
        }
        // event reports
        let due: Vec<usize> = self.info.pending.iter().enumerate().filter(|(_, p)| self.t >= p.due).map(|(i, _)| i).collect();
        for i in due.into_iter().rev() {
            let p = self.info.pending.remove(i);
            self.finalize_report(p);
        }
    }

    fn prot_demand(&mut self, f: ProtFn, cond: bool, delay: f64, dt: f64) -> bool {
        let tm = self.protection.timers.entry(f).or_insert(0.0);
        if cond {
            *tm += dt;
        } else {
            *tm = 0.0;
        }
        let active = cond && *tm >= delay;
        let was = self.protection.demand.get(&f).copied().unwrap_or(false);
        self.protection.demand.insert(f, active);
        if active && !was {
            let (tag, what, action, _) = f.data();
            if self.protection.is_bypassed(f) {
                self.log.add(self.t, Severity::Alarm, "PROTECTION", format!("{tag} demand while BYPASSED: {what}"));
                self.protection.history.push((self.t, f, false));
                return false;
            }
            self.log.add(self.t, Severity::Alarm, "PROTECTION", format!("{tag} TRIP: {what} -> {action}"));
            self.info.soe(self.t, tag, what, true);
            self.protection.trip_latched = true;
            if self.protection.first_out.is_none() {
                self.protection.first_out = Some((self.t, format!("{tag} {what}")));
            }
            self.protection.history.push((self.t, f, true));
            return true;
        }
        false
    }

    fn protection_step(&mut self, dt: f64) {
        let on = self.plasma_on();
        let fwf = self.fw.flow;
        let dvf = self.divc.flow;
        let vvp = self.vessel.pressure();
        let c4 = self.elec.class4;
        let thi = self.pht.t_out > self.pht.t_max();
        let marg = self.mag.tf_margin() < 0.6 && self.mag.cryo_avail < 1.0;
        let crp = self.mag.tf_frac > 0.05 && self.cryostat.pressure > 1.0 && self.mag.tf_state != TfState::FastDischarge;
        let vault = self.conf.zones[0].dp > 2000.0;
        let loca = vvp > 5.0e3 && (self.fw.break_in > 0.0 || self.divc.break_in > 0.0);
        let hcd_fire = self.fire.zones.iter().any(|f| f.zone == FireZone::HcdPowerSupplies && matches!(f.state, FireState::Developing));
        if self.prot_demand(ProtFn::FwFlowLow, on && fwf < 0.6, 0.2, dt) {
            self.pcs.dms_fired = true;
            let _ = self.fast_shutdown("PPS-01 first wall coolant flow low");
            self.info.queue_report(self.t, "Plasma protection trip", "first wall coolant flow low");
        }
        if self.prot_demand(ProtFn::DivFlowLow, on && dvf < 0.6, 0.3, dt) {
            if dvf < 0.3 {
                self.pcs.dms_fired = true;
            }
            let _ = self.fast_shutdown("PPS-02 divertor coolant flow low");
            self.info.queue_report(self.t, "Plasma protection trip", "divertor coolant flow low");
        }
        if self.prot_demand(ProtFn::VesselPressure, on && vvp > 1.0e-2, 0.05, dt) {
            self.pcs.dms_fired = true;
            self.info.queue_report(self.t, "Plasma protection trip", "vacuum vessel pressure high");
        }
        if self.prot_demand(ProtFn::LossOfPower, on && !c4, 0.0, dt) {
            let _ = self.fast_shutdown("loss of off-site power");
            self.info.queue_report(self.t, "Loss of off-site power", "class IV buses de-energised during plasma operation");
        }
        if self.prot_demand(ProtFn::CoolantTemp, on && thi, 0.5, dt) {
            let _ = self.fast_shutdown("primary coolant temperature high");
        }
        if self.prot_demand(ProtFn::TfMargin, on && marg, 0.5, dt) {
            let _ = self.soft_stop("TF temperature margin low");
        }
        if self.prot_demand(ProtFn::CryostatVacuum, crp, 1.0, dt) {
            self.mag.fast_discharge("SIC-01 cryostat vacuum lost");
            self.info.queue_report(self.t, "Magnet fast discharge", "cryostat vacuum lost");
        }
        if self.prot_demand(ProtFn::VaultPressure, vault, 1.0, dt) {
            for i in 0..2 {
                let lp = self.loop_mut(i);
                if lp.break_ex > 0.0 && !lp.isolated {
                    lp.isolated = true;
                    let name = lp.name.clone();
                    self.log.add(self.t, Severity::Alarm, "PROTECTION", format!("SIC-02 isolation valves closed: {name}"));
                }
            }
        }
        if self.prot_demand(ProtFn::LocaIsolation, loca, 2.0, dt) {
            for i in 0..2 {
                let lp = self.loop_mut(i);
                if lp.break_in > 0.0 && !lp.isolated {
                    lp.isolated = true;
                    let name = lp.name.clone();
                    self.log.add(self.t, Severity::Alarm, "PROTECTION", format!("SIC-03 in-vessel break isolation: {name} isolated and draining"));
                }
            }
        }
        if self.prot_demand(ProtFn::FireHcd, on && hcd_fire, 0.0, dt) {
            let _ = self.fast_shutdown("fire in H&CD power supply hall");
        }
        if !self.phase.in_pulse() && !self.plasma_alive() && self.protection.trip_latched && self.phase == super::Phase::Idle {
            // latched until reset by the operator (Command::ResetProtection)
        }
    }

    // ================================================================= reliability
    fn reliability_step(&mut self) {
        let on = self.plasma_on();
        let s = |c: Comp| -> f64 {
            match c {
                Comp::NbiSource | Comp::NbiAccelerator => {
                    if self.nbi.sys.p > 0.5 {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::Gyrotron => {
                    if self.ecrh.sys.p > 0.5 {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::IcrhMatching => {
                    if self.icrh.sys.p > 0.5 {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::VsPowerSupply => {
                    if self.mag.tf_frac > 0.0 {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::FwPumpA => {
                    if self.fw.pumps[0].state == PumpState::Running {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::FwPumpB => {
                    if self.fw.pumps[1].state == PumpState::Running {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::DivPumpA => {
                    if self.divc.pumps[0].state == PumpState::Running {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::DivPumpB => {
                    if self.divc.pumps[1].state == PumpState::Running {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::D2Valve => {
                    if self.phase.in_pulse() {
                        1.0
                    } else {
                        0.2
                    }
                }
                Comp::PelletInjector => {
                    if self.fuel.pellets.freq > 0.0 {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::Interferometer => {
                    if on {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::FirstWallPipe => {
                    if on {
                        1.0 + (100.0 - self.health.first_wall) / 10.0 + f64::from(self.pulse_no) / 500.0
                    } else {
                        0.05
                    }
                }
                Comp::DivertorCassette => {
                    if on {
                        1.0 + self.div.fatigue / 500.0 + f64::from(self.div.melt_events) * 0.5 + (100.0 - self.health.divertor) / 10.0
                    } else {
                        0.05
                    }
                }
                Comp::PortWindow => 1.0 + f64::from(self.health.vdes) * 0.5,
                Comp::Turbine => {
                    if self.pht.turbine_state == TurbineState::Online {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::HcdPowerSupply => {
                    if self.nbi.sys.p + self.ecrh.sys.p + self.icrh.sys.p > 1.0 {
                        1.0
                    } else {
                        0.0
                    }
                }
                Comp::CryostatSeal => 1.0 + f64::from(self.mag.quench_count) * 0.2,
                Comp::DieselA => {
                    if self.elec.diesels[0].state == DieselState::Running {
                        20.0
                    } else {
                        1.0
                    }
                }
                Comp::DieselB => {
                    if self.elec.diesels[1].state == DieselState::Running {
                        20.0
                    } else {
                        1.0
                    }
                }
                _ => 1.0,
            }
        };
        let fails = {
            let t = self.t;
            let mut rng = std::mem::replace(&mut self.rng_rel, crate::rng::Rng::new(0, 0));
            let f = self.rel.step(1.0, t, &mut rng, s);
            self.rng_rel = rng;
            f
        };
        for c in fails {
            self.apply_failure(c, None);
        }
    }

    /// Apply the plant effect of a component failure.  `cause` = consequential cause, if any.
    pub fn apply_failure(&mut self, c: Comp, cause: Option<&str>) {
        let t = self.t;
        if !self.rel.is_failed(c) {
            self.rel.fail(c, t);
        }
        let (tag, desc, _sys, _rate, hours, latent) = c.data();
        if let Some(cs) = cause {
            self.info.note_cause(t, format!("{tag} {desc}: {cs}"));
        }
        let mut wo_cond = WorkCondition::NoPlasma;
        let mut announce = !latent;
        match c {
            Comp::NbiSource => {
                self.nbi.sys.units_ok = self.nbi.sys.units_ok.saturating_sub(1);
                self.nbi.sys.trip("ion source failure");
            }
            Comp::NbiAccelerator => {
                self.nbi.sys.units_ok = self.nbi.sys.units_ok.saturating_sub(1);
                self.nbi.sys.trip("accelerator grid breakdown");
            }
            Comp::Gyrotron => {
                self.ecrh.sys.units_ok = self.ecrh.sys.units_ok.saturating_sub(1);
                self.rel.restore(Comp::Gyrotron);
                wo_cond = WorkCondition::Any;
            }
            Comp::IcrhMatching => {
                self.icrh.sys.units_ok = 0;
                self.icrh.sys.trip("transmission line arc damage");
            }
            Comp::VsPowerSupply => self.mag.vs_ok = false,
            Comp::FwPumpA => self.fw.pumps[0].state = PumpState::Failed,
            Comp::FwPumpB => self.fw.pumps[1].state = PumpState::Failed,
            Comp::DivPumpA => self.divc.pumps[0].state = PumpState::Failed,
            Comp::DivPumpB => self.divc.pumps[1].state = PumpState::Failed,
            Comp::D2Valve => {
                self.fuel.d2.stuck_open = true;
                wo_cond = WorkCondition::Any;
            }
            Comp::PelletInjector => {
                self.fuel.pellets.jammed = true;
                wo_cond = WorkCondition::Any;
            }
            Comp::CryoCompressor => wo_cond = WorkCondition::Any,
            Comp::TorusCryopump => {}
            Comp::QuenchDetection => {
                self.mag.qds_ok = false;
                wo_cond = WorkCondition::TfOff;
            }
            Comp::Interferometer => {
                self.fringe_offset = if self.rng_acc.random() < 0.5 { 0.35 } else { -0.35 };
                wo_cond = WorkCondition::Any;
            }
            Comp::DieselA | Comp::DieselB => {
                let i = usize::from(c != Comp::DieselA);
                self.elec.diesels[i].fail_to_start = true;
                if self.elec.diesels[i].state == DieselState::Running {
                    self.elec.diesels[i].state = DieselState::Failed;
                    announce = true;
                }
                wo_cond = WorkCondition::Any;
            }
            Comp::DetritiationA | Comp::DetritiationB => {
                let i = usize::from(c != Comp::DetritiationA);
                self.conf.ds_fail_to_start[i] = true;
                if self.conf.ds_trains[i] == TrainState::Running {
                    self.conf.ds_trains[i] = TrainState::Failed;
                    announce = true;
                }
                wo_cond = WorkCondition::Any;
            }
            Comp::MainTransformer => {
                self.elec.main_tx[0] = false;
                if self.rng_acc.random() < 0.3 {
                    self.fire.ignite(FireZone::MainTransformer);
                    self.info.note_cause(t, "main transformer internal fault ignited transformer oil");
                }
                wo_cond = WorkCondition::Any;
            }
            Comp::OffsiteGrid => {
                self.elec.grid = false;
                self.x.grid_restore = 900.0 + self.rng_acc.random() * 9000.0;
                announce = false;
                self.info.note_cause(t, "grid fault on the 154 kV connection");
                self.info.queue_report(t, "Loss of off-site power", "154 kV grid fault");
                let _ = announce;
                return;
            }
            Comp::FirstWallPipe => {
                let size = 0.5 + 4.5 * self.rng_acc.random();
                self.start_loca_in(0, size, cause.unwrap_or("first wall cooling channel weld failure"));
                announce = false;
                wo_cond = WorkCondition::VesselVented;
            }
            Comp::DivertorCassette => {
                let size = 0.3 + 2.0 * self.rng_acc.random();
                self.start_loca_in(1, size, cause.unwrap_or("divertor cassette cooling pipe crack"));
                announce = false;
                wo_cond = WorkCondition::VesselVented;
            }
            Comp::PortWindow => {
                let rate = 0.05 * 10f64.powf(2.0 * self.rng_acc.random());
                self.start_air_ingress(rate, cause.unwrap_or("vacuum boundary failure (port window / bellows)"));
                announce = false;
                wo_cond = WorkCondition::VesselVented;
            }
            Comp::CableTrainA | Comp::CableTrainB => {
                let i = usize::from(c != Comp::CableTrainA);
                if self.rng_acc.random() < 0.5 {
                    self.fire.ignite(if i == 0 { FireZone::CableGalleryA } else { FireZone::CableGalleryB });
                    self.info.note_cause(t, format!("cable fault ignited cable insulation in train {}", if i == 0 { "A" } else { "B" }));
                } else {
                    self.elec.class3_lost[i] = true;
                }
                wo_cond = WorkCondition::Any;
            }
            Comp::TritiumProcessing => {
                self.trit.processing_ok = false;
                if self.rng_acc.random() < 0.3 {
                    self.trit.process_leak = 2.0e-4;
                    self.info.queue_report(t, "Tritium plant leak", "isotope separation column leak");
                }
                wo_cond = WorkCondition::Any;
            }
            Comp::Turbine => {
                if self.pht.turbine_state == TurbineState::Online {
                    self.pht.turbine_state = TurbineState::Tripped;
                }
                wo_cond = WorkCondition::Any;
            }
            Comp::QuenchLineRelief => {
                self.cryostat.quench_line_ok = false;
                wo_cond = WorkCondition::TfOff;
            }
            Comp::HcdPowerSupply => {
                if self.rng_acc.random() < 0.1 {
                    self.fire.ignite(FireZone::HcdPowerSupplies);
                }
            }
            Comp::Pressuriser => {
                self.fw.pressuriser_ok = false;
                wo_cond = WorkCondition::Any;
            }
            Comp::CryostatSeal => {
                self.cryostat.air_leak = 0.05;
                wo_cond = WorkCondition::TfOff;
            }
        }
        if announce {
            self.log.add(t, Severity::Alarm, c.system(), format!("EQUIPMENT FAILURE {tag}: {desc}"));
            self.info.shift_auto(t, format!("Equipment failure {tag} ({desc})"));
        }
        if !latent || announce {
            self.work.create(t, format!("Corrective maintenance {tag}: {desc}"), WorkTarget::Component(c), wo_cond, hours, 2);
        }
    }

    pub fn start_loca_in(&mut self, lp: usize, size: f64, cause: &str) {
        let t = self.t;
        let l = self.loop_mut(lp);
        if l.break_in >= size {
            return;
        }
        l.break_in = size;
        let name = l.name.clone();
        let he = l.coolant == "He";
        self.log.add(t, Severity::Alarm, "COOLING", format!("in-vessel break in {name}: {cause}"));
        self.info.soe(t, "LOCA-IN", cause, true);
        self.info.note_cause(t, cause.to_string());
        if he {
            // helium coolant: non-condensable pressurisation instead of steam
            self.vessel.inert_leak += size * 5000.0;
        }
        self.info.queue_report(t, "In-vessel loss of coolant", cause);
        let target = if lp == 0 { WorkTarget::FirstWall } else { WorkTarget::Divertor };
        let title = if lp == 0 { "Repair first wall cooling leak (blanket module replacement)" } else { "Replace leaking divertor cassette" };
        self.work.create(t, title.into(), target, WorkCondition::VesselVented, if lp == 0 { 2880.0 } else { 720.0 }, 1);
    }

    pub fn start_loca_ex(&mut self, lp: usize, size: f64, cause: &str) {
        let t = self.t;
        let l = self.loop_mut(lp);
        l.break_ex = l.break_ex.max(size);
        let name = l.name.clone();
        self.log.add(t, Severity::Alarm, "COOLING", format!("ex-vessel break in {name}: {cause}"));
        self.info.soe(t, "LOCA-EX", cause, true);
        self.info.note_cause(t, cause.to_string());
        self.info.queue_report(t, "Ex-vessel loss of coolant", cause);
        self.work.create(
            t,
            format!("Repair ex-vessel pipe break ({name})"),
            WorkTarget::Component(if lp == 0 { Comp::Pressuriser } else { Comp::DivPumpB }),
            WorkCondition::TfOff,
            720.0,
            1,
        );
    }

    pub fn start_air_ingress(&mut self, rate: f64, cause: &str) {
        let t = self.t;
        self.vessel.air_leak = self.vessel.air_leak.max(rate);
        self.log.add(t, Severity::Alarm, "VACUUM", format!("air ingress into vacuum vessel: {cause}"));
        self.info.soe(t, "AIR-IN", cause, true);
        self.info.note_cause(t, cause.to_string());
        self.info.queue_report(t, "Loss of vacuum (air ingress)", cause);
        self.work.create(t, "Locate and repair vacuum boundary leak".into(), WorkTarget::Vessel, WorkCondition::VesselVented, 480.0, 1);
    }

    // ================================================================= accident progression
    fn progression_checks(&mut self) {
        // first wall overheating leads to cooling channel failure
        if self.fw.component_temp > 800.0 && self.fw.break_in == 0.0 {
            self.health.first_wall = (self.health.first_wall - 30.0).max(0.0);
            self.start_loca_in(0, 15.0, "first wall overheating: cooling channel failure");
        }
        if self.divc.component_temp > 1500.0 && self.divc.break_in == 0.0 {
            self.start_loca_in(1, 8.0, "divertor target overheating: cassette cooling pipe failure");
        }
        if self.div.t_surf > 3420.0 && self.divc.break_in == 0.0 && self.rng_acc.random() < 0.05 {
            self.start_loca_in(1, 1.0, "divertor monoblock melting breached cooling tube");
        }
        // deflagration damage and breach consequences
        if self.vessel.breached && self.vessel.outleak > 0.0 && !self.work.open().any(|w| w.target == WorkTarget::Vessel) {
            self.work.create(self.t, "Vacuum vessel structural repair".into(), WorkTarget::Vessel, WorkCondition::VesselVented, 4380.0, 1);
            self.info.queue_report(self.t, "Loss of primary confinement", "vacuum vessel boundary failure");
        }
        // magnet arc consequences
        if !self.mag.coil_ok && !self.work.open().any(|w| w.target == WorkTarget::TfCoils) {
            self.health.tf_coils = (self.health.tf_coils - 60.0).max(0.0);
            self.techspec.qds_known_bad = true;
            self.work.create(self.t, "TF coil repair (warm-up, winding pack replacement)".into(), WorkTarget::TfCoils, WorkCondition::MagnetsWarm, 8760.0, 1);
            self.info.queue_report(self.t, "TF coil arc", "quench not detected by the quench detection system");
        }
        if self.cryostat.burst_open && !self.work.open().any(|w| w.target == WorkTarget::Cryostat) {
            self.work.create(self.t, "Replace cryostat burst disk, re-establish cryostat vacuum".into(), WorkTarget::Cryostat, WorkCondition::TfOff, 240.0, 1);
            self.info.queue_report(self.t, "Cryostat helium release", "cryostat overpressure");
        }
        // contamination requiring decontamination
        let contaminated = self.conf.zones.iter().any(|z| z.dac() > 50.0);
        if contaminated && !self.work.open().any(|w| w.target == WorkTarget::Decontamination) {
            self.work.create(self.t, "Decontaminate affected rooms (tritium)".into(), WorkTarget::Decontamination, WorkCondition::NoPlasma, 336.0, 2);
            self.info.queue_report(self.t, "Tritium release", "airborne tritium above 50 DAC");
        }
        // decay heat with no forced cooling: slow heat-up reported
        if self.elec.sbo && self.elec.sbo_time > 0.0 && self.elec.sbo_time < 1.5 {
            self.info.queue_report(self.t, "Station blackout", "loss of off-site power with both diesels unavailable");
        }
    }

    /// Consequences of a disruption for the in-vessel components.
    pub(crate) fn disruption_consequences(&mut self, d: &DisruptionInfo, dmg: &DisruptionDamage) {
        let t = self.t;
        if dmg.re_energy > 1.0 {
            self.info.note_cause(t, format!("runaway beam deposited ~{:.0} MJ locally on the first wall", dmg.re_energy));
            let p = (dmg.re_energy / 15.0).clamp(0.0, 0.9);
            if self.rng_acc.random() < p {
                let size = 1.0 + 0.5 * dmg.re_energy;
                self.health.first_wall = (self.health.first_wall - 15.0).max(0.0);
                self.start_loca_in(0, size.min(40.0), "runaway electron beam burned through first wall cooling channel");
            }
        }
        if d.vde && dmg.halo > 0.6 {
            let p = ((dmg.halo - 0.6) * 0.8).clamp(0.0, 0.8);
            if self.rng_acc.random() < p {
                self.vessel.integrity = (self.vessel.integrity - 0.1).max(0.0);
                let pick = self.rng_acc.random();
                let x = self.rng_acc.random();
                if pick < 0.5 {
                    self.start_air_ingress(0.5 + 20.0 * x, "halo current forces cracked a port bellows");
                } else {
                    self.start_loca_in(0, 0.5 + 2.0 * x, "halo current forces cracked a blanket module cooling connection");
                }
            }
        }
        if dmg.fw_loss > 5.0 {
            self.info.note_cause(t, format!("first wall condition reduced by {:.1} %", dmg.fw_loss));
        }
        if self.health.first_wall < 50.0 && !self.work.open().any(|w| w.target == WorkTarget::FirstWall) {
            self.work.create(t, "Replace damaged first wall panels".into(), WorkTarget::FirstWall, WorkCondition::VesselVented, 1440.0, 2);
        }
        if self.health.divertor < 50.0 && !self.work.open().any(|w| w.target == WorkTarget::Divertor) {
            self.work.create(t, "Replace divertor cassettes".into(), WorkTarget::Divertor, WorkCondition::VesselVented, 720.0, 2);
        }
    }

    pub(crate) fn fire_damage(&mut self, z: FireZone) {
        let t = self.t;
        self.info.note_cause(t, format!("fire damage in {}", z.label()));
        match z {
            FireZone::MainTransformer => {
                self.elec.main_tx = [false, false];
                self.info.queue_report(t, "Fire", "main transformer fire - loss of off-site supply to plant");
            }
            FireZone::CableGalleryA => self.elec.class3_lost[0] = true,
            FireZone::CableGalleryB => self.elec.class3_lost[1] = true,
            FireZone::HcdPowerSupplies => {
                for s in [&mut self.nbi.sys, &mut self.ecrh.sys, &mut self.icrh.sys] {
                    s.trip("fire damage to power supplies");
                }
            }
            FireZone::CryoCompressors => {}
            FireZone::TritiumBuilding => {
                self.trit.processing_ok = false;
                self.trit.process_leak = self.trit.process_leak.max(5.0e-4);
            }
        }
        self.work.create(t, format!("Fire damage repair: {}", z.label()), WorkTarget::Fire(z), WorkCondition::Any, 720.0, 1);
        if !self.info.pending.iter().any(|p| t - p.t0 < 60.0) {
            self.info.queue_report(t, "Fire", z.label());
        }
    }

    // ================================================================= work completion
    pub(crate) fn complete_work(&mut self, wo: &WorkOrder) {
        let t = self.t;
        self.log.add(t, Severity::Info, "MAINTENANCE", format!("{} complete: {}", wo.tag(), wo.title));
        self.info.shift_auto(t, format!("{} complete: {}", wo.tag(), wo.title));
        match wo.target {
            WorkTarget::Component(c) => {
                self.rel.restore(c);
                match c {
                    Comp::NbiSource | Comp::NbiAccelerator => self.nbi.sys.units_ok = self.nbi.sys.units,
                    Comp::Gyrotron => self.ecrh.sys.units_ok = self.ecrh.sys.units,
                    Comp::IcrhMatching => self.icrh.sys.units_ok = self.icrh.sys.units,
                    Comp::VsPowerSupply => self.mag.vs_ok = true,
                    Comp::FwPumpA => self.fw.pumps[0].state = PumpState::Stopped,
                    Comp::FwPumpB => self.fw.pumps[1].state = PumpState::Stopped,
                    Comp::DivPumpA => self.divc.pumps[0].state = PumpState::Stopped,
                    Comp::DivPumpB => {
                        self.divc.pumps[1].state = PumpState::Stopped;
                        self.repair_ex_break(1);
                    }
                    Comp::D2Valve => self.fuel.d2.stuck_open = false,
                    Comp::PelletInjector => self.fuel.pellets.jammed = false,
                    Comp::QuenchDetection => self.mag.qds_ok = true,
                    Comp::Interferometer => self.fringe_offset = 0.0,
                    Comp::DieselA | Comp::DieselB => {
                        let i = usize::from(c != Comp::DieselA);
                        self.elec.diesels[i].fail_to_start = false;
                        self.elec.diesels[i].state = DieselState::Standby;
                        self.elec.diesels[i].fuel_h = 72.0;
                    }
                    Comp::DetritiationA | Comp::DetritiationB => {
                        let i = usize::from(c != Comp::DetritiationA);
                        self.conf.ds_fail_to_start[i] = false;
                        self.conf.ds_trains[i] = TrainState::Standby;
                    }
                    Comp::MainTransformer => self.elec.main_tx[0] = true,
                    Comp::CableTrainA => self.elec.class3_lost[0] = false,
                    Comp::CableTrainB => self.elec.class3_lost[1] = false,
                    Comp::TritiumProcessing => {
                        self.trit.processing_ok = true;
                        self.trit.process_leak = 0.0;
                    }
                    Comp::Turbine => self.pht.reset_turbine(),
                    Comp::QuenchLineRelief => self.cryostat.quench_line_ok = true,
                    Comp::Pressuriser => {
                        self.fw.pressuriser_ok = true;
                        self.repair_ex_break(0);
                    }
                    Comp::CryostatSeal => self.cryostat.restore(),
                    _ => {}
                }
            }
            WorkTarget::Vessel => {
                self.vessel.integrity = 1.0;
                self.vessel.breached = false;
                self.vessel.air_leak = 0.0;
                self.rel.restore(Comp::PortWindow);
            }
            WorkTarget::FirstWall => {
                self.health.first_wall = 100.0;
                self.fw.break_in = 0.0;
                self.fw.isolated = false;
                self.fw.inventory = self.fw.inventory_design;
                self.fw.pressure = self.fw.p_design;
                self.rel.restore(Comp::FirstWallPipe);
            }
            WorkTarget::Divertor => {
                self.health.divertor = 100.0;
                self.div.erosion = 0.0;
                self.div.melt_events = 0;
                self.div.recryst_time = 0.0;
                self.div.fatigue = 0.0;
                self.divc.break_in = 0.0;
                self.divc.isolated = false;
                self.divc.inventory = self.divc.inventory_design;
                self.divc.pressure = self.divc.p_design;
                self.rel.restore(Comp::DivertorCassette);
            }
            WorkTarget::TfCoils => {
                self.mag.coil_ok = true;
                self.mag.arc_damage = 0.0;
                self.mag.qds_ok = true;
                self.health.tf_coils = 100.0;
                self.techspec.qds_known_bad = false;
                self.rel.restore(Comp::QuenchDetection);
            }
            WorkTarget::Cryostat => {
                self.cryostat.restore();
                self.cryostat.quench_line_ok = !self.rel.is_failed(Comp::QuenchLineRelief);
            }
            WorkTarget::Fire(z) => {
                if let Some(f) = self.fire.zones.iter_mut().find(|f| f.zone == z) {
                    f.state = FireState::None;
                    f.damage_done = false;
                    f.detected = false;
                }
                match z {
                    FireZone::MainTransformer => self.elec.main_tx = [true, true],
                    FireZone::CableGalleryA => self.elec.class3_lost[0] = false,
                    FireZone::CableGalleryB => self.elec.class3_lost[1] = false,
                    FireZone::TritiumBuilding => {
                        self.trit.processing_ok = true;
                        self.trit.process_leak = 0.0;
                    }
                    _ => {}
                }
            }
            WorkTarget::PumpDown => {
                self.vessel.restore();
                self.x.t_vessel_atm = 0.0;
                self.log.add(t, Severity::Info, "VACUUM", "vacuum vessel at base pressure - leak test satisfactory");
            }
            WorkTarget::Decontamination => {
                for z in &mut self.conf.zones {
                    z.tritium = 0.0;
                    z.steam = 0.0;
                    z.oxygen = 20.9;
                }
                self.conf.reset_ventilation();
            }
        }
    }

    fn repair_ex_break(&mut self, lp: usize) {
        let l = self.loop_mut(lp);
        if l.break_ex > 0.0 {
            l.break_ex = 0.0;
            l.isolated = false;
            l.inventory = l.inventory_design;
            l.pressure = l.p_design;
        }
    }

    // ================================================================= instructor malfunctions
    pub fn inject_malfunction(&mut self, m: Malfunction) {
        let t = self.t;
        self.info.audit(t, format!("instructor malfunction inserted: {}", m.description()));
        match m {
            Malfunction::NbiSource => self.apply_failure(Comp::NbiSource, None),
            Malfunction::NbiTrip => {
                self.nbi.sys.trip("HV breakdown in accelerator");
            }
            Malfunction::Gyrotrons => {
                self.ecrh.sys.units_ok = self.ecrh.sys.units_ok.saturating_sub(4);
                self.work.create(
                    t,
                    "Corrective maintenance EC-GYR: gyrotron failures".into(),
                    WorkTarget::Component(Comp::Gyrotron),
                    WorkCondition::Any,
                    48.0,
                    2,
                );
            }
            Malfunction::IcrhArc => {
                self.icrh.sys.trip("antenna arc detected (VSWR)");
            }
            Malfunction::VsPs => self.apply_failure(Comp::VsPowerSupply, None),
            Malfunction::Fringe => self.fringe_offset = if self.rng_acc.random() < 0.5 { 0.35 } else { -0.35 },
            Malfunction::ValveOpen => self.apply_failure(Comp::D2Valve, None),
            Malfunction::PelletJam => self.apply_failure(Comp::PelletInjector, None),
            Malfunction::CryoCompressor => {}
            Malfunction::FwPumpTrip => {
                self.fw.pumps[1].state = PumpState::Tripped;
                self.log.add(t, Severity::Alarm, "COOLING", "FW-P-B tripped (motor protection)");
            }
            Malfunction::FwPumpsBoth => {
                for p in &mut self.fw.pumps {
                    p.state = PumpState::Tripped;
                }
                self.log.add(t, Severity::Alarm, "COOLING", "FW-P-A and FW-P-B tripped (common-mode motor protection)");
                self.info.queue_report(t, "Loss of flow", "both first wall coolant pumps tripped");
            }
            Malfunction::TfQuench => self.mag.force_quench("quench detected on TF coil"),
            Malfunction::TfQuenchUndetected => {
                self.mag.qds_ok = false;
                self.rel.fail(Comp::QuenchDetection, t);
                self.mag.force_quench("quench on TF coil");
            }
            Malfunction::Grid => {
                self.elec.grid = false;
                self.x.grid_restore = 0.0;
                self.info.queue_report(t, "Loss of off-site power", "grid disconnection");
            }
            Malfunction::Sbo => {
                self.elec.grid = false;
                self.elec.diesels[0].fail_to_start = true;
                self.elec.diesels[1].fail_to_start = true;
                self.rel.fail(Comp::DieselA, t);
                self.rel.fail(Comp::DieselB, t);
            }
            Malfunction::DieselFailStart => {
                self.elec.diesels[0].fail_to_start = true;
                self.rel.fail(Comp::DieselA, t);
            }
            Malfunction::TritProc => self.trit.processing_ok = false,
            Malfunction::TritLeak => {
                self.trit.processing_ok = false;
                self.trit.process_leak = 2.0e-4;
                self.info.queue_report(t, "Tritium plant leak", "process line leak in the tritium building");
            }
            Malfunction::WFlake => {
                if let Some(p) = self.plasma.as_mut().filter(|p| p.alive) {
                    p.n_w += 0.02 * p.vol / 830.0 * 8.0;
                }
            }
            Malfunction::LocaInSmall => self.start_loca_in(0, 2.0, "first wall cooling channel leak"),
            Malfunction::LocaInLarge => self.start_loca_in(0, 30.0, "first wall cooling manifold guillotine break"),
            Malfunction::LocaEx => self.start_loca_ex(0, 50.0, "first wall loop pipe rupture in the vault"),
            Malfunction::AirIngress => self.start_air_ingress(5.0, "port window crack"),
            Malfunction::DivCassetteLeak => self.start_loca_in(1, 1.5, "divertor cassette cooling pipe crack"),
            Malfunction::CryostatHe => {
                self.cryostat.quench_line_ok = false;
                self.rel.fail(Comp::QuenchLineRelief, t);
                self.mag.force_quench("quench on TF coil");
                self.mag.he_vent_rate = 0.0;
                self.cryostat.he_inside += 200.0 * (self.cryostat.volume / 16000.0);
            }
            Malfunction::DsFail => {
                self.conf.ds_fail_to_start = [true, true];
                self.rel.fail(Comp::DetritiationA, t);
                self.rel.fail(Comp::DetritiationB, t);
            }
            Malfunction::FireTransformer => {
                self.fire.ignite(FireZone::MainTransformer);
            }
            Malfunction::FireCableA => {
                self.fire.ignite(FireZone::CableGalleryA);
            }
            Malfunction::FireHcd => {
                self.fire.ignite(FireZone::HcdPowerSupplies);
            }
            Malfunction::HeatSinkLoss => self.pht.heat_sink = 0.2,
            Malfunction::TurbineTrip => self.apply_failure(Comp::Turbine, None),
            Malfunction::RunawayDisruption => {
                if let Some(p) = self.plasma.as_mut().filter(|p| p.alive && p.disrupt.is_none()) {
                    let mut ev = Vec::new();
                    p.dms_fired = false;
                    p.trigger_disruption("locked mode", &mut ev, false, false);
                    if let Some(d) = p.disrupt.as_mut() {
                        d.re = true;
                        d.mitigated = false;
                    }
                    self.pcs.dms_armed = false;
                    for e in ev {
                        self.log.add(t, e.severity, "PLASMA", e.message.clone());
                        if let Some(d) = e.disruption {
                            self.x.last_disr = Some(d.clone());
                            if let Some(dd) = self.x.last_disr.as_mut() {
                                dd.re = true;
                            }
                            self.info.soe(t, "PL-DISR", &d.cause, true);
                            self.info.pa(Priority::High, "Plasma disruption.");
                            self.set_phase(super::Phase::Termination);
                        }
                    }
                }
            }
            Malfunction::Pressuriser => self.apply_failure(Comp::Pressuriser, None),
        }
        self.faults.insert(m);
    }

    pub fn clear_malfunctions(&mut self) {
        let t = self.t;
        for m in std::mem::take(&mut self.faults) {
            match m {
                Malfunction::Fringe => self.fringe_offset = 0.0,
                Malfunction::Grid | Malfunction::Sbo => {
                    self.elec.grid = true;
                    self.elec.diesels[0].fail_to_start = false;
                    self.elec.diesels[1].fail_to_start = false;
                    self.rel.restore(Comp::DieselA);
                    self.rel.restore(Comp::DieselB);
                    for d in &mut self.elec.diesels {
                        if d.state == DieselState::Failed {
                            d.state = DieselState::Standby;
                        }
                    }
                }
                Malfunction::DieselFailStart => {
                    self.elec.diesels[0].fail_to_start = false;
                    self.rel.restore(Comp::DieselA);
                }
                Malfunction::TritProc | Malfunction::TritLeak => {
                    self.trit.processing_ok = true;
                    self.trit.process_leak = 0.0;
                }
                Malfunction::FwPumpTrip | Malfunction::FwPumpsBoth => {
                    for p in &mut self.fw.pumps {
                        if p.state == PumpState::Tripped {
                            p.state = PumpState::Stopped;
                        }
                    }
                }
                Malfunction::HeatSinkLoss => self.pht.heat_sink = 1.0,
                Malfunction::DsFail => {
                    self.conf.ds_fail_to_start = [false, false];
                    self.rel.restore(Comp::DetritiationA);
                    self.rel.restore(Comp::DetritiationB);
                    for tr in &mut self.conf.ds_trains {
                        if *tr == TrainState::Failed {
                            *tr = TrainState::Standby;
                        }
                    }
                }
                Malfunction::ValveOpen => {
                    self.fuel.d2.stuck_open = false;
                    self.rel.restore(Comp::D2Valve);
                }
                Malfunction::PelletJam => {
                    self.fuel.pellets.jammed = false;
                    self.rel.restore(Comp::PelletInjector);
                }
                Malfunction::VsPs => {
                    self.mag.vs_ok = true;
                    self.rel.restore(Comp::VsPowerSupply);
                }
                Malfunction::Gyrotrons => self.ecrh.sys.units_ok = self.ecrh.sys.units,
                Malfunction::NbiSource => {
                    self.nbi.sys.units_ok = self.nbi.sys.units;
                    self.rel.restore(Comp::NbiSource);
                }
                _ => {}
            }
        }
        self.info.audit(t, "instructor cleared active malfunctions");
    }

    /// Instructor: complete all open work immediately.
    pub fn complete_all_work(&mut self) {
        let open: Vec<WorkOrder> = self.work.open().cloned().collect();
        for mut wo in open {
            wo.done_hours = wo.hours;
            if let Some(o) = self.work.get_mut(wo.id) {
                o.state = crate::plant::maintenance::WoState::Completed;
                o.completed = Some(self.t);
                o.done_hours = o.hours;
            }
            self.complete_work(&wo);
        }
        if self.vessel.vented || self.vessel.pressure() > 1e-3 {
            self.vessel.restore();
            self.x.t_vessel_atm = 0.0;
        }
        for i in 0..2 {
            let l = self.loop_mut(i);
            l.break_in = 0.0;
            l.break_ex = 0.0;
            l.isolated = false;
            l.inventory = l.inventory_design;
            l.pressure = l.p_design;
            for p in &mut l.pumps {
                if p.state != PumpState::Running {
                    p.state = PumpState::Running;
                }
            }
        }
    }

    // ================================================================= event reports
    fn finalize_report(&mut self, p: super::info::PendingReport) {
        self.info.report_seq += 1;
        let year = self.plant_clock(p.t0).get(..4).unwrap_or("2031").to_string();
        let id = format!("ER-{year}-{:04}", self.info.report_seq);
        let mut r = EventReport {
            id: id.clone(),
            t: p.t0,
            clock: self.plant_clock(p.t0),
            title: p.title.clone(),
            initiating: p.initiating.clone(),
            plant_state: format!("{} | pulse {} | {}", self.op_mode().label(), self.pulse_no, self.phase.label()),
            ..Default::default()
        };
        for e in self.log.entries.iter().filter(|e| e.t >= p.t0 - 20.0 && e.t <= self.t && e.severity >= Severity::Warn) {
            if r.sequence.len() < 80 {
                r.sequence.push((e.t, e.source.clone(), e.text.clone()));
            }
        }
        r.causes.push(p.initiating.clone());
        r.causes.extend(p.causes.iter().cloned());
        for (t, c) in self.info.cause_notes.iter().filter(|(t, _)| *t >= p.t0 - 60.0 && *t <= self.t) {
            let _ = t;
            if !r.causes.contains(c) {
                r.causes.push(c.clone());
            }
        }
        for rec in &self.rel.records {
            if rec.last_failure.is_some_and(|t| t >= p.t0 - 60.0) && (rec.failed || rec.latent_failed) {
                r.equipment.push(format!("{} {}", rec.comp.tag(), rec.comp.description()));
            }
        }
        if self.fw.break_in > 0.0 {
            r.equipment.push(format!("first wall cooling loop: in-vessel break {:.1} kg/s", self.fw.break_in));
        }
        if self.divc.break_in > 0.0 {
            r.equipment.push(format!("divertor cooling loop: in-vessel break {:.1} kg/s", self.divc.break_in));
        }
        if self.fw.break_ex + self.divc.break_ex > 0.0 {
            r.equipment.push("cooling loop: ex-vessel break".into());
        }
        if !self.mag.coil_ok {
            r.equipment.push("TF coil winding pack (arc damage)".into());
        }
        let h = &self.health;
        r.consequences.push(format!(
            "component condition: first wall {:.0} %, divertor {:.0} %, vessel {:.0} %, TF {:.0} %",
            h.first_wall, h.divertor, h.vessel, h.tf_coils
        ));
        if let Some(cp) = self.pulses.last().filter(|cp| cp.t_end >= p.t0 - 1.0) {
            r.consequences.push(format!("pulse {} terminated: {}", cp.pulse, cp.reason));
        }
        if self.vessel.pressure() > 1.0 {
            r.consequences.push(format!("vacuum vessel pressure {:.1} kPa", self.vessel.pressure() / 1e3));
        }
        if self.vessel.rupture_disk_open {
            r.consequences.push(format!("VVPSS actuated; {:.0} kg condensed in suppression tank", self.vessel.tank_mass));
        }
        if self.vessel.deflagrations > 0 {
            r.consequences.push(format!("{} hydrogen deflagration(s) in the vacuum vessel", self.vessel.deflagrations));
        }
        r.release_g = self.conf.stack_release;
        r.dose_msv = self.conf.offsite_dose;
        if r.release_g > 1e-6 {
            r.consequences.push(format!("cumulative stack tritium release {:.3} g (estimated off-site dose {:.4} mSv)", r.release_g, r.dose_msv));
        }
        for wo in self.work.orders.iter().filter(|w| w.created >= p.t0 - 60.0) {
            r.actions.push(format!("{} {} ({:.0} h, requires {})", wo.tag(), wo.title, wo.hours, wo.condition.label()));
        }
        if let Some((t, fo)) = self.protection.first_out.as_ref().filter(|(t, _)| *t >= p.t0 - 20.0) {
            r.sequence.insert(0, (*t, "FIRST OUT".into(), fo.clone()));
        }
        self.log.add(self.t, Severity::Info, "EVENT REPORT", format!("{id} drafted: {}", r.title));
        self.info.shift_auto(self.t, format!("Event report {id} drafted: {}", r.title));
        self.info.reports.push(r);
        let _ = HcdState::Off;
        let _ = ZoneId::Vault;
    }

    // ================================================================= surveillance tests
    /// Run a surveillance test. Returns (test name, passed).
    pub fn surveillance(&mut self, which: SurvTest) -> Result<(String, bool), crate::error::Refused> {
        let t = self.t;
        let (name, ok) = match which {
            SurvTest::EdgA | SurvTest::EdgB => {
                let i = usize::from(which != SurvTest::EdgA);
                if !self.elec.class4 {
                    return Err("diesel surveillance not permitted with class IV de-energised".into());
                }
                let ok = !self.elec.diesels[i].fail_to_start;
                if !ok {
                    self.elec.diesels[i].state = DieselState::Failed;
                    let c = if i == 0 { Comp::DieselA } else { Comp::DieselB };
                    self.apply_failure(c, Some("revealed by surveillance test"));
                }
                (format!("EDG-{} monthly start test", if i == 0 { "A" } else { "B" }), ok)
            }
            SurvTest::Qds => {
                let ok = self.mag.qds_ok;
                if !ok {
                    self.techspec.qds_known_bad = true;
                    self.apply_failure(Comp::QuenchDetection, Some("revealed by surveillance test"));
                }
                ("TF quench detection channel test".to_string(), ok)
            }
            SurvTest::DsA | SurvTest::DsB => {
                let i = usize::from(which != SurvTest::DsA);
                let ok = !self.conf.ds_fail_to_start[i];
                if !ok {
                    self.conf.ds_trains[i] = TrainState::Failed;
                    let c = if i == 0 { Comp::DetritiationA } else { Comp::DetritiationB };
                    self.apply_failure(c, Some("revealed by surveillance test"));
                }
                (format!("detritiation train {} start test", if i == 0 { "A" } else { "B" }), ok)
            }
            SurvTest::QuenchLine => {
                let ok = self.cryostat.quench_line_ok;
                if !ok {
                    self.apply_failure(Comp::QuenchLineRelief, Some("revealed by surveillance test"));
                }
                ("quench line relief valve stroke test".to_string(), ok)
            }
        };
        self.techspec.surveillance.push((t, name.clone(), ok));
        self.log.add(t, if ok { Severity::Info } else { Severity::Alarm }, "SURVEILLANCE", format!("{name}: {}", if ok { "SATISFACTORY" } else { "FAILED" }));
        Ok((name, ok))
    }
}

/// A periodic surveillance test of a standby safety system. Serialised as its
/// short key (`"edg_a"`, `"qds"`, ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurvTest {
    /// Emergency diesel generator A monthly start.
    EdgA,
    /// Emergency diesel generator B monthly start.
    EdgB,
    /// TF quench detection channel test.
    Qds,
    /// Detritiation train A start.
    DsA,
    /// Detritiation train B start.
    DsB,
    /// Quench line relief valve stroke.
    QuenchLine,
}

impl SurvTest {
    /// Every test, in the order the surveillance display lists them.
    pub const ALL: [SurvTest; 6] = [SurvTest::EdgA, SurvTest::EdgB, SurvTest::Qds, SurvTest::DsA, SurvTest::DsB, SurvTest::QuenchLine];

    /// Short label for buttons.
    pub fn label(self) -> &'static str {
        match self {
            SurvTest::EdgA => "EDG-A start",
            SurvTest::EdgB => "EDG-B start",
            SurvTest::Qds => "TF quench detection",
            SurvTest::DsA => "DS-A start",
            SurvTest::DsB => "DS-B start",
            SurvTest::QuenchLine => "quench line relief",
        }
    }
}
