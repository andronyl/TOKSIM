//! HSN-1: a pulsed spallation neutron source fed by the HCR-18 injector.
//!
//! The collider's linac and booster send 1.2 GeV proton pulses at 25 Hz to a
//! water-cooled tungsten target whenever the collider is not taking beam for
//! a fill. Spallation neutrons are slowed down in a 20 K liquid-hydrogen cold
//! moderator (refrigerated by the central cryoplant) and a water moderator,
//! and feed six instrument beamlines. A machine protection system trips the
//! beam on target over-temperature, low cooling flow, a warm moderator, an
//! open shutter with the hall open, or loss of the injector.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::eventlog::EventLog;
use crate::rng::Rng;

/// Spallation source design beam power \[MW\].
pub const P_MAX_MW: f64 = 1.0;
/// target life \[MWh on target\] before the window is due for exchange
pub const TARGET_LIFE_MWH: f64 = 5000.0;

/// A spallation source fault the instructor can insert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SnsFault {
    /// HSN-1 target cooling pump trip.
    TargetCoolingTrip,
    /// HSN-1 target cooling pump trip.
    ModeratorRefrigerator,
    /// HSN-1 target cooling pump trip.
    ShutterStuck,
    /// HSN-1 target cooling pump trip.
    TargetLeak,
}

impl SnsFault {
    /// Every variant, in display order.
    pub const ALL: [SnsFault; 4] = [SnsFault::TargetCoolingTrip, SnsFault::ModeratorRefrigerator, SnsFault::ShutterStuck, SnsFault::TargetLeak];
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            SnsFault::TargetCoolingTrip => "HSN-1 target cooling pump trip",
            SnsFault::ModeratorRefrigerator => "HSN-1 cold moderator circulator failure",
            SnsFault::ShutterStuck => "HSN-1 beamline 3 shutter stuck open",
            SnsFault::TargetLeak => "HSN-1 target cladding breach (spallation products to the cooling water)",
        }
    }
}

/// A neutron beamline.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Beamline {
    /// Tag.
    pub tag: String,
    /// Instrument.
    pub instrument: String,
    /// views the cold moderator (else the water moderator)
    pub cold: bool,
    /// Whether shutter.
    pub shutter: bool,
    /// Whether it is running.
    pub running: bool,
    /// neutrons counted in this experiment \[1e9\]
    pub counts: f64,
    /// Experiments.
    pub experiments: u32,
}

/// The spallation neutron source.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Sns {
    /// Whether beam on.
    pub beam_on: bool,
    /// requested beam power \[MW\]
    pub p_set: f64,
    /// Beam power.
    pub p_beam: f64,
    /// pulses go to HCR-18 for a fill
    pub injector_busy: bool,
    /// Whether injector is healthy.
    pub injector_ok: bool,
    /// Target time.
    pub target_t: f64,
    /// Target flow.
    pub target_flow: f64,
    /// Target \[MWh\].
    pub target_mwh: f64,
    /// Moderator time.
    pub moderator_t: f64,
    /// Whether hall open.
    pub hall_open: bool,
    /// Beamlines.
    pub beamlines: Vec<Beamline>,
    /// Trips.
    pub trips: u32,
    /// Trip reason.
    pub trip_reason: String,
    /// activity in the target cooling water \[GBq\]
    pub water_gbq: f64,
    /// release to the stack \[Bq/s\]
    pub release_bq_s: f64,
    /// instrument hall dose rate \[uSv/h\]
    pub hall_dose: f64,
    /// Whether it has power.
    pub powered: bool,
    /// Electrical power.
    pub p_elec: f64,
    /// refrigeration needed by the cold moderator \[kW eq.\]
    pub cryo_demand: f64,
    /// fraction of it delivered
    pub cryo_supply: f64,
    /// Active instructor faults.
    pub faults: Vec<SnsFault>,
    /// Delivered \[MWh\].
    pub delivered_mwh: f64,
    /// Random number generator.
    pub rng: Rng,
}

impl Default for Sns {
    fn default() -> Self {
        let bl = |i: usize, name: &str, cold: bool| Beamline {
            tag: format!("BL-{}", i + 1),
            instrument: name.into(),
            cold,
            shutter: true,
            running: true,
            counts: 0.0,
            experiments: 0,
        };
        Self {
            beam_on: true,
            p_set: 0.8,
            p_beam: 0.8,
            injector_busy: false,
            injector_ok: true,
            target_t: 95.0,
            target_flow: 1.0,
            target_mwh: 1800.0,
            moderator_t: 20.0,
            hall_open: false,
            beamlines: vec![
                bl(0, "SANS small-angle scattering", true),
                bl(1, "reflectometer", true),
                bl(2, "powder diffractometer", false),
                bl(3, "backscattering spectrometer", true),
                bl(4, "imaging station", false),
                bl(5, "irradiation / fundamental physics", true),
            ],
            trips: 0,
            trip_reason: String::new(),
            water_gbq: 30.0,
            release_bq_s: 0.0,
            hall_dose: 0.3,
            powered: true,
            p_elec: 0.0,
            cryo_demand: 0.0,
            cryo_supply: 1.0,
            faults: Vec::new(),
            delivered_mwh: 0.0,
            rng: Rng::new(0x5115, 23),
        }
    }
}

impl Sns {
    /// Has.
    pub fn has(&self, f: SnsFault) -> bool {
        self.faults.contains(&f)
    }

    /// Insert an instructor fault.
    pub fn inject(&mut self, f: SnsFault, log: &mut EventLog, t: f64) {
        if !self.faults.contains(&f) {
            self.faults.push(f);
        }
        log.add(t, Severity::Info, "INSTRUCTOR", format!("malfunction: {}", f.label()));
    }

    /// Clear faults.
    pub fn clear_faults(&mut self) {
        self.faults.clear();
    }

    fn trip(&mut self, why: &str, log: &mut EventLog, t: f64) {
        if self.beam_on {
            self.beam_on = false;
            self.trips += 1;
            self.trip_reason = why.into();
            log.add(t, Severity::Alarm, "HSN-1", format!("BEAM TRIP: {why}"));
        }
    }

    /// Beam.
    pub fn beam(&mut self, on: bool) -> Result<String, crate::error::Refused> {
        if on {
            if !self.powered {
                return Err("HSN-1 feeder de-energised".into());
            }
            if self.hall_open {
                return Err("instrument hall open: search and lock it first".into());
            }
            if self.target_flow < 0.8 {
                return Err("target cooling flow low".into());
            }
            if self.moderator_t > 26.0 {
                return Err(format!("cold moderator at {:.0} K", self.moderator_t).into());
            }
            self.trip_reason.clear();
        }
        self.beam_on = on;
        Ok(format!("HSN-1 beam {}", if on { "ON (ramping)" } else { "OFF" }))
    }

    /// Set the hall.
    pub fn set_hall(&mut self, open: bool) -> Result<String, crate::error::Refused> {
        if open && self.beam_on {
            return Err("beam on: the hall cannot be opened".into());
        }
        self.hall_open = open;
        Ok(format!("instrument hall {}", if open { "OPEN for access" } else { "searched and locked" }))
    }

    /// Shutter.
    pub fn shutter(&mut self, i: usize, open: bool) -> Result<String, crate::error::Refused> {
        let stuck = self.has(SnsFault::ShutterStuck) && i == 2;
        let b = self.beamlines.get_mut(i).ok_or("no such beamline")?;
        if stuck && !open {
            return Err(format!("{} shutter does not move (stuck open)", b.tag).into());
        }
        b.shutter = open;
        Ok(format!("{} shutter {}", b.tag, if open { "open" } else { "closed" }))
    }

    /// `col_injecting`: HCR-18 is taking injector pulses; `injector_fault`: the injector is down.
    pub fn step(&mut self, dt: f64, t: f64, col_injecting: bool, injector_fault: bool, log: &mut EventLog) {
        self.injector_busy = col_injecting;
        self.injector_ok = !injector_fault;
        if !self.powered {
            self.trip("loss of supply", log, t);
        }
        if injector_fault {
            self.trip("injector fault", log, t);
        }
        // target cooling and temperature
        let flow_target = if self.has(SnsFault::TargetCoolingTrip) || !self.powered { 0.15 } else { 1.0 };
        self.target_flow += (flow_target - self.target_flow) * (dt / 8.0).min(1.0);
        let heat = self.p_beam * 0.6;
        let t_eq = 35.0 + heat * 75.0 / self.target_flow.max(0.05);
        self.target_t += (t_eq - self.target_t) * (dt / 20.0).min(1.0);
        // cold moderator: heated by the beam, cooled by the cryoplant share
        self.cryo_demand = 2.0 + 4.0 * self.p_beam;
        let cool = if self.has(SnsFault::ModeratorRefrigerator) { 0.0 } else { self.cryo_supply.min(1.2) };
        let dtm = (1.0 - cool) * (0.4 + self.p_beam * 1.6) - (self.moderator_t - 20.0) * cool * 0.05;
        self.moderator_t = (self.moderator_t + dtm * dt / 60.0).clamp(20.0, 300.0);
        // machine protection
        if self.target_t > 160.0 {
            self.trip("target temperature high", log, t);
        } else if self.target_flow < 0.6 && self.p_beam > 0.05 {
            self.trip("target cooling flow low", log, t);
        } else if self.moderator_t > 26.0 {
            self.trip("cold moderator temperature high (hydrogen)", log, t);
        } else if self.hall_open {
            self.trip("instrument hall access", log, t);
        }
        // beam power: shared with HCR-18 fills, ramped
        let target = if self.beam_on && !self.injector_busy { self.p_set.clamp(0.0, P_MAX_MW) } else { 0.0 };
        let rate = if target < self.p_beam { 1.0 } else { 0.02 };
        self.p_beam += (target - self.p_beam).clamp(-rate * dt, rate * dt);
        let mwh = self.p_beam * dt / 3600.0;
        self.target_mwh += mwh;
        self.delivered_mwh += mwh;
        // neutrons to the instruments
        let cold_factor = ((30.0 - self.moderator_t) / 10.0).clamp(0.0, 1.0);
        for b in &mut self.beamlines {
            if b.shutter && b.running {
                let f = if b.cold { cold_factor } else { 1.0 };
                b.counts += self.p_beam * f * 3.0 * dt;
                if b.counts > 5.0e5 {
                    b.counts = 0.0;
                    b.experiments += 1;
                }
            }
        }
        // target ageing and leaks
        let breached = self.has(SnsFault::TargetLeak) || self.target_mwh > TARGET_LIFE_MWH * 1.1;
        if breached {
            self.water_gbq += self.p_beam * 20.0 * dt / 60.0 + 0.05 * dt;
        }
        self.water_gbq *= 1.0 - dt / (12.0 * 3600.0);
        // the cooling water gas separator vents to the stack (tritium, noble gases)
        self.release_bq_s = self.water_gbq * 1e9 * 2.0e-6;
        // instrument hall: open shutters with beam, or the hall opened under a stuck shutter
        let open = self.beamlines.iter().filter(|b| b.shutter).count() as f64;
        self.hall_dose = 0.2 + if self.hall_open { open * self.p_beam * 800.0 } else { self.p_beam * 0.4 };
        self.p_elec = if self.powered { 2.0 + 5.5 * self.p_beam } else { 0.0 };
    }

    /// Exchange target.
    pub fn exchange_target(&mut self, log: &mut EventLog, t: f64) -> Result<String, crate::error::Refused> {
        if self.beam_on || self.p_beam > 0.0 {
            return Err("beam must be off".into());
        }
        if !self.hall_open {
            return Err("the target exchange needs the hall open".into());
        }
        self.target_mwh = 0.0;
        self.faults.retain(|f| *f != SnsFault::TargetLeak);
        log.add(t, Severity::Info, "HSN-1", "target exchanged (remote handling)");
        Ok("new target installed".into())
    }
}
