//! Derived plant values: diagnostics, the display snapshot and alarm announcements.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

impl Engine {
    pub(super) fn diagnostics(&mut self) {
        let g = &mut self.rng_diag;
        let mut m = Meas::default();
        if let Some(pl) = self.plasma.as_ref().filter(|p| p.alive && p.has_out) {
            let o = &pl.out;
            m.ip = o.ip * (1.0 + 0.002 * g.gauss(0.0, 1.0));
            m.nbar = (o.nbar * (1.0 + 0.01 * g.gauss(0.0, 1.0)) + self.fringe_offset).max(0.0);
            m.te0 = o.te0 * (1.0 + 0.03 * g.gauss(0.0, 1.0));
            m.ti0 = o.ti0 * (1.0 + 0.05 * g.gauss(0.0, 1.0));
            m.p_rad = o.p_rad * (1.0 + 0.05 * g.gauss(0.0, 1.0));
            m.p_fus = o.p_fus * (1.0 + 0.03 * g.gauss(0.0, 1.0));
            m.w_th = o.w_th * (1.0 + 0.02 * g.gauss(0.0, 1.0));
            m.v_loop = o.v_loop + 0.002 * g.gauss(0.0, 1.0);
            m.f_t = (o.f_t + 0.01 * g.gauss(0.0, 1.0)).clamp(0.0, 1.0);
            m.zeff = o.zeff * (1.0 + 0.08 * g.gauss(0.0, 1.0));
            m.q95 = o.q95 * (1.0 + 0.02 * g.gauss(0.0, 1.0));
            m.beta_n = o.beta_n * (1.0 + 0.03 * g.gauss(0.0, 1.0));
            let lim = self.cfg.machine.beta_n_limit;
            let ntm21 = o.ntm == Some((2, 1));
            let terms = [
                if o.ip > 0.2 * self.cfg.machine.ip_max { (o.fg - 0.9) / 0.2 } else { 0.0 },
                (o.beta_n / lim - 0.8) / 0.2,
                (2.6 - o.q95) / 0.6,
                if ntm21 { (o.ntm_w / pl.a) / 0.07 } else { 0.0 },
                if o.locked { 1.0 } else { 0.0 },
                if o.vs_margin < 0.03 { -o.vs_margin / 0.1 + 0.3 } else { 0.0 },
                if o.p_heat > 5.0 { (o.p_rad / o.p_heat.max(1e-3) - 0.95) / 0.25 } else { 0.0 },
                if self.mag.vs_ok { 0.0 } else { 0.95 },
                (o.c_o - 0.005) / 0.02,
                f64::midpoint(self.vessel.pressure().log10(), 3.0),
            ];
            m.risk = terms.iter().copied().fold(f64::NEG_INFINITY, f64::max).clamp(0.0, 1.0);
        } else if let Some(pl) = self.plasma.as_ref() {
            m.ip = pl.ip;
        }
        m.fringe_jump = self.fringe_offset != 0.0;
        m.q_div = self.div.q_peak * (1.0 + 0.05 * g.gauss(0.0, 1.0));
        m.t_surf = self.div.t_surf + 5.0 * g.gauss(0.0, 1.0);
        self.meas = m;
    }

    /// Precheck.
    pub fn precheck(&self) -> Vec<(&'static str, bool)> {
        let c = &self.cfg;
        vec![
            ("TF coils at field", self.mag.tf_state == TfState::AtField),
            ("CS flux >= 95% charged", self.mag.cs_frac() >= 0.95),
            ("TF temperature margin >= 1.0 K", self.mag.tf_margin() >= 1.0),
            ("vertical stability supply available", self.mag.vs_ok),
            ("off-site power available", self.elec.class4),
            ("vacuum vessel pressure < 1e-3 Pa", self.vessel.vacuum_ok()),
            ("first wall cooling: both pumps running", self.fw.running_pumps() >= 2 && self.fw.flow > 0.95),
            ("divertor cooling: both pumps running", self.divc.running_pumps() >= 2 && self.divc.flow > 0.95),
            ("cryostat vacuum", self.cryostat.vacuum_ok()),
            ("tritium storage sufficient", c.pulse.tritium_frac <= 0.0 || self.trit.storage > 20.0),
            ("first wall / divertor condition >= 20%", self.health.first_wall.min(self.health.divertor) >= 20.0),
            ("no LCO completion time exceeded", !self.techspec.safe_state_required()),
            ("no fire alarm in progress", !self.fire.any_active()),
            ("no pulse in progress", matches!(self.phase, Phase::Idle | Phase::Dwell | Phase::PrePulseCheck)),
        ]
    }

    /// Set the Phase.
    pub fn set_phase(&mut self, ph: Phase) {
        if ph != self.phase {
            self.phase = ph;
            self.phase_t = 0.0;
            if ph != Phase::Idle {
                self.log.add(self.t, Severity::Info, "SEQUENCER", format!("phase -> {}", ph.label()));
            }
        }
    }

    /// Calendar time string for a simulation time value.
    pub fn plant_clock(&self, t: f64) -> String {
        crate::clock::iso(self.plant_time - self.t + t)
    }

    /// Update the snapshot.
    pub fn update_snapshot(&mut self) {
        let mut v = Snapshot::default();
        let pl = self.plasma.as_ref();
        let alive = pl.is_some_and(|p| p.alive);
        v.t = self.t;
        v.plant_time = self.plant_time;
        if let Some(p) = pl.filter(|p| p.has_out) {
            let o = &p.out;
            v.q95 = o.q95;
            v.fg = o.fg;
            v.beta_n = o.beta_n;
            v.beta_t = o.beta_t;
            v.beta_p = o.beta_p;
            v.ntm = o.ntm;
            v.locked = o.locked;
            v.vs_margin = o.vs_margin;
            v.kappa_lim = o.kappa_lim;
            v.zpos = o.zpos;
            v.p_heat = o.p_heat;
            v.p_rad = o.p_rad;
            v.p_brem = o.p_brem;
            v.p_line = o.p_line;
            v.p_sync = o.p_sync;
            v.zeff = o.zeff;
            v.c_w = o.c_w;
            v.c_he = o.c_he;
            v.c_seed = o.c_seed;
            v.c_o = o.c_o;
            v.dil = o.dil;
            v.mode = o.mode.label();
            v.p_sep = o.p_sep;
            v.p_lh = o.p_lh;
            v.n_min_lh = o.n_min_lh;
            v.nbar = o.nbar;
            v.ne0 = o.ne0;
            v.te0 = o.te0;
            v.ti0 = o.ti0;
            v.te_ped = o.te_ped;
            v.ti_ped = o.ti_ped;
            v.ne_ped = o.ne_ped;
            v.n_sep = o.n_sep;
            v.w_th = o.w_th;
            v.p_fus = o.p_fus;
            v.p_alpha = o.p_alpha;
            v.p_ohm = o.p_ohm;
            v.q_plasma = o.q_plasma;
            v.li = o.li;
            v.q0 = o.q0;
            v.v_loop = o.v_loop;
            v.f_ni = o.f_ni;
            v.f_t = o.f_t;
            v.h98 = o.h98;
            v.tau_e = o.tau_e;
            v.tau98 = o.tau98;
            v.ntm_w = o.ntm_w;
            v.p_neut = o.p_neut;
            v.n_gw = o.n_gw;
            v.elm_freq = o.elm_freq;
            v.elm_dw = o.elm_dw;
            v.elm_count = o.elm_count;
            v.saw_period = o.saw_period;
            v.saw_count = o.saw_count;
            v.alpha_ped = o.alpha_ped;
            v.alpha_crit = o.alpha_crit;
            v.rho_q1 = o.rho_q1;
            v.rho_q32 = o.rho_q32;
            v.rho_q21 = o.rho_q21;
            v.i_bs = o.i_bs;
            v.i_nbcd = o.i_nbcd;
            v.i_eccd = o.i_eccd;
            v.lp = o.lp;
            v.shine = o.shine;
            v.ec_absorb = o.ec_absorb;
            v.ic_coupling = o.ic_coupling;
            v.rho_nb = o.rho_nb;
            v.gamma_out = o.gamma_out;
            v.fuel_in = o.fuel_in;
            v.s_fus = o.s_fus;
            v.p_aux_abs = o.p_aux_abs;
            v.ip = o.ip;
        } else {
            v.mode = "-";
        }
        if !alive {
            v.p_fus = 0.0;
            v.p_alpha = 0.0;
            v.p_neut = 0.0;
            v.w_th = 0.0;
            v.q_plasma = 0.0;
            v.p_heat = 0.0;
            v.p_rad = 0.0;
            v.p_sep = 0.0;
            v.beta_n = 0.0;
            v.nbar = 0.0;
            v.te0 = 0.0;
            v.ti0 = 0.0;
            v.p_ohm = 0.0;
            v.elm_freq = 0.0;
            v.locked = false;
            v.ntm = None;
            v.vs_margin = 1.0;
            v.fg = 0.0;
            v.c_o = 0.0;
            v.p_aux_abs = 0.0;
            v.mode = if pl.is_some_and(|p| p.disrupt.is_some() && p.ip > 0.0) { "DIS" } else { "-" };
            v.ip = pl.filter(|p| p.disrupt.is_some()).map_or(0.0, |p| p.ip);
        } else if pl.is_some_and(|p| p.disrupt.is_some()) {
            v.mode = "DIS";
        }
        v.plasma = alive;
        v.pulse_active = self.phase.in_pulse();
        v.phase = self.phase.label();
        v.pulse_no = self.pulse_no;
        v.op_mode = self.op_mode().label();
        v.ip_ref = if v.pulse_active { self.refs.ip } else { 0.0 };
        v.ne_ref = self.refs.ne;
        v.pfus_ref = if self.pcs.get(crate::control::pcs::LoopTag::Pfus).active { self.refs.pfus } else { 0.0 };
        v.q_div_ref = self.refs.q_div;
        v.risk = self.meas.risk;
        v.p_nbi = self.nbi.sys.p;
        v.p_ec = self.ecrh.sys.p;
        v.p_ic = self.icrh.sys.p;
        v.p_aux = v.p_nbi + v.p_ec + v.p_ic;
        v.nbi_state = self.nbi.sys.state.label();
        v.ecrh_state = self.ecrh.sys.state.label();
        v.icrh_state = self.icrh.sys.state.label();
        v.ecrh_units_ok = self.ecrh.sys.units_ok;
        v.ecrh_units = self.ecrh.sys.units;
        v.nbi_units_ok = self.nbi.sys.units_ok;
        v.nbi_units = self.nbi.sys.units;
        v.rho_ec = self.ecrh.rho;
        v.v_cs = self.v_cs;
        v.gas = self.fuel.d2.q + self.fuel.t2.q;
        v.gas_d2 = self.fuel.d2.q;
        v.gas_t2 = self.fuel.t2.q;
        v.pellet_hz = self.fuel.pellets.freq;
        v.seed = self.x.seed_cmd;
        v.pump = self.fuel.pump();
        v.halpha_base = 0.02 * v.gas / self.cfg.fuelling.gas_max.max(1.0) + if alive { 0.05 } else { 0.0 };
        v.cs_frac = self.mag.cs_frac();
        v.cs_remaining = self.mag.cs_remaining();
        v.tf_temp = self.mag.tf_temp;
        v.tf_margin = self.mag.tf_margin();
        v.tf_state = self.mag.tf_state.label();
        v.tf_on = self.mag.tf_frac > 0.05;
        v.tf_fast_discharge = self.mag.tf_state == TfState::FastDischarge;
        v.b0 = self.mag.b0();
        v.vs_ok = self.mag.vs_ok;
        v.cryo_load = self.mag.cryo_load;
        v.cryo_cap = self.mag.site_cap.unwrap_or(f64::INFINITY).min(self.cfg.magnets.cryo_capacity * self.mag.cryo_avail);
        v.cryo_avail = self.mag.cryo_avail;
        v.tf_arc = !self.mag.coil_ok;
        v.tf_stored = self.mag.stored_energy();
        v.q_div = self.div.q_peak;
        v.t_surf = self.div.t_surf;
        v.f_rad_div = self.div.f_rad;
        v.te_target = self.div.te_target;
        v.detach = self.div.detached.label();
        v.lambda_q = self.div.lambda_q;
        v.a_wet = self.div.a_wet;
        v.elm_hif = self.x.elm_hif_last;
        v.marfe = self.div.marfe;
        v.t_out = self.pht.t_out;
        v.t_in = self.pht.t_in;
        v.p_th = self.pht.p_th;
        v.p_gross = self.pht.p_gross;
        v.turbine = self.pht.turbine_state.label();
        v.flow_frac = self.pht.flow_frac;
        v.t_out_hi = self.pht.t_out > self.pht.t_max();
        // electrical balance
        let p_hcd = self.nbi.sys.wallplug() + self.ecrh.sys.wallplug() + self.icrh.sys.wallplug();
        let (p_cryo, p_mps) = self.mag.electric_power();
        let p_pump = self.pht.pump_power();
        let p_cs = (self.v_cs * v.ip).abs() * 1.5;
        let safety = 2.0 + 1.5 * self.conf.ds_running() as f64;
        let mut rc = snapshot::Recirc {
            hcd: p_hcd,
            cryo: p_cryo,
            magnets: p_mps + p_cs,
            pumps: p_pump,
            tritium: self.cfg.site.tritium_plant,
            base: self.cfg.site.base_load,
            safety,
        };
        if !self.elec.class4 {
            rc = snapshot::Recirc { base: 0.2 * self.cfg.site.base_load, safety, ..Default::default() };
        }
        v.p_recirc = rc.hcd + rc.cryo + rc.magnets + rc.pumps + rc.tritium + rc.base + rc.safety;
        v.recirc = rc;
        v.p_net = v.p_gross - v.p_recirc;
        v.q_eng = v.p_gross / v.p_recirc.max(1e-3);
        v.grid_lost = !self.elec.class4;
        v.class4 = self.elec.class4;
        v.class3a = self.elec.class3[0];
        v.class3b = self.elec.class3[1];
        v.sbo = self.elec.sbo;
        v.battery = self.elec.battery;
        v.edg_a = self.elec.diesels[0].state.label();
        v.edg_b = self.elec.diesels[1].state.label();
        v.valve_stuck = self.fuel.d2.stuck_open;
        v.pellet_jam = self.fuel.pellets.jammed;
        v.fringe_jump = self.fringe_offset != 0.0;
        v.t_storage = self.trit.storage;
        v.t_invessel = self.trit.in_vessel;
        v.t_coolant = self.trit.coolant;
        v.t_proc_ok = self.trit.processing_ok;
        v.h_fw = self.health.first_wall;
        v.h_div = self.health.divertor;
        v.h_vessel = self.health.vessel;
        v.h_tf = self.health.tf_coils;
        v.hmode = if v.mode == "H" { 1.0 } else { 0.0 };
        v.nwl = v.p_neut * 0.8 / self.a_fw;
        v.vv_pressure = self.vessel.pressure();
        v.vv_h2_frac = self.vessel.h2_fraction();
        v.vv_o2_frac = self.vessel.o2_fraction();
        v.vv_breached = self.vessel.breached;
        v.vv_rupture_disk = self.vessel.rupture_disk_open;
        v.vacuum_ok = self.vessel.vacuum_ok();
        v.vv_water = self.vessel.water_mass;
        v.vv_vented = self.vessel.vented;
        v.vv_integrity = self.vessel.integrity;
        v.fw_flow = self.fw.flow;
        v.fw_pressure = self.fw.pressure;
        v.fw_pressure_design = self.fw.p_design;
        v.fw_inventory = self.fw.inventory / self.fw.inventory_design.max(1e-9);
        v.fw_temp = self.fw.component_temp;
        v.fw_t_out = self.fw.t_out;
        v.div_flow = self.divc.flow;
        v.div_pressure = self.divc.pressure;
        v.div_temp = self.divc.component_temp;
        v.fw_pumps = self.fw.running_pumps();
        v.div_pumps = self.divc.running_pumps();
        v.loca_in = self.fw.leak_in + self.divc.leak_in > 0.0;
        v.loca_ex = self.fw.leak_ex + self.divc.leak_ex > 0.0;
        v.fw_isolated = self.fw.isolated;
        v.cryostat_pressure = self.cryostat.pressure;
        v.cryostat_burst = self.cryostat.burst_open;
        v.vault_dac = self.conf.zone(ZoneId::Vault).dac();
        v.hall_dac = self.conf.zone(ZoneId::TokamakHall).dac();
        v.tbuild_dac = self.conf.zone(ZoneId::TritiumBuilding).dac();
        v.hall_o2 = self.conf.zone(ZoneId::TokamakHall).oxygen;
        v.vault_dp = self.conf.zone(ZoneId::Vault).dp;
        v.vault_dose = self.conf.zone(ZoneId::Vault).dose_rate;
        v.hall_dose = self.conf.zone(ZoneId::TokamakHall).dose_rate;
        v.ds_running = self.conf.ds_running();
        v.ds_operable = self.conf.ds_operable();
        v.stack_release = self.conf.stack_release;
        v.offsite_dose = self.conf.offsite_dose;
        v.decay_heat = self.conf.decay_heat;
        for (i, f) in self.fire.zones.iter().enumerate() {
            v.fires[i] = matches!(f.state, FireState::Incipient | FireState::Developing) && f.detected;
        }
        v.fire_active = v.fires.iter().any(|&b| b);
        v.protection_trip = self.protection.trip_latched;
        v.bypasses = self.protection.bypass_count();
        v.open_work_orders = self.work.open().count();
        v.lco_entered = self.techspec.entered_count();
        v.lco_overdue = self.techspec.overdue_count();
        v.safe_state_required = self.techspec.safe_state_required();
        self.v = v;
    }

    pub(super) fn announce_alarms(&mut self) {
        let tags = std::mem::take(&mut self.alarms.new_raised);
        for tag in tags {
            if let Some(d) = self.alarms.def(tag)
                && let Some(pa) = d.pa
            {
                let pr = d.priority;
                self.info.pa(pr, pa);
            }
        }
    }
}
