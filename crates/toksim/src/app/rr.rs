//! SRR-1 research reactor displays: the reactor and pool board (rods, nuclear
//! instruments, pulse panel, pool cooling mimic) and the experiments board
//! (beam ports, irradiation positions, the isotope link).
use eframe::egui::{self, Align2, Color32, RichText, Sense, Stroke, Ui, Vec2};
use toksim_core::rr::{RR_CHANNELS, ResearchReactor, Rod, RrCommand, RrMode};
use toksim_core::site::isotopes::Product;
use toksim_core::site::{Site, SiteCommand};

use super::chart::{self, PenKind, Src, StripOpts, pen_ch};
use super::mimic::Canvas;
use super::sbr::run_color;
use super::style;
use super::widgets::{self, Lvl, grade, state_tag};
use super::{Disp, St};
use crate::i18n::{t, tf};

fn rr(st: &mut St, c: RrCommand) {
    st.site(SiteCommand::Rr(c));
}

fn btn(ui: &mut Ui, txt: &str, danger: bool) -> bool {
    let mut b = egui::Button::new(RichText::new(t!(txt)).font(style::prop(11.5)));
    if danger {
        b = b.stroke(Stroke::new(1.5, style::EMERG));
    }
    ui.add(b).clicked()
}

fn ch(name: &str) -> usize {
    RR_CHANNELS.iter().position(|c| c.0 == name).unwrap_or(0)
}

/// Key parameters panel.
pub fn key_params(s: &Site) -> Vec<(String, String, &'static str, Lvl)> {
    let r = &s.rr;
    let v = &r.v;
    vec![
        (t!("REACTOR"), String::new(), "", Lvl::Normal),
        (t!("Mode"), t!(r.mode.label()), "", Lvl::Normal),
        (t!("State"), t!(if r.scrammed { "SCRAMMED" } else { "OPERABLE" }), "", if r.scrammed { Lvl::Med } else { Lvl::Normal }),
        (t!("Power"), format!("{:.1}", v.power_kw), "kW", grade(v.power_kw, 2100.0, 2200.0, false)),
        (
            t!("Period"),
            if v.period == 0.0 { "∞".into() } else { format!("{:.1}", v.period) },
            "s",
            if v.period > 0.0 { grade(-v.period, -10.0, -3.0, false) } else { Lvl::Normal },
        ),
        (t!("Reactivity"), format!("{:+.3}", v.rho), "$", Lvl::Normal),
        (t!("Fuel temperature"), format!("{:.0}", v.t_fuel), "C", grade(v.t_fuel, 500.0, 600.0, false)),
        (t!("POOL"), String::new(), "", Lvl::Normal),
        (t!("Pool level"), format!("{:.2}", v.level), "m", grade(v.level, 6.6, 6.0, true)),
        (t!("Pool temperature"), format!("{:.1}", v.t_pool), "C", grade(v.t_pool, 40.0, 50.0, false)),
        (t!("Bridge dose rate"), format!("{:.0}", v.pool_dose), "uSv/h", grade(v.pool_dose, 100.0, 250.0, false)),
        (t!("Pool activity"), format!("{:.0}", v.pool_activity), "Bq/L", grade(v.pool_activity, 100.0, 500.0, false)),
        (t!("Ar-41 to stack"), format!("{:.2e}", v.ar41), "Bq/s", Lvl::Normal),
        (t!("EXPERIMENTS"), String::new(), "", Lvl::Normal),
        (t!("Beam shutters open"), format!("{}", v.shutters_open), "", if v.beam_area_unsafe { Lvl::Emerg } else { Lvl::Normal }),
        (t!("Last pulse"), format!("{:.0}", r.last_pulse.peak_mw), "MW", Lvl::Normal),
        (t!("Energy produced"), format!("{:.2}", r.mwh), "MWh", Lvl::Normal),
    ]
}

/// Log-scale power meter, 1 mW to 10 GW (wide range channel).
fn log_meter(ui: &mut Ui, st: &St, kw: f64, w: f32) {
    let p = st.pal;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::hover());
    let pt = ui.painter_at(rect);
    pt.rect_filled(rect, 0.0, p.surface);
    pt.rect_stroke(rect, 0.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    let lo = -6.0; // 1 mW
    let hi = 7.0; // 10 GW
    let x_of = |d: f64| rect.left() + 8.0 + ((d - lo) / (hi - lo)) as f32 * (rect.width() - 16.0);
    for d in (lo as i32)..=(hi as i32) {
        let x = x_of(f64::from(d));
        pt.line_segment([egui::pos2(x, rect.top() + 26.0), egui::pos2(x, rect.bottom() - 4.0)], Stroke::new(1.0, p.axis));
        if d % 3 == 0 {
            let lab = match d {
                -6 => "1 mW",
                -3 => "1 W",
                0 => "1 kW",
                3 => "1 MW",
                6 => "1 GW",
                _ => "",
            };
            pt.text(egui::pos2(x, rect.bottom() - 2.0), Align2::CENTER_BOTTOM, t!(lab), style::mono(9.0), p.ink2);
        }
    }
    let d = kw.max(1e-9).log10();
    let x = x_of(d.clamp(lo, hi));
    let c = if kw > 2200.0 { style::HIGH } else { p.series[0] };
    pt.rect_filled(egui::Rect::from_min_max(egui::pos2(rect.left() + 8.0, rect.top() + 8.0), egui::pos2(x, rect.top() + 22.0)), 0.0, c);
    pt.text(rect.right_top() + Vec2::new(-6.0, 4.0), Align2::RIGHT_TOP, widgets::fmt(kw * 1e3) + " W", style::mono(13.0), p.ink);
}

/// A vertical rod position indicator with drive buttons.
fn rod_column(ui: &mut Ui, st: &mut St, r: &ResearchReactor, rod: Rod) {
    let p = st.pal;
    let i = Rod::ALL.iter().position(|x| *x == rod).unwrap_or(0);
    let pos = r.rods[i];
    ui.vertical(|ui| {
        ui.label(RichText::new(t!(rod.label())).font(style::prop(10.5)).strong());
        let (rect, _) = ui.allocate_exact_size(Vec2::new(46.0, 150.0), Sense::hover());
        let pt = ui.painter_at(rect);
        pt.rect_filled(rect, 0.0, p.surface);
        pt.rect_stroke(rect, 0.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
        let h = rect.height() * pos as f32;
        // rod withdrawn = bar from the bottom; Japanese convention: red when withdrawn (energised magnet)
        pt.rect_filled(
            egui::Rect::from_min_max(egui::pos2(rect.left() + 10.0, rect.bottom() - h), egui::pos2(rect.right() - 10.0, rect.bottom())),
            0.0,
            run_color(pos > 0.01),
        );
        pt.text(rect.center_top() + Vec2::new(0.0, 3.0), Align2::CENTER_TOP, tf!("{:.0}%", pos * 100.0), style::mono(11.0), p.ink);
        ui.label(RichText::new(tf!("worth ${:.1}", rod.worth())).font(style::mono(9.5)).color(p.ink2));
        if rod == Rod::Transient {
            ui.label(RichText::new(t!("pneumatic")).font(style::prop(9.5)).color(p.ink2));
        } else {
            ui.horizontal(|ui| {
                if ui.small_button("▲").on_hover_text(t!("withdraw 2 %")).clicked() {
                    rr(st, RrCommand::RodStep(rod, 0.02));
                }
                if ui.small_button("▼").on_hover_text(t!("insert 2 %")).clicked() {
                    rr(st, RrCommand::RodStep(rod, -0.02));
                }
            });
        }
    });
}

fn trend(ui: &mut Ui, r: &ResearchReactor, st: &St, pens: &[chart::Pen], o: &StripOpts) {
    let Some(tr) = r.trend.as_ref() else { return };
    let clock = |t: f64| format!("{t:.0} s");
    chart::strip_src(ui, &st.pal, &Src { tr, t: r.t, clock: &clock }, pens, st.window, o);
}

// ================================================================= reactor and pool
/// Reactor and pool board.
pub fn overview(ui: &mut Ui, s: &Site, st: &mut St) {
    let r = &s.rr;
    let v = &r.v;
    let p = st.pal;
    ui.horizontal(|ui| {
        ui.label(RichText::new(t!("MODE")).font(style::prop(10.5)).color(p.ink2));
        for m in RrMode::ALL {
            if ui.selectable_label(r.mode == m, RichText::new(t!(m.label())).font(style::prop(11.5))).clicked() && r.mode != m {
                rr(st, RrCommand::Mode(m));
            }
        }
        ui.separator();
        if btn(ui, "SCRAM", true) {
            rr(st, RrCommand::Scram);
        }
        if btn(ui, "SCRAM RESET", false) {
            rr(st, RrCommand::ScramReset);
        }
        ui.separator();
        state_tag(ui, &p, &t!(if r.scrammed { "SCRAMMED" } else { "OPERABLE" }), if r.scrammed { Lvl::Med } else { Lvl::Normal }, 100.0);
        if r.scrammed && !r.scram_why.is_empty() {
            ui.label(RichText::new(t!(&r.scram_why)).font(style::mono(11.0)).color(style::HIGH));
        }
        if !r.powered {
            state_tag(ui, &p, &t!("NO SUPPLY"), Lvl::Emerg, 90.0);
        }
    });
    ui.add_space(4.0);
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        // ---- left: nuclear instruments and rods
        widgets::header(a, &p, &t!("NUCLEAR INSTRUMENTATION"));
        log_meter(a, st, v.power_kw, a.available_width().min(520.0));
        egui::Grid::new("rr_ni").num_columns(4).show(a, |ui| {
            ui.label(t!("linear power"));
            ui.label(RichText::new(tf!("{:.1} kW", v.power_kw)).font(style::mono(13.0)).strong());
            ui.label(t!("period"));
            let per = if v.period == 0.0 { "∞".to_string() } else { format!("{:.1} s", v.period) };
            ui.label(RichText::new(per).font(style::mono(13.0)).color(if v.period > 0.0 && v.period < 10.0 { style::HIGH } else { p.ink }));
            ui.end_row();
            ui.label(t!("reactivity"));
            ui.label(RichText::new(tf!("{:+.3} $", v.rho)).font(style::mono(13.0)));
            ui.label(t!("fuel temperature"));
            ui.label(RichText::new(tf!("{:.0} C", v.t_fuel)).font(style::mono(13.0)));
            ui.end_row();
        });
        widgets::header(a, &p, &t!("CONTROL RODS"));
        a.horizontal(|ui| {
            for rod in Rod::ALL {
                rod_column(ui, st, r, rod);
                ui.add_space(6.0);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(t!("AUTOMATIC CONTROL")).font(style::prop(10.5)).strong());
                let mut auto = r.auto;
                if ui.checkbox(&mut auto, t!("regulating rod on auto")).changed() {
                    rr(st, RrCommand::Auto(auto));
                }
                ui.label(t!("power demand [kW]"));
                ui.add(egui::DragValue::new(&mut st.rr_demand).range(0.0..=2000.0).speed(10.0));
                if ui.button(t!("SET DEMAND")).clicked() {
                    let d = st.rr_demand;
                    rr(st, RrCommand::Demand(d));
                }
                ui.label(RichText::new(tf!("demand now {:.0} kW", r.demand_kw)).font(style::mono(10.5)).color(p.ink2));
            });
        });
        widgets::header(a, &p, &t!("PULSE"));
        a.horizontal(|ui| {
            ui.label(t!("preset"));
            let mut pre = r.pulse_preset;
            if ui.add(egui::Slider::new(&mut pre, 0.5..=3.2).step_by(0.05).suffix(" $")).changed() {
                rr(st, RrCommand::PulsePreset(pre));
            }
            let ok = r.mode == RrMode::Pulse && !r.scrammed && v.power_kw < 1.0;
            if ui.add_enabled(ok, egui::Button::new(RichText::new(t!("FIRE")).strong()).stroke(Stroke::new(1.5, style::HIGH))).clicked() {
                rr(st, RrCommand::Fire);
            }
        });
        let lp = &r.last_pulse;
        if r.pulses > 0 {
            a.label(
                RichText::new(tf!(
                    "pulse {}: ${:.2}  peak {:.0} MW  FWHM {:.1} ms  {:.1} MJ  peak fuel {:.0} C",
                    r.pulses,
                    lp.dollars,
                    lp.peak_mw,
                    lp.fwhm_ms,
                    lp.energy_mj,
                    lp.peak_fuel
                ))
                .font(style::mono(11.0)),
            );
        } else {
            a.label(RichText::new(t!("no pulse fired this session")).color(p.ink2));
        }
        trend(a, r, st, &[pen_ch(ch("power"), "power kW", PenKind::Series(0))], &StripOpts { title: "power", unit: "kW", height: 120.0, ..Default::default() });
        trend(
            a,
            r,
            st,
            &[pen_ch(ch("t_fuel"), "fuel", PenKind::Series(1)), pen_ch(ch("t_pool"), "pool", PenKind::Series(2))],
            &StripOpts { title: "temperatures", unit: "C", height: 110.0, ..Default::default() },
        );
        // ---- right: pool and cooling mimic
        widgets::header(b, &p, &t!("POOL AND COOLING"));
        pool_mimic(b, s, st);
    });
}

fn pool_mimic(ui: &mut Ui, s: &Site, st: &mut St) {
    let r = &s.rr;
    let v = &r.v;
    let p = st.pal;
    let c = Canvas::with_height(ui, &p, Vec2::new(ui.available_width(), 470.0), 470.0);
    // pool
    let water = Color32::from_rgb(0x3A, 0x7F, 0xC8);
    let (x0, x1, top, bottom) = (40.0, 260.0, 40.0, 430.0);
    let lvl = top + (7.4 - v.level as f32).max(0.0) / 7.4 * (bottom - top);
    c.painter.rect_filled(egui::Rect::from_min_max(c.at(x0, lvl), c.at(x1, bottom)), 0.0, water.gamma_multiply(0.35));
    c.painter.rect_stroke(egui::Rect::from_min_max(c.at(x0, top), c.at(x1, bottom)), 0.0, Stroke::new(2.0, p.equip), egui::StrokeKind::Inside);
    c.text(x0, top - 16.0, &tf!("POOL  level {:.2} m above core  {:.1} C", v.level, v.t_pool), 10.0, p.ink, Align2::LEFT_TOP);
    // core with the Cherenkov glow
    let glow = (v.power_kw / 2000.0).clamp(0.0, 1.0) as f32;
    let core = egui::Rect::from_min_max(c.at(120.0, 370.0), c.at(180.0, 425.0));
    c.painter.rect_filled(core.expand(6.0 * glow * c.s()), 6.0, Color32::from_rgba_unmultiplied(0x60, 0xA8, 0xFF, (200.0 * glow) as u8));
    c.painter.rect_filled(core, 0.0, p.equip_off);
    c.painter.rect_stroke(core, 0.0, Stroke::new(1.5, p.equip), egui::StrokeKind::Inside);
    c.text(150.0, 397.0, &t!("CORE"), 9.0, p.ink, Align2::CENTER_CENTER);
    // rods hanging from the bridge
    for (k, rod) in Rod::ALL.iter().enumerate() {
        let x = 126.0 + k as f32 * 16.0;
        let out = r.rods[k] as f32;
        let tip = 425.0 - 55.0 * (1.0 - out) - 55.0 * out - 40.0 * out;
        c.painter.line_segment([c.at(x, top - 4.0), c.at(x, tip)], Stroke::new(3.0, run_color(out > 0.01)));
        c.text(x, top - 8.0, &rod.label()[..1], 8.0, p.ink2, Align2::CENTER_BOTTOM);
    }
    // primary loop: pool outlet -> pump -> heat exchanger -> pool inlet
    let on = v.pump;
    c.pipe(&[(x1, 300.0), (320.0, 300.0), (320.0, 200.0)], on);
    c.pipe(&[(320.0, 160.0), (320.0, 110.0), (x1, 110.0)], on);
    c.painter.circle_filled(c.at(320.0, 180.0), 12.0 * c.s(), run_color(on));
    c.text(340.0, 180.0, &t!("PRIMARY PUMP"), 9.0, p.ink, Align2::LEFT_CENTER);
    let hx = egui::Rect::from_min_max(c.at(380.0, 90.0), c.at(440.0, 150.0));
    c.painter.rect_stroke(hx, 0.0, Stroke::new(1.5, p.equip), egui::StrokeKind::Inside);
    c.text(410.0, 120.0, &tf!("HX {:.0} kW", v.q_hx), 9.0, p.ink, Align2::CENTER_CENTER);
    c.pipe(&[(440.0, 100.0), (490.0, 100.0)], on);
    c.pipe(&[(440.0, 140.0), (490.0, 140.0)], on);
    c.text(492.0, 120.0, &tf!("site CW {:.1} C", r.cw_temp), 9.0, p.ink2, Align2::LEFT_CENTER);
    c.pipe(&[(320.0, 110.0), (380.0, 110.0)], on);
    // N-16 diffuser and makeup
    let d = v.diffuser;
    c.painter.circle_filled(c.at(200.0, 330.0), 8.0 * c.s(), run_color(d));
    c.text(212.0, 330.0, &t!("N-16 diffuser"), 9.0, p.ink, Align2::LEFT_CENTER);
    c.painter.circle_filled(c.at(60.0, 20.0), 8.0 * c.s(), run_color(r.makeup));
    c.text(72.0, 20.0, &t!("makeup"), 9.0, p.ink, Align2::LEFT_CENTER);
    c.text(
        x0,
        bottom + 8.0,
        &tf!("bridge {:.0} uSv/h   pool water {:.0} Bq/L   stack Ar-41 {:.1e} Bq/s", v.pool_dose, v.pool_activity, v.ar41),
        9.5,
        p.ink2,
        Align2::LEFT_TOP,
    );
    c.finish(st);
    ui.horizontal_wrapped(|ui| {
        for (lab, on, cmd) in [
            ("PRIMARY PUMP", r.pump, RrCommand::Pump(!r.pump)),
            ("N-16 DIFFUSER", r.diffuser, RrCommand::Diffuser(!r.diffuser)),
            ("POOL MAKEUP", r.makeup, RrCommand::Makeup(!r.makeup)),
        ] {
            ui.label(RichText::new(t!(lab)).font(style::prop(10.5)));
            let txt = if on { t!("STOP") } else { t!("START") };
            if ui.button(t!(txt)).clicked() {
                rr(st, cmd);
            }
            ui.separator();
        }
    });
    trend(ui, r, st, &[pen_ch(ch("level"), "level", PenKind::Series(3))], &StripOpts { title: "pool level", unit: "m", height: 90.0, ..Default::default() });
}

// ================================================================= experiments
/// Beam ports and irradiation positions.
pub fn experiments(ui: &mut Ui, s: &Site, st: &mut St) {
    let r = &s.rr;
    let p = st.pal;
    widgets::header(ui, &p, &t!("BEAM PORTS"));
    egui::Grid::new("rr_ports").num_columns(7).striped(true).show(ui, |ui| {
        for h in ["port", "instrument", "area", "shutter", "flux [n/cm2 s]", "runs", ""] {
            ui.label(RichText::new(t!(h)).font(style::prop(10.5)).color(p.ink2));
        }
        ui.end_row();
        for (i, bp) in r.ports.iter().enumerate() {
            ui.label(RichText::new(&bp.tag).font(style::mono(11.5)));
            ui.label(t!(&bp.instrument));
            let mut clear = bp.area_clear;
            if ui.checkbox(&mut clear, t!("searched and clear")).changed() {
                rr(st, RrCommand::AreaClear(i, clear));
            }
            state_tag(
                ui,
                &p,
                &t!(if bp.open { "OPEN" } else { "CLOSED" }),
                if bp.open && !bp.area_clear {
                    Lvl::Emerg
                } else if bp.open {
                    Lvl::Med
                } else {
                    Lvl::Normal
                },
                70.0,
            );
            ui.label(RichText::new(tf!("{:.2e}", bp.flux)).font(style::mono(11.0)));
            ui.label(tf!("{}", bp.runs));
            if ui.button(if bp.open { t!("CLOSE") } else { t!("OPEN") }).clicked() {
                rr(st, RrCommand::Shutter(i, !bp.open));
            }
            ui.end_row();
        }
    });
    ui.add_space(6.0);
    widgets::header(ui, &p, &t!("IRRADIATION POSITIONS"));
    ui.horizontal(|ui| {
        ui.label(t!("target to load"));
        let prods = [Product::I131, Product::Sm153];
        egui::ComboBox::from_id_salt("rr_prod").selected_text(prods[st.rr_product.min(1)].label()).show_ui(ui, |ui| {
            for (k, pr) in prods.iter().enumerate() {
                ui.selectable_value(&mut st.rr_product, k, t!(pr.label()));
            }
        });
    });
    egui::Grid::new("rr_pos").num_columns(6).striped(true).show(ui, |ui| {
        for h in ["position", "relative flux", "content", "activity [GBq]", "in since", ""] {
            ui.label(RichText::new(t!(h)).font(style::prop(10.5)).color(p.ink2));
        }
        ui.end_row();
        for (i, x) in r.positions.iter().enumerate() {
            ui.label(RichText::new(t!(&x.tag)).font(style::mono(11.0)));
            ui.label(tf!("{:.2}", x.flux_rel));
            ui.label(x.product.map_or_else(|| t!("empty"), |pr| pr.label().to_string()));
            ui.label(RichText::new(tf!("{:.1}", x.gbq)).font(style::mono(11.0)));
            ui.label(if x.product.is_some() { format!("{:.0} min", (r.t - x.since) / 60.0) } else { String::new() });
            ui.horizontal(|ui| {
                if x.product.is_some() {
                    if ui.button(t!("UNLOAD")).clicked() {
                        rr(st, RrCommand::Unload(i));
                    }
                } else if ui.button(t!("LOAD")).clicked() {
                    let pr = if i == 3 { Product::Mo99 } else { [Product::I131, Product::Sm153][st.rr_product.min(1)] };
                    rr(st, RrCommand::Load(i, pr));
                }
            });
            ui.end_row();
        }
    });
    ui.label(RichText::new(tf!("activation analysis samples counted: {}", r.naa_samples)).color(p.ink2));
    ui.label(RichText::new(t!("Unloaded isotope targets go to the isotope laboratory (SITE UTILITIES / ISOTOPES) for processing and dispatch.")).color(p.ink2));
    if ui.link(t!("open the isotope laboratory")).clicked() {
        st.goto(Disp::UtilIsotopes);
    }
    ui.add_space(6.0);
    widgets::header(ui, &p, &t!("PULSE LOG"));
    let clock = |t: f64| s.tok.plant_clock(t);
    for l in r.log.entries.iter().rev().filter(|l| l.source == "PULSE").take(12) {
        ui.label(RichText::new(tf!("{}  {}", clock(l.t), crate::i18n::tr(&l.text))).font(style::mono(11.0)));
    }
}
