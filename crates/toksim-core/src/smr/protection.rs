//! Reactor protection: scram signals, isolations, ECCS initiation, ATWS
//! recirculation pump trip and alternate rod insertion, ADS, turbine trips.
use super::{DW_HI_P, L1, L1_5, L2, L3, L8, ModeSwitch, RhrMode, RpsFlags, Severity, Smr, SmrMalfunction, TurbineState, W_ST_NOM};

impl Smr {
    pub(super) fn protection(&mut self, dt: f64) {
        let aprm = self.aprm();
        let mut new = RpsFlags::default();
        if self.mode == ModeSwitch::Run {
            new.aprm_hi = aprm > self.aprm_scram_sp();
            new.msiv = self.msiv[0].min(self.msiv[1]) < 0.9;
        } else {
            new.aprm_setdown = aprm > 15.0;
            new.irm_hihi = (0..2).any(|c| self.irm(c) > 120.0);
        }
        new.p_hi = self.p > 7.48;
        new.level_lo = self.level < L3 && !(self.mode == ModeSwitch::Shutdown && self.tripped);
        new.dw_p = self.cont.p_dw > DW_HI_P;
        new.sdv = self.rods.sdv > 0.6 && !self.tripped && !self.bypass.contains("sdv_hi");
        new.oprm = self.oprm.armed && !self.oprm.bypassed && self.oprm.count >= 10 && self.oprm.amp >= 1.15;
        let reasons = [
            (new.aprm_hi, "APRM high flux (flow biased)"),
            (new.aprm_setdown, "APRM high flux (set-down 15 %)"),
            (new.irm_hihi, "IRM high-high"),
            (new.p_hi, "reactor pressure high 7.48 MPa"),
            (new.level_lo, "reactor water level low (L3)"),
            (new.msiv, "MSIV closure"),
            (new.dw_p, "drywell pressure high"),
            (new.sdv, "scram discharge volume high"),
            (new.oprm, "OPRM: power oscillation detected"),
        ];
        for (on, why) in reasons {
            if on && !self.tripped {
                self.reactor_trip(why, true);
            }
        }
        let r = &mut self.rps;
        r.aprm_hi |= new.aprm_hi;
        r.aprm_setdown |= new.aprm_setdown;
        r.irm_hihi |= new.irm_hihi;
        r.p_hi |= new.p_hi;
        r.level_lo |= new.level_lo;
        r.msiv |= new.msiv;
        r.dw_p |= new.dw_p;
        r.sdv |= new.sdv;
        r.oprm |= new.oprm;

        // ---- group 1 isolation: MSIVs
        let msl_flow = self.w_steam.turbine + self.w_steam.bypass + self.w_steam.brk;
        let iso = if self.level < L1_5 {
            Some("reactor water level low (L1.5)")
        } else if msl_flow > 1.4 * W_ST_NOM {
            Some("main steam line flow high")
        } else if self.mode == ModeSwitch::Run && self.p < 5.9 && !self.bypass.contains("msiv_lo_p") {
            Some("main steam line pressure low (RUN)")
        } else if !self.cond_avail && self.p > 1.0 && self.msiv_cmd.iter().any(|m| *m) && !self.bypass.contains("msiv_vacuum") {
            Some("condenser vacuum low")
        } else if self.source.rcs[1] > 1e15 && self.msiv_cmd.iter().any(|m| *m) {
            Some("main steam line radiation high")
        } else {
            None
        };
        if let Some(why) = iso
            && self.msiv_cmd.iter().any(|m| *m)
        {
            self.msiv_cmd = [false, false];
            self.log.add(self.t, Severity::Alarm, "ISOLATION", format!("MSIV CLOSURE: {why}"));
            self.info.soe(self.t, "MSIV", why, false);
            self.sound("valve");
        }
        // ---- containment isolation
        if (self.level < L3 || self.cont.p_dw > DW_HI_P) && !self.cont.isolated {
            self.cont.isolated = true;
            self.log.add(self.t, Severity::Warn, "ISOLATION", "primary containment isolation (L3 / drywell pressure)");
        }
        if self.level < L2 && self.eccs.rwcu {
            self.eccs.rwcu = false;
            self.log.add(self.t, Severity::Warn, "ISOLATION", "RWCU isolated on low level (L2)");
        }
        // ---- ECCS initiation
        let init = self.level < L1 || self.cont.p_dw > DW_HI_P;
        if init && !self.eccs.init {
            self.eccs.init = true;
            self.log.add(
                self.t,
                Severity::Alarm,
                "ECCS",
                format!("ECCS INITIATION: {}", if self.level < L1 { "reactor water level L1" } else { "drywell pressure high" }),
            );
            self.info.soe(self.t, "ECCS", "ECCS initiation", false);
            self.info.pa(crate::control::alarms::Priority::High, "Attention control room. S B R one emergency core cooling initiated.");
        }
        if self.eccs.init {
            let pw = self.elec.bus_1e;
            for r in &mut self.eccs.rhr {
                if !r.running && r.mode == RhrMode::Standby && pw[r.div] {
                    r.running = true;
                }
            }
            if self.eccs.cs.auto && pw[0] {
                self.eccs.cs.running = true;
            }
        }
        if (self.eccs.init || self.level < L1_5) && self.eccs.hpcf.auto && !self.eccs.hpcf.running && self.elec.bus_1e[1] {
            self.eccs.hpcf.running = true;
            self.eccs.hpcf.inject = true;
            self.log.add(self.t, Severity::Warn, "ECCS", "HPCF auto start");
        }
        if self.level < L2 && self.eccs.rcic.auto && !self.eccs.rcic.running && !self.eccs.rcic.tripped && self.elec.dc && self.p > 0.45 {
            self.eccs.rcic.running = true;
            self.log.add(self.t, Severity::Warn, "ECCS", "RCIC auto start on low level (L2)");
            if self.has(SmrMalfunction::RcicTrip) {
                self.eccs.rcic.running = false;
                self.eccs.rcic.tripped = true;
                self.eccs.rcic.trip_why = "mechanical overspeed on start".into();
                self.log.add(self.t, Severity::Alarm, "ECCS", "RCIC tripped on overspeed: reset at the trip throttle valve");
            }
        }
        // ---- ATWS: recirculation pump trip and alternate rod insertion
        let atws = self.p > 7.58 || self.level < L2;
        if atws {
            let mut tripped_any = false;
            for r in &mut self.recirc {
                if r.running && !r.tripped {
                    r.tripped = true;
                    tripped_any = true;
                }
            }
            if tripped_any {
                self.log.add(
                    self.t,
                    Severity::Alarm,
                    "RPT",
                    if self.p > 7.58 { "ATWS recirculation pump trip: reactor pressure high" } else { "recirculation pump trip: reactor water level L2" },
                );
            }
            if !self.rods.ari && self.kin.n > 0.05 {
                self.rods.ari = true;
                self.log.add(self.t, Severity::Alarm, "ARI", "ALTERNATE ROD INSERTION actuated");
            }
        }
        // ---- ADS
        self.ads_logic(dt);
        // ---- turbine trips
        if self.turbine != TurbineState::Tripped && self.level > L8 {
            self.turbine_trip("reactor water level high (L8)");
        }
        if self.level > L8 {
            let mut t = false;
            for f in &mut self.fw {
                if f.running && !f.tripped {
                    f.tripped = true;
                    t = true;
                }
            }
            if t {
                self.log.add(self.t, Severity::Alarm, "FEEDWATER", "feed pumps tripped: reactor water level high (L8)");
            }
        }
        if self.turbine == TurbineState::Online && self.tripped && self.t - self.trip_time > 20.0 && self.p_e < 1.0 {
            self.generator_trip("reverse power after scram");
        }
        if self.has(SmrMalfunction::TurbineTrip) && self.turbine != TurbineState::Tripped {
            self.faults.remove(&SmrMalfunction::TurbineTrip);
            self.turbine_trip("turbine trip (malfunction)");
        }
        if self.has(SmrMalfunction::RecircTrip) {
            self.faults.remove(&SmrMalfunction::RecircTrip);
            for r in &mut self.recirc {
                r.tripped = true;
            }
            self.log.add(self.t, Severity::Alarm, "RECIRC", "both recirculation pumps tripped (drive power supply fault)");
            self.info.queue_report(self.t, "SBR-1 two recirculation pump trip", "variable-frequency drive power supply fault");
        }
        if self.has(SmrMalfunction::FeedwaterLoss) {
            for f in &mut self.fw {
                f.tripped = true;
            }
        }
    }

    fn ads_logic(&mut self, dt: f64) {
        let pw = self.elec.bus_1e;
        let lp_running =
            (self.eccs.cs.running && pw[0]) || self.eccs.rhr.iter().any(|r| r.running && pw[r.div] && matches!(r.mode, RhrMode::Standby | RhrMode::Lpci));
        if self.level < L1 {
            self.ads.low_level_s += dt;
        } else {
            self.ads.low_level_s = 0.0;
        }
        let cond = self.level < L1 && (self.cont.p_dw > DW_HI_P || self.ads.low_level_s > 480.0) && lp_running;
        if self.ads.inhibit || !cond {
            if !self.ads.actuated {
                self.ads.timer = None;
            }
            return;
        }
        let t = self.ads.timer.unwrap_or(0.0) + dt;
        self.ads.timer = Some(t);
        if t >= 120.0 && !self.ads.actuated {
            self.ads.actuated = true;
            self.log.add(self.t, Severity::Alarm, "ADS", "AUTOMATIC DEPRESSURISATION: ADS valves open");
            self.info.soe(self.t, "ADS", "ADS actuation", false);
            self.sound("relief");
        }
    }

    /// Scram (RPS). `auto`: from a protection signal (subject to ATWS faults).
    pub fn reactor_trip(&mut self, why: &str, auto: bool) {
        if !auto {
            self.rps.manual = true;
        }
        if self.tripped {
            return;
        }
        self.tripped = true;
        self.trip_time = self.t;
        self.first_out = why.to_string();
        self.count("trips");
        self.fwc.setdown_until = self.t + 60.0;
        let elec = self.has(SmrMalfunction::AtwsElectrical);
        let hyd = self.has(SmrMalfunction::AtwsHydraulic) && self.rods.sdv > 0.5;
        if elec || hyd {
            self.log.add(self.t, Severity::Alarm, "RPS", format!("SCRAM DEMAND ({why}) - CONTROL RODS DID NOT INSERT"));
            if !self.counters.contains_key("atws") {
                self.count("atws");
                self.info.queue_report(
                    self.t,
                    "Anticipated transient without scram",
                    if elec { "RPS scram solenoids failed to de-energise" } else { "hydraulic lock in the scram discharge volume" },
                );
                self.info.note_cause(self.t, if elec { "RPS logic common-cause failure" } else { "scram discharge volume vent valve failure, SDV full" });
            }
        } else {
            self.sound("trip");
            self.log.add(self.t, Severity::Alarm, "RPS", format!("SCRAM: {why}"));
        }
        self.info.soe(self.t, "RPS", &format!("scram: {why}"), true);
        self.info.pa(crate::control::alarms::Priority::High, "Attention control room. S B R one scram.");
        self.info.queue_report(self.t, "SBR-1 scram", why);
    }

    /// Generator protection trip (also from the site network).
    pub fn generator_trip(&mut self, why: &str) {
        if self.turbine == TurbineState::Online {
            self.log.add(self.t, Severity::Alarm, "ELECTRICAL", format!("GENERATOR PROTECTION TRIP: {why}"));
            self.island = false;
            self.turbine_trip(&format!("generator protection: {why}"));
        }
    }

    /// Turbine trip: stop valves close; scram above 30 % power.
    pub fn turbine_trip(&mut self, why: &str) {
        if self.turbine == TurbineState::Tripped {
            return;
        }
        self.was_online = self.turbine == TurbineState::Online;
        self.turbine = TurbineState::Tripped;
        self.house_load = false;
        self.island = false;
        self.log.add(self.t, Severity::Alarm, "TURBINE", format!("TURBINE TRIP: {why}"));
        self.info.soe(self.t, "TURBINE", why, false);
        self.sound("turbine");
        if self.aprm() > 30.0 && self.mode == ModeSwitch::Run {
            self.rps.tsv = true;
            self.reactor_trip("turbine stop valve closure", true);
            // end-of-cycle recirculation pump trip: run back to minimum speed
            for r in &mut self.recirc {
                r.demand = 0.25;
                r.speed = r.speed.min(0.45);
            }
            self.flow_demand = 0.3;
        }
    }

    /// Reset the scram once rods are in and signals clear (engineers may
    /// bypass the RPS reset for ATWS recovery).
    pub fn scram_reset(&mut self, engineer: bool) -> Result<String, crate::error::Refused> {
        if !self.tripped {
            return Err("no scram to reset".into());
        }
        if self.t - self.trip_time < 10.0 {
            return Err("scram reset blocked for 10 s".into());
        }
        let atws = !self.rods.all_in();
        if atws && !engineer {
            return Err("rods not all in: RPS reset needs the ATWS bypass (engineer)".into());
        }
        let clear = self.p <= 7.48 && self.level >= L3 && self.cont.p_dw <= DW_HI_P && !(self.mode == ModeSwitch::Run && self.msiv[0].min(self.msiv[1]) < 0.9);
        if !clear && !engineer {
            return Err("scram signals still present".into());
        }
        self.tripped = false;
        self.rps = RpsFlags::default();
        self.rods.sdv_drain = true;
        self.log.add(self.t, Severity::Info, "RPS", "scram reset: SDV vent and drain valves open");
        Ok("scram reset".into())
    }
}
