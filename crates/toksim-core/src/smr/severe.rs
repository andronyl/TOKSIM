//! Severe accidents: core uncovery and heat-up, zirconium oxidation, melt and
//! relocation, vessel failure, debris in the pedestal and core-concrete
//! interaction, the fission-product source term, severe accident management
//! guidelines (SAMG) and portable equipment.
use super::props::{h_fg, t_sat};
use super::{BAF, CORE_INV, DT, P_FIS, P_RATED, PortState, PortTarget, Portable, PortableKind, Severity, Smr, SmrMalfunction};

/// Zirconium in the core \[kg\].
pub const M_ZR: f64 = 4000.0;
/// Heat of oxidation \[J/kg Zr\].
pub const H_OX: f64 = 6.5e6;
/// Heat capacity of the core materials \[J/K\].
pub const C_CORE: f64 = 5.0e6;
/// Core exit temperature for SAMG entry \[C\].
pub const SAMG_ENTRY: f64 = 650.0;

/// A severe accident management guideline and its status.
#[derive(Clone, Debug, PartialEq)]
pub struct SamgItem {
    /// guideline id
    pub id: &'static str,
    /// title
    pub title: &'static str,
    /// the plant condition calls for it now
    pub needed: bool,
    /// the actions are being taken
    pub in_hand: bool,
    /// what to do
    pub action: &'static str,
}

impl Smr {
    /// Core exit thermocouple temperature \[C\].
    pub fn cet(&self) -> f64 {
        if self.sa.uncovered > 0.01 { self.t_clad.max(self.t_w) } else { self.t_w + 3.0 }
    }

    pub(super) fn severe(&mut self, dt: f64) {
        // ---- coverage: two-phase level in the core
        let q_dec = self.kin.decay() * P_FIS + self.kin.n * P_FIS * 0.1;
        let alpha_c = (0.35 * (q_dec / (0.01 * P_RATED)).min(1.0)).clamp(0.0, 0.6);
        let l = self.level;
        let l2 = if l >= 0.0 { l } else { BAF + (l - BAF) / (1.0 - alpha_c) };
        self.sa.uncovered = if self.sa.vessel_failed && l < BAF { 1.0 } else { (-l2 / -BAF).clamp(0.0, 1.0) };
        let u = self.sa.uncovered;
        let p = self.p.max(0.1);
        let tsat = t_sat(p);
        if u > 0.001 {
            let mut dox = 0.0;
            let tk = self.t_clad + 273.15;
            if self.t_clad > 900.0 && self.sa.ox < 0.98 {
                let k = 135.0 * (-22_900.0 / tk).exp();
                dox = (u * k / (self.sa.ox + 0.002) * dt).min(0.98 - self.sa.ox);
            }
            let q_ox = H_OX * M_ZR * dox / dt;
            let steam = (q_dec * (1.0 - u) / h_fg(p).max(1e5)) + self.eccs_injection() * 0.05;
            let h_eff = steam * 2100.0 + 300.0;
            let d_t = (q_dec * u + q_ox - h_eff * (self.t_clad - tsat)) / (C_CORE * u.max(0.05));
            self.t_clad = (self.t_clad + dt * d_t).clamp(tsat, 2850.0);
            self.sa.ox += dox;
            self.sa.h2_rpv += 0.0441 * M_ZR * dox;
            if self.t_clad > 1200.0 && self.sa.clad_failed < u {
                if self.sa.clad_failed < 0.01 {
                    self.log.add(self.t, Severity::Alarm, "CORE", "fuel cladding failure: core exit temperatures above 1200 C");
                    self.info.queue_report(self.t, "SBR-1 fuel damage", "inadequate core cooling");
                }
                self.sa.clad_failed = u.max(self.sa.clad_failed);
            }
            if self.t_clad > 2000.0 {
                let was = self.sa.core_damage;
                self.sa.core_damage = (self.sa.core_damage + dt * u * ((self.t_clad - 2000.0) / 800.0).min(1.0) / 600.0).min(1.0);
                if was < 0.05 && self.sa.core_damage >= 0.05 {
                    self.log.add(self.t, Severity::Alarm, "CORE", "CORE MELT IN PROGRESS");
                    self.info.pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. General emergency. S B R one core damage.");
                    self.sound("melt");
                }
            }
        } else if self.t_clad > tsat + 50.0 && self.bt_time == 0.0 {
            // reflood quench
            self.t_clad += (tsat + 15.0 - self.t_clad) * (dt / 20.0).min(1.0);
        }
        if self.cet() > SAMG_ENTRY && !self.sa.samg {
            self.sa.samg = true;
            self.sa.samg_t = self.t;
            self.log.add(self.t, Severity::Alarm, "SAMG", "core exit temperature above 650 C: exit the EOPs, enter the severe accident management guidelines");
            self.info.queue_report(self.t, "SBR-1 transition to SAMG", "core exit temperature above 650 C");
        }
        if self.sa.core_damage > 0.4 && !self.sa.relocated {
            self.sa.relocated = true;
            self.log.add(self.t, Severity::Alarm, "CORE", "molten core material relocating to the lower plenum");
        }
        if self.sa.relocated && !self.sa.vessel_failed {
            if self.level < BAF + 0.5 {
                self.sa.lower_head += dt;
            } else {
                self.sa.lower_head = (self.sa.lower_head - 0.5 * dt).max(0.0);
            }
            if self.sa.lower_head > 2400.0 {
                self.sa.vessel_failed = true;
                self.sa.debris = self.sa.core_damage;
                self.sound("vessel");
                self.log.add(self.t, Severity::Alarm, "CORE", "REACTOR PRESSURE VESSEL LOWER HEAD FAILURE - core debris in the pedestal");
                self.info.pa(crate::control::alarms::Priority::Emergency, "Attention all personnel. General emergency. Reactor vessel failure at S B R one.");
                self.info.queue_report(self.t, "SBR-1 reactor vessel failure", "lower head failure after core relocation");
            }
        }
        // ---- debris in the pedestal: quenched under water, otherwise attacks the concrete
        if self.sa.debris > 0.0 {
            if self.cont.dw_floor >= 0.5 {
                let boil = self.sa.debris * self.kin.decay() * P_FIS / 2.257e6;
                self.cont.dw_steam += boil * dt;
                self.cont.dw_floor -= boil * dt / (958.0 * 100.0);
            } else {
                self.sa.mcci += dt * 1.0e-4 * self.sa.debris;
                self.cont.dw_h2 += dt * 0.004 * self.sa.debris;
            }
        }
        // ---- hydrogen leaves the vessel with the steam
        let to_pool = self.w_steam.srv + self.w_steam.rcic;
        let to_dw = self.brk_steam + self.brk_liq * 0.2 + if self.sa.vessel_failed { 5.0 } else { 0.0 };
        let out = (to_pool + to_dw) / self.m_s.max(1.0) * dt;
        if self.sa.h2_rpv > 0.0 && out > 0.0 {
            let f = out.min(0.5);
            let h = self.sa.h2_rpv * f;
            self.sa.h2_rpv -= h;
            let share = to_pool / (to_pool + to_dw).max(1e-9);
            self.cont.ww_h2 += h * share;
            self.cont.dw_h2 += h * (1.0 - share);
        }
    }

    pub(super) fn radiology(&mut self, dt: f64) {
        let sa = &self.sa;
        let gap = 0.03 * sa.clad_failed;
        let target = [gap + 0.6 * sa.core_damage, gap + 0.95 * sa.core_damage, gap * 0.5 + 0.5 * sa.core_damage];
        for k in 0..3 {
            if target[k] > self.source.fuel_rel[k] {
                let d = target[k] - self.source.fuel_rel[k];
                self.source.fuel_rel[k] = target[k];
                self.source.rcs[k] += d * CORE_INV[k];
            }
        }
        let decay = [1e-6, 4e-6, 7e-10];
        let m = self.m_s.max(1.0);
        let to_pool = (self.w_steam.srv + self.w_steam.rcic) / m;
        let to_dw = ((self.brk_steam + self.brk_liq * 0.2) / m + if self.sa.vessel_failed { 0.01 } else { 0.0 }).min(0.5);
        let bypass = (self.w_steam.brk + self.w_steam.turbine + self.w_steam.bypass) / m * if self.msiv[0].max(self.msiv[1]) > 0.0 { 1.0 } else { 0.0 };
        let mut env = [0.0; 3];
        for k in 0..3 {
            let a = self.source.rcs[k];
            // pool scrubbing: aerosols and iodine retained (DF 100), noble gases pass
            let df_pool = if k == 1 {
                1.0
            } else if self.cont.pool_t < 95.0 {
                100.0
            } else {
                10.0
            };
            let t_pool = a * to_pool * dt;
            let t_dw = a * to_dw * dt;
            // steam to the turbine and condenser: the condenser holds most of it
            let t_by = a * bypass * dt;
            self.source.rcs[k] = (a - t_pool - t_dw - t_by - a * decay[k] * dt).max(0.0);
            self.source.cont[k] += t_pool / df_pool + t_dw;
            env[k] += t_by * if self.w_steam.brk > 0.0 { 0.5 } else { 0.001 };
        }
        // containment: natural deposition and sprays, leakage, vent, failure
        let spray = if self.cont_spray.0 > 0.0 { 3e-3 } else { 0.0 };
        let c = &self.cont;
        let vent_f = if c.fcvs_flow > 0.0 { c.fcvs_flow / 2000.0 } else { 0.0 };
        for k in 0..3 {
            let a = self.source.cont[k];
            let removal = if k == 1 { 0.0 } else { 1e-4 + spray };
            let leak = a * c.leak * dt;
            let vent = a * vent_f * dt;
            self.source.cont[k] = (a - a * (removal + decay[k]) * dt - leak - vent).max(0.0);
            self.source.rb[k] += leak;
            let df_filter = if k == 1 { 1.0 } else { 1000.0 };
            env[k] += vent / df_filter;
        }
        // reactor building: standby gas treatment (filtered) unless damaged or vented
        let sgts = self.elec.bus_1e[0] || self.elec.bus_1e[1];
        for k in 0..3 {
            let a = self.source.rb[k];
            let out = if self.cont.rb_damaged || self.cont.rb_vent { 2e-3 } else { 2e-4 };
            let df = if self.cont.rb_damaged || self.cont.rb_vent || !sgts || k == 1 { 1.0 } else { 100.0 };
            let o = a * out * dt;
            self.source.rb[k] = (a - o - a * decay[k] * dt).max(0.0);
            env[k] += o / df;
        }
        for k in 0..3 {
            self.source.env[k] += env[k];
        }
        let dose_sv = 1e-3 * (3.3e-4 * (7.4e-9 * env[0] + 4.6e-9 * env[2]) + 1.5e-17 * env[1]);
        self.source.dose_msv += dose_sv * 1e3;
        self.source.dose_rate = self.source.dose_rate * (1.0 - dt / 60.0) + dose_sv * 1e3 / dt * (dt / 60.0) * 3600.0;
        if self.source.dose_msv > 1.0 && !self.counters.contains_key("dose_pa") {
            self.count("dose_pa");
            self.info.pa(
                crate::control::alarms::Priority::Emergency,
                "Attention all personnel. Radiological release from S B R one. Site boundary dose above one millisievert.",
            );
        }
    }

    /// Send portable equipment to the unit: arrives after `travel_s`, then connects.
    pub fn deploy(&mut self, kind: PortableKind, target: PortTarget, from: &str, travel_s: f64) -> Result<String, crate::error::Refused> {
        let ok = match kind {
            PortableKind::FireEngine => target != PortTarget::Bus1e,
            _ => target == PortTarget::Bus1e,
        };
        if !ok {
            return Err(format!("a {} cannot connect to {}", kind.label(), target.label()).into());
        }
        if self.portable.len() >= 8 {
            return Err("all connection points in use".into());
        }
        self.portable.push(Portable { kind, target, state: PortState::EnRoute(self.t + travel_s.max(0.0)), from: from.into(), flow: 0.0 });
        self.log.add(
            self.t,
            Severity::Info,
            "PORTABLE",
            format!("{} from {} dispatched to {} (arrival in {:.0} min)", kind.label(), from, target.label(), travel_s / 60.0),
        );
        Ok(format!("{} on the way", kind.label()))
    }

    pub(super) fn portable_step(&mut self, _dt: f64) {
        let t = self.t;
        let slow = if self.cont.rb_damaged || self.source.dose_rate > 1.0 { 2.0 } else { 1.0 };
        let mut msgs = Vec::new();
        for p in &mut self.portable {
            match p.state {
                PortState::EnRoute(at) if t >= at => {
                    let connect = match p.kind {
                        PortableKind::FireEngine => 1500.0,
                        _ => 2400.0,
                    } * slow;
                    p.state = PortState::Connecting(t + connect);
                    msgs.push(format!("{} from {} on scene: connecting to {}", p.kind.label(), p.from, p.target.label()));
                }
                PortState::Connecting(at) if t >= at => {
                    p.state = PortState::Connected;
                    msgs.push(format!("{} connected to {}", p.kind.label(), p.target.label()));
                }
                _ => {}
            }
        }
        for m in msgs {
            self.log.add(t, Severity::Warn, "PORTABLE", m);
        }
        for p in &mut self.portable {
            p.flow = if p.kind == PortableKind::FireEngine && p.state == PortState::Connected {
                match p.target {
                    PortTarget::RpvInjection => 20.0 * (1.0 - (self.p / 1.0).powi(2)).max(0.0).sqrt(),
                    _ => 20.0,
                }
            } else {
                0.0
            };
        }
        let makeup: f64 = self.portable.iter().filter(|p| p.target == PortTarget::PoolMakeup).map(|p| p.flow).sum();
        if makeup > 0.0 {
            self.cst = (self.cst + makeup * DT / 600_000.0).min(1.0);
        }
    }

    /// Severe accident management guidelines and their status.
    pub fn samg_status(&self) -> Vec<SamgItem> {
        let inj = self.eccs_injection() > 1.0;
        let dep = self.p < 1.0;
        let dw_spray = self.cont_spray.0 > 0.0 || self.portable.iter().any(|p| p.target == PortTarget::DwSpray && p.state == PortState::Connected);
        let ((h_dw, _), (h_ww, _)) = self.gas_fractions();
        vec![
            SamgItem {
                id: "SAG-1",
                title: "Depressurise the reactor",
                needed: self.sa.samg && self.p > 1.0,
                in_hand: dep || self.ads.actuated || self.srv.iter().any(|s| s.open),
                action: "Open SRVs (ADS) to get below 1 MPa so low-pressure and fire engine injection can reach the core; prevents high-pressure melt ejection.",
            },
            SamgItem {
                id: "SAG-2",
                title: "Inject into the reactor vessel",
                needed: self.sa.samg && !self.sa.vessel_failed,
                in_hand: inj,
                action: "Any source: LPCI, core spray, fire protection cross-tie, fire engines on the LPCI connection. Aim for the vessel level above TAF.",
            },
            SamgItem {
                id: "SAG-3",
                title: "Flood the drywell (pedestal)",
                needed: self.sa.relocated || self.sa.vessel_failed,
                in_hand: self.cont.dw_floor > 0.5,
                action: "Drywell spray or fire engines on the spray header until the pedestal water is above 0.5 m: quench debris, stop core-concrete interaction.",
            },
            SamgItem {
                id: "SAG-4",
                title: "Control containment pressure",
                needed: self.cont.p_dw > 0.41,
                in_hand: dw_spray || self.cont.fcvs_flow > 0.0,
                action: "Containment spray if available; otherwise vent through the filtered vent before 2 Pd (0.62 MPa). Prefer the wetwell path for pool scrubbing.",
            },
            SamgItem {
                id: "SAG-5",
                title: "Control containment hydrogen",
                needed: h_dw > 0.04 || h_ww > 0.04 || self.rb_h2_frac() > 0.02,
                in_hand: self.cont.fcvs_flow > 0.0 || self.cont.rb_vent,
                action: "Keep the containment inerted; vent containment gas through the filter; open the reactor building top vent if building hydrogen rises (PARs work passively).",
            },
            SamgItem {
                id: "SAG-6",
                title: "Restore power",
                needed: !self.elec.bus_1e[0] && !self.elec.bus_1e[1],
                in_hand: self.portable.iter().any(|p| p.target == PortTarget::Bus1e),
                action: "Power supply trucks to the division I bus; shed DC loads to stretch the battery.",
            },
            SamgItem {
                id: "SCG-1",
                title: "Mitigate fission product release",
                needed: self.source.env[0] > 1e12 || self.cont.failed,
                in_hand: self.cont_spray.0 > 0.0 || self.cont.fcvs_flow > 0.0,
                action: "Sprays scrub the drywell; vent only through the filter; notify off-site authorities.",
            },
        ]
    }

    /// INES estimate from the release and the core state.
    pub fn ines(&self) -> u8 {
        let i_eq = self.source.env[0] + 40.0 * self.source.env[2];
        if i_eq > 5e16 {
            7
        } else if i_eq > 5e15 {
            6
        } else if i_eq > 5e14 || self.sa.core_damage > 0.3 {
            5
        } else if self.sa.core_damage > 0.01 || self.sa.clad_failed > 0.1 || self.source.dose_msv > 1.0 {
            4
        } else if self.sa.clad_failed > 0.0 || self.eccs.init || self.has(SmrMalfunction::AtwsElectrical) || self.has(SmrMalfunction::AtwsHydraulic) {
            2
        } else {
            u8::from(self.tripped)
        }
    }
}
