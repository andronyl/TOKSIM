//! Site services, environment and spallation source displays.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

pub fn services(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let sv = &s.u.svc;
    let w = &sv.weather;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tf!("ambient {:.1} C  RH {:.0} %  wet bulb {:.1} C  rain {:.0} mm/h", w.temp, w.humidity, w.wet_bulb(), w.rain))
                .font(style::mono(12.0)),
        );
        if s.u.events.heatwave {
            state_tag(ui, &p, "HEATWAVE", Lvl::Med, 100.0);
        }
        if s.u.events.storm > 0.0 {
            state_tag(ui, &p, "THUNDERSTORM", Lvl::Med, 120.0);
        }
    });
    ui.columns(3, |cols| {
        let [a, b, c] = cols else { return };
        widgets::header(a, &p, "COOLING TOWERS");
        egui::Grid::new("ct").num_columns(3).show(a, |ui| {
            for (i, cell) in sv.towers.iter().enumerate() {
                ui.label(RichText::new(&cell.tag).font(style::mono(11.5)));
                state_tag(
                    ui,
                    &p,
                    if cell.failed {
                        "FAILED"
                    } else if cell.fans {
                        "FANS ON"
                    } else {
                        "FANS OFF"
                    },
                    lvl_of(cell.failed, Lvl::High),
                    80.0,
                );
                if !cell.failed && ui.small_button(if cell.fans { "STOP" } else { "START" }).clicked() {
                    u(st, UtilCommand::TowerFans(i, !cell.fans));
                }
                ui.end_row();
            }
        });
        widgets::analog(a, &p, "Cold water", Some(sv.cw_temp), "C", (10.0, 45.0), (15.0, 26.0), (Some(28.0), Some(36.0)), false);
        widgets::analog(
            a,
            &p,
            "Heat load / capacity",
            Some(sv.heat_load / sv.capacity.max(1.0) * 100.0),
            "%",
            (0.0, 150.0),
            (30.0, 85.0),
            (Some(90.0), Some(100.0)),
            false,
        );
        widgets::analog(a, &p, "Basin level", Some(sv.basin * 100.0), "%", (0.0, 100.0), (60.0, 95.0), (Some(40.0), Some(30.0)), true);
        widgets::header(a, &p, "WATER TREATMENT");
        widgets::kv_table(
            a,
            &p,
            "wt",
            &[
                ("Conductivity".into(), format!("{:.0}", sv.conductivity), "uS/cm", grade(sv.conductivity, 2000.0, 3000.0, false)),
                ("Legionella".into(), format!("{:.0}", sv.legionella), "CFU/L", grade(sv.legionella, 100.0, 1000.0, false)),
                ("SBR-1 condenser".into(), format!("{:.0}", s.smr.cw_factor * 100.0), "%", grade(s.smr.cw_factor, 0.6, 0.2, true)),
            ],
        );
        a.horizontal(|ui| {
            let mut m = sv.makeup_on;
            if ui.checkbox(&mut m, t!("make-up")).changed() {
                u(st, UtilCommand::Makeup(m));
            }
            let mut bi = sv.biocide;
            if ui.checkbox(&mut bi, t!("biocide dosing")).changed() {
                u(st, UtilCommand::Biocide(bi));
            }
        });
        widgets::header(b, &p, "FIRE PROTECTION");
        widgets::kv_table(
            b,
            &p,
            "fire",
            &[
                ("Fire main".into(), format!("{:.1}", sv.fire_main_bar), "bar", grade(sv.fire_main_bar, 6.0, 3.0, true)),
                ("Fire water tank".into(), format!("{:.0}", sv.fire_tank * 100.0), "%", grade(sv.fire_tank, 0.5, 0.2, true)),
                ("Electric fire pump".into(), (if sv.fire_pump_elec { "RUNNING" } else { "standby" }).into(), "", Lvl::Normal),
                ("Diesel fire pump".into(), (if sv.fire_pump_diesel { "RUNNING" } else { "standby" }).into(), "", Lvl::Normal),
                (
                    "Site fire brigade".into(),
                    match sv.brigade {
                        BrigadeState::Station => "at station".into(),
                        BrigadeState::Responding => format!("responding, ETA {:.0} s", sv.brigade_timer),
                        BrigadeState::OnScene => format!("on scene: {}", sv.brigade_target),
                        BrigadeState::Returning => "returning".into(),
                    },
                    "",
                    lvl_of(sv.brigade != BrigadeState::Station, Lvl::Low),
                ),
            ],
        );
        if b.button(t!("TURN OUT FIRE BRIGADE")).clicked() {
            u(st, UtilCommand::CallBrigade);
        }
        for f in &sv.fires {
            b.label(
                RichText::new(tf!("{} {}  size {:.0} %", if f.out { "OUT " } else { "FIRE" }, t!(f.loc.label()), f.size * 100.0))
                    .font(style::mono(11.0))
                    .color(if f.out { p.ink2 } else { style::HIGH }),
            );
        }
        for z in s.tok.fire.zones.iter().filter(|z| z.state != toksim_core::plant::fire::FireState::None) {
            b.label(RichText::new(tf!("LSC {}  {}", t!(z.zone.label()), t!(z.state.label()))).font(style::mono(11.0)));
        }
        widgets::header(c, &p, "LOW AREAS / FLOODING");
        egui::Grid::new("fl").num_columns(4).show(c, |ui| {
            for f in &sv.floods {
                ui.label(RichText::new(t!(f.area.label())).font(style::prop(10.5)));
                ui.label(RichText::new(tf!("{:.2} m", f.level)).font(style::mono(11.0)).color(if f.level > 0.3 { style::HIGH } else { p.ink }));
                let mut pumps = f.pumps_on;
                if ui.checkbox(&mut pumps, if f.pump_failed { "pumps (FAILED)" } else { "pumps" }).changed() {
                    u(st, UtilCommand::SumpPumps(f.area, pumps));
                }
                let mut bar = f.barrier;
                if ui.checkbox(&mut bar, t!("barrier")).changed() {
                    u(st, UtilCommand::FloodBarrier(f.area, bar));
                }
                ui.end_row();
            }
        });
        let _ = Area::ALL;
        widgets::header(c, &p, "ELECTRICAL LOAD");
        c.label(RichText::new(tf!("services feeder {:.1} MW", sv.p_elec)).font(style::mono(11.0)));
    });
}

// ======================================================================== environment

pub(super) fn dose_color(v: f32) -> Color32 {
    if v < 0.02 {
        return Color32::TRANSPARENT;
    }
    // log scale 0.02 .. 200 uSv/h
    let x = ((v.max(0.02).log10() + 1.7) / 4.0).clamp(0.0, 1.0);
    let (r, g, b) = if x < 0.5 { (255.0 * x * 2.0, 200.0, 40.0) } else { (255.0, 200.0 * (1.0 - (x - 0.5) * 2.0), 40.0) };
    Color32::from_rgba_unmultiplied(r as u8, g as u8, b as u8, (60.0 + 140.0 * x) as u8)
}

pub fn environment(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    let en = &s.u.env;
    let m = &en.met;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tf!("wind {:.0} deg  {:.1} m/s   stability {}   {:.1} C   rain {:.0} mm/h", m.dir, m.speed, STAB[m.stability], m.temp, m.rain))
                .font(style::mono(12.0)),
        );
        state_tag(ui, &p, &format!("FENCE MAX {:.2} uSv/h", en.max_gamma), grade(en.max_gamma, 0.5, 1.0, false), 170.0);
        state_tag(ui, &p, &format!("DOSE {:.4} mSv", en.max_dose), grade(en.max_dose, 0.01, 0.1, false), 140.0);
    });
    // map (recomputed every 2 s)
    let t = s.t();
    let stale = st.env_map.as_ref().is_none_or(|(t0, _)| (t - t0).abs() > 2.0);
    if stale {
        st.env_map = Some((t, en.map(48, 3200.0)));
    }
    let avail = ui.available_size();
    let side = (avail.y * 0.98).min(avail.x * 0.6).max(300.0);
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::hover());
        let pa = ui.painter_at(rect);
        pa.rect_filled(rect, 0.0, p.surface);
        let ext = 3200.0;
        let to = |x: f64, y: f64| egui::pos2(rect.left() + ((x + ext) / (2.0 * ext)) as f32 * side, rect.top() + ((ext - y) / (2.0 * ext)) as f32 * side);
        if let Some((_, map)) = &st.env_map {
            let n = 48;
            let cs = side / n as f32;
            for j in 0..n {
                for i in 0..n {
                    let c = dose_color(map[j * n + i]);
                    if c != Color32::TRANSPARENT {
                        pa.rect_filled(
                            egui::Rect::from_min_size(egui::pos2(rect.left() + i as f32 * cs, rect.top() + j as f32 * cs), Vec2::splat(cs + 0.5)),
                            0.0,
                            c,
                        );
                    }
                }
            }
        }
        // fence ring and range rings
        for r in [950.0, 2000.0, 3000.0] {
            pa.circle_stroke(to(0.0, 0.0), (r / (2.0 * ext)) as f32 * side, Stroke::new(if r == 950.0 { 1.5 } else { 0.7 }, p.axis));
        }
        pa.text(to(0.0, 950.0), Align2::CENTER_BOTTOM, t!("site fence"), style::mono(9.0), p.ink2);
        // facilities
        for (lab, x, y) in [
            ("LSC", 160.0, -120.0),
            ("HCR-18 ring", 0.0, -450.0),
            ("SBR-1", -320.0, 180.0),
            ("TRITIUM", 330.0, 60.0),
            ("HOT CELLS", -220.0, 330.0),
            ("CRYO", 120.0, 250.0),
        ] {
            pa.rect_filled(egui::Rect::from_center_size(to(x, y), Vec2::splat(7.0)), 0.0, p.equip);
            pa.text(to(x, y) + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, t!(lab), style::mono(9.5), p.ink);
        }
        pa.circle_stroke(to(0.0, -450.0), (430.0 / (2.0 * ext)) as f32 * side, Stroke::new(1.0, p.equip));
        for src in SourceId::ALL {
            let r = en.release(src);
            if r.noble + r.iodine + r.tritium > 0.0 {
                let (x, y, _) = src.pos();
                pa.circle_filled(to(x, y), 5.0, style::HIGH);
            }
        }
        // monitors
        for mo in &en.monitors {
            let lv = if mo.failed { Lvl::Low } else { grade(mo.gamma.max(mo.air_t / 1e4), 0.5, 1.0, false) };
            let c = lv.color().unwrap_or(p.pipe);
            pa.circle_filled(to(mo.x, mo.y), 4.5, c);
            pa.text(to(mo.x, mo.y) + Vec2::new(5.0, -5.0), Align2::LEFT_BOTTOM, &mo.tag, style::mono(8.5), p.ink2);
        }
        // assembly points
        for (k, (name, x, y)) in ASSEMBLY.iter().enumerate() {
            let chosen = s.u.ecc.muster.ordered.is_some() && s.u.ecc.muster.point == k;
            pa.rect_stroke(
                egui::Rect::from_center_size(to(*x, *y), Vec2::splat(10.0)),
                0.0,
                Stroke::new(if chosen { 3.0 } else { 1.5 }, style::LOW),
                egui::StrokeKind::Inside,
            );
            pa.text(to(*x, *y) + Vec2::new(0.0, 8.0), Align2::CENTER_TOP, name.split_whitespace().next().unwrap_or(""), style::mono(9.0), p.ink2);
        }
        // wind arrow (towards)
        let c0 = egui::pos2(rect.right() - 50.0, rect.top() + 50.0);
        let a = (m.dir + 180.0).to_radians() as f32;
        let d = Vec2::new(a.sin(), -a.cos()) * 30.0;
        pa.circle_stroke(c0, 34.0, Stroke::new(1.0, p.axis));
        pa.arrow(c0 - d, d * 2.0, Stroke::new(2.5, p.ink));
        pa.text(c0 + Vec2::new(0.0, 38.0), Align2::CENTER_TOP, tf!("{:.0} deg {:.1} m/s", m.dir, m.speed), style::mono(9.5), p.ink2);
        pa.text(
            rect.left_bottom() + Vec2::new(6.0, -6.0),
            Align2::LEFT_BOTTOM,
            t!("dose rate uSv/h (cloud + inhalation)  0.02 .. 200, log scale"),
            style::mono(9.0),
            p.ink2,
        );
        ui.vertical(|ui| {
            widgets::header(ui, &p, "FENCE-LINE AND OFF-SITE MONITORS");
            egui::ScrollArea::vertical().id_salt("mon").max_height(side * 0.5).show(ui, |ui| {
                egui::Grid::new("mons").num_columns(5).striped(true).show(ui, |ui| {
                    for h in ["Monitor", "gamma uSv/h", "H-3 Bq/m3", "I Bq/m3", "dose mSv"] {
                        ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(10.0)));
                    }
                    ui.end_row();
                    for mo in &en.monitors {
                        ui.label(RichText::new(&mo.tag).font(style::mono(10.5)));
                        ui.label(
                            RichText::new(if mo.failed { "FAILED".into() } else { format!("{:.3}", mo.gamma) })
                                .font(style::mono(10.5))
                                .color(if mo.gamma > 1.0 { style::HIGH } else { p.ink }),
                        );
                        ui.label(RichText::new(fmt(mo.air_t)).font(style::mono(10.5)));
                        ui.label(RichText::new(fmt(mo.air_i)).font(style::mono(10.5)));
                        ui.label(RichText::new(tf!("{:.5}", mo.dose)).font(style::mono(10.5)));
                        ui.end_row();
                    }
                });
            });
            widgets::header(ui, &p, "ENVIRONMENTAL SAMPLING");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("skind").width(110.0).selected_text(t!(st.sample_kind.label())).show_ui(ui, |ui| {
                    for k in SampleKind::ALL {
                        ui.selectable_value(&mut st.sample_kind, k, t!(k.label()));
                    }
                });
                let names: Vec<String> = en.monitors.iter().map(|m| m.tag.clone()).collect();
                egui::ComboBox::from_id_salt("smon").width(80.0).selected_text(names.get(st.sample_mon).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut st.sample_mon, i, t!(n));
                    }
                });
                if ui.button(t!("TAKE SAMPLE")).clicked() {
                    let (k, mo) = (st.sample_kind, st.sample_mon);
                    u(st, UtilCommand::TakeSample(k, mo));
                }
            });
            egui::ScrollArea::vertical().id_salt("smp").max_height(160.0).show(ui, |ui| {
                for x in en.samples.iter().rev().take(40) {
                    let mo = &en.monitors[x.monitor];
                    let v = match x.value {
                        Some(v) => format!("{v:.3} {}", x.kind.unit()),
                        None => format!("lab, {:.1} h", ((x.ready - s.t()) / 3600.0).max(0.0)),
                    };
                    let hi = x.value.is_some_and(|v| v > x.kind.action_level());
                    ui.label(RichText::new(tf!("S{:04} {:12} {:7} {}", x.id, t!(x.kind.label()), mo.tag, v)).font(style::mono(10.5)).color(if hi {
                        style::HIGH
                    } else {
                        p.ink
                    }));
                }
            });
            widgets::kv_table(
                ui,
                &p,
                "rel",
                &[
                    ("Released H-3".into(), fmt(en.released_t_bq), "Bq", Lvl::Normal),
                    ("Released iodine".into(), fmt(en.released_i_bq), "Bq", Lvl::Normal),
                    ("Released noble gas".into(), fmt(en.released_ng_bq), "Bq", Lvl::Normal),
                ],
            );
        });
    });
}

// ======================================================================== HSN-1 spallation source

pub fn sns(ui: &mut Ui, s: &Site, st: &mut St) {
    use toksim_core::site::sns::{P_MAX_MW, TARGET_LIFE_MWH};
    let p = st.pal;
    let n = &s.u.sns;
    ui.horizontal(|ui| {
        let (txt, l) = if n.beam_on && n.p_beam > 0.01 {
            ("BEAM ON TARGET", Lvl::Normal)
        } else if n.beam_on && n.injector_busy {
            ("PAUSED: HCR-18 FILL", Lvl::Low)
        } else if n.trip_reason.is_empty() {
            ("BEAM OFF", Lvl::Normal)
        } else {
            ("BEAM TRIPPED", Lvl::High)
        };
        state_tag(ui, &p, txt, l, 170.0);
        ui.label(RichText::new(tf!("{:.2} MW  (set {:.2})   {:.0} MWh delivered", n.p_beam, n.p_set, n.delivered_mwh)).font(style::mono(12.0)));
        if !n.trip_reason.is_empty() {
            ui.label(RichText::new(tf!("last trip: {}", n.trip_reason)).color(style::HIGH));
        }
    });
    let h = (ui.available_height() * 0.5).max(280.0);
    let mut c = Canvas::with_height(ui, &p, Vec2::new(ui.available_width(), h), 400.0);
    let beam = n.p_beam > 0.01;
    c.text(40.0, 40.0, "HCR-18 INJECTOR (linac + booster)", 10.5, p.ink2, Align2::LEFT_CENTER);
    c.pipe(&[(40.0, 60.0), (300.0, 60.0)], n.injector_ok);
    c.pipe(&[(300.0, 60.0), (300.0, 20.0), (600.0, 20.0)], n.injector_busy);
    c.text(610.0, 20.0, "to HCR-18 (fills)", 9.5, p.ink2, Align2::LEFT_CENTER);
    c.pipe(&[(300.0, 60.0), (520.0, 60.0), (520.0, 160.0)], beam);
    c.block(
        440.0,
        160.0,
        170.0,
        110.0,
        "TARGET (W, water)",
        &[
            (format!("{:5.0} C", n.target_t), grade(n.target_t, 140.0, 160.0, false)),
            (format!("flow {:3.0} %", n.target_flow * 100.0), grade(n.target_flow, 0.8, 0.6, true)),
            (format!("life {:3.0} %", n.target_mwh / TARGET_LIFE_MWH * 100.0), grade(n.target_mwh / TARGET_LIFE_MWH, 0.9, 1.0, false)),
            (format!("water {:5.0} GBq", n.water_gbq), grade(n.water_gbq, 500.0, 2000.0, false)),
        ],
        None,
    );
    c.block(
        250.0,
        280.0,
        170.0,
        100.0,
        "COLD MODERATOR (H2)",
        &[
            (format!("{:5.1} K", n.moderator_t), grade(n.moderator_t, 24.0, 26.0, false)),
            (format!("cryo {:4.1}/{:4.1} kW", s.u.cryo.alloc_sns, n.cryo_demand), lvl_of(n.cryo_supply < 0.99, Lvl::Med)),
        ],
        Some(Disp::UtilCryo),
    );
    let pos = |i: usize| (680.0 + (i % 2) as f32 * 160.0, 120.0 + (i / 2) as f32 * 90.0);
    for (i, b) in n.beamlines.iter().enumerate() {
        let (x, y) = pos(i);
        c.pipe(&[(610.0, 215.0), (650.0, 215.0), (650.0, y + 40.0), (x, y + 40.0)], b.shutter && beam);
    }
    for (i, b) in n.beamlines.iter().enumerate() {
        let (x, y) = pos(i);
        c.block(
            x,
            y,
            150.0,
            80.0,
            &format!("{} {}", b.tag, if b.cold { "cold" } else { "thermal" }),
            &[
                (b.instrument.split_whitespace().take(2).collect::<Vec<_>>().join(" "), Lvl::Normal),
                (format!("shutter {}", if b.shutter { "OPEN" } else { "closed" }), Lvl::Normal),
                (format!("expts {}  {:.0}%", b.experiments, b.counts / 5.0e3), Lvl::Normal),
            ],
            None,
        );
    }
    c.text(
        40.0,
        380.0,
        &format!("hall {}  dose {:.2} uSv/h", if n.hall_open { "OPEN" } else { "locked" }, n.hall_dose),
        11.0,
        if n.hall_dose > 25.0 { style::EMERG } else { p.ink },
        Align2::LEFT_CENTER,
    );
    c.finish(st);
    ui.columns(2, |cols| {
        let (a, b) = cols.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        widgets::header(a, &p, "BEAM");
        a.horizontal(|ui| {
            if ui.button(if n.beam_on { "BEAM OFF" } else { "BEAM ON" }).clicked() {
                u(st, UtilCommand::SnsBeam(!n.beam_on));
            }
            let mut pw = n.p_set;
            ui.label(t!("power"));
            if ui.add(egui::Slider::new(&mut pw, 0.0..=P_MAX_MW).suffix(" MW")).changed() {
                u(st, UtilCommand::SnsPower(pw));
            }
        });
        a.horizontal(|ui| {
            if ui.button(if n.hall_open { "SEARCH AND LOCK HALL" } else { "OPEN HALL FOR ACCESS" }).clicked() {
                u(st, UtilCommand::SnsHall(!n.hall_open));
            }
            if ui.button(t!("EXCHANGE TARGET")).clicked() {
                u(st, UtilCommand::SnsTargetExchange);
            }
        });
        widgets::header(b, &p, "INSTRUMENT SHUTTERS");
        egui::Grid::new("bls").num_columns(3).show(b, |ui| {
            for (i, bl) in n.beamlines.iter().enumerate() {
                ui.label(RichText::new(tf!("{} {}", bl.tag, t!(bl.instrument))).font(style::prop(11.0)));
                ui.label(RichText::new(tf!("{} experiments", bl.experiments)).font(style::mono(10.5)).color(p.ink2));
                if ui.small_button(if bl.shutter { "CLOSE" } else { "OPEN" }).clicked() {
                    u(st, UtilCommand::SnsShutter(i, !bl.shutter));
                }
                ui.end_row();
            }
        });
    });
}
