//! ECCS and containment, electrical supplies, severe accident management.
use eframe::egui::{RichText, Ui};
use toksim_core::smr::{EdgState, PortState, PortTarget, PortableKind, RhrMode, Smr, SmrCommand};

use super::super::St;
use super::super::chart::{PenKind::Series, StripOpts};
use super::super::style;
use super::super::widgets::{self, Lvl, grade};
use super::{btn, cols2, lamp, pc, trend};
use crate::i18n::{t, tf};

/// ECCS and primary containment.
pub fn eccs(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    cols2(ui, |a, b| {
        widgets::header(a, &p, &t!("EMERGENCY CORE COOLING"));
        if v.eccs_init {
            a.horizontal(|ui| {
                ui.label(RichText::new(t!("ECCS INITIATION SIGNAL")).font(style::mono(11.5)).color(style::HIGH).strong());
                if ui.small_button(t!("reset")).clicked() {
                    st.smr(SmrCommand::EccsReset);
                }
            });
        }
        a.horizontal(|ui| {
            let r = &s.eccs.rcic;
            lamp(ui, r.running, &tf!("RCIC {:4.1} kg/s{}", r.flow, if r.suction_pool { t!(" (pool suction)") } else { String::new() }));
            if r.tripped {
                ui.label(RichText::new(tf!("TRIPPED: {}", t!(&r.trip_why))).font(style::mono(10.5)).color(style::HIGH));
                if ui.small_button(t!("reset trip throttle valve")).clicked() {
                    st.smr(SmrCommand::RcicReset);
                }
            } else if ui.small_button(t!(if r.running { "stop" } else { "start" })).clicked() {
                st.smr(SmrCommand::Rcic(!r.running));
            }
            let mut auto = r.auto;
            if ui.checkbox(&mut auto, t!("auto")).changed() {
                st.smr(SmrCommand::RcicAuto(auto));
            }
        });
        a.horizontal(|ui| {
            let h = &s.eccs.hpcf;
            lamp(ui, h.running, &tf!("HPCF {:4.1} kg/s", h.flow));
            if ui.small_button(t!(if h.running { "stop" } else { "start" })).clicked() {
                st.smr(SmrCommand::Hpcf(!h.running));
            }
            let mut auto = h.auto;
            if ui.checkbox(&mut auto, t!("auto")).changed() {
                st.smr(SmrCommand::HpcfAuto(auto));
            }
        });
        a.horizontal(|ui| {
            let c = &s.eccs.cs;
            lamp(ui, c.running, &tf!("core spray {:4.1} kg/s", c.flow));
            if ui.small_button(t!(if c.running { "stop" } else { "start" })).clicked() {
                st.smr(SmrCommand::CoreSpray(!c.running));
            }
        });
        for i in 0..3 {
            let r = &s.eccs.rhr[i];
            a.horizontal(|ui| {
                lamp(ui, r.running, &tf!("{} div {}  {:4.1} kg/s  HX {:4.1} MW", r.tag, ["I", "II"][r.div], r.flow, r.q_hx / 1e6));
                if ui.small_button(t!(if r.running { "stop" } else { "start" })).clicked() {
                    st.smr(SmrCommand::RhrPump(i, !r.running));
                }
                eframe::egui::ComboBox::from_id_salt(("rhr_mode", i)).selected_text(t!(r.mode.label())).show_ui(ui, |ui| {
                    for m in RhrMode::ALL {
                        if ui.selectable_label(r.mode == m, t!(m.label())).clicked() {
                            st.smr(SmrCommand::RhrLineup(i, m));
                        }
                    }
                });
            });
        }
        a.horizontal(|ui| {
            let x = s.eccs.fp_crosstie;
            if ui.selectable_label(x, t!("fire protection cross-tie to RHR")).clicked() {
                st.smr(SmrCommand::FpCrosstie(!x));
            }
            ui.label(RichText::new(tf!("alternative injection {:4.1} kg/s   CST {:3.0} %", v.alt_inj, v.cst * 100.0)).font(style::mono(10.5)));
        });
        widgets::header(b, &p, &t!("PRIMARY CONTAINMENT (N2 inerted)"));
        let rows = vec![
            (t!("drywell pressure"), format!("{:6.3}", v.p_dw), "MPa", grade(v.p_dw, toksim_core::smr::DW_HI_P, 0.62, false)),
            (t!("drywell temperature"), format!("{:5.0}", v.t_dw), "C", grade(v.t_dw, 80.0, 170.0, false)),
            (t!("wetwell pressure"), format!("{:6.3}", v.p_ww), "MPa", grade(v.p_ww, 0.2, 0.62, false)),
            (t!("suppression pool temperature"), format!("{:5.1}", v.pool_t), "C", if v.hctl { Lvl::Emerg } else { grade(v.pool_t, 35.0, 43.0, false) }),
            (t!("pool level"), format!("{:+5.2}", v.pool_level), "m", Lvl::Normal),
            (t!("drywell floor water"), format!("{:4.2}", v.dw_floor), "m", Lvl::Normal),
            (t!("H2 / O2 drywell"), format!("{:4.1} / {:4.1}", v.h2_dw * 100.0, v.o2_dw * 100.0), "%", grade(v.h2_dw.max(v.o2_dw / 0.875), 0.035, 0.05, false)),
            (t!("H2 / O2 wetwell"), format!("{:4.1} / {:4.1}", v.h2_ww * 100.0, v.o2_ww * 100.0), "%", grade(v.h2_ww, 0.04, 0.06, false)),
            (t!("reactor building H2"), format!("{:4.2}", v.h2_rb * 100.0), "%", grade(v.h2_rb, 0.02, 0.04, false)),
            (t!("containment radiation"), format!("{:8.3}", v.cont_rad), "Sv/h", grade(v.cont_rad, 0.1, 10.0, false)),
        ];
        widgets::kv_table(b, &p, "sbr_cont", &rows);
        b.horizontal(|ui| {
            let c = s.cont.dw_coolers;
            if ui.selectable_label(c, t!("drywell coolers")).clicked() {
                st.smr(SmrCommand::DwCoolers(!c));
            }
            let open = s.cont.fcvs_open;
            if btn(ui, if open { "CLOSE FILTERED VENT" } else { "OPEN FILTERED VENT" }, !open) {
                st.smr(SmrCommand::Fcvs(!open));
            }
            if !open && btn(ui, "VENT BY HAND (30 min)", true) {
                st.smr(SmrCommand::FcvsManual);
            }
        });
        b.horizontal(|ui| {
            let dw = s.cont.fcvs_dw;
            if ui.selectable_label(!dw, t!("vent path: wetwell (scrubbed)")).clicked() {
                st.smr(SmrCommand::FcvsLine(false));
            }
            if ui.selectable_label(dw, t!("drywell")).clicked() {
                st.smr(SmrCommand::FcvsLine(true));
            }
            ui.label(RichText::new(tf!("vent flow {:4.1} kg/s", v.fcvs_flow)).font(style::mono(10.5)));
            let rbv = s.cont.rb_vent;
            if ui.selectable_label(rbv, t!("reactor building top vent")).clicked() {
                st.smr(SmrCommand::RbVent(!rbv));
            }
        });
        if v.cont_failed {
            b.label(RichText::new(tf!("CONTAINMENT FAILED: {}", t!(&s.cont.fail_why))).font(style::mono(12.0)).color(style::EMERG).strong());
        }
        if v.rb_damaged {
            b.label(RichText::new(t!("REACTOR BUILDING DAMAGED BY A HYDROGEN EXPLOSION")).font(style::mono(12.0)).color(style::EMERG).strong());
        }
    });
    trend(
        ui,
        s,
        st,
        &[pc("p_dw", "drywell MPa", Series(0)), pc("pool_t", "pool C", Series(1)), pc("rcic", "RCIC kg/s", Series(2)), pc("lpci", "LPCI kg/s", Series(3))],
        &StripOpts { height: 160.0, ..Default::default() },
    );
}

/// Electrical supplies of the unit.
pub fn electrical(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    cols2(ui, |a, b| {
        widgets::header(a, &p, &t!("UNIT ELECTRICAL"));
        lamp(a, v.grid, "154 kV off-site power");
        lamp(a, v.bus_n, "6.9 kV normal buses");
        for i in 0..2 {
            a.horizontal(|ui| {
                lamp(ui, v.bus_1e[i], &tf!("division {} emergency bus", ["I", "II"][i]));
                let e = s.elec.edg[i];
                let lvl = match e {
                    EdgState::Failed => Lvl::High,
                    EdgState::Running => Lvl::Normal,
                    _ => Lvl::Normal,
                };
                ui.label(RichText::new(tf!("EDG-{} {}", ["A", "B"][i], t!(e.label()))).font(style::mono(11.0)).color(lvl.color().unwrap_or(p.ink)));
                if ui.small_button(t!("start")).clicked() {
                    st.smr(SmrCommand::EdgStart(i));
                }
                if ui.small_button(t!("stop")).clicked() {
                    st.smr(SmrCommand::EdgStop(i));
                }
            });
        }
        a.horizontal(|ui| {
            ui.label(
                RichText::new(tf!("125 V DC {}   battery {:3.0} %", t!(if v.dc { "available" } else { "LOST" }), v.battery * 100.0)).font(style::mono(11.5)),
            );
            let ls = s.elec.load_shed;
            if ui.selectable_label(ls, t!("DC load shed (8 h)")).clicked() {
                st.smr(SmrCommand::LoadShed(!ls));
            }
        });
        if v.truck_kva > 0.0 {
            a.label(RichText::new(tf!("power supply truck connected: {:.0} kVA on division I", v.truck_kva)).font(style::mono(11.0)).color(style::MED));
        }
        widgets::header(b, &p, &t!("REACTOR PROTECTION"));
        b.label(RichText::new(tf!("first out: {}", if s.first_out.is_empty() { "-".into() } else { t!(&s.first_out) })).font(style::mono(11.5)).strong());
        let r = &v.rps;
        for (on, label) in [
            (r.aprm_hi || r.aprm_setdown, "APRM high"),
            (r.irm_hihi, "IRM high-high"),
            (r.p_hi, "reactor pressure high"),
            (r.level_lo, "level low L3"),
            (r.msiv, "MSIV closure"),
            (r.tsv, "turbine stop valve"),
            (r.dw_p, "drywell pressure high"),
            (r.sdv, "SDV high"),
            (r.oprm, "OPRM"),
            (r.manual || r.mode_sd, "manual / mode switch"),
        ] {
            lamp(b, on, label);
        }
        b.horizontal(|ui| {
            for k in ["msiv_lo_p", "msiv_vacuum", "sdv_hi"] {
                let on = s.bypass.contains(k);
                if ui.selectable_label(on, tf!("bypass {}", k)).clicked() {
                    st.smr(SmrCommand::Bypass(k.into(), !on));
                }
            }
        });
    });
}

/// Severe accident management and portable equipment.
pub fn samg(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    ui.horizontal(|ui| {
        let txt = if v.samg { tf!("SAMG ENTERED at {}", s.clock(s.sa.samg_t)) } else { t!("EOP domain: SAMG entry at core exit temperature above 650 C") };
        ui.label(RichText::new(t!(txt)).font(style::mono(12.5)).strong().color(if v.samg { style::EMERG } else { p.ink2 }));
        ui.separator();
        ui.label(
            RichText::new(tf!(
                "CET {:5.0} C   uncovered {:3.0} %   core damage {:4.1} %   Zr oxidised {:4.1} %",
                v.t_cet,
                v.uncovered * 100.0,
                v.core_damage * 100.0,
                v.ox * 100.0
            ))
            .font(style::mono(11.5)),
        );
    });
    cols2(ui, |a, b| {
        widgets::header(a, &p, &t!("SEVERE ACCIDENT MANAGEMENT GUIDELINES"));
        for g in s.samg_status() {
            let (txt, c) = if g.needed && g.in_hand {
                (t!("IN HAND"), style::MED)
            } else if g.needed {
                (t!("NEEDED"), style::EMERG)
            } else {
                (t!("not needed"), p.ink2)
            };
            a.horizontal(|ui| {
                ui.label(RichText::new(tf!("{:6} {}", g.id, t!(g.title))).font(style::mono(11.5)).strong());
                ui.label(RichText::new(t!(txt)).font(style::mono(11.0)).color(c));
            });
            a.label(RichText::new(t!(g.action)).font(style::prop(10.5)).color(p.ink2));
        }
        if v.vessel_failed {
            a.label(
                RichText::new(tf!("VESSEL FAILED: debris {:3.0} % of the core in the pedestal, concrete eroded {:4.2} m", v.debris * 100.0, v.mcci))
                    .font(style::mono(11.5))
                    .color(style::EMERG),
            );
        }
        widgets::header(b, &p, &t!("PORTABLE EQUIPMENT (emergency equipment yard, high ground)"));
        for (k, tg) in [
            (PortableKind::FireEngine, PortTarget::RpvInjection),
            (PortableKind::FireEngine, PortTarget::DwSpray),
            (PortableKind::FireEngine, PortTarget::PoolMakeup),
            (PortableKind::PowerTruckSmall, PortTarget::Bus1e),
            (PortableKind::PowerTruckLarge, PortTarget::Bus1e),
        ] {
            b.horizontal(|ui| {
                if ui.button(tf!("send {} to {}", t!(k.label()), t!(tg.label()))).clicked() {
                    st.smr(SmrCommand::Deploy(k, tg));
                }
            });
        }
        for x in &s.portable {
            let state = match x.state {
                PortState::EnRoute(at) => tf!("en route, {:.0} min", ((at - s.t) / 60.0).max(0.0)),
                PortState::Connecting(at) => tf!("connecting, {:.0} min", ((at - s.t) / 60.0).max(0.0)),
                PortState::Connected => tf!("CONNECTED {:4.1} kg/s", x.flow),
            };
            b.label(RichText::new(tf!("{} -> {}: {}  (from {})", t!(x.kind.label()), t!(x.target.label()), state, t!(&x.from))).font(style::mono(10.5)));
        }
        widgets::header(b, &p, &t!("RELEASE"));
        b.label(
            RichText::new(tf!(
                "iodine-131 eq released {:9.2e} Bq   boundary dose {:7.3} mSv ({:7.3} mSv/h)   INES estimate {}",
                v.release_i,
                v.dose_msv,
                v.dose_rate,
                v.ines
            ))
            .font(style::mono(10.5)),
        );
    });
    trend(
        ui,
        s,
        st,
        &[
            pc("t_cet", "CET C", Series(0)),
            pc("level_fz", "fuel zone m", Series(1)),
            pc("alt_inj", "alt injection kg/s", Series(2)),
            pc("core_damage", "core damage %", Series(3)),
        ],
        &StripOpts { height: 160.0, ..Default::default() },
    );
}
