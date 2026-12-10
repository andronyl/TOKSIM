//! Primary containment: nitrogen-inerted drywell and wetwell with the
//! suppression pool, vents and vacuum breakers, sprays and flooding, leakage
//! to the reactor building, the filtered containment vent, hydrogen and the
//! reactor building.
use super::props::{cp_l, p_sat, t_sat};
use super::types::{V_DW, V_RB, V_WW};
use super::{CONT_FAIL_P, P_FIS, PortState, PortTarget, PortableKind, RhrMode, Severity, Smr};

const R_GAS: f64 = 8.314;
const M_H2: f64 = 0.002016;
const M_H2O: f64 = 0.018015;
/// Drywell structures heat capacity \[J/K\].
const C_WALL: f64 = 2.0e8;
/// Drywell floor area \[m2\].
const A_FLOOR: f64 = 100.0;
/// Pool surface area \[m2\].
const A_POOL: f64 = 300.0;

impl Smr {
    /// Gas temperature of the wetwell air space \[C\].
    pub fn ww_t(&self) -> f64 {
        self.cont.pool_t
    }

    fn ww_volume(&self) -> f64 {
        (V_WW - (self.cont.pool_m - 8.0e5) / 1000.0).max(500.0)
    }

    /// Hydrogen and oxygen mole fractions in the drywell and the wetwell.
    pub fn gas_fractions(&self) -> ((f64, f64), (f64, f64)) {
        let c = &self.cont;
        let st_dw = c.dw_steam / M_H2O;
        let h_dw = c.dw_h2 / M_H2;
        let tot_dw = (c.dw_n2 + c.dw_o2 + h_dw + st_dw).max(1.0);
        let st_ww = p_sat(c.pool_t) * 1e6 * self.ww_volume() / (R_GAS * (c.pool_t + 273.15));
        let h_ww = c.ww_h2 / M_H2;
        let tot_ww = (c.ww_n2 + c.ww_o2 + h_ww + st_ww).max(1.0);
        ((h_dw / tot_dw, c.dw_o2 / tot_dw), (h_ww / tot_ww, c.ww_o2 / tot_ww))
    }

    /// Reactor building hydrogen fraction.
    pub fn rb_h2_frac(&self) -> f64 {
        let n_air = 0.101e6 * V_RB / (R_GAS * 300.0);
        let h = self.cont.rb_h2 / M_H2;
        h / (n_air + h)
    }

    fn pool_heat(&mut self, q_j: f64) {
        let c = &mut self.cont;
        c.pool_t = (c.pool_t + q_j / (c.pool_m.max(1e5) * 4180.0)).clamp(5.0, 200.0);
    }

    pub(super) fn containment(&mut self, dt: f64) {
        let p_rpv = self.p.max(0.1);
        // ---- SRV and RCIC exhaust into the pool
        let w_pool = self.w_steam.srv + self.w_steam.rcic;
        if w_pool > 0.0 {
            let h = 2.77e6 - 4180.0 * self.cont.pool_t;
            self.cont.pool_m += w_pool * dt;
            self.pool_heat(w_pool * h * dt);
        }
        // ---- ECCS suction from the pool, LPCI and sprays return it
        let e = &self.eccs;
        let suction = e.cs.flow
            + e.rhr.iter().filter(|r| r.mode == RhrMode::Lpci).map(|r| r.flow).sum::<f64>()
            + if e.hpcf.suction_pool { e.hpcf.flow } else { 0.0 }
            + if e.rcic.suction_pool { e.rcic.flow } else { 0.0 };
        let (spray_dw, spray_ww, q_hx) = self.cont_spray;
        self.cont.pool_m = (self.cont.pool_m - (suction + spray_dw) * dt).max(1e5);
        self.pool_heat(-q_hx * dt);
        // ---- breaks into the drywell: liquid flashes, steam heats
        let flash_x = (cp_l(self.t_w) * (self.t_w - 100.0) / 2.257e6).clamp(0.0, 0.5);
        let steam_in = self.brk_steam + self.brk_liq * flash_x;
        let water_in = self.brk_liq * (1.0 - flash_x);
        let c = &mut self.cont;
        c.dw_steam += steam_in * dt;
        c.dw_floor += water_in * dt / (958.0 * A_FLOOR);
        // condensation on structures, coolers and sprays
        let p_st = c.dw_steam / M_H2O * R_GAS * (c.dw_t + 273.15) / V_DW / 1e6;
        let p_wall = p_sat(c.dw_wall);
        let mut cond = (12.0 * (p_st - p_wall) / 0.01).max(0.0).min(c.dw_steam / dt * 0.2);
        let coolers = c.dw_coolers && self.elec.bus_n;
        if coolers {
            cond += (0.5 * c.dw_steam / 60.0).min(1.0);
        }
        let fire_spray: f64 =
            self.portable.iter().filter(|x| x.kind == PortableKind::FireEngine && x.target == PortTarget::DwSpray && x.state == PortState::Connected).count()
                as f64
                * 20.0;
        let spray = spray_dw + fire_spray;
        if spray > 0.0 {
            cond += c.dw_steam * (spray / 60.0) / 30.0;
        }
        cond = cond.min(c.dw_steam / dt);
        c.dw_steam -= cond * dt;
        c.dw_floor += (cond * dt + spray * dt) / (958.0 * A_FLOOR);
        c.dw_wall += (cond * 2.257e6 + steam_in * 0.3e6) * dt / C_WALL;
        if coolers {
            c.dw_wall += (57.0 - c.dw_wall) * (dt / 1800.0).min(1.0);
        }
        if spray > 0.0 {
            let t_spray = c.pool_t.min(60.0);
            c.dw_wall += (t_spray - c.dw_wall) * (dt / 900.0).min(1.0);
        }
        // debris in the pedestal heats the drywell
        let debris_q = self.sa.debris * self.kin.decay() * P_FIS * if c.dw_floor > 0.3 { 0.1 } else { 1.0 };
        c.dw_wall += debris_q * 0.5 * dt / C_WALL;
        let t_target = c.dw_wall + if self.sa.debris > 0.0 && c.dw_floor < 0.3 { 120.0 } else { 0.0 } + if spray > 0.0 { -5.0 } else { 3.0 };
        c.dw_t += (t_target - c.dw_t) * (dt / 30.0).min(1.0);
        // floor water drains to the pool above the vent inlets
        if c.dw_floor > 1.0 {
            let drain = ((c.dw_floor - 1.0) * A_FLOOR * 958.0).min(200.0 * dt);
            c.dw_floor -= drain / (958.0 * A_FLOOR);
            c.pool_m += drain;
        }
        // ---- pressures
        let t_dw_k = c.dw_t + 273.15;
        let n_dw = c.dw_n2 + c.dw_o2 + c.dw_h2 / M_H2 + c.dw_steam / M_H2O;
        c.p_dw = n_dw * R_GAS * t_dw_k / V_DW / 1e6;
        let v_ww = (V_WW - (c.pool_m - 8.0e5) / 1000.0).max(500.0);
        let t_ww_k = c.pool_t + 273.15;
        let n_ww = c.ww_n2 + c.ww_o2 + c.ww_h2 / M_H2;
        c.p_ww = n_ww * R_GAS * t_ww_k / v_ww / 1e6 + p_sat(c.pool_t).min(1.0);
        // ---- drywell to wetwell vents (steam condensed while the pool is subcooled)
        let dp = c.p_dw - c.p_ww - 0.010;
        if dp > 0.0 {
            let f = (dp / c.p_dw.max(0.05) * dt * 4.0).min(0.3);
            let (n2, o2, h2, st) = (c.dw_n2 * f, c.dw_o2 * f, c.dw_h2 * f, c.dw_steam * f);
            c.dw_n2 -= n2;
            c.dw_o2 -= o2;
            c.dw_h2 -= h2;
            c.dw_steam -= st;
            c.ww_n2 += n2;
            c.ww_o2 += o2;
            c.ww_h2 += h2;
            c.pool_m += st;
            let h = 2.68e6 - 4180.0 * c.pool_t;
            c.pool_t = (c.pool_t + st * h / (c.pool_m * 4180.0)).clamp(5.0, 200.0);
        } else if c.p_ww - c.p_dw > 0.003 {
            // vacuum breakers
            let f = ((c.p_ww - c.p_dw) / c.p_ww * dt * 4.0).min(0.3);
            let (n2, o2, h2) = (c.ww_n2 * f, c.ww_o2 * f, c.ww_h2 * f);
            c.ww_n2 -= n2;
            c.ww_o2 -= o2;
            c.ww_h2 -= h2;
            c.dw_n2 += n2;
            c.dw_o2 += o2;
            c.dw_h2 += h2;
        }
        // wetwell spray: cools the gas space towards the spray water
        let _ = spray_ww;
        // ---- leakage to the reactor building
        let degraded = c.dw_t > 200.0 && c.p_dw > 0.4;
        c.leak = if c.failed {
            0.01
        } else if degraded {
            5.8e-6 * (c.p_dw / 0.41)
        } else if c.isolated {
            5.8e-8 * (c.p_dw / 0.41)
        } else {
            1.0e-7
        };
        let leak_h2 = (c.dw_h2 + c.ww_h2) * c.leak * dt;
        c.rb_h2 += leak_h2;
        let f = c.leak * dt;
        c.dw_h2 *= 1.0 - f;
        c.ww_h2 *= 1.0 - f;
        c.dw_n2 *= 1.0 - f;
        c.ww_n2 *= 1.0 - f;
        c.dw_steam *= 1.0 - f;
        // ---- filtered containment vent
        let can_open = self.elec.dc || c.fcvs_manual_at.is_some_and(|t| self.t >= t);
        let p_src = if c.fcvs_dw { c.p_dw } else { c.p_ww };
        c.fcvs_flow = if c.fcvs_open && can_open { 25.0 * ((p_src - 0.11) / 0.5).max(0.0) } else { 0.0 };
        if c.fcvs_flow > 0.0 {
            if c.fcvs_dw {
                let gas_kg = c.dw_n2 * 0.028 + c.dw_steam + c.dw_h2;
                let f = (c.fcvs_flow * dt / gas_kg.max(1.0)).min(0.2);
                c.dw_n2 *= 1.0 - f;
                c.dw_o2 *= 1.0 - f;
                c.dw_h2 *= 1.0 - f;
                c.dw_steam *= 1.0 - f;
            } else {
                let st_kg = p_sat(c.pool_t) * 1e6 * v_ww / (R_GAS * t_ww_k) * M_H2O;
                let gas_kg = c.ww_n2 * 0.028 + c.ww_h2 + st_kg;
                let f = (c.fcvs_flow * dt / gas_kg.max(1.0)).min(0.2);
                c.ww_n2 *= 1.0 - f;
                c.ww_o2 *= 1.0 - f;
                c.ww_h2 *= 1.0 - f;
                // venting steam boils the pool down when it is saturated
                let st_out = st_kg * f;
                c.pool_m -= st_out;
                c.pool_t -= st_out * 2.257e6 / (c.pool_m.max(1e5) * 4180.0);
            }
        }
        // the pool boils off to the wetwell when above saturation at its pressure
        let ts_ww = t_sat(c.p_ww.max(0.05));
        if c.pool_t > ts_ww {
            let boil = (c.pool_t - ts_ww) * c.pool_m * 4180.0 / 2.257e6 * (dt / 5.0).min(1.0);
            c.pool_t -= boil * 2.257e6 / (c.pool_m.max(1e5) * 4180.0);
        }
        let _ = (A_POOL, p_rpv);
        self.hydrogen(dt);
        // ---- failure
        let c = &mut self.cont;
        if !c.failed && (c.p_dw > CONT_FAIL_P || c.p_ww > CONT_FAIL_P) {
            c.failed = true;
            c.fail_why = format!("over-pressure {:.2} MPa", c.p_dw.max(c.p_ww));
        } else if !c.failed && c.dw_t > 300.0 {
            c.failed = true;
            c.fail_why = format!("drywell head seals failed at {:.0} C", c.dw_t);
        } else if !c.failed && self.sa.mcci > 2.0 {
            c.failed = true;
            c.fail_why = "basemat melt-through".into();
        }
        if c.failed && !self.counters.contains_key("cont_fail") {
            let why = c.fail_why.clone();
            self.count("cont_fail");
            self.sound("vessel");
            self.log.add(self.t, Severity::Alarm, "CONTAINMENT", format!("PRIMARY CONTAINMENT FAILURE: {why}"));
            self.info.pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. General emergency. Primary containment failure at S B R one.");
            self.info.queue_report(self.t, "SBR-1 containment failure", &why);
        }
    }

    fn hydrogen(&mut self, dt: f64) {
        let ((h_dw, o_dw), (h_ww, o_ww)) = self.gas_fractions();
        // burns where the atmosphere is no longer inert
        for (h, o, dw) in [(h_dw, o_dw, true), (h_ww, o_ww, false)] {
            if h > 0.06 && o > 0.05 {
                let c = &mut self.cont;
                c.burns += 1;
                if dw {
                    let burnt = c.dw_h2 * 0.9;
                    c.dw_h2 -= burnt;
                    c.dw_o2 = (c.dw_o2 - burnt / M_H2 * 0.5).max(0.0);
                    c.dw_steam += burnt / M_H2 * M_H2O;
                    c.dw_t += 250.0;
                } else {
                    let burnt = c.ww_h2 * 0.9;
                    c.ww_h2 -= burnt;
                    c.ww_o2 = (c.ww_o2 - burnt / M_H2 * 0.5).max(0.0);
                    c.pool_t += 1.0;
                }
                self.sound("burn");
                self.log.add(self.t, Severity::Alarm, "CONTAINMENT", format!("hydrogen burn in the {}", if dw { "drywell" } else { "wetwell" }));
            }
        }
        // reactor building: PARs, top vent, explosion
        let c = &mut self.cont;
        if c.par_ok && c.rb_h2 > 0.0 {
            c.rb_h2 -= c.rb_h2 * 2.0e-4 * dt;
        }
        if c.rb_vent {
            c.rb_h2 -= c.rb_h2 * 2.0e-3 * dt;
        }
        let frac = self.rb_h2_frac();
        if frac > 0.08 && !self.cont.rb_damaged && self.rng.chance(0.02, dt) {
            self.cont.rb_damaged = true;
            self.cont.rb_h2 = 0.0;
            self.sound("explosion");
            self.log.add(self.t, Severity::Alarm, "REACTOR BUILDING", "HYDROGEN EXPLOSION IN THE REACTOR BUILDING");
            self.info.pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. Explosion in the S B R one reactor building. Take cover.");
            self.info.queue_report(self.t, "SBR-1 reactor building hydrogen explosion", "hydrogen leaked from the primary containment");
            for p in &mut self.portable {
                if p.state == PortState::Connected && p.kind == PortableKind::FireEngine {
                    p.state = PortState::Connecting(self.t + 2400.0);
                }
            }
        }
    }
}
