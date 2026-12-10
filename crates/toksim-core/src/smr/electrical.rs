//! Unit electrical supplies: normal buses from the grid or the generator,
//! two divisions of emergency buses on their diesels, the station battery and
//! power supply trucks.
use super::{EdgState, PortState, PortTarget, PortableKind, Severity, Smr, SmrMalfunction, TurbineState};

impl Smr {
    pub(super) fn electrical(&mut self, dt: f64) {
        let was_n = self.elec.bus_n;
        let was_1e = self.elec.bus_1e;
        if self.island && self.turbine != TurbineState::Online {
            self.island = false;
        }
        // losing the grid on line without the island scheme: full load rejection
        if !self.elec.grid && self.turbine == TurbineState::Online && !self.island && !self.house_load {
            self.generator_trip("loss of off-site power (load rejection)");
        }
        // in the island the master flow controller takes over pressure (and so frequency)
        if self.island && !self.flow_auto {
            self.flow_auto = true;
            self.flow_demand = self.recirc.iter().map(|r| r.speed).sum::<f64>() / 2.0;
        }
        let gen_carries = self.turbine == TurbineState::Online && (self.island || self.house_load);
        self.elec.bus_n = self.elec.grid || gen_carries;
        if !self.elec.bus_n && was_n {
            self.log.add(self.t, Severity::Alarm, "ELECTRICAL", "6.9 kV normal buses de-energised: recirculation, feedwater and CRD pumps lost");
            self.info.soe(self.t, "ELEC", "loss of normal AC", false);
        }
        // diesels start on bus undervoltage or an ECCS signal
        let sbo = self.has(SmrMalfunction::Sbo);
        for i in 0..2 {
            let fails = self.elec.edg_fts[i] || sbo || self.has(if i == 0 { SmrMalfunction::EdgAFail } else { SmrMalfunction::EdgBFail });
            let demand = !self.elec.bus_n || self.eccs.init;
            match self.elec.edg[i] {
                EdgState::Standby if demand => {
                    if self.elec.dc {
                        self.elec.edg[i] = EdgState::Starting;
                        self.elec.edg_timer[i] = 0.0;
                    }
                }
                EdgState::Starting => {
                    self.elec.edg_timer[i] += dt;
                    if self.elec.edg_timer[i] > 10.0 {
                        if fails {
                            self.elec.edg[i] = EdgState::Failed;
                            self.log.add(self.t, Severity::Alarm, "ELECTRICAL", format!("EDG-{} failed to start", ["A", "B"][i]));
                        } else {
                            self.elec.edg[i] = EdgState::Running;
                            self.log.add(
                                self.t,
                                Severity::Info,
                                "ELECTRICAL",
                                format!("EDG-{} running, division {} bus energised", ["A", "B"][i], ["I", "II"][i]),
                            );
                        }
                    }
                }
                EdgState::Running => {
                    // the diesels are cooled by seawater: no intake, they overheat
                    if self.seawater < 0.2 {
                        self.elec.edg_timer[i] += dt;
                        if self.elec.edg_timer[i] > 70.0 {
                            self.elec.edg[i] = EdgState::Failed;
                            self.log.add(
                                self.t,
                                Severity::Alarm,
                                "ELECTRICAL",
                                format!("EDG-{} tripped: jacket water temperature high (no seawater cooling)", ["A", "B"][i]),
                            );
                        }
                    }
                    if sbo {
                        self.elec.edg[i] = EdgState::Failed;
                    }
                }
                _ => {}
            }
        }
        let truck_big =
            self.portable.iter().any(|p| p.kind == PortableKind::PowerTruckLarge && p.target == PortTarget::Bus1e && p.state == PortState::Connected);
        let truck_small =
            self.portable.iter().any(|p| p.kind == PortableKind::PowerTruckSmall && p.target == PortTarget::Bus1e && p.state == PortState::Connected);
        self.elec.truck_kva = if truck_big {
            4000.0
        } else if truck_small {
            500.0
        } else {
            0.0
        };
        for i in 0..2 {
            self.elec.bus_1e[i] = self.elec.bus_n || self.elec.edg[i] == EdgState::Running || (i == 0 && truck_big);
        }
        for i in 0..2 {
            if was_1e[i] && !self.elec.bus_1e[i] {
                self.log.add(self.t, Severity::Alarm, "ELECTRICAL", format!("division {} emergency bus de-energised", ["I", "II"][i]));
            }
        }
        if !self.elec.bus_1e[0] && !self.elec.bus_1e[1] && (was_1e[0] || was_1e[1]) {
            self.log.add(self.t, Severity::Alarm, "ELECTRICAL", "STATION BLACKOUT: no AC on either division");
            self.info.queue_report(self.t, "SBR-1 station blackout", "loss of all AC power");
            self.info.pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. Station blackout at S B R one.");
        }
        // battery: charged from either division or a small truck
        let charging = self.elec.bus_1e[0] || self.elec.bus_1e[1] || truck_small;
        if charging {
            self.elec.battery = (self.elec.battery + dt / 7200.0).min(1.0);
        } else {
            let hours = if self.elec.load_shed { 8.0 } else { 5.0 } / if self.has(SmrMalfunction::BatteryDegraded) { 4.0 } else { 1.0 };
            self.elec.battery = (self.elec.battery - dt / (hours * 3600.0)).max(0.0);
        }
        let was_dc = self.elec.dc;
        self.elec.dc = charging || self.elec.battery > 0.01;
        if was_dc && !self.elec.dc {
            self.log.add(self.t, Severity::Alarm, "ELECTRICAL", "125 V DC lost: battery exhausted. RCIC, SRV solenoids and instrumentation lost");
            self.info.queue_report(self.t, "SBR-1 loss of DC power", "station battery exhausted during station blackout");
        }
    }
}
