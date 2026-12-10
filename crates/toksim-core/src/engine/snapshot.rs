//! Process-value snapshot: every tagged value the displays, alarms and historian
//! read.  Rebuilt after each simulation step.

/// Recirculating power: what the plant uses to run itself.
#[derive(Clone, Debug, Default)]
pub struct Recirc {
    /// Hcd.
    pub hcd: f64,
    /// Cryogenic.
    pub cryo: f64,
    /// Magnets.
    pub magnets: f64,
    /// Pumps.
    pub pumps: f64,
    /// Tritium.
    pub tritium: f64,
    /// Base.
    pub base: f64,
    /// Safety.
    pub safety: f64,
}

/// The tokamak values that displays, alarms and the historian read.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// sequencer / pulse
    pub t: f64,
    /// Plant time.
    pub plant_time: f64,
    /// Whether plasma.
    pub plasma: bool,
    /// Whether pulse active.
    pub pulse_active: bool,
    /// Phase.
    pub phase: &'static str,
    /// Pulse no.
    pub pulse_no: u32,
    /// Op mode.
    pub op_mode: &'static str,
    // plasma
    /// Plasma current \[MA\].
    pub ip: f64,
    /// Ip reference.
    pub ip_ref: f64,
    /// Line-averaged density \[1e20 m^-3\].
    pub nbar: f64,
    /// Electron density reference.
    pub ne_ref: f64,
    /// Central electron density \[1e20 m^-3\].
    pub ne0: f64,
    /// Number of Greenwald.
    pub n_gw: f64,
    /// Greenwald fraction.
    pub fg: f64,
    /// Central electron temperature \[keV\].
    pub te0: f64,
    /// Central ion temperature \[keV\].
    pub ti0: f64,
    /// Electron temperature pedestal.
    pub te_ped: f64,
    /// Ion temperature pedestal.
    pub ti_ped: f64,
    /// Electron density pedestal.
    pub ne_ped: f64,
    /// Number of separatrix.
    pub n_sep: f64,
    /// Stored thermal energy \[MJ\].
    pub w_th: f64,
    /// Fusion power \[MW\].
    pub p_fus: f64,
    /// Alpha heating power \[MW\].
    pub p_alpha: f64,
    /// Neutron power \[MW\].
    pub p_neut: f64,
    /// Auxiliary heating power \[MW\].
    pub p_aux: f64,
    /// Auxiliary absorbed power.
    pub p_aux_abs: f64,
    /// NBI power.
    pub p_nbi: f64,
    /// Electron cyclotron power.
    pub p_ec: f64,
    /// Ion cyclotron power.
    pub p_ic: f64,
    /// Ohmic power \[MW\].
    pub p_ohm: f64,
    /// Radiated power \[MW\].
    pub p_rad: f64,
    /// Bremsstrahlung power.
    pub p_brem: f64,
    /// Line power.
    pub p_line: f64,
    /// Synchrotron power.
    pub p_sync: f64,
    /// Total heating power \[MW\].
    pub p_heat: f64,
    /// Power crossing the separatrix \[MW\].
    pub p_sep: f64,
    /// L-H power.
    pub p_lh: f64,
    /// Number of minimum L-H.
    pub n_min_lh: f64,
    /// Fusion gain Q.
    pub q_plasma: f64,
    /// Normalised beta.
    pub beta_n: f64,
    /// Beta time.
    pub beta_t: f64,
    /// Beta power.
    pub beta_p: f64,
    /// Edge safety factor q95.
    pub q95: f64,
    /// Central safety factor.
    pub q0: f64,
    /// Internal inductance.
    pub li: f64,
    /// Loop voltage.
    pub v_loop: f64,
    /// Central solenoid voltage.
    pub v_cs: f64,
    /// Ion density fraction.
    pub f_ni: f64,
    /// Effective charge.
    pub zeff: f64,
    /// Helium concentration.
    pub c_he: f64,
    /// Energy concentration.
    pub c_w: f64,
    /// Seed concentration.
    pub c_seed: f64,
    /// O concentration.
    pub c_o: f64,
    /// Dilution.
    pub dil: f64,
    /// Time fraction.
    pub f_t: f64,
    /// Confinement enhancement factor H98.
    pub h98: f64,
    /// Energy time constant.
    pub tau_e: f64,
    /// IPB98(y,2) confinement time \[s\].
    pub tau98: f64,
    /// Operating mode.
    pub mode: &'static str,
    /// Hmode.
    pub hmode: f64,
    /// NTM, if any.
    pub ntm: Option<(u8, u8)>,
    /// NTM energy.
    pub ntm_w: f64,
    /// Whether it is locked.
    pub locked: bool,
    /// Vertical stability margin.
    pub vs_margin: f64,
    /// Kappa limit.
    pub kappa_lim: f64,
    /// Vertical position \[m\].
    pub zpos: f64,
    /// ELM freq.
    pub elm_freq: f64,
    /// ELM energy change.
    pub elm_dw: f64,
    /// ELM count.
    pub elm_count: u64,
    /// Sawtooth period.
    pub saw_period: f64,
    /// Sawtooth count.
    pub saw_count: u64,
    /// Alpha pedestal.
    pub alpha_ped: f64,
    /// Alpha critical.
    pub alpha_crit: f64,
    /// Q1 radius.
    pub rho_q1: f64,
    /// Q32 radius.
    pub rho_q32: f64,
    /// Q21 radius.
    pub rho_q21: f64,
    /// Bootstrap current.
    pub i_bs: f64,
    /// NBI current drive current.
    pub i_nbcd: f64,
    /// ECCD current.
    pub i_eccd: f64,
    /// Loop index.
    pub lp: f64,
    /// Shine.
    pub shine: f64,
    /// Electron cyclotron absorb.
    pub ec_absorb: f64,
    /// Ion cyclotron coupling.
    pub ic_coupling: f64,
    /// Number of bunches radius.
    pub rho_nb: f64,
    /// Gamma output.
    pub gamma_out: f64,
    /// Fuel in.
    pub fuel_in: f64,
    /// S fusion.
    pub s_fus: f64,
    /// Risk.
    pub risk: f64,
    /// Fusion power reference.
    pub pfus_ref: f64,
    /// Divertor reference heat flux.
    pub q_div_ref: f64,
    /// H-alpha.
    pub halpha: f64,
    /// H-alpha base.
    pub halpha_base: f64,
    /// Nwl.
    pub nwl: f64,
    // heating
    /// NBI state.
    pub nbi_state: &'static str,
    /// ECRH state.
    pub ecrh_state: &'static str,
    /// ICRH state.
    pub icrh_state: &'static str,
    /// Whether ECRH units is healthy.
    pub ecrh_units_ok: u32,
    /// ECRH units.
    pub ecrh_units: u32,
    /// Whether NBI units is healthy.
    pub nbi_units_ok: u32,
    /// NBI units.
    pub nbi_units: u32,
    /// Electron cyclotron radius.
    pub rho_ec: f64,
    // fuelling
    /// Gas.
    pub gas: f64,
    /// Gas d2.
    pub gas_d2: f64,
    /// Gas t2.
    pub gas_t2: f64,
    /// Pellet hz.
    pub pellet_hz: f64,
    /// Random seed.
    pub seed: f64,
    /// Whether valve stuck.
    pub valve_stuck: bool,
    /// Whether pellet jam.
    pub pellet_jam: bool,
    /// Pump.
    pub pump: f64,
    /// magnets & cryo
    pub cs_frac: f64,
    /// Central solenoid remaining.
    pub cs_remaining: f64,
    /// TF coil temperature.
    pub tf_temp: f64,
    /// TF coil margin.
    pub tf_margin: f64,
    /// TF coil state.
    pub tf_state: &'static str,
    /// Whether TF coil on.
    pub tf_on: bool,
    /// Whether TF coil fast discharge.
    pub tf_fast_discharge: bool,
    /// Toroidal field on axis \[T\].
    pub b0: f64,
    /// Whether vertical stability is healthy.
    pub vs_ok: bool,
    /// Cryogenic load.
    pub cryo_load: f64,
    /// Cryogenic cap.
    pub cryo_cap: f64,
    /// Cryogenic available.
    pub cryo_avail: f64,
    /// Whether TF coil arc.
    pub tf_arc: bool,
    /// TF coil stored.
    pub tf_stored: f64,
    // divertor
    /// Divertor heat flux.
    pub q_div: f64,
    /// Time of surface \[s\].
    pub t_surf: f64,
    /// Radiated divertor fraction.
    pub f_rad_div: f64,
    /// Electron temperature target.
    pub te_target: f64,
    /// Detach.
    pub detach: &'static str,
    /// Lambda heat flux.
    pub lambda_q: f64,
    /// A wet.
    pub a_wet: f64,
    /// ELM high-intensity.
    pub elm_hif: f64,
    /// Whether MARFE.
    pub marfe: bool,
    /// primary heat transport / BoP
    pub t_out: f64,
    /// Time of in \[s\].
    pub t_in: f64,
    /// Thermal power.
    pub p_th: f64,
    /// Gross power.
    pub p_gross: f64,
    /// Turbine.
    pub turbine: &'static str,
    /// Flow fraction.
    pub flow_frac: f64,
    /// Whether time of output hi \[s\].
    pub t_out_hi: bool,
    // electrical
    /// Recirc.
    pub recirc: Recirc,
    /// Recirc power.
    pub p_recirc: f64,
    /// Net power.
    pub p_net: f64,
    /// Eng heat flux.
    pub q_eng: f64,
    /// Whether grid lost.
    pub grid_lost: bool,
    /// Whether class4.
    pub class4: bool,
    /// Whether class3a.
    pub class3a: bool,
    /// Whether class3b.
    pub class3b: bool,
    /// Whether station blackout.
    pub sbo: bool,
    /// Battery.
    pub battery: f64,
    /// Diesel a.
    pub edg_a: &'static str,
    /// Diesel b.
    pub edg_b: &'static str,
    // tritium
    /// Time of storage \[s\].
    pub t_storage: f64,
    /// Time of invessel \[s\].
    pub t_invessel: f64,
    /// Time of coolant \[s\].
    pub t_coolant: f64,
    /// Whether time of proc healthy \[s\].
    pub t_proc_ok: bool,
    // component condition
    /// First wall height.
    pub h_fw: f64,
    /// Divertor height.
    pub h_div: f64,
    /// Vessel height.
    pub h_vessel: f64,
    /// TF coil height.
    pub h_tf: f64,
    // vacuum vessel
    /// Vacuum vessel pressure.
    pub vv_pressure: f64,
    /// Vacuum vessel hydrogen fraction.
    pub vv_h2_frac: f64,
    /// Vacuum vessel oxygen fraction.
    pub vv_o2_frac: f64,
    /// Whether vacuum vessel breached.
    pub vv_breached: bool,
    /// Whether vacuum vessel rupture disk.
    pub vv_rupture_disk: bool,
    /// Whether vacuum is healthy.
    pub vacuum_ok: bool,
    /// Vacuum vessel water.
    pub vv_water: f64,
    /// Whether vacuum vessel vented.
    pub vv_vented: bool,
    /// Vacuum vessel integrity.
    pub vv_integrity: f64,
    // in-vessel cooling
    /// First wall flow.
    pub fw_flow: f64,
    /// First wall pressure.
    pub fw_pressure: f64,
    /// First wall pressure design.
    pub fw_pressure_design: f64,
    /// First wall inventory.
    pub fw_inventory: f64,
    /// First wall temperature.
    pub fw_temp: f64,
    /// First wall time output.
    pub fw_t_out: f64,
    /// Divertor flow.
    pub div_flow: f64,
    /// Divertor pressure.
    pub div_pressure: f64,
    /// Divertor temperature.
    pub div_temp: f64,
    /// First wall pumps.
    pub fw_pumps: usize,
    /// Divertor pumps.
    pub div_pumps: usize,
    /// Whether LOCA in.
    pub loca_in: bool,
    /// Whether LOCA ex-vessel.
    pub loca_ex: bool,
    /// Whether first wall isolated.
    pub fw_isolated: bool,
    // cryostat
    /// Cryostat pressure.
    pub cryostat_pressure: f64,
    /// Whether cryostat burst.
    pub cryostat_burst: bool,
    /// confinement & radiation
    pub vault_dac: f64,
    /// Hall DAC.
    pub hall_dac: f64,
    /// Tbuild DAC.
    pub tbuild_dac: f64,
    /// Hall oxygen.
    pub hall_o2: f64,
    /// Vault dp.
    pub vault_dp: f64,
    /// Vault dose.
    pub vault_dose: f64,
    /// Hall dose.
    pub hall_dose: f64,
    /// Detritiation running.
    pub ds_running: usize,
    /// Detritiation operable.
    pub ds_operable: usize,
    /// Stack release.
    pub stack_release: f64,
    /// Offsite dose.
    pub offsite_dose: f64,
    /// Decay heat.
    pub decay_heat: f64,
    // fire
    /// Whether fire active.
    pub fire_active: bool,
    /// Fires.
    pub fires: [bool; 6],
    /// diagnostics / misc
    pub fringe_jump: bool,
    /// Whether protection trip.
    pub protection_trip: bool,
    /// Bypasses.
    pub bypasses: usize,
    /// Open work orders.
    pub open_work_orders: usize,
    /// LCO entered.
    pub lco_entered: usize,
    /// LCO overdue.
    pub lco_overdue: usize,
    /// Whether safe state required.
    pub safe_state_required: bool,
}

/// Historian / trend channel: (name, unit, getter).  The first 61 names and their
/// order match the CSV columns of the previous version.
pub type ChannelFn = fn(&Snapshot) -> f64;

macro_rules! ch {
    ($name:literal, $unit:literal, $e:expr) => {
        ($name, $unit, $e as ChannelFn)
    };
}

/// Tokamak historian channels: (name, unit, reader).
pub const CHANNELS: &[(&str, &str, ChannelFn)] = &[
    ch!("ip", "MA", |s: &Snapshot| s.ip),
    ch!("ip_ref", "MA", |s: &Snapshot| s.ip_ref),
    ch!("nbar", "1e20/m3", |s: &Snapshot| s.nbar),
    ch!("ne_ref", "1e20/m3", |s: &Snapshot| s.ne_ref),
    ch!("n_gw", "1e20/m3", |s: &Snapshot| s.n_gw),
    ch!("te0", "keV", |s: &Snapshot| s.te0),
    ch!("ti0", "keV", |s: &Snapshot| s.ti0),
    ch!("te_ped", "keV", |s: &Snapshot| s.te_ped),
    ch!("w_th", "MJ", |s: &Snapshot| s.w_th),
    ch!("p_fus", "MW", |s: &Snapshot| s.p_fus),
    ch!("p_alpha", "MW", |s: &Snapshot| s.p_alpha),
    ch!("p_aux", "MW", |s: &Snapshot| s.p_aux),
    ch!("p_nbi", "MW", |s: &Snapshot| s.p_nbi),
    ch!("p_ec", "MW", |s: &Snapshot| s.p_ec),
    ch!("p_ic", "MW", |s: &Snapshot| s.p_ic),
    ch!("p_ohm", "MW", |s: &Snapshot| s.p_ohm),
    ch!("p_rad", "MW", |s: &Snapshot| s.p_rad),
    ch!("p_sep", "MW", |s: &Snapshot| s.p_sep),
    ch!("p_lh", "MW", |s: &Snapshot| s.p_lh),
    ch!("q_plasma", "-", |s: &Snapshot| s.q_plasma),
    ch!("beta_n", "-", |s: &Snapshot| s.beta_n),
    ch!("q95", "-", |s: &Snapshot| s.q95),
    ch!("li", "-", |s: &Snapshot| s.li),
    ch!("q0", "-", |s: &Snapshot| s.q0),
    ch!("v_loop", "V", |s: &Snapshot| s.v_loop),
    ch!("v_cs", "V", |s: &Snapshot| s.v_cs),
    ch!("f_ni", "-", |s: &Snapshot| s.f_ni),
    ch!("zeff", "-", |s: &Snapshot| s.zeff),
    ch!("c_he", "-", |s: &Snapshot| s.c_he),
    ch!("c_w", "-", |s: &Snapshot| s.c_w),
    ch!("f_t", "-", |s: &Snapshot| s.f_t),
    ch!("q_div", "MW/m2", |s: &Snapshot| s.q_div),
    ch!("t_surf", "C", |s: &Snapshot| s.t_surf),
    ch!("f_rad_div", "-", |s: &Snapshot| s.f_rad_div),
    ch!("gas", "Pa m3/s", |s: &Snapshot| s.gas),
    ch!("pellet_hz", "Hz", |s: &Snapshot| s.pellet_hz),
    ch!("seed", "1e20/s", |s: &Snapshot| s.seed),
    ch!("cs_frac", "-", |s: &Snapshot| s.cs_frac),
    ch!("tf_temp", "K", |s: &Snapshot| s.tf_temp),
    ch!("tf_margin", "K", |s: &Snapshot| s.tf_margin),
    ch!("b0", "T", |s: &Snapshot| s.b0),
    ch!("cryo_load", "kW", |s: &Snapshot| s.cryo_load),
    ch!("t_out", "C", |s: &Snapshot| s.t_out),
    ch!("p_th", "MW", |s: &Snapshot| s.p_th),
    ch!("p_gross", "MWe", |s: &Snapshot| s.p_gross),
    ch!("p_net", "MWe", |s: &Snapshot| s.p_net),
    ch!("p_recirc", "MWe", |s: &Snapshot| s.p_recirc),
    ch!("h98", "-", |s: &Snapshot| s.h98),
    ch!("tau_e", "s", |s: &Snapshot| s.tau_e),
    ch!("halpha", "a.u.", |s: &Snapshot| s.halpha),
    ch!("risk", "-", |s: &Snapshot| s.risk),
    ch!("hmode", "-", |s: &Snapshot| s.hmode),
    ch!("t_storage", "g", |s: &Snapshot| s.t_storage),
    ch!("ntm_w", "m", |s: &Snapshot| s.ntm_w),
    ch!("vs_margin", "-", |s: &Snapshot| s.vs_margin),
    ch!("p_neut", "MW", |s: &Snapshot| s.p_neut),
    ch!("fg", "-", |s: &Snapshot| s.fg),
    ch!("elm_freq", "Hz", |s: &Snapshot| s.elm_freq),
    ch!("pfus_ref", "MW", |s: &Snapshot| s.pfus_ref),
    ch!("q_div_ref", "MW/m2", |s: &Snapshot| s.q_div_ref),
    ch!("rho_ec", "-", |s: &Snapshot| s.rho_ec),
    // added in TOKSIM 2
    ch!("vv_pressure", "Pa", |s: &Snapshot| s.vv_pressure),
    ch!("fw_flow", "-", |s: &Snapshot| s.fw_flow),
    ch!("fw_pressure", "MPa", |s: &Snapshot| s.fw_pressure),
    ch!("fw_temp", "C", |s: &Snapshot| s.fw_temp),
    ch!("div_flow", "-", |s: &Snapshot| s.div_flow),
    ch!("div_temp", "C", |s: &Snapshot| s.div_temp),
    ch!("vault_dac", "DAC", |s: &Snapshot| s.vault_dac),
    ch!("hall_o2", "%", |s: &Snapshot| s.hall_o2),
    ch!("stack_release", "g", |s: &Snapshot| s.stack_release),
    ch!("decay_heat", "MW", |s: &Snapshot| s.decay_heat),
    ch!("battery", "-", |s: &Snapshot| s.battery),
    ch!("cryostat_pressure", "Pa", |s: &Snapshot| s.cryostat_pressure),
    ch!("zpos", "m", |s: &Snapshot| s.zpos),
    ch!("vv_h2_frac", "-", |s: &Snapshot| s.vv_h2_frac),
    ch!("p_aux_abs", "MW", |s: &Snapshot| s.p_aux_abs),
];

/// Index of a tokamak historian channel by name.
pub fn channel_index(name: &str) -> Option<usize> {
    CHANNELS.iter().position(|c| c.0 == name)
}

/// Number of tokamak historian channels.
pub const NCH: usize = 76;
