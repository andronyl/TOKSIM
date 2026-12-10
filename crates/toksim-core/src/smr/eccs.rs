//! Emergency core cooling: RCIC, HPCF, core spray, RHR (LPCI, shutdown
//! cooling, pool cooling, sprays), standby liquid control and alternative
//! injection (fire protection cross-tie, fire engines).
use super::props::t_sat;
use super::{L2, L8, PortState, PortTarget, PortableKind, RhrMode, Severity, Smr, SmrMalfunction};

/// Seawater temperature at the RHR heat exchangers \[C\].
pub const T_SEAWATER: f64 = 15.0;
/// RHR heat exchanger UA \[W/K\].
pub const RHR_UA: f64 = 0.12e6;

fn pump_curve(design: f64, shutoff_mpa: f64, p: f64) -> f64 {
    design * (1.0 - (p / shutoff_mpa).powi(2)).max(0.0).sqrt()
}

impl Smr {
    /// Power to an electrical division (0 = I, 1 = II).
    pub fn div_powered(&self, div: usize) -> bool {
        self.elec.bus_1e[div.min(1)]
    }

    pub(super) fn eccs_flows(&mut self, dt: f64) {
        let p = self.p;
        let pool_low = self.cont.pool_m < 5.0e5;
        let cst_low = self.cst < 0.1;
        // ---- RCIC: steam driven, DC controls, 8 kg/s from 0.5 to 8 MPa
        {
            let dc = self.elec.dc;
            let r = &mut self.eccs.rcic;
            if r.running && (!dc || p < 0.45) {
                r.running = false;
                if !r.tripped {
                    r.trip_why = if dc { "low steam pressure".into() } else { "loss of DC control power".into() };
                }
            }
            if r.running && self.cont.p_ww > 0.35 {
                r.running = false;
                r.tripped = true;
                r.trip_why = "turbine exhaust pressure high".into();
            }
            if r.running && self.level > L8 {
                r.running = false;
                r.trip_why = "reactor water level high (L8)".into();
            }
            if cst_low && !r.suction_pool {
                r.suction_pool = true;
            }
            r.flow = if r.running && !(r.suction_pool && pool_low) { 8.0 * (p / 1.0).min(1.0) } else { 0.0 };
            if r.running {
                self.cst = (self.cst - if r.suction_pool { 0.0 } else { r.flow * dt / 600_000.0 }).max(0.0);
            }
        }
        // ---- HPCF: division II motor-driven, shutoff 9 MPa
        let div2 = self.div_powered(1);
        let div1 = self.div_powered(0);
        {
            let fail = self.has(SmrMalfunction::HpcfFail);
            let h = &mut self.eccs.hpcf;
            if h.running && !div2 {
                h.running = false;
            }
            if self.level > L8 {
                h.inject = false;
            } else if h.auto && self.level < L2 && h.running {
                h.inject = true;
            }
            if cst_low {
                h.suction_pool = true;
            }
            h.flow = if h.running && h.inject && !fail && !(h.suction_pool && pool_low) { pump_curve(24.0, 9.0, p) } else { 0.0 };
            if h.running && !h.suction_pool {
                self.cst = (self.cst - h.flow * dt / 600_000.0).max(0.0);
            }
        }
        // ---- core spray: division I, shutoff 2.2 MPa
        {
            let c = &mut self.eccs.cs;
            if c.running && !div1 {
                c.running = false;
            }
            c.suction_pool = true;
            c.flow = if c.running && c.inject && !pool_low { pump_curve(45.0, 2.2, p) } else { 0.0 };
        }
        // ---- RHR trains
        let sw = self.seawater.clamp(0.0, 1.0);
        let mut q_sdc = 0.0;
        let mut q_spc = 0.0;
        let mut spray_dw = 0.0;
        let mut spray_ww = 0.0;
        for i in 0..3 {
            let powered = self.div_powered(self.eccs.rhr[i].div) && !(i == 0 && self.has(SmrMalfunction::RhrAFail));
            let r = &mut self.eccs.rhr[i];
            if r.running && !powered {
                r.running = false;
            }
            if !r.running {
                r.flow = 0.0;
                r.q_hx = 0.0;
                continue;
            }
            match r.mode {
                RhrMode::Standby | RhrMode::Lpci => {
                    r.flow = if pool_low { 0.0 } else { pump_curve(60.0, 1.5, p) };
                    if r.flow > 0.0 {
                        r.mode = RhrMode::Lpci;
                    }
                    r.q_hx = (RHR_UA * (self.cont.pool_t - T_SEAWATER) * sw).max(0.0) * (r.flow / 60.0);
                    q_spc += r.q_hx;
                }
                RhrMode::Sdc => {
                    if p > 0.9 {
                        r.mode = RhrMode::Standby;
                        r.flow = 0.0;
                        r.q_hx = 0.0;
                        self.log.add(self.t, Severity::Alarm, "RHR", format!("{} shutdown cooling isolated: reactor pressure above 0.9 MPa", r.tag));
                        continue;
                    }
                    r.flow = 60.0;
                    r.q_hx = (RHR_UA * (self.t_w - T_SEAWATER) * sw).max(0.0);
                    q_sdc += r.q_hx;
                }
                RhrMode::Spc => {
                    r.flow = 60.0;
                    r.q_hx = (RHR_UA * (self.cont.pool_t - T_SEAWATER) * sw).max(0.0);
                    q_spc += r.q_hx;
                }
                RhrMode::DwSpray => {
                    r.flow = 60.0;
                    r.q_hx = (RHR_UA * (self.cont.pool_t - T_SEAWATER) * sw).max(0.0);
                    q_spc += r.q_hx;
                    spray_dw += r.flow;
                }
                RhrMode::WwSpray => {
                    r.flow = 60.0;
                    r.q_hx = (RHR_UA * (self.cont.pool_t - T_SEAWATER) * sw).max(0.0);
                    q_spc += r.q_hx;
                    spray_ww += r.flow;
                }
            }
        }
        self.eccs.q_sdc = q_sdc;
        self.cont_spray = (spray_dw, spray_ww, q_spc);
        // ---- standby liquid control
        let mixing = self.flow > 0.08;
        let pumps = [div1, div2].iter().zip(self.eccs.slc.iter()).filter(|(pw, on)| **pw && **on).count() as f64;
        if pumps > 0.0 && self.eccs.slc_tank > 0.0 && !self.has(SmrMalfunction::SlcFail) {
            let add = 0.9 * pumps * dt * if mixing { 1.0 } else { 0.4 };
            self.boron += add;
            self.eccs.slc_tank = (self.eccs.slc_tank - 0.9 * pumps * dt / 1400.0).max(0.0);
            if self.eccs.rwcu {
                self.eccs.rwcu = false;
                self.log.add(self.t, Severity::Warn, "SLC", "RWCU isolated on SLC initiation");
            }
        }
        if self.eccs.rwcu {
            self.boron *= 1.0 - dt / 3600.0;
        }
        // ---- alternative injection: fire protection cross-tie and fire engines
        let fp = if self.eccs.fp_crosstie && self.eccs.fire_main_bar > 5.0 { pump_curve(15.0, 0.8, p) } else { 0.0 };
        let engines: f64 = self
            .portable
            .iter()
            .filter(|x| x.kind == PortableKind::FireEngine && x.target == PortTarget::RpvInjection && x.state == PortState::Connected)
            .map(|_| pump_curve(20.0, 1.0, p))
            .sum();
        self.eccs.w_alt = fp + engines;
        let _ = (t_sat(p), dt);
    }
}
