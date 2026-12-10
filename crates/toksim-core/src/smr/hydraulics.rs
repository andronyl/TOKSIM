//! Reactor vessel thermal-hydraulics: recirculation and core flow, steam
//! lines, turbine control and bypass, SRVs, feedwater, and the water and
//! steam inventories that set pressure and level.
use super::props::{cp_l, h_fg, p_sat, rho_g, rho_l, t_sat};
use super::{
    A_UP, BAF, BPV_CAP, C_METAL, P_NOM, P_RATED, PE_RATED, RhrMode, SRV_CAP, Smr, SmrMalfunction, SteamFlows, TCV_CAP, TurbineState, V_2PH, V_BELOW_BAF,
    V_CORE, V_DOME, ValveMode, W_ST_NOM,
};

/// Free volume below the narrow-range zero for a level \[m above TAF\].
fn volume_at(level: f64) -> f64 {
    if level >= 0.0 {
        V_BELOW_BAF + V_CORE + A_UP * level
    } else if level >= BAF {
        V_BELOW_BAF + V_CORE * (level - BAF) / -BAF
    } else {
        (V_BELOW_BAF + (level - BAF) * 5.0).max(0.0)
    }
}

fn level_at(v: f64) -> f64 {
    if v >= V_BELOW_BAF + V_CORE {
        (v - V_BELOW_BAF - V_CORE) / A_UP
    } else if v >= V_BELOW_BAF {
        BAF + (v - V_BELOW_BAF) / V_CORE * -BAF
    } else {
        BAF - (V_BELOW_BAF - v) / 5.0
    }
}

/// Void volume displacing water into the downcomer \[m3\].
fn void_volume(v_liq: f64, void: f64) -> f64 {
    let cover = ((v_liq - V_BELOW_BAF) / V_CORE).clamp(0.0, 1.0);
    void * V_2PH * cover
}

/// Water inventory \[kg\] giving a narrow-range level at temperature and voids.
pub fn mass_for_level(level: f64, t_w: f64, void: f64) -> f64 {
    let v = volume_at(level);
    // solve v = v_liq + void_volume(v_liq)
    let mut v_liq = v - void * V_2PH;
    for _ in 0..20 {
        v_liq = v - void_volume(v_liq, void);
    }
    v_liq.max(0.0) * rho_l(t_w)
}

/// Narrow-range (downcomer) level for an inventory.
pub fn level_of(m_w: f64, t_w: f64, void: f64) -> f64 {
    let v_liq = m_w / rho_l(t_w);
    level_at(v_liq + void_volume(v_liq, void))
}

/// Dome pressure \[MPa\] from the steam density.
pub fn p_from_rho(rho: f64) -> f64 {
    (-5.0 + (25.0 + 0.08 * rho.max(0.0)).sqrt()) / 0.04
}

impl Smr {
    /// Water injected into the vessel by ECCS and CRD this step \[kg/s\].
    pub fn eccs_injection(&self) -> f64 {
        let e = &self.eccs;
        e.hpcf.flow + e.cs.flow + e.rcic.flow + e.rhr.iter().filter(|r| r.mode == RhrMode::Lpci).map(|r| r.flow).sum::<f64>() + e.w_alt + self.crd_flow()
    }

    /// CRD hydraulic system flow into the vessel \[kg/s\].
    pub fn crd_flow(&self) -> f64 {
        if self.rods.crd_pump && self.elec.bus_n { if self.counters.contains_key("crd_max") { 6.0 } else { 2.0 } } else { 0.0 }
    }

    pub(super) fn hydraulics(&mut self, dt: f64) {
        self.recirculation(dt);
        self.steam_lines(dt);
        self.feedwater(dt);
        self.eccs_flows(dt);
        self.inventory(dt);
    }

    fn recirculation(&mut self, dt: f64) {
        let power_ok = self.elec.bus_n;
        if self.flow_auto && self.turbine == TurbineState::Online {
            // what the reactor makes, whether the turbine or the bypass takes it
            let p_reactor = PE_RATED * (self.w_steam.turbine + self.w_steam.bypass) / W_ST_NOM;
            let err = if self.island { (self.p_sp - self.p) / 0.2 } else { (self.load_sp + self.gov_bias - p_reactor) / PE_RATED };
            let up_blocked = self.aprm() > 100.5 || self.tripped;
            let d = if err > 0.0 && up_blocked { 0.0 } else { 0.03 * err.clamp(-1.0, 1.0) * dt };
            // automatic load following stays between 60 and 100 % flow (40 % in the island)
            let lo = if self.island { 0.45 } else { 0.60 };
            self.flow_demand = (self.flow_demand + d).clamp(lo, 1.0);
        }
        // feed pump trip runback
        if self.fw.iter().any(|f| f.tripped) && self.fw.iter().filter(|f| f.running && !f.tripped).count() == 1 {
            self.flow_demand = self.flow_demand.min(0.6);
            for r in &mut self.recirc {
                r.demand = r.demand.min(0.6);
            }
        }
        let mut s_sum = 0.0;
        let mut heat = 0.0;
        for r in &mut self.recirc {
            if self.flow_auto {
                r.demand = self.flow_demand;
            }
            if r.running && !r.tripped && power_ok {
                let tgt = r.demand.clamp(0.25, 1.0);
                r.speed += (tgt - r.speed).clamp(-0.02 * dt, 0.02 * dt);
                if r.speed < 0.25 {
                    r.speed = (r.speed + 0.1 * dt).min(0.25);
                }
            } else {
                r.speed *= 1.0 - dt / 5.0;
                if r.running && (r.tripped || !power_ok) {
                    r.running = false;
                }
            }
            s_sum += r.speed;
            heat += 1.2e6 * r.speed.powi(3);
        }
        let q = (self.q_core() / P_RATED).max(0.0);
        let nc = if self.level > 1.0 {
            0.40
        } else if self.level > 0.0 {
            0.18
        } else {
            0.06
        } * q.powf(0.33);
        let target = (s_sum / 2.0).max(nc);
        self.flow += (target - self.flow) * (dt / 1.5).min(1.0);
        let _ = heat;
    }

    fn steam_lines(&mut self, dt: f64) {
        // MSIVs: close in 4 s, open in 20 s
        if self.has(SmrMalfunction::MsivClosure) {
            self.msiv_cmd = [false, false];
        }
        for i in 0..2 {
            let dc_air = self.elec.dc || self.msiv[i] > 0.0;
            if self.msiv_cmd[i] && dc_air {
                self.msiv[i] = (self.msiv[i] + dt / 20.0).min(1.0);
            } else if !self.msiv_cmd[i] {
                self.msiv[i] = (self.msiv[i] - dt / 4.0).max(0.0);
            }
        }
        let msiv_f = f64::midpoint(self.msiv[0], self.msiv[1]);
        let p = self.p.max(0.0);
        // cooldown: lower the pressure set point to follow the target rate
        if let Some(rate) = self.cooldown_target {
            let ts = t_sat(self.p_sp) - rate / 3600.0 * dt;
            self.p_sp = p_sat(ts.max(100.0)).max(0.12);
        }
        // pressure regulator: total steam demand as a fraction of rated
        let e = p - self.p_sp;
        self.pr_int = (self.pr_int + dt * 0.4 * e).clamp(-0.2, 1.4);
        let u = (self.pr_int + 2.5 * e).clamp(0.0, 1.35);
        self.cond_avail = self.cw_factor > 0.15 && !self.has(SmrMalfunction::CondenserLoss) && self.elec.bus_n;
        // turbine
        let tcv_flow = match self.turbine {
            TurbineState::Online => {
                let load = ((self.load_sp + self.gov_bias) / PE_RATED).clamp(0.0, 1.1);
                if self.island {
                    let lim = (1.0 - (self.p_sp - 0.3 - p).max(0.0) / 0.4).clamp(0.0, 1.0);
                    load * lim
                } else {
                    u.min(load + 0.03)
                }
            }
            TurbineState::Latched => {
                let avail = p > 4.0 && msiv_f > 0.5;
                if avail {
                    self.turb_speed = (self.turb_speed + 2.5 * dt).min(1500.0);
                } else {
                    self.turb_speed = (self.turb_speed - 3.0 * dt).max(0.0);
                }
                if avail { 0.03 } else { 0.0 }
            }
            TurbineState::Tripped => {
                self.turb_speed = (self.turb_speed - 3.0 * dt).max(0.0);
                0.0
            }
        };
        let tcv_target = (tcv_flow * W_ST_NOM / (TCV_CAP * p.max(0.5))).clamp(0.0, 1.0);
        let slew = if tcv_target < self.tv { 2.0 } else { 0.25 };
        self.tv += (tcv_target - self.tv).clamp(-slew * dt, slew * dt);
        let w_t = TCV_CAP * p * self.tv * msiv_f;
        // bypass takes what the turbine does not
        let bp_flow = (u - w_t / W_ST_NOM).max(0.0);
        let bp_target =
            if self.cond_avail && !self.has(SmrMalfunction::BypassFail) { (bp_flow * W_ST_NOM / (BPV_CAP * p.max(0.3))).clamp(0.0, 1.0) } else { 0.0 };
        self.bp_pos += (bp_target - self.bp_pos).clamp(-dt, 2.0 * dt);
        let w_bp = BPV_CAP * p * self.bp_pos * msiv_f;
        // SRVs: relief mode on pressure, safety mode (no DC) 0.3 MPa higher
        let mut n_open = 0.0;
        let dc = self.elec.dc;
        let truck = self.elec.truck_kva > 0.0;
        for s in &mut self.srv {
            let sp = if dc { s.setpoint } else { s.setpoint + 0.3 };
            let auto_open = if s.open { p > sp - 0.35 } else { p > sp };
            let was = s.open;
            s.open = s.stuck
                || match s.mode {
                    ValveMode::Open => dc || truck || auto_open,
                    ValveMode::Closed => auto_open && !dc,
                    ValveMode::Auto => auto_open || (s.ads && self.ads.actuated && dc),
                };
            if s.open && !was {
                s.lifts += 1;
            }
            if s.open {
                n_open += 1.0;
            }
        }
        let w_srv = SRV_CAP * p * n_open;
        let w_rcic = if self.eccs.rcic.running { 0.45 * (p / P_NOM).min(1.0) } else { 0.0 };
        let w_brk = if self.has(SmrMalfunction::MslBreak) { 2.5 * W_ST_NOM / P_NOM * p * msiv_f } else { 0.0 };
        self.w_steam = SteamFlows { turbine: w_t, bypass: w_bp, srv: w_srv, rcic: w_rcic, brk: w_brk };
        // generator output
        let eff = 0.85 + 0.15 * self.cw_factor.min(1.0);
        self.p_e = if self.turbine == TurbineState::Online { PE_RATED * w_t / W_ST_NOM * eff } else { 0.0 };
        if self.turbine == TurbineState::Online && !self.cond_avail {
            self.turbine_trip("condenser vacuum low");
        }
    }

    fn feedwater(&mut self, dt: f64) {
        let pumps = self.fw.iter().filter(|f| f.running && !f.tripped).count() as f64;
        let avail = self.elec.bus_n && self.hotwell > 0.02 && !self.has(SmrMalfunction::FeedwaterLoss);
        let shutoff = (1.0 - (self.p / 9.5).powi(2)).max(0.0).sqrt();
        let cap = if avail { pumps * 0.65 * W_ST_NOM * 1.15 * shutoff } else { 0.0 };
        let c = &mut self.fwc;
        let sp = if self.t < c.setdown_until { 4.3 } else { c.level_sp };
        let err = sp - self.level;
        let steam = self.w_steam.total();
        let demand = if c.auto {
            let three = c.three_element && steam > 0.25 * W_ST_NOM;
            let lim = if three { 30.0 } else { (steam + 15.0).min(40.0) };
            c.integral = (c.integral + dt * 1.0 * err).clamp(-lim, lim);
            if three { steam + 40.0 * err + c.integral } else { 25.0 * err + c.integral.max(0.0) + 0.5 * steam }
        } else {
            c.manual
        };
        let demand = if self.has(SmrMalfunction::FwControlFail) { cap } else { demand };
        let target = demand.clamp(0.0, cap);
        self.w_fw += (target - self.w_fw) * (dt / 2.0).min(1.0);
        if cap <= 0.0 {
            self.w_fw = 0.0;
        }
        // hotwell: returned condensate from the turbine and bypass, makeup from the CST
        let back = self.w_steam.turbine + self.w_steam.bypass;
        self.hotwell += dt * (back - self.w_fw + if self.hotwell < 0.9 && self.cst > 0.05 { 2.0 } else { 0.0 }) / 300_000.0;
        self.hotwell = self.hotwell.clamp(0.0, 1.0);
        let heaters = (self.w_steam.turbine / W_ST_NOM).clamp(0.0, 1.0).sqrt();
        let target_t = 40.0 + 175.0 * heaters - if self.has(SmrMalfunction::FwHeaterLoss) { 60.0 } else { 0.0 };
        self.t_fw += (target_t.max(30.0) - self.t_fw) * (dt / 120.0).min(1.0);
    }

    fn inventory(&mut self, dt: f64) {
        let ts = t_sat(self.p.max(0.006));
        let cp = cp_l(self.t_w);
        let c_w = self.m_w.max(1000.0) * cp + C_METAL;
        let hfg = h_fg(self.p.max(0.006)).max(2e5);
        let pump_heat = self.recirc.iter().map(|r| 1.2e6 * r.speed.powi(3)).sum::<f64>();
        let e = &self.eccs;
        let t_pool_in = self.cont.pool_t;
        let lpci: f64 = e.rhr.iter().filter(|r| r.mode == RhrMode::Lpci).map(|r| r.flow).sum();
        let lpci_t = (t_pool_in - e.rhr.iter().filter(|r| r.mode == RhrMode::Lpci).map(|r| r.q_hx).sum::<f64>() / (lpci.max(1.0) * 4200.0)).max(15.0);
        let src_t = |pool: bool| if pool { t_pool_in } else { 30.0 };
        let inj = [
            (self.w_fw, self.t_fw),
            (e.hpcf.flow, src_t(e.hpcf.suction_pool)),
            (e.cs.flow, t_pool_in),
            (e.rcic.flow, src_t(e.rcic.suction_pool)),
            (lpci, lpci_t),
            (e.w_alt, 15.0),
            (self.crd_flow(), 30.0),
        ];
        let w_in: f64 = inj.iter().map(|x| x.0).sum();
        let q_sub: f64 = inj.iter().map(|(w, t)| w * cp * (self.t_w - t)).sum();
        let q_loss = 0.3e6 * ((self.t_w - 30.0) / 256.0).max(0.0) + if e.rwcu { 0.4e6 * ((self.t_w - 40.0) / 250.0).max(0.0) } else { 0.0 };
        let q_net = self.q_core() + pump_heat - q_sub - self.eccs.q_sdc - q_loss;
        // liquid breaks (recirculation line in the drywell, below the core)
        let w_brk_liq = self.liquid_break();
        let w_brk_st = self.steam_break();
        let reject = if e.rwcu { e.rwcu_reject } else { 0.0 };
        let boiling = self.t_w >= ts - 0.5;
        let (w_gen, mut q_liq) = if boiling && q_net > 0.0 { (q_net / hfg, 0.0) } else { (0.0, q_net) };
        let d = self.t_w - ts;
        let (mut w_flash, mut w_cond) = (0.0, 0.0);
        if d > 0.0 {
            w_flash = c_w * d / (hfg * 0.5);
            q_liq -= w_flash * hfg;
        } else if self.m_s > 0.1 {
            w_cond = (4.0 * -d).min(self.m_s * 0.5 / dt);
            q_liq += w_cond * hfg;
        }
        self.t_w = (self.t_w + dt * q_liq / c_w).clamp(5.0, 374.0);
        self.m_w = (self.m_w + dt * (w_in + w_cond - w_gen - w_flash - w_brk_liq - reject)).max(500.0);
        // a full vessel spills through the steam lines and the SRVs
        let m_max = mass_for_level(7.5, self.t_w, self.void);
        if self.m_w > m_max {
            let spill = self.m_w - m_max;
            self.m_w = m_max;
            self.cont.pool_m += spill;
        }
        self.m_s += dt * (w_gen + w_flash - w_cond - self.w_steam.total() - w_brk_st);
        let vent_floor = rho_g(0.101) * V_DOME;
        if self.head_vent && self.m_s > vent_floor {
            self.m_s = vent_floor;
        }
        self.m_s = self.m_s.max(0.03);
        // below 100 C the dome holds air at about atmospheric pressure
        self.p = p_from_rho(self.m_s / V_DOME).max(if self.head_vent || self.t_w < 100.0 { 0.101 } else { 0.0 }).clamp(0.02, 12.0);
        self.level = level_of(self.m_w, self.t_w, self.void);
        self.brk_liq = w_brk_liq;
        self.brk_steam = w_brk_st;
    }

    /// Liquid lost through a break in the recirculation piping \[kg/s\].
    fn liquid_break(&self) -> f64 {
        let area = if self.has(SmrMalfunction::LargeLoca) {
            0.12
        } else if self.has(SmrMalfunction::MediumLoca) {
            0.01
        } else if self.has(SmrMalfunction::SmallLoca) {
            0.0012
        } else {
            0.0
        } + if self.sa.vessel_failed { 0.05 } else { 0.0 };
        if area <= 0.0 {
            return 0.0;
        }
        let dp = ((self.p - self.cont.p_dw) * 1e6).max(0.0);
        // the suction line is about 2 m below the top of the fuel
        let liquid = self.level > -2.0;
        if liquid { 0.61 * area * (2.0 * rho_l(self.t_w) * dp).sqrt() * 0.6 } else { 0.0 }
    }

    /// Steam leaving through a break above the liquid (uncovered break) \[kg/s\].
    pub(super) fn steam_break(&self) -> f64 {
        let area = if self.has(SmrMalfunction::LargeLoca) {
            0.12
        } else if self.has(SmrMalfunction::MediumLoca) {
            0.01
        } else if self.has(SmrMalfunction::SmallLoca) {
            0.0012
        } else {
            0.0
        } + if self.sa.vessel_failed { 0.05 } else { 0.0 };
        if area <= 0.0 || self.level > -2.0 {
            return 0.0;
        }
        area * 1460.0 * self.p.max(0.0)
    }
}
