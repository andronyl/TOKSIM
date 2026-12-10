//! Component reliability, failures and accident progression.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl Engine {
    // ================================================================= reliability
    pub(super) fn reliability_step(&mut self) {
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

    /// Start the LOCA in.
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

    /// Start the LOCA ex-vessel.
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

    /// Start the air ingress.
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
    pub(super) fn progression_checks(&mut self) {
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
}
