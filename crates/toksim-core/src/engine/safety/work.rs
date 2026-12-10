//! Work order completion and instructor malfunction injection.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl Engine {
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

    pub(super) fn repair_ex_break(&mut self, lp: usize) {
        let l = self.loop_mut(lp);
        if l.break_ex > 0.0 {
            l.break_ex = 0.0;
            l.isolated = false;
            l.inventory = l.inventory_design;
            l.pressure = l.p_design;
        }
    }

    // ================================================================= instructor malfunctions
    /// Inject malfunction.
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
                            self.set_phase(super::super::Phase::Termination);
                        }
                    }
                }
            }
            Malfunction::Pressuriser => self.apply_failure(Comp::Pressuriser, None),
        }
        self.faults.insert(m);
    }

    /// Clear malfunctions.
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
}
