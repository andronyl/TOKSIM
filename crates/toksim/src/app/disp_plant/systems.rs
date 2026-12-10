//! Cooling, electrical, safety and power balance displays.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

pub fn cooling(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let mut c = Canvas::with_height(ui, &p, Vec2::new(ui.available_width(), (ui.available_height() - 300.0).max(300.0)), 400.0);
    for (k, (lp, y)) in [(&e.fw, 15.0f32), (&e.divc, 225.0f32)].into_iter().enumerate() {
        let flow_on = lp.flow > 0.05;
        // vessel component
        c.block(
            20.0,
            y,
            170.0,
            160.0,
            if k == 0 { "FIRST WALL / BLANKET" } else { "DIVERTOR CASSETTES" },
            &[
                (format!("component {:5.0} C", lp.component_temp), grade(lp.component_temp, 450.0, 600.0, false)),
                (format!("heat load {:6.1} MW", lp.p_load), Lvl::Normal),
                (format!("in-vsl leak {:5.1} kg/s", lp.leak_in), if lp.leak_in > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
            ],
            None,
        );
        c.pipe(&[(190.0, y + 40.0), (300.0, y + 40.0)], flow_on);
        c.valve(250.0, y + 40.0, !lp.isolated, &format!("{}-IV-1", if k == 0 { "FW" } else { "DIV" }), if lp.isolated { Some(style::HIGH) } else { None });
        c.pipe(&[(300.0, y + 40.0), (300.0, y + 20.0), (420.0, y + 20.0)], flow_on);
        c.pipe(&[(300.0, y + 40.0), (300.0, y + 80.0), (420.0, y + 80.0)], flow_on);
        let pa = Eq::from_pump(lp.pumps[0].state);
        let pb = Eq::from_pump(lp.pumps[1].state);
        c.pump(440.0, y + 20.0, &lp.pumps[0].tag, pa, Some(Faceplate::Pump(k, 0)));
        c.pump(440.0, y + 80.0, &lp.pumps[1].tag, pb, Some(Faceplate::Pump(k, 1)));
        c.pipe(&[(460.0, y + 20.0), (540.0, y + 20.0), (540.0, y + 50.0), (600.0, y + 50.0)], flow_on);
        c.pipe(&[(460.0, y + 80.0), (540.0, y + 80.0), (540.0, y + 50.0)], flow_on);
        c.block(
            600.0,
            y,
            190.0,
            160.0,
            if k == 0 { "FW LOOP / PRIMARY HX" } else { "DIVERTOR LOOP HX" },
            &[
                (format!("flow     {:5.0} %", lp.flow * 100.0), grade(lp.flow, 0.9, 0.6, true)),
                (format!("pressure {:5.2} MPa", lp.pressure), grade(lp.pressure / lp.p_design, 0.92, 0.85, true)),
                (format!("T in/out {:4.0}/{:4.0} C", lp.t_in, lp.t_out), Lvl::Normal),
                (format!("inventory {:5.0} %", lp.inventory / lp.inventory_design * 100.0), grade(lp.inventory / lp.inventory_design, 0.95, 0.92, true)),
                (format!("coolant  {}", lp.coolant), Lvl::Normal),
                (format!("ex-vsl leak {:5.1} kg/s", lp.leak_ex), if lp.leak_ex > 0.0 { Lvl::Emerg } else { Lvl::Normal }),
                (format!("pressuriser {}", if lp.pressuriser_ok { "NORMAL" } else { "FAILED" }), if lp.pressuriser_ok { Lvl::Normal } else { Lvl::Med }),
            ],
            None,
        );
        c.pipe(&[(790.0, y + 50.0), (870.0, y + 50.0)], flow_on);
        c.ui_clicks.push((egui::Rect::from_min_max(c.at(600.0, y), c.at(790.0, y + 160.0)), Faceplate::CoolingLoop(k)));
    }
    c.block(
        870.0,
        15.0,
        120.0,
        160.0,
        "TURBINE",
        &[
            (v.turbine.to_string(), if v.turbine == "TRIPPED" { Lvl::Med } else { Lvl::Normal }),
            (format!("{:5.0} MWe", v.p_gross), Lvl::Normal),
            (format!("sink {:3.0} %", e.pht.heat_sink * 100.0), if e.pht.heat_sink < 1.0 { Lvl::High } else { Lvl::Normal }),
        ],
        Some(super::super::Disp::Power),
    );
    c.text(500.0, 195.0, &format!("decay heat {:.2} MW", v.decay_heat), 11.0, p.ink2, egui::Align2::CENTER_TOP);
    c.finish(st);
    let w = st.window;
    cols2(ui, |a, b| {
        let mut f = pen("fw_flow", "FW", Series(0));
        f.scale = 100.0;
        let mut d = pen("div_flow", "DIV", Series(1));
        d.scale = 100.0;
        let fl = [(60.0, "PPS-01 trip")];
        chart::strip(a, &p, e, &[f, d], w, &StripOpts { title: "Coolant flow", unit: "%", ymin: Some(0.0), ymax: Some(110.0), limits: &fl, height: 140.0 });
        let tl = [(600.0, "damage threshold")];
        chart::strip(
            b,
            &p,
            e,
            &[pen("fw_temp", "FW", Series(0)), pen("div_temp", "DIV", Series(1))],
            w,
            &StripOpts { title: "Component temperature", unit: "C", ymin: Some(0.0), limits: &tl, height: 140.0, ..Default::default() },
        );
        chart::strip(
            a,
            &p,
            e,
            &[pen("fw_pressure", "FW", Series(0))],
            w,
            &StripOpts { title: "First wall loop pressure", unit: "MPa", ymin: Some(0.0), height: 130.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("decay_heat", "decay", Series(0))],
            w,
            &StripOpts { title: "Decay heat", unit: "MW", ymin: Some(0.0), height: 130.0, ..Default::default() },
        );
    });
}

pub fn electrical(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let el = &e.elec;
    let mut c = Canvas::new(ui, &p, Vec2::new(ui.available_width(), (ui.available_height() - 166.0).max(320.0)));
    // single-line diagram
    c.text(
        120.0,
        20.0,
        &format!("154 kV GRID  {}", if el.grid { "CONNECTED" } else { "LOST" }),
        12.0,
        if el.grid { p.ink } else { style::EMERG },
        egui::Align2::CENTER_TOP,
    );
    c.pipe(&[(120.0, 40.0), (120.0, 70.0)], el.grid);
    for (i, x) in [60.0f32, 180.0].into_iter().enumerate() {
        c.pipe(&[(120.0, 70.0), (x, 70.0), (x, 90.0)], el.grid);
        c.breaker(x, 100.0, el.main_tx[i] && el.grid, &format!("MT-{}", i + 1));
        c.pipe(&[(x, 110.0), (x, 140.0)], el.main_tx[i] && el.grid);
        if !el.main_tx[i] {
            c.text(x, 115.0, "OUT", 10.0, style::HIGH, egui::Align2::CENTER_TOP);
        }
    }
    let c4col = v.class4;
    c.pipe(&[(40.0, 140.0), (900.0, 140.0)], c4col);
    c.text(
        910.0,
        132.0,
        &format!("CLASS IV {}", if c4col { "ENERGISED" } else { "DEAD" }),
        11.0,
        if c4col { p.ink } else { style::HIGH },
        egui::Align2::LEFT_TOP,
    );
    for (x, lab, val) in [
        (300.0, "H&CD", format!("{:.0} MWe", v.recirc.hcd)),
        (420.0, "CRYO", format!("{:.0} MWe", v.recirc.cryo)),
        (540.0, "MAGNET PS", format!("{:.0} MWe", v.recirc.magnets)),
        (660.0, "PUMPS", format!("{:.0} MWe", v.recirc.pumps)),
        (780.0, "SITE", format!("{:.0} MWe", v.recirc.base + v.recirc.tritium)),
    ] {
        c.pipe(&[(x, 140.0), (x, 180.0)], c4col);
        c.breaker(x, 190.0, c4col, "");
        c.text(x, 205.0, lab, 10.5, p.ink, egui::Align2::CENTER_TOP);
        c.text(x, 220.0, &val, 10.5, p.ink2, egui::Align2::CENTER_TOP);
    }
    for (i, x) in [120.0f32, 600.0].into_iter().enumerate() {
        let train = if i == 0 { "A" } else { "B" };
        let on = el.class3[i];
        c.pipe(&[(x, 140.0), (x, 270.0)], c4col);
        c.breaker(x, 280.0, c4col && !el.class3_lost[i], "");
        c.pipe(&[(x - 60.0, 300.0), (x + 260.0, 300.0)], on);
        c.text(
            x + 270.0,
            293.0,
            &format!("CLASS III {train} {}", if on { "" } else { "DEAD" }),
            11.0,
            if on { p.ink } else { style::HIGH },
            egui::Align2::LEFT_TOP,
        );
        let d = &el.diesels[i];
        c.pump(x + 60.0, 360.0, &d.tag, Eq::from_diesel(d.state), Some(Faceplate::Diesel(i)));
        c.text(x + 60.0, 412.0, d.state.label(), 10.0, p.ink2, egui::Align2::CENTER_TOP);
        c.pipe(&[(x + 60.0, 345.0), (x + 60.0, 300.0)], d.state == toksim_core::plant::electrical::DieselState::Running);
        c.text(x + 160.0, 320.0, &format!("{}-P-A  DS-{}  VAC  I&C", if i == 0 { "FW" } else { "DIV" }, train), 10.0, p.ink2, egui::Align2::CENTER_TOP);
        if el.class3_lost[i] {
            c.text(x, 250.0, "TRAIN LOST", 10.5, style::EMERG, egui::Align2::CENTER_TOP);
        }
    }
    c.block(
        40.0,
        430.0,
        260.0,
        110.0,
        "CLASS II / UPS",
        &[
            (format!("battery {:5.0} %", el.battery * 100.0), grade(el.battery, 0.8, 0.25, true)),
            (format!("class II {}", if el.class2 { "AVAILABLE" } else { "LOST" }), if el.class2 { Lvl::Normal } else { Lvl::Emerg }),
            (format!("SBO time {:6.0} s", el.sbo_time), if el.sbo { Lvl::Emerg } else { Lvl::Normal }),
        ],
        None,
    );
    c.finish(st);
    let w = st.window;
    cols2(ui, |a, b| {
        chart::strip(
            a,
            &p,
            e,
            &[pen("p_gross", "gross", Series(0)), pen("p_recirc", "recirc", Series(1)), pen("p_net", "net", Series(2))],
            w,
            &StripOpts { title: "Electrical power", unit: "MWe", height: 150.0, ..Default::default() },
        );
        let mut bt = pen("battery", "battery", Series(0));
        bt.scale = 100.0;
        chart::strip(
            b,
            &p,
            e,
            &[bt],
            w,
            &StripOpts { title: "Station battery", unit: "%", ymin: Some(0.0), ymax: Some(100.0), height: 150.0, ..Default::default() },
        );
    });
}

pub fn safety(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let conf = &e.conf;
    cols2(ui, |a, b| {
        widgets::header(a, &p, "BUILDING ZONES");
        egui::Grid::new("zones").num_columns(6).striped(true).spacing([10.0, 3.0]).show(a, |ui| {
            for h in ["Zone", "Tritium DAC", "dP Pa", "O2 %", "Dose uSv/h", ""] {
                ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(11.0)));
            }
            ui.end_row();
            for z in &conf.zones {
                ui.label(t!(z.id.label()));
                ui.label(RichText::new(tf!("{:.2}", z.dac())).font(style::mono(11.5)));
                ui.label(RichText::new(tf!("{:.0}", z.dp)).font(style::mono(11.5)));
                ui.label(RichText::new(tf!("{:.1}", z.oxygen)).font(style::mono(11.5)));
                ui.label(RichText::new(fmt(z.dose_rate)).font(style::mono(11.5)));
                let lvl = if z.dac() > 10.0 || z.oxygen < 19.5 {
                    Lvl::Emerg
                } else if z.dac() > 1.0 {
                    Lvl::Med
                } else {
                    Lvl::Normal
                };
                state_tag(
                    ui,
                    &p,
                    if lvl == Lvl::Emerg {
                        "EVACUATE"
                    } else if lvl == Lvl::Med {
                        "RESTRICT"
                    } else {
                        "NORMAL"
                    },
                    lvl,
                    80.0,
                );
                ui.end_row();
            }
        });
        widgets::header(a, &p, "DETRITIATION AND VENTILATION");
        a.horizontal(|ui| {
            for i in 0..2 {
                let lvl = match conf.ds_trains[i] {
                    toksim_core::plant::confinement::TrainState::Failed => Lvl::High,
                    toksim_core::plant::confinement::TrainState::TaggedOut => Lvl::Low,
                    _ => Lvl::Normal,
                };
                if state_tag(ui, &p, &format!("DS-{} {}", if i == 0 { "A" } else { "B" }, conf.ds_trains[i].label()), lvl, 150.0).clicked() {
                    st.open(Faceplate::DsTrain(i));
                }
            }
        });
        a.horizontal(|ui| {
            state_tag(
                ui,
                &p,
                if conf.normal_vent { "NORMAL VENTILATION RUNNING" } else { "NORMAL VENTILATION ISOLATED" },
                if conf.normal_vent { Lvl::Normal } else { Lvl::Low },
                230.0,
            );
            if ui.button(t!("RESTORE NORMAL VENTILATION")).clicked() {
                st.cmd(Command::ResetVentilation);
            }
        });
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("Stack release rate".into(), format!("{:.2e}", conf.stack_rate), "g/s", Lvl::Normal),
            ("Cumulative stack release".into(), format!("{:.4}", conf.stack_release), "g", grade(conf.stack_release, 0.01, 0.1, false)),
            ("Off-site dose estimate".into(), format!("{:.4}", conf.offsite_dose), "mSv", grade(conf.offsite_dose, 0.01, 0.1, false)),
            ("Helium released".into(), format!("{:.0}", conf.he_released), "kg", Lvl::Normal),
            ("Decay heat".into(), format!("{:.2}", conf.decay_heat), "MW", Lvl::Normal),
            ("TRITIUM INVENTORY".into(), String::new(), "", Lvl::Normal),
            ("Storage".into(), format!("{:.1}", e.trit.storage), "g", grade(e.trit.storage, 100.0, 20.0, true)),
            (
                "In-vessel".into(),
                format!("{:.3}", e.trit.in_vessel),
                "g",
                grade(e.trit.in_vessel, 0.8 * e.cfg.site.t_invessel_limit, e.cfg.site.t_invessel_limit, false),
            ),
            ("Vessel atmosphere".into(), format!("{:.4}", e.x.t_vessel_atm), "g", Lvl::Normal),
            ("Coolant (HTO)".into(), format!("{:.4}", e.trit.coolant), "g", Lvl::Normal),
            ("Processing".into(), format!("{:.3}", e.trit.processing), "g", if e.trit.processing_ok { Lvl::Normal } else { Lvl::Med }),
            ("Blanket".into(), format!("{:.4}", e.trit.blanket), "g", Lvl::Normal),
            (
                "Burn / feed / breed".into(),
                format!("{:.2} / {:.2} / {:.2}", e.trit.burn_rate * 1e3, e.trit.feed_rate * 1e3, e.trit.breed_rate * 1e3),
                "mg/s",
                Lvl::Normal,
            ),
        ];
        widgets::kv_table(a, &p, "trit", &rows);
        widgets::header(b, &p, "FIRE PROTECTION");
        egui::Grid::new("fire").num_columns(3).striped(true).show(b, |ui| {
            for f in &e.fire.zones {
                ui.label(t!(f.zone.label()));
                let lvl = match f.state {
                    FireState::None => Lvl::Normal,
                    FireState::Suppressed | FireState::BurnedOut => Lvl::Low,
                    _ => Lvl::Emerg,
                };
                state_tag(ui, &p, f.state.label(), lvl, 100.0);
                ui.label(if f.suppression_ok { "suppression ready" } else { "suppression IMPAIRED" });
                ui.end_row();
            }
        });
        let w = st.window;
        chart::strip(
            b,
            &p,
            e,
            &[pen("vault_dac", "vault", Series(0))],
            w,
            &StripOpts { title: "Vault airborne tritium", unit: "DAC", ymin: Some(0.0), limits: &[(10.0, "evacuation")], height: 130.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("hall_o2", "O2", Series(0))],
            w,
            &StripOpts { title: "Tokamak building oxygen", unit: "%", limits: &[(19.5, "ODH")], height: 130.0, ..Default::default() },
        );
        chart::strip(
            b,
            &p,
            e,
            &[pen("stack_release", "stack", Series(0))],
            w,
            &StripOpts { title: "Cumulative stack release", unit: "g", ymin: Some(0.0), height: 130.0, ..Default::default() },
        );
        let _ = (v, ZoneId::Vault);
    });
}

pub fn power(ui: &mut Ui, e: &Engine, st: &mut St) {
    let p = st.pal;
    let v = &e.v;
    let b = &e.cfg.blanket;
    let h = &e.health;
    let r = &v.recirc;
    cols2(ui, |a, c| {
        let rows: Vec<(String, String, &str, Lvl)> = vec![
            ("PLASMA".into(), String::new(), "", Lvl::Normal),
            ("Fusion power".into(), format!("{:.1}", v.p_fus), "MW", Lvl::Normal),
            ("  neutrons / alphas".into(), format!("{:.1} / {:.1}", v.p_neut, v.p_alpha), "MW", Lvl::Normal),
            ("Physics gain Q".into(), format!("{:.2}", v.q_plasma), "-", Lvl::Normal),
            ("Neutron wall load".into(), format!("{:.3}", v.nwl), "MW/m2", Lvl::Normal),
            ("THERMAL".into(), String::new(), "", Lvl::Normal),
            ("Blanket multiplication".into(), format!("{:.2}", b.multiplication), "-", Lvl::Normal),
            ("Thermal power".into(), format!("{:.1}", v.p_th), "MWth", Lvl::Normal),
            ("Coolant".into(), b.coolant.clone(), "", Lvl::Normal),
            ("Inlet / outlet".into(), format!("{:.0} / {:.0}", v.t_in, v.t_out), "C", if v.t_out_hi { Lvl::High } else { Lvl::Normal }),
            ("ELECTRICAL".into(), String::new(), "", Lvl::Normal),
            ("Turbine-generator".into(), v.turbine.into(), "", Lvl::Normal),
            ("Gross electric".into(), format!("{:.1}", v.p_gross), "MWe", Lvl::Normal),
            ("  H&CD".into(), format!("{:.1}", r.hcd), "MWe", Lvl::Normal),
            ("  cryoplant".into(), format!("{:.1}", r.cryo), "MWe", Lvl::Normal),
            ("  magnet supplies".into(), format!("{:.1}", r.magnets), "MWe", Lvl::Normal),
            ("  coolant pumps".into(), format!("{:.1}", r.pumps), "MWe", Lvl::Normal),
            ("  tritium plant".into(), format!("{:.1}", r.tritium), "MWe", Lvl::Normal),
            ("  safety systems".into(), format!("{:.1}", r.safety), "MWe", Lvl::Normal),
            ("  site base load".into(), format!("{:.1}", r.base), "MWe", Lvl::Normal),
            ("Recirculating".into(), format!("{:.1}", v.p_recirc), "MWe", Lvl::Normal),
            ("Net electric".into(), format!("{:.1}", v.p_net), "MWe", Lvl::Normal),
            ("Engineering gain".into(), format!("{:.3}", v.q_eng), "-", Lvl::Normal),
            ("Gross energy (session)".into(), format!("{:.2}", e.pht.e_gross), "MWh", Lvl::Normal),
        ];
        widgets::kv_table(a, &p, "power", &rows);
        widgets::header(a, &p, "COMPONENT CONDITION");
        for (n, x) in [("First wall", h.first_wall), ("Divertor", h.divertor), ("Vacuum vessel", h.vessel), ("TF coils", h.tf_coils)] {
            widgets::analog(a, &p, n, Some(x), "%", (0.0, 100.0), (60.0, 100.0), (Some(50.0), Some(20.0)), true);
        }
        a.label(
            RichText::new(tf!(
                "disruptions {}  unmitigated {}  runaway beams {}  VDEs {}   FW fluence {:.0} MW s/m2 ({:.1e} dpa)",
                h.disruptions,
                h.unmitigated,
                h.runaways,
                h.vdes,
                h.fluence,
                h.dpa()
            ))
            .font(style::mono(11.0)),
        );
        let w = st.window;
        chart::strip(
            c,
            &p,
            e,
            &[pen("p_gross", "gross", Series(0)), pen("p_recirc", "recirc", Series(1)), pen("p_net", "net", Series(2))],
            w,
            &StripOpts { title: "Electrical power", unit: "MWe", height: 150.0, ..Default::default() },
        );
        chart::strip(
            c,
            &p,
            e,
            &[pen("p_th", "P_th", Series(0))],
            w,
            &StripOpts { title: "Thermal power", unit: "MWth", ymin: Some(0.0), height: 140.0, ..Default::default() },
        );
        chart::strip(
            c,
            &p,
            e,
            &[pen("t_out", "T_out", Series(0))],
            w,
            &StripOpts { title: "Primary outlet temperature", unit: "C", height: 140.0, ..Default::default() },
        );
        chart::strip(
            c,
            &p,
            e,
            &[pen("t_storage", "storage", Series(0))],
            w,
            &StripOpts { title: "Tritium storage", unit: "g", height: 140.0, ..Default::default() },
        );
    });
}
