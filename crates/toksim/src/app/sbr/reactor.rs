//! Reactor display: mode switch, control rods (RWM, rod blocks), neutron
//! monitoring, the power-flow map and the thermal limits.
use eframe::egui::{self, Align2, Color32, RichText, Sense, Stroke, Ui, Vec2};
use toksim_core::smr::{ModeSwitch, N_GROUPS, NOTCH_MAX, Smr, SmrCommand};

use super::super::St;
use super::super::chart::{PenKind::Series, StripOpts};
use super::super::style;
use super::super::widgets::{self, Lvl, grade};
use super::{btn, cols2, pc, trend};
use crate::i18n::{t, tf};

/// Reactor display.
pub fn reactor(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    ui.horizontal(|ui| {
        ui.label(RichText::new(t!("MODE SWITCH")).font(style::mono(11.5)).strong());
        for m in ModeSwitch::ALL {
            if ui.selectable_label(s.mode == m, t!(m.label())).clicked() && s.mode != m {
                st.smr(SmrCommand::Mode(m));
            }
        }
        ui.separator();
        if btn(ui, "MANUAL SCRAM", true) {
            st.smr(SmrCommand::ManualScram);
        }
        if btn(ui, "SCRAM RESET", false) {
            st.smr(SmrCommand::ScramReset);
        }
        if btn(ui, "ARI", true) {
            st.smr(SmrCommand::Ari);
        }
        ui.separator();
        ui.label(RichText::new(t!("SLC")).font(style::mono(11.5)).strong());
        for i in 0..2 {
            let on = s.eccs.slc[i];
            if ui.selectable_label(on, tf!("pump {}", ["A", "B"][i])).clicked() {
                st.smr(SmrCommand::Slc(i, !on));
            }
        }
        ui.label(RichText::new(tf!("boron {:4.0} ppm  tank {:3.0} %", v.boron, v.slc_tank * 100.0)).font(style::mono(11.0)));
    });
    cols2(ui, |a, b| {
        rods(a, s, st);
        a.add_space(6.0);
        nms(a, s, st);
        power_flow_map(b, s, st);
        widgets::header(b, &p, &t!("THERMAL LIMITS"));
        let rows = vec![
            (t!("MCPR"), format!("{:5.2}", v.mcpr.min(9.99)), "", grade(v.mflcpr, 0.95, 1.0, false)),
            (t!("MFLCPR (OLMCPR 1.30)"), format!("{:5.3}", v.mflcpr), "", grade(v.mflcpr, 0.95, 1.0, false)),
            (t!("LHGR"), format!("{:5.1}", v.lhgr), "kW/m", grade(v.mflpd, 0.95, 1.0, false)),
            (t!("MFLPD (44 kW/m)"), format!("{:5.3}", v.mflpd), "", grade(v.mflpd, 0.95, 1.0, false)),
            (t!("MAPRAT"), format!("{:5.3}", v.maprat), "", grade(v.maprat, 0.95, 1.0, false)),
            (t!("core average void"), format!("{:5.1}", v.void_frac * 100.0), "%", Lvl::Normal),
            (t!("xenon / samarium (rel.)"), format!("{:4.2} / {:4.2}", v.xenon, v.samarium), "", Lvl::Normal),
            (t!("reactivity"), format!("{:+7.1}", v.rho), "pcm", Lvl::Normal),
            (t!("fuel / clad"), format!("{:4.0} / {:4.0}", v.t_fuel, v.t_clad), "C", grade(v.t_clad, 400.0, 1200.0, false)),
        ];
        widgets::kv_table(b, &p, "sbr_limits", &rows);
    });
    trend(
        ui,
        s,
        st,
        &[pc("aprm", "APRM %", Series(0)), pc("flow", "core flow %", Series(1)), pc("lprm_osc", "LPRM osc %pp", Series(2)), pc("mflcpr", "MFLCPR", Series(3))],
        &StripOpts { height: 160.0, ..Default::default() },
    );
}

fn rods(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    widgets::header(ui, &p, &t!("CONTROL RODS (notch 00 = in, 48 = out)"));
    let w = ui.available_width().min(520.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 120.0), Sense::click());
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 0.0, p.surface);
    let bw = w / N_GROUPS as f32;
    for g in 0..N_GROUPS {
        let x0 = r.left() + g as f32 * bw;
        let frac = (v.rods[g] / NOTCH_MAX) as f32;
        let bar = egui::Rect::from_min_max(egui::pos2(x0 + 4.0, r.top() + 14.0 + (1.0 - frac) * 80.0), egui::pos2(x0 + bw - 4.0, r.top() + 94.0));
        let full_in = v.rods[g] <= 0.0;
        painter.rect_filled(bar, 0.0, if full_in { super::run_color(false) } else { style::HIGH.gamma_multiply(0.8) });
        painter.rect_stroke(
            egui::Rect::from_min_max(egui::pos2(x0 + 4.0, r.top() + 14.0), egui::pos2(x0 + bw - 4.0, r.top() + 94.0)),
            0.0,
            Stroke::new(1.0, p.border),
            egui::StrokeKind::Inside,
        );
        painter.text(egui::pos2(x0 + bw / 2.0, r.top() + 2.0), Align2::CENTER_TOP, tf!("{:02.0}", v.rods[g]), style::mono(9.5), p.ink);
        painter.text(
            egui::pos2(x0 + bw / 2.0, r.bottom() - 2.0),
            Align2::CENTER_BOTTOM,
            tf!("G{}", g + 1),
            style::mono(9.5),
            if g == v.rod_sel { p.select } else { p.ink2 },
        );
        if g == v.rod_sel {
            painter.rect_stroke(
                egui::Rect::from_min_max(egui::pos2(x0 + 1.0, r.top()), egui::pos2(x0 + bw - 1.0, r.bottom())),
                0.0,
                Stroke::new(2.0, p.select),
                egui::StrokeKind::Inside,
            );
        }
    }
    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let g = (((pos.x - r.left()) / bw) as usize).min(N_GROUPS - 1);
        st.smr(SmrCommand::RodSelect(g));
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(tf!("selected G{}", v.rod_sel + 1)).font(style::mono(11.5)).strong());
        if btn(ui, "WITHDRAW 1 NOTCH", false) {
            st.smr(SmrCommand::RodWithdraw);
        }
        if btn(ui, "INSERT 1 NOTCH", false) {
            st.smr(SmrCommand::RodInsert);
        }
        if btn(ui, "DRIVE IN", true) {
            st.smr(SmrCommand::RodDriveIn(v.rod_sel));
        }
    });
    ui.horizontal(|ui| {
        let rwm = if v.rwm_active { tf!("RWM ACTIVE, insert errors {}", v.rwm_errors) } else { t!("RWM not active (power above 10 %)") };
        ui.label(RichText::new(rwm).font(style::mono(10.5)));
        let mut bypass = s.rods.rwm_bypass;
        if ui.checkbox(&mut bypass, t!("RWM bypass")).changed() {
            st.smr(SmrCommand::RwmBypass(bypass));
        }
        ui.label(RichText::new(tf!("SDV {:3.0} %", v.sdv * 100.0)).font(style::mono(10.5)).color(if v.sdv > 0.3 { style::HIGH } else { p.ink2 }));
        if v.ari {
            ui.label(RichText::new(t!("ARI ACTUATED")).font(style::mono(10.5)).color(style::EMERG));
        }
    });
    if v.rod_blocks.is_empty() {
        ui.label(RichText::new(t!("no rod blocks")).font(style::mono(10.5)).color(p.ink2));
    } else {
        for b in &v.rod_blocks {
            ui.label(RichText::new(tf!("ROD BLOCK: {}", t!(b))).font(style::mono(10.5)).color(style::MED));
        }
    }
}

fn nms(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    widgets::header(ui, &p, &t!("NEUTRON MONITORING"));
    ui.horizontal(|ui| {
        ui.label(RichText::new(tf!("SRM {:9.1} cps   period rate {:+5.2} dpm", v.srm, v.sur)).font(style::mono(11.5)));
        let ins = s.nms.srm_inserted;
        if ui.selectable_label(ins, t!(if ins { "SRM INSERTED" } else { "SRM RETRACTED" })).clicked() {
            st.smr(SmrCommand::SrmInsert(!ins));
        }
    });
    if s.mode == ModeSwitch::Run {
        ui.label(RichText::new(t!("IRM: bypassed in RUN (detectors withdrawn)")).font(style::mono(11.0)).color(p.ink2));
    }
    for ch in 0..2 {
        if s.mode == ModeSwitch::Run {
            break;
        }
        ui.horizontal(|ui| {
            let r = v.irm[ch];
            let lvl = if r > 120.0 {
                Lvl::Emerg
            } else if !(5.0..=108.0).contains(&r) {
                Lvl::Med
            } else {
                Lvl::Normal
            };
            ui.label(
                RichText::new(tf!("IRM {} range {:2}  {:6.1} /125", ["A", "B"][ch], v.irm_range[ch], r))
                    .font(style::mono(11.5))
                    .color(lvl.color().unwrap_or(p.ink)),
            );
            if ui.small_button(t!("range down")).clicked() && v.irm_range[ch] > 1 {
                st.smr(SmrCommand::IrmRange(ch, v.irm_range[ch] - 1));
            }
            if ui.small_button(t!("range up")).clicked() && v.irm_range[ch] < 10 {
                st.smr(SmrCommand::IrmRange(ch, v.irm_range[ch] + 1));
            }
        });
    }
    let sp = if s.mode == ModeSwitch::Run {
        tf!("scram {:5.1} %, rod block {:5.1} % (flow biased)", v.aprm_scram, v.aprm_block)
    } else {
        t!("set-down scram 15 %, rod block 12 %")
    };
    ui.label(RichText::new(tf!("APRM {:6.2} %   {}", v.aprm, sp)).font(style::mono(11.5)).strong());
    // LPRM strings
    ui.horizontal(|ui| {
        for string in 0..4 {
            ui.vertical(|ui| {
                ui.label(RichText::new(tf!("string {}", string + 1)).font(style::mono(9.5)).color(p.ink2));
                for level in (0..4).rev() {
                    let x = v.lprm[string][level];
                    ui.label(RichText::new(tf!("{}{:5.0}", ["A", "B", "C", "D"][level], x)).font(style::mono(10.0)).color(if x < 3.0 && v.aprm > 20.0 {
                        style::MED
                    } else {
                        p.ink
                    }));
                }
            });
        }
        ui.vertical(|ui| {
            let lvl = if v.oprm_count >= 7 {
                Lvl::High
            } else if v.oprm_armed {
                Lvl::Med
            } else {
                Lvl::Normal
            };
            ui.label(RichText::new(t!("OPRM")).font(style::mono(11.0)).strong());
            ui.label(RichText::new(t!(if v.oprm_armed { "ARMED" } else { "not armed" })).font(style::mono(10.5)).color(lvl.color().unwrap_or(p.ink)));
            ui.label(RichText::new(tf!("count {:2}/10", v.oprm_count)).font(style::mono(10.5)));
            ui.label(RichText::new(tf!("amp {:4.2}/1.15", v.oprm_amp)).font(style::mono(10.5)));
            ui.label(RichText::new(tf!("osc {:4.1} %pp", v.osc_pp)).font(style::mono(10.5)));
            let mut byp = s.oprm.bypassed;
            if ui.checkbox(&mut byp, t!("bypass")).changed() {
                st.smr(SmrCommand::OprmBypass(byp));
            }
        });
    });
}

/// The power-flow map: rod lines, natural circulation, the APRM lines and
/// the exclusion region, with the operating point.
fn power_flow_map(ui: &mut Ui, s: &Smr, st: &mut St) {
    let p = st.pal;
    let v = &s.v;
    widgets::header(ui, &p, &t!("POWER-FLOW MAP"));
    let w = ui.available_width().min(520.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 260.0), Sense::hover());
    let painter = ui.painter_at(r);
    let plot = egui::Rect::from_min_max(r.min + Vec2::new(36.0, 8.0), r.max - Vec2::new(8.0, 24.0));
    painter.rect_filled(plot, 0.0, p.surface);
    let xs = |w: f64| plot.left() + (w / 110.0) as f32 * plot.width();
    let ys = |pw: f64| plot.bottom() - (pw / 125.0) as f32 * plot.height();
    // exclusion region (P/W > 1.65 above 35 %) and buffer
    let region = |k: f64| -> Vec<egui::Pos2> {
        let mut pts = vec![egui::pos2(xs(35.0 / k), ys(35.0))];
        for i in 0..=20 {
            let wf = 35.0 / k + f64::from(i) * (100.0 / k - 35.0 / k) / 20.0;
            pts.push(egui::pos2(xs(wf), ys((wf * k).min(125.0))));
        }
        pts.push(egui::pos2(xs(0.0), ys(125.0)));
        pts.push(egui::pos2(xs(0.0), ys(35.0)));
        pts
    };
    painter.add(egui::Shape::convex_polygon(region(1.50), Color32::from_rgba_unmultiplied(0xF0, 0xA8, 0x20, 40), Stroke::NONE));
    painter.add(egui::Shape::convex_polygon(region(1.65), Color32::from_rgba_unmultiplied(0xE8, 0x2A, 0x22, 60), Stroke::NONE));
    painter.text(egui::pos2(xs(12.0), ys(80.0)), Align2::LEFT_CENTER, t!("EXCLUSION REGION"), style::mono(9.5), style::EMERG);
    // grid
    for k in (0..=100).step_by(20) {
        let x = xs(f64::from(k));
        painter.line_segment([egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())], Stroke::new(0.5, p.grid));
        painter.text(egui::pos2(x, plot.bottom() + 2.0), Align2::CENTER_TOP, k.to_string(), style::mono(9.0), p.ink2);
    }
    for k in (0..=120).step_by(20) {
        let y = ys(f64::from(k));
        painter.line_segment([egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)], Stroke::new(0.5, p.grid));
        painter.text(egui::pos2(plot.left() - 3.0, y), Align2::RIGHT_CENTER, k.to_string(), style::mono(9.0), p.ink2);
    }
    // rod lines P = RL * W^0.45 (through 100/100 for the 100 % line)
    for (rl, label) in [(1.0, "100 %"), (0.8, "80 %"), (0.6, "60 %")] {
        let pts: Vec<egui::Pos2> = (2..=50).map(|i| f64::from(i) * 0.02).map(|wf| egui::pos2(xs(wf * 100.0), ys(rl * wf.powf(0.45) * 100.0))).collect();
        painter.add(egui::Shape::line(pts, Stroke::new(1.0, p.axis)));
        painter.text(egui::pos2(xs(100.0), ys(rl * 100.0)), Align2::RIGHT_BOTTOM, tf!("{} rod line", label), style::mono(8.5), p.ink2);
    }
    // natural circulation and minimum pump speed
    let nc: Vec<egui::Pos2> = (1..=50).map(|i| f64::from(i) * 0.02).map(|q| egui::pos2(xs(40.0 * q.powf(0.33)), ys(q * 100.0))).collect();
    painter.add(egui::Shape::dashed_line(&nc, Stroke::new(1.0, p.ink2), 4.0, 3.0));
    painter.text(egui::pos2(xs(28.0), ys(20.0)), Align2::RIGHT_CENTER, t!("natural circulation"), style::mono(8.5), p.ink2);
    // APRM scram and rod block lines
    for (a, cap, c, label) in [(71.0, 120.0, style::EMERG, "APRM scram"), (58.0, 108.0, style::MED, "rod block")] {
        let pts: Vec<egui::Pos2> = (0..=22).map(|i| f64::from(i) * 5.0).map(|wf| egui::pos2(xs(wf), ys((0.66 * wf + a).min(cap)))).collect();
        painter.add(egui::Shape::line(pts, Stroke::new(1.2, c)));
        painter.text(egui::pos2(xs(2.0), ys(a + 2.0)), Align2::LEFT_BOTTOM, t!(label), style::mono(8.5), c);
    }
    // operating point
    let op = egui::pos2(xs(v.flow * 100.0), ys(v.aprm.min(124.0)));
    painter.circle_filled(op, 5.0, p.select);
    painter.circle_stroke(op, 7.0, Stroke::new(1.5, p.ink));
    painter.text(egui::pos2(plot.center().x, r.bottom()), Align2::CENTER_BOTTOM, t!("core flow [% rated]   vs   APRM [%]"), style::mono(9.5), p.ink2);
    let stab = if v.stability >= 1.0 {
        (t!("IN THE EXCLUSION REGION: insert rods or raise flow now"), style::EMERG)
    } else if v.stability >= 0.8 {
        (t!("buffer zone: stability margin small"), style::MED)
    } else {
        (t!("stable"), p.ink2)
    };
    ui.label(RichText::new(tf!("operating point {:4.0} % flow, {:5.1} % power: {}", v.flow * 100.0, v.aprm, stab.0)).font(style::mono(10.5)).color(stab.1));
}
