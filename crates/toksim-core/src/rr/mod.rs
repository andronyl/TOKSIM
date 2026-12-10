//! SRR-1: the site's pool-type research reactor (2 MW steady state, pulsing to
//! about 1 GW for milliseconds). Uranium-zirconium-hydride fuel gives a strong
//! prompt negative temperature coefficient, which is what ends a pulse.
//!
//! * Steady-state mode with an automatic power controller on the regulating
//!   rod, and pulse mode: the transient rod is fired out by compressed air
//!   from below 1 kW, the power rises on a millisecond period and the fuel
//!   temperature turns it round; the pulse ends with a scram.
//! * Pool cooling: primary pump, heat exchanger to the site cooling water,
//!   N-16 diffuser, pool level and makeup.
//! * Four beam ports (radiography, small-angle scattering, prompt gamma
//!   analysis, diffraction) with shutters and a beam-area interlock.
//! * Irradiation positions: central thimble, two rotary-rack positions for
//!   isotopes (I-131, Sm-153, delivered to the isotope laboratory) and a
//!   pneumatic rabbit for activation analysis samples.
pub mod commands;
pub mod view;

use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::control::alarms::AlarmManager;
use crate::control::eventlog::EventLog;
use crate::engine::info::PlantInfo;
use crate::engine::trend::Trend;
use crate::rng::Rng;
use crate::site::isotopes::Product;
use crate::smr::props::{BETA_T, Kinetics};
pub use commands::{RrCommand, RrMalfunction};
pub use view::{RR_CHANNELS, RrView, rr_alarms};

/// Integration step \[s\].
pub const DT: f64 = 0.01;
/// Rated steady-state power \[W\].
pub const P_RATED: f64 = 2.0e6;
/// Prompt fuel temperature coefficient \[pcm/K\].
pub const ALPHA_FUEL: f64 = 10.0;
/// Fuel heat capacity \[J/K\] and fuel-to-pool resistance \[K/W\].
pub const C_FUEL: f64 = 1.2e5;
/// Fuel to pool thermal resistance \[K/W\].
pub const R_FUEL: f64 = 1.2e-4;
/// Pool water \[kg\].
pub const M_POOL: f64 = 1.2e5;
/// Nominal pool level above the core \[m\].
pub const POOL_LEVEL: f64 = 7.0;
/// Pool heat exchanger UA \[W/K\].
pub const UA_HX: f64 = 0.12e6;

/// Reactor operating mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RrMode {
    /// key off, rods in
    Shutdown,
    /// steady-state operation up to 2 MW
    Steady,
    /// pulse mode (fire the transient rod from below 1 kW)
    Pulse,
}

impl RrMode {
    /// All modes.
    pub const ALL: [RrMode; 3] = [RrMode::Shutdown, RrMode::Steady, RrMode::Pulse];
    /// Display text.
    pub fn label(self) -> &'static str {
        match self {
            RrMode::Shutdown => "SHUTDOWN",
            RrMode::Steady => "STEADY STATE",
            RrMode::Pulse => "PULSE",
        }
    }
}

/// Control rod identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rod {
    /// safety rod
    Safety,
    /// shim rod
    Shim,
    /// regulating rod (servo)
    Reg,
    /// transient rod (pneumatic, pulsing)
    Transient,
}

impl Rod {
    /// All rods.
    pub const ALL: [Rod; 4] = [Rod::Safety, Rod::Shim, Rod::Reg, Rod::Transient];
    /// Display text.
    pub fn label(self) -> &'static str {
        match self {
            Rod::Safety => "SAFETY",
            Rod::Shim => "SHIM",
            Rod::Reg => "REG",
            Rod::Transient => "TRANSIENT",
        }
    }
    /// Integral worth \[$\].
    pub fn worth(self) -> f64 {
        match self {
            Rod::Safety => 2.8,
            Rod::Shim => 3.6,
            Rod::Reg => 1.0,
            Rod::Transient => 3.2,
        }
    }
    fn idx(self) -> usize {
        self as usize
    }
}

/// A beam port.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BeamPort {
    /// tag
    pub tag: String,
    /// instrument
    pub instrument: String,
    /// shutter open
    pub open: bool,
    /// beam area clear (interlock)
    pub area_clear: bool,
    /// neutron flux at the sample \[n/cm2/s\]
    pub flux: f64,
    /// fluence delivered to the current experiment \[n/cm2\]
    pub fluence: f64,
    /// experiment runs completed
    pub runs: u32,
}

/// An irradiation position.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct IrrPosition {
    /// tag
    pub tag: String,
    /// relative flux
    pub flux_rel: f64,
    /// loaded product
    pub product: Option<Product>,
    /// activity \[GBq\]
    pub gbq: f64,
    /// loaded at \[s\]
    pub since: f64,
}

/// The last pulse.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PulseRecord {
    /// inserted reactivity \[$\]
    pub dollars: f64,
    /// peak power \[MW\]
    pub peak_mw: f64,
    /// width at half maximum \[ms\]
    pub fwhm_ms: f64,
    /// energy \[MJ\]
    pub energy_mj: f64,
    /// peak fuel temperature \[C\]
    pub peak_fuel: f64,
    /// fired at \[s\]
    pub t: f64,
}

/// The research reactor.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResearchReactor {
    /// simulation time \[s\]
    pub t: f64,
    /// display name
    pub name: String,
    /// operating mode
    pub mode: RrMode,
    /// kinetics (n = 1 at 2 MW)
    pub kin: Kinetics,
    /// rod positions 0 (in) .. 1 (out): safety, shim, regulating, transient
    pub rods: [f64; 4],
    /// automatic power control on the regulating rod
    pub auto: bool,
    /// power demand \[kW\]
    pub demand_kw: f64,
    /// pulse reactivity preset \[$\] (transient rod stroke)
    pub pulse_preset: f64,
    /// transient rod fired at \[s\]
    pub fired_at: Option<f64>,
    /// scram latched
    pub scrammed: bool,
    /// scram reason
    pub scram_why: String,
    /// rods magnet power (lost: rods drop)
    pub magnets: bool,
    /// excess reactivity bias \[$\]
    pub bias: f64,
    /// reactivity \[$\]
    pub rho: f64,
    /// fuel temperature \[C\]
    pub t_fuel: f64,
    /// pool temperature \[C\]
    pub t_pool: f64,
    /// pool level above the core \[m\]
    pub level: f64,
    /// primary pump running
    pub pump: bool,
    /// N-16 diffuser running
    pub diffuser: bool,
    /// makeup water valve open
    pub makeup: bool,
    /// site cooling water temperature \[C\] (set by the site)
    pub cw_temp: f64,
    /// electrical supply available (set by the site)
    pub powered: bool,
    /// heat removed by the heat exchanger \[W\]
    pub q_hx: f64,
    /// pool water activity \[Bq/L\]
    pub pool_activity: f64,
    /// Ar-41 release rate to the stack \[Bq/s\]
    pub ar41_bq_s: f64,
    /// beam ports
    pub ports: Vec<BeamPort>,
    /// irradiation positions: central thimble, rack A, rack B, rabbit
    pub positions: Vec<IrrPosition>,
    /// targets delivered to the isotope laboratory (product, GBq), taken by the site
    #[serde(default)]
    pub to_lab: Vec<(Product, f64)>,
    /// activation analysis samples counted
    pub naa_samples: u32,
    /// energy produced \[MWh\]
    pub mwh: f64,
    /// the last pulse
    pub last_pulse: PulseRecord,
    /// pulses fired
    pub pulses: u32,
    /// peak tracking during a pulse
    pulse_trk: Option<PulseTrack>,
    /// malfunctions
    pub faults: std::collections::BTreeSet<RrMalfunction>,
    /// alarms
    #[serde(skip, default = "rr_alarm_mgr")]
    pub alarms: AlarmManager<RrView>,
    /// process view
    #[serde(skip)]
    pub v: RrView,
    /// historian
    #[serde(skip)]
    pub trend: Option<Trend>,
    /// plant information (audit, PA, reports)
    pub info: PlantInfo,
    /// event log
    pub log: EventLog,
    /// random numbers
    pub rng: Rng,
    /// one-shot sound serial
    pub sound_serial: u64,
    /// last one-shot sound
    pub sound_last: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
struct PulseTrack {
    peak: f64,
    t_peak: f64,
    above_half: f64,
    samples: Vec<f64>,
    h: f64,
    energy: f64,
    peak_fuel: f64,
}

fn rr_alarm_mgr() -> AlarmManager<RrView> {
    AlarmManager::with_defs(rr_alarms())
}

impl Default for ResearchReactor {
    fn default() -> Self {
        Self::new(7)
    }
}

impl ResearchReactor {
    /// Shut down, rods in, pool at 25 C.
    pub fn new(seed: u64) -> Self {
        let port =
            |tag: &str, inst: &str| BeamPort { tag: tag.into(), instrument: inst.into(), open: false, area_clear: true, flux: 0.0, fluence: 0.0, runs: 0 };
        let pos = |tag: &str, f: f64| IrrPosition { tag: tag.into(), flux_rel: f, product: None, gbq: 0.0, since: 0.0 };
        let mut r = Self {
            t: 0.0,
            name: "SRR-1  Pool research reactor".into(),
            mode: RrMode::Shutdown,
            kin: Kinetics::equilibrium(1e-9, false),
            rods: [0.0; 4],
            auto: false,
            demand_kw: 1000.0,
            pulse_preset: 2.0,
            fired_at: None,
            scrammed: false,
            scram_why: String::new(),
            magnets: true,
            bias: 0.0,
            rho: 0.0,
            t_fuel: 25.0,
            t_pool: 25.0,
            level: POOL_LEVEL,
            pump: false,
            diffuser: false,
            makeup: false,
            cw_temp: 20.0,
            powered: true,
            q_hx: 0.0,
            pool_activity: 5.0,
            ar41_bq_s: 0.0,
            ports: vec![
                port("BP-1", "neutron radiography"),
                port("BP-2", "small-angle scattering"),
                port("BP-3", "prompt gamma analysis"),
                port("BP-4", "powder diffraction"),
            ],
            positions: vec![pos("CT central thimble", 1.0), pos("RSR-A rotary rack", 0.35), pos("RSR-B rotary rack", 0.35), pos("PTS rabbit", 0.6)],
            to_lab: Vec::new(),
            naa_samples: 0,
            mwh: 0.0,
            last_pulse: PulseRecord::default(),
            pulses: 0,
            pulse_trk: None,
            faults: std::collections::BTreeSet::default(),
            alarms: rr_alarm_mgr(),
            v: RrView::default(),
            trend: None,
            info: PlantInfo::default(),
            log: EventLog::default(),
            rng: Rng::new(seed, 53),
            sound_serial: 0,
            sound_last: String::new(),
        };
        r.kin.d = [0.0; 7];
        // cold clean excess $8.4: shut down by $2.2 with all rods in; enough for 2 MW with equilibrium xenon
        r.bias = 8.4;
        r.post_load();
        r.log.add(0.0, Severity::Info, "SRR", "SRR-1 shut down, rods in, pool 25 C");
        r
    }

    /// In steady state at `kw` under automatic control, critical on the shim
    /// rod with the regulating rod at mid stroke and equilibrium xenon.
    pub fn at_power(seed: u64, kw: f64) -> Self {
        let mut r = Self::new(seed);
        let n = (kw * 1e3 / P_RATED).clamp(1e-6, 1.0);
        r.mode = RrMode::Steady;
        r.pump = true;
        r.diffuser = true;
        r.kin = Kinetics::equilibrium(n, true);
        r.t_pool = r.cw_temp + n * P_RATED / UA_HX;
        r.t_fuel = r.t_pool + n * P_RATED * R_FUEL;
        r.rods = [1.0, 0.5, 0.5, 0.0];
        let (mut a, mut b) = (0.0, 1.0);
        for _ in 0..40 {
            r.rods[1] = 0.5 * (a + b);
            let rho = r.bias + r.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
            if rho < 0.0 {
                a = r.rods[1];
            } else {
                b = r.rods[1];
            }
        }
        r.demand_kw = kw;
        r.auto = true;
        r.log.add(0.0, Severity::Info, "SRR", format!("SRR-1 at {kw:.0} kW, automatic control"));
        r.update_view();
        r.v.inv_period = 0.0;
        r.v.period = 0.0;
        r
    }

    /// Shut down in PULSE mode at source level, just subcritical on the safety
    /// rod (shim and regulating rods in), pump running: ready to fire.
    pub fn pulse_ready(seed: u64) -> Self {
        let mut r = Self::new(seed);
        r.mode = RrMode::Pulse;
        r.pump = true;
        let (mut a, mut b) = (0.0, 1.0);
        for _ in 0..40 {
            r.rods[0] = 0.5 * (a + b);
            let rho = r.bias + r.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
            if rho < -0.05 {
                a = r.rods[0];
            } else {
                b = r.rods[0];
            }
        }
        r.rods[0] = a;
        r.log.add(0.0, Severity::Info, "SRR", "SRR-1 in PULSE mode, just subcritical");
        r.update_view();
        r
    }

    /// Rebuild unsaved state.
    pub fn post_load(&mut self) {
        if self.trend.is_none() {
            self.trend = Some(Trend::with_channels(48_000, RR_CHANNELS.len()));
        }
        self.alarms.defs = rr_alarms();
        self.update_view();
    }

    pub(crate) fn sound(&mut self, what: &str) {
        self.sound_serial += 1;
        self.sound_last = what.into();
    }

    /// Whether a malfunction is active.
    pub fn has(&self, m: RrMalfunction) -> bool {
        self.faults.contains(&m)
    }

    /// Integral worth of a rod at its position \[$\] (S-curve).
    pub fn rod_rho(rod: Rod, pos: f64) -> f64 {
        let z = pos.clamp(0.0, 1.0);
        rod.worth() * (z - (std::f64::consts::TAU * z).sin() / std::f64::consts::TAU)
    }

    /// Reactivity components \[$\].
    pub fn reactivity_terms(&self) -> [(&'static str, f64); 5] {
        let rods: f64 = Rod::ALL.iter().map(|r| Self::rod_rho(*r, self.rods[r.idx()]) - r.worth()).sum();
        [
            ("rods", rods),
            ("fuel temperature", -ALPHA_FUEL * (self.t_fuel - 25.0) / (BETA_T * 1e5)),
            ("pool temperature", -(self.t_pool - 25.0) / (BETA_T * 1e5)),
            ("xenon", -0.9 * self.kin.xenon_rel()),
            ("experiments", if self.positions.iter().any(|p| p.product.is_some()) { -0.12 } else { 0.0 }),
        ]
    }

    /// Thermal power \[MW\].
    pub fn power_mw(&self) -> f64 {
        self.kin.n * P_RATED / 1e6
    }

    /// Indicated power \[kW\] (a drifting channel reads low).
    pub fn indicated_kw(&self) -> f64 {
        let k = if self.has(RrMalfunction::ChannelDrift) { 0.8 } else { 1.0 };
        self.kin.n * P_RATED / 1e3 * k
    }

    /// Reactor period \[s\] (infinite when steady).
    pub fn period(&self) -> f64 {
        self.v.period
    }

    /// Advance one step.
    pub fn step(&mut self) {
        let dt = DT;
        self.t += dt;
        self.info.set_clock(self.t);
        self.magnets = self.powered && !self.has(RrMalfunction::LossOfPower);
        if !self.magnets && !self.scrammed && self.rods.iter().take(3).any(|r| *r > 0.0) {
            self.scram("loss of rod magnet power");
        }
        self.protection();
        self.rod_motion(dt);
        // kinetics: sub-step finely around a pulse
        self.rho = self.bias + self.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
        let pulsing = self.fired_at.is_some_and(|t0| self.t - t0 < 1.0);
        let sub = if pulsing { 20 } else { 1 };
        let h = dt / f64::from(sub);
        for _ in 0..sub {
            self.rho = self.bias + self.reactivity_terms().iter().map(|x| x.1).sum::<f64>();
            self.kin.step(self.rho * BETA_T, h);
            // fuel heats adiabatically on the pulse time scale
            let q = self.kin.n * P_RATED;
            let to_pool = (self.t_fuel - self.t_pool) / R_FUEL;
            self.t_fuel += h * (q - to_pool) / C_FUEL;
            self.track_pulse(q, h);
        }
        self.thermal(dt);
        self.experiments(dt);
        if self.kin.n > 1e-3 {
            self.mwh += self.power_mw() * dt / 3600.0;
        }
        self.update_view();
        let v = self.v.clone();
        if ((self.t * 100.0).round() as u64).is_multiple_of(50) {
            self.alarms.evaluate(self.t, &v, 0.5, &mut self.log);
        }
        if let Some(tr) = self.trend.as_mut()
            && ((self.t * 100.0).round() as u64).is_multiple_of(10)
        {
            let row: Vec<f64> = RR_CHANNELS.iter().map(|c| (c.2)(&self.v)).collect();
            tr.append_row(self.t, &row);
        }
    }

    fn track_pulse(&mut self, q: f64, h: f64) {
        if self.fired_at.is_none_or(|t0| self.t - t0 > 0.5) {
            return;
        }
        let Some(tk) = self.pulse_trk.as_mut() else { return };
        tk.energy += q * h;
        tk.h = h;
        tk.samples.push(q);
        if q > tk.peak {
            tk.peak = q;
            tk.t_peak = self.t;
        }

        tk.peak_fuel = tk.peak_fuel.max(self.t_fuel);
    }

    fn protection(&mut self) {
        if self.scrammed {
            return;
        }
        let kw = self.indicated_kw();
        let why = if self.mode == RrMode::Steady && kw > 2200.0 {
            Some("power high 110 %")
        } else if self.t_fuel > if self.mode == RrMode::Pulse { 900.0 } else { 600.0 } {
            Some("fuel temperature high")
        } else if self.mode == RrMode::Steady && self.v.period > 0.0 && self.v.period < 3.0 && kw > 1.0 {
            Some("period short (3 s)")
        } else if self.level < 6.0 {
            Some("pool level low")
        } else if kw > 300.0 && !self.pump && self.mode == RrMode::Steady {
            Some("primary flow low above 300 kW")
        } else if self.t_pool > 50.0 {
            Some("pool temperature high")
        } else {
            None
        };
        if let Some(w) = why {
            self.scram(w);
        }
        // a pulse ends with a scram after 15 s
        if let Some(t0) = self.fired_at
            && self.t - t0 > 15.0
            && self.mode == RrMode::Pulse
        {
            self.scram("end of pulse");
        }
    }

    /// Scram: magnets released, rods fall in, transient rod vented.
    pub fn scram(&mut self, why: &str) {
        if self.scrammed {
            return;
        }
        self.scrammed = true;
        self.scram_why = why.into();
        self.auto = false;
        self.sound("trip");
        self.log.add(self.t, Severity::Alarm, "SRR", format!("SCRAM: {why}"));
        if why != "end of pulse" {
            self.info.pa(crate::control::alarms::Priority::High, "Attention control room. S R R one scram.");
        }
    }

    fn rod_motion(&mut self, dt: f64) {
        if self.scrammed {
            for i in 0..3 {
                self.rods[i] = (self.rods[i] - dt / 0.7).max(0.0);
            }
            if !self.has(RrMalfunction::TransientRodStuck) {
                self.rods[3] = (self.rods[3] - dt / 0.5).max(0.0);
            }
            if let Some(tk) = self.pulse_trk.take() {
                self.finish_pulse(tk);
            }
            return;
        }
        // automatic power control on the regulating rod
        if self.auto && self.mode == RrMode::Steady {
            let target = self.demand_kw.clamp(0.0, 2000.0) / 1000.0 / 2.0;
            let err = (target - self.kin.n) / target.max(0.01);
            let per = self.v.period;
            let mut speed = (err * 0.05).clamp(-0.02, 0.02);
            if per > 0.0 && per < 20.0 && speed > 0.0 {
                speed = 0.0;
            }
            self.rods[2] = (self.rods[2] + speed * dt).clamp(0.0, 1.0);
            // the shim follows slowly when the regulating rod nears the end of its stroke
            let follow = if self.rods[2] > 0.85 && speed > 0.0 {
                0.004
            } else if self.rods[2] < 0.15 && speed < 0.0 {
                -0.004
            } else {
                0.0
            };
            self.rods[1] = (self.rods[1] + follow * dt).clamp(0.0, 1.0);
        }
        if self.has(RrMalfunction::ShimRodDrop) {
            self.rods[1] = (self.rods[1] - dt / 0.7).max(0.0);
        }
    }

    fn finish_pulse(&mut self, mut tk: PulseTrack) {
        tk.above_half = tk.samples.iter().filter(|x| **x > 0.5 * tk.peak).count() as f64 * tk.h;
        self.last_pulse = PulseRecord {
            dollars: self.last_pulse.dollars,
            peak_mw: tk.peak / 1e6,
            fwhm_ms: tk.above_half * 1e3,
            energy_mj: tk.energy / 1e6,
            peak_fuel: tk.peak_fuel,
            t: self.fired_at.unwrap_or(self.t),
        };
        self.log.add(
            self.t,
            Severity::Info,
            "PULSE",
            format!(
                "pulse {}: ${:.2}, peak {:.0} MW, FWHM {:.1} ms, {:.1} MJ, peak fuel {:.0} C",
                self.pulses, self.last_pulse.dollars, self.last_pulse.peak_mw, self.last_pulse.fwhm_ms, self.last_pulse.energy_mj, self.last_pulse.peak_fuel
            ),
        );
    }

    fn thermal(&mut self, dt: f64) {
        let pump = self.pump && self.powered && !self.has(RrMalfunction::PumpTrip);
        if self.pump && !pump && self.has(RrMalfunction::PumpTrip) {
            self.pump = false;
            self.log.add(self.t, Severity::Alarm, "SRR", "primary pump tripped");
        }
        let fouling = if self.has(RrMalfunction::HxFouling) { 0.4 } else { 1.0 };
        self.q_hx = if pump { UA_HX * fouling * (self.t_pool - self.cw_temp).max(0.0) } else { 0.0 };
        let to_pool = (self.t_fuel - self.t_pool) / R_FUEL;
        let loss = 2.0e3 * (self.t_pool - 20.0).max(0.0);
        self.t_pool += dt * (to_pool - self.q_hx - loss) / (M_POOL * 4180.0);
        // pool level: evaporation, leaks, makeup
        // the leak is in the primary loop: stopping the pump leaves only a slow seep past the isolation valve
        let leak = match (self.has(RrMalfunction::PoolLeak), self.pump) {
            (false, _) => 0.0,
            (true, true) => 4.0e-4,
            (true, false) => 0.6e-4,
        };
        let evap = 2.0e-8 * (self.t_pool - 20.0).max(0.0);
        let mk = if self.makeup { 3.0e-4 } else { 0.0 };
        self.level = (self.level + dt * (mk - leak - evap)).clamp(0.0, 7.4);
        if self.level >= 7.39 && self.makeup {
            self.makeup = false;
        }
        self.diffuser = self.diffuser && self.powered && !self.has(RrMalfunction::DiffuserTrip);
        // activity: fission products from a failed element, Ar-41 from the ports and the pool
        let failed = self.has(RrMalfunction::FuelFailure);
        let src = if failed { 4.0e3 * self.kin.n.max(0.01) } else { 0.0 };
        self.pool_activity += dt * (src - self.pool_activity * 1e-5);
        self.pool_activity = self.pool_activity.max(5.0);
        let ports_open = self.ports.iter().filter(|p| p.open).count() as f64;
        self.ar41_bq_s = self.kin.n.clamp(0.0, 2.0) * (4.0e5 + 2.5e5 * ports_open) + if failed { self.kin.n * 2.0e6 } else { 0.0 };
    }

    fn experiments(&mut self, dt: f64) {
        let phi = self.kin.n.clamp(0.0, 2.0) * 2.0e13;
        for p in &mut self.ports {
            p.flux = if p.open { phi * 1e-4 } else { 0.0 };
            if p.open {
                p.fluence += p.flux * dt;
                if p.fluence >= 5.0e12 {
                    p.fluence = 0.0;
                    p.runs += 1;
                }
            }
        }
        let n = self.kin.n.clamp(0.0, 2.0);
        for x in &mut self.positions {
            if let Some(prod) = x.product {
                let l = prod.lambda();
                x.gbq += (prod.saturation_gbq() * 0.25 * n * x.flux_rel * l - l * x.gbq) * dt;
            }
        }
    }

    /// Fire the transient rod (pulse mode, from below 1 kW).
    pub fn fire(&mut self) -> Result<String, crate::error::Refused> {
        if self.mode != RrMode::Pulse {
            return Err("not in PULSE mode".into());
        }
        if self.scrammed {
            return Err("scram not reset".into());
        }
        if self.indicated_kw() > 1.0 {
            return Err("pulse interlock: power must be below 1 kW".into());
        }
        if self.pulse_preset > 3.2 {
            return Err("pulse interlock: preset above $3.20".into());
        }
        let stroke = {
            // invert the transient rod worth curve for the preset
            let (mut a, mut b) = (0.0, 1.0);
            for _ in 0..40 {
                let m = 0.5 * (a + b);
                if Self::rod_rho(Rod::Transient, m) < self.pulse_preset {
                    a = m;
                } else {
                    b = m;
                }
            }
            a
        };
        self.rods[3] = stroke;
        self.fired_at = Some(self.t);
        self.pulses += 1;
        self.last_pulse.dollars = self.pulse_preset;
        self.pulse_trk = Some(PulseTrack { peak_fuel: self.t_fuel, ..Default::default() });
        self.sound("pulse");
        self.log.add(self.t, Severity::Warn, "PULSE", format!("transient rod fired: ${:.2}", self.pulse_preset));
        Ok(format!("pulse ${:.2} fired", self.pulse_preset))
    }

    /// Take a target out of a position and send it to the isotope laboratory.
    pub fn unload(&mut self, i: usize) -> Result<String, crate::error::Refused> {
        if self.has(RrMalfunction::RabbitStuck) && i == 3 {
            return Err("rabbit capsule stuck in the transfer tube".into());
        }
        let x = self.positions.get_mut(i).ok_or("no such position")?;
        let prod = x.product.take().ok_or("position empty")?;
        let gbq = x.gbq;
        x.gbq = 0.0;
        if i == 3 {
            self.naa_samples += 1;
            return Ok(format!("activation analysis sample counted ({gbq:.3} GBq)"));
        }
        self.to_lab.push((prod, gbq));
        Ok(format!("{} target ({gbq:.0} GBq) to the isotope laboratory", prod.label()))
    }
}
