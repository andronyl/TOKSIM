//! RPV, recirculation and feedwater; main steam, SRVs, ADS, turbine.
use eframe::egui::{RichText, Ui};
use toksim_core::smr::{L1, L1_5, L2, L3, L4, L7, L8, Smr, SmrCommand, TurbineState, ValveMode};

use super::super::St;
use super::super::chart::{PenKind::Series, StripOpts};
use super::super::style;
use super::super::widgets::{self, Lvl, grade};
use super::{btn, cols2, lamp, level_lvl, pc, trend};
use crate::i18n::{t, tf};

/// Reactor vessel, recirculation and feedwater.
pub fn rpv(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    cols2(ui, |a, b| {
        widgets::header(a, &p, &t!("REACTOR PRESSURE VESSEL"));
        let rows = vec![
            (t!("dome pressure"), format!("{:6.3}", v.p), "MPa", grade(v.p, 7.3, 7.48, false)),
            (t!("water temperature / saturation"), format!("{:5.1} / {:5.1}", v.t_w, v.t_sat), "C", Lvl::Normal),
            (t!("heat-up / cooldown rate"), format!("{:+6.1}", v.heat_rate), "C/h", grade(v.heat_rate.abs(), 45.0, 55.0, false)),
            (t!("narrow range level"), if v.level.is_finite() { format!("{:+6.2}", v.level) } else { t!("NO DC") }, "m", level_lvl(v.level)),
            (t!("fuel zone level"), format!("{:+6.2}", v.level_fz), "m", level_lvl(v.level_fz)),
            (t!("core flow"), format!("{:5.1}", v.flow * 100.0), "%", Lvl::Normal),
            (t!("steam flow"), format!("{:5.1}", v.steam), "kg/s", Lvl::Normal),
            (t!("feedwater flow / temperature"), format!("{:5.1} / {:4.0}", v.fw_flow, v.t_fw), "kg/s / C", Lvl::Normal),
            (t!("CRD flow"), format!("{:4.1}", v.crd), "kg/s", Lvl::Normal),
        ];
        widgets::kv_table(a, &p, "sbr_rpv", &rows);
        a.label(
            RichText::new(tf!(
                "level set points: L8 {:.1}  L7 {:.1}  L4 {:.2}  L3 {:.2}  L2 {:.1}  L1.5 {:.1}  L1 {:.1} m above the top of the fuel",
                L8,
                L7,
                L4,
                L3,
                L2,
                L1_5,
                L1
            ))
            .font(style::mono(9.5))
            .color(p.ink2),
        );
        a.horizontal(|ui| {
            let hv = s.head_vent;
            if ui.selectable_label(hv, t!(if hv { "HEAD VENT OPEN" } else { "head vent closed" })).clicked() {
                st.smr(SmrCommand::HeadVent(!hv));
            }
            let rw = s.eccs.rwcu;
            if ui.selectable_label(rw, t!(if rw { "RWCU IN SERVICE" } else { "RWCU isolated" })).clicked() {
                st.smr(SmrCommand::Rwcu(!rw));
            }
            let mut rej = s.eccs.rwcu_reject;
            ui.label(t!("reject"));
            if ui.add(eframe::egui::DragValue::new(&mut rej).range(0.0..=8.0).speed(0.1).suffix(" kg/s")).changed() {
                st.smr(SmrCommand::RwcuReject(rej));
            }
        });
        a.horizontal(|ui| {
            let crd = s.rods.crd_pump;
            if ui.selectable_label(crd, t!("CRD pump")).clicked() {
                st.smr(SmrCommand::CrdPump(!crd));
            }
            let max = s.counters.contains_key("crd_max");
            if ui.selectable_label(max, t!("CRD flow maximised")).clicked() {
                st.smr(SmrCommand::CrdMax(!max));
            }
        });
        widgets::header(b, &p, &t!("RECIRCULATION (jet pumps)"));
        for i in 0..2 {
            b.horizontal(|ui| {
                let r = &s.recirc[i];
                lamp(ui, r.running, &tf!("RIP-{}", ["A", "B"][i]));
                ui.label(RichText::new(tf!("speed {:5.1} %  demand {:5.1} %", r.speed * 100.0, r.demand * 100.0)).font(style::mono(11.0)));
                if r.tripped {
                    ui.label(RichText::new(t!("TRIPPED")).font(style::mono(11.0)).color(style::HIGH));
                    if ui.small_button(t!("reset")).clicked() {
                        st.smr(SmrCommand::RecircReset(i));
                    }
                }
                if ui.small_button(t!(if r.running { "stop" } else { "start" })).clicked() {
                    st.smr(SmrCommand::RecircPump(i, !r.running));
                }
                let mut d = r.demand * 100.0;
                if ui.add(eframe::egui::DragValue::new(&mut d).range(25.0..=100.0).speed(0.5).suffix(" %")).changed() {
                    st.smr(SmrCommand::RecircSpeed(i, d / 100.0));
                }
            });
        }
        b.horizontal(|ui| {
            let fa = s.flow_auto;
            if ui.selectable_label(fa, t!("MASTER FLOW AUTO (load following)")).clicked() {
                st.smr(SmrCommand::FlowAuto(!fa));
            }
            ui.label(RichText::new(tf!("demand {:4.0} %", s.flow_demand * 100.0)).font(style::mono(11.0)));
        });
        widgets::header(b, &p, &t!("FEEDWATER"));
        for i in 0..2 {
            b.horizontal(|ui| {
                let f = &s.fw[i];
                lamp(ui, f.running && !f.tripped, &tf!("FWP-{}", ["A", "B"][i]));
                if f.tripped {
                    ui.label(RichText::new(t!("TRIPPED")).font(style::mono(11.0)).color(style::HIGH));
                    if ui.small_button(t!("reset")).clicked() {
                        st.smr(SmrCommand::FwReset(i));
                    }
                }
                if ui.small_button(t!(if f.running { "stop" } else { "start" })).clicked() {
                    st.smr(SmrCommand::FwPump(i, !f.running));
                }
            });
        }
        b.horizontal(|ui| {
            let a = s.fwc.auto;
            if ui.selectable_label(a, t!("AUTO")).clicked() {
                st.smr(SmrCommand::FwAuto(!a));
            }
            let e3 = s.fwc.three_element;
            if ui.selectable_label(e3, t!("3-ELEMENT")).clicked() {
                st.smr(SmrCommand::FwThreeElement(!e3));
            }
            let mut sp = s.fwc.level_sp;
            ui.label(t!("level set"));
            if ui.add(eframe::egui::DragValue::new(&mut sp).range(3.8..=5.0).speed(0.01).suffix(" m")).changed() {
                st.smr(SmrCommand::LevelSetpoint(sp));
            }
            if !a {
                let mut m = s.fwc.manual;
                ui.label(t!("manual"));
                if ui.add(eframe::egui::DragValue::new(&mut m).range(0.0..=150.0).speed(0.5).suffix(" kg/s")).changed() {
                    st.smr(SmrCommand::FwManual(m));
                }
            }
        });
    });
    trend(
        ui,
        s,
        st,
        &[pc("level", "level m", Series(0)), pc("p", "pressure MPa", Series(1)), pc("fw_flow", "feed kg/s", Series(2)), pc("steam", "steam kg/s", Series(3))],
        &StripOpts { height: 170.0, ..Default::default() },
    );
}

/// Main steam, SRVs, ADS and the turbine-generator.
pub fn steam(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    cols2(ui, |a, b| {
        widgets::header(a, &p, &t!("MAIN STEAM ISOLATION VALVES"));
        for i in 0..2 {
            a.horizontal(|ui| {
                lamp(ui, v.msiv[i] > 0.5, &tf!("MSIV line {}  {:3.0} %", ["A", "B"][i], v.msiv[i] * 100.0));
                if btn(ui, if s.msiv_cmd[i] { "CLOSE" } else { "OPEN" }, s.msiv_cmd[i]) {
                    st.smr(SmrCommand::Msiv(i, !s.msiv_cmd[i]));
                }
            });
        }
        widgets::header(a, &p, &t!("SAFETY RELIEF VALVES (to the suppression pool)"));
        for (i, sv) in s.srv.iter().enumerate() {
            a.horizontal(|ui| {
                lamp(
                    ui,
                    sv.open,
                    &tf!(
                        "{} {}{}  set {:.2} MPa  lifts {}",
                        sv.tag,
                        if sv.ads { "ADS " } else { "" },
                        if sv.stuck { t!("STUCK") } else { String::new() },
                        sv.setpoint,
                        sv.lifts
                    ),
                );
                for m in [ValveMode::Auto, ValveMode::Open, ValveMode::Closed] {
                    if ui.selectable_label(sv.mode == m, t!(m.label())).clicked() {
                        st.smr(SmrCommand::Srv(i, m));
                    }
                }
            });
        }
        a.horizontal(|ui| {
            let inh = v.ads_inhibit;
            if ui.selectable_label(inh, t!(if inh { "ADS INHIBITED" } else { "ADS inhibit" })).clicked() {
                st.smr(SmrCommand::AdsInhibit(!inh));
            }
            let txt = if v.ads {
                t!("ADS ACTUATED")
            } else if v.ads_timer > 0.0 {
                tf!("ADS timer {:3.0} / 120 s", v.ads_timer)
            } else {
                t!("ADS ready")
            };
            ui.label(RichText::new(t!(txt)).font(style::mono(11.0)).color(if v.ads || v.ads_timer > 0.0 { style::HIGH } else { p.ink2 }));
        });
        widgets::header(b, &p, &t!("PRESSURE CONTROL (EHC)"));
        b.horizontal(|ui| {
            let mut sp = s.p_sp;
            ui.label(t!("pressure set point"));
            if ui.add(eframe::egui::DragValue::new(&mut sp).range(0.2..=7.2).speed(0.01).suffix(" MPa")).changed() {
                st.smr(SmrCommand::PressureSetpoint(sp));
            }
            let cd = s.cooldown_target.is_some();
            if ui.selectable_label(cd, t!("cooldown 50 C/h")).clicked() {
                st.smr(SmrCommand::Cooldown(if cd { None } else { Some(50.0) }));
            }
        });
        b.label(
            RichText::new(tf!(
                "turbine valves {:3.0} %   bypass {:3.0} %   condenser {}",
                v.tcv * 100.0,
                v.bpv * 100.0,
                t!(if v.cond_avail { "available" } else { "NOT AVAILABLE" })
            ))
            .font(style::mono(11.0)),
        );
        widgets::header(b, &p, &t!("TURBINE-GENERATOR"));
        b.label(RichText::new(tf!("{}   {:5.0} rpm   {:5.1} MWe", t!(s.turbine.label()), v.turb_speed, v.p_e)).font(style::mono(12.5)).strong());
        b.horizontal(|ui| {
            if s.turbine == TurbineState::Tripped && btn(ui, "LATCH / ROLL", false) {
                st.smr(SmrCommand::TurbineLatch);
            }
            if s.turbine == TurbineState::Latched && btn(ui, "SYNCHRONISE", false) {
                st.smr(SmrCommand::GeneratorSync);
            }
            if s.turbine != TurbineState::Tripped && btn(ui, "TRIP", true) {
                st.smr(SmrCommand::TurbineTrip);
            }
            let mut l = s.load_sp;
            ui.label(t!("load set point"));
            if ui.add(eframe::egui::DragValue::new(&mut l).range(0.0..=58.0).speed(0.2).suffix(" MWe")).changed() {
                st.smr(SmrCommand::TurbineLoad(l));
            }
        });
        if s.island {
            b.label(RichText::new(t!("SITE ISLAND: the generator carries the site; flow control holds pressure")).font(style::mono(10.5)).color(style::MED));
        }
    });
    trend(
        ui,
        s,
        st,
        &[pc("p_e", "MWe", Series(0)), pc("p", "pressure MPa", Series(1)), pc("steam_srv", "SRV kg/s", Series(2)), pc("pool_t", "pool C", Series(3))],
        &StripOpts { height: 170.0, ..Default::default() },
    );
}
