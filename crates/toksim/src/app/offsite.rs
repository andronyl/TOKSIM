//! Off-site response display for the emergency control centre: the PAZ and
//! UPZ communities with their protective actions and doses, the telephone
//! (ringing calls and requests to the authorities), the provisional INES
//! rating, ferries and roads, and the projected 7-day dose map.
use eframe::egui::{self, Align2, Color32, RichText, Sense, Stroke, Ui, Vec2};
use toksim_core::geo;
use toksim_core::offsite::{Action, CallKind, FerryState, OffCommand, OffsiteResponse, Zone};
use toksim_core::site::{Site, SiteCommand};

use super::St;
use super::style;
use super::widgets::{self, Lvl, state_tag};
use crate::i18n::{Lang, lang, t, tf, tr};

fn off(st: &mut St, c: OffCommand) {
    st.site(SiteCommand::Off(c));
}

/// JMA-style colour scale for dose rates [uSv/h] (as used on monitoring maps).
pub fn dose_color(usv_h: f64) -> Color32 {
    match usv_h {
        x if x < 0.1 => Color32::from_rgb(0x2C, 0x7B, 0xB6),
        x if x < 0.5 => Color32::from_rgb(0x00, 0xA6, 0xCA),
        x if x < 1.0 => Color32::from_rgb(0x00, 0xCC, 0xBC),
        x if x < 5.0 => Color32::from_rgb(0x90, 0xEB, 0x9D),
        x if x < 20.0 => Color32::from_rgb(0xFF, 0xFF, 0x8C),
        x if x < 100.0 => Color32::from_rgb(0xF9, 0xD0, 0x57),
        x if x < 500.0 => Color32::from_rgb(0xF2, 0x9E, 0x2E),
        _ => Color32::from_rgb(0xD7, 0x19, 0x1C),
    }
}

fn action_lvl(a: Action) -> Lvl {
    match a {
        Action::Normal => Lvl::Normal,
        Action::Prepare => Lvl::Low,
        Action::Shelter => Lvl::Med,
        Action::Evacuate | Action::Relocate => Lvl::High,
    }
}

fn action_label(a: Action) -> String {
    if lang() == Lang::Ja { a.label_ja().to_string() } else { a.label().to_string() }
}

fn place_name(en: &str, ja: &str) -> String {
    if lang() == Lang::Ja && !ja.is_empty() { ja.to_string() } else { en.to_string() }
}

/// The off-site response board.
pub fn offsite(ui: &mut Ui, s: &Site, st: &mut St) {
    let o = &s.off;
    let p = st.pal;
    ui.horizontal(|ui| {
        let k = o.known_class();
        state_tag(
            ui,
            &p,
            &tf!("AUTHORITIES KNOW: {}", t!(toksim_core::site::ecc::CLASSES[k as usize])),
            if k >= 3 {
                Lvl::Emerg
            } else if k > 0 {
                Lvl::High
            } else {
                Lvl::Normal
            },
            330.0,
        );
        if o.late_notifications > 0 {
            state_tag(ui, &p, &tf!("LATE NOTIFICATIONS {}", o.late_notifications), Lvl::High, 180.0);
        }
        let ring = o.ringing().count();
        if ring > 0 {
            state_tag(ui, &p, &tf!("PHONE RINGING ({})", ring), Lvl::Med, 160.0);
        }
    });
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        zones(a, o, st);
        communities(a, s, st);
        orders(a, s, st);
        phone(b, s, st);
        ines(b, s, st);
        transport(b, s, st);
        projection(b, s, st);
    });
}

fn zones(ui: &mut Ui, o: &OffsiteResponse, st: &St) {
    let p = st.pal;
    widgets::header(ui, &p, &t!("PLANNING ZONES"));
    egui::Grid::new("zones").num_columns(5).show(ui, |ui| {
        for h in ["zone", "residents", "left home", "safe", "collective dose"] {
            ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(10.5)));
        }
        ui.end_row();
        for (z, name) in [(Zone::Paz, "PAZ (5 km)"), (Zone::Upz, "UPZ (30 km)")] {
            ui.label(RichText::new(t!(name)).strong());
            ui.label(crate::i18n::number(f64::from(o.zone_pop(z)), 0));
            ui.label(crate::i18n::number(f64::from(o.zone_left(z)), 0));
            ui.label(crate::i18n::number(f64::from(o.zone_safe(z)), 0));
            ui.label("");
            ui.end_row();
        }
        ui.label(t!("all"));
        ui.label("");
        ui.label("");
        ui.label(tf!("{} off the island", o.off_island));
        ui.label(RichText::new(tf!("{:.1} person-mSv", o.collective)).font(style::mono(11.0)));
        ui.end_row();
    });
}

fn communities(ui: &mut Ui, s: &Site, st: &mut St) {
    let o = &s.off;
    let p = st.pal;
    widgets::header(ui, &p, &t!("COMMUNITIES"));
    egui::ScrollArea::vertical().id_salt("comm").max_height(330.0).show(ui, |ui| {
        egui::Grid::new("commg").num_columns(9).striped(true).show(ui, |ui| {
            for h in ["", "km", "zone", "action", "iodine", "post uSv/h", "dose mSv", "home / road / safe", ""] {
                ui.label(RichText::new(t!(h)).color(p.ink2).font(style::prop(10.0)));
            }
            ui.end_row();
            for (i, c) in o.communities.iter().enumerate() {
                if ui.selectable_label(st.off_sel == i, place_name(&c.name, &c.ja)).clicked() {
                    st.off_sel = i;
                }
                ui.label(tf!("{:.1}", c.km));
                ui.label(t!(c.zone.label()));
                state_tag(ui, &p, &action_label(c.action), action_lvl(c.action), 110.0);
                ui.label(t!(match c.iodine {
                    toksim_core::offsite::Iodine::None => "-",
                    toksim_core::offsite::Iodine::Distributed => "issued",
                    toksim_core::offsite::Iodine::Taken => "TAKEN",
                }));
                let failed = o.failed_posts.contains(&i);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(70.0, 16.0), Sense::hover());
                ui.painter().rect_filled(rect, 2.0, if failed { p.raised } else { dose_color(c.post_usv_h) });
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    if failed { "FAIL".to_string() } else { format!("{:.2}", c.post_usv_h) },
                    style::mono(10.5),
                    Color32::BLACK,
                );
                ui.label(RichText::new(tf!("{:.3}", c.dose_msv)).font(style::mono(10.5)));
                ui.label(RichText::new(tf!("{} / {} / {}", c.home, c.transit, c.safe)).font(style::mono(10.5)));
                ui.label("");
                ui.end_row();
            }
        });
    });
    let i = st.off_sel.min(o.communities.len().saturating_sub(1));
    if let Some(c) = o.communities.get(i) {
        ui.horizontal(|ui| {
            ui.label(tf!("recommend for {}:", place_name(&c.name, &c.ja)));
            for a in [Action::Shelter, Action::Evacuate, Action::Relocate] {
                if ui.button(action_label(a)).clicked() {
                    off(st, OffCommand::Recommend(i, a));
                }
            }
        });
        let pr = OffsiteResponse::projected_7d(&s.u.env, c.x, c.y);
        ui.label(
            RichText::new(tf!("projected 7-day dose if nothing is done: {:.2} mSv  (thyroid, child: {:.1} mSv so far)", pr, c.thyroid_msv))
                .font(style::mono(10.5))
                .color(p.ink2),
        );
    }
}

fn orders(ui: &mut Ui, s: &Site, st: &St) {
    let o = &s.off;
    let p = st.pal;
    widgets::header(ui, &p, &t!("PROTECTIVE ACTION ORDERS"));
    if o.orders.is_empty() {
        ui.label(RichText::new(t!("none")).color(p.ink2));
    }
    for ord in o.orders.iter().rev().take(10) {
        let names: Vec<String> = ord.communities.iter().filter_map(|&i| o.communities.get(i)).map(|c| place_name(&c.name, &c.ja)).collect();
        ui.label(
            RichText::new(tf!(
                "{}  {}  {}{}  — {}  ({})",
                s.tok.plant_clock(ord.t).get(11..19).unwrap_or(""),
                tr(ord.by.label()),
                action_label(ord.action),
                if ord.iodine { t!(" + iodine") } else { String::new() },
                names.join(", "),
                tr(&ord.why)
            ))
            .font(style::mono(10.5)),
        );
    }
}

fn phone(ui: &mut Ui, s: &Site, st: &mut St) {
    let o = &s.off;
    let p = st.pal;
    widgets::header(ui, &p, &t!("TELEPHONE"));
    let ja = lang() == Lang::Ja;
    let ringing: Vec<_> = o.ringing().cloned().collect();
    for c in ringing {
        ui.horizontal(|ui| {
            ui.label(RichText::new("☎").color(style::HIGH).font(style::prop(14.0)));
            ui.label(RichText::new(if ja { c.agency.label_ja().to_string() } else { c.agency.label().to_string() }).strong());
            ui.label(tr(&c.text));
            if ui.button(t!("ANSWER")).clicked() {
                off(st, OffCommand::Answer(c.id));
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        for (a, k) in CallKind::OUTGOING {
            let label = format!("{}: {}", if ja { a.label_ja().to_string() } else { a.label().to_string() }, tr(k.label()));
            if ui.button(RichText::new(t!(label)).font(style::prop(11.0))).clicked() {
                off(st, OffCommand::Call(a, k));
            }
        }
    });
    egui::ScrollArea::vertical().id_salt("calls").max_height(140.0).show(ui, |ui| {
        for c in o.calls.iter().rev().filter(|c| c.kind != CallKind::Marker).take(30) {
            let state = if c.missed {
                t!("MISSED")
            } else if c.incoming && c.answered.is_none() {
                t!("ringing")
            } else {
                String::new()
            };
            let who = if ja { c.agency.label_ja() } else { c.agency.label() };
            ui.label(
                RichText::new(tf!(
                    "{} {} {}  {}  {} {}",
                    s.tok.plant_clock(c.t).get(11..19).unwrap_or(""),
                    if c.incoming { "←" } else { "→" },
                    who,
                    tr(&c.text),
                    tr(&c.reply),
                    state
                ))
                .font(style::mono(10.5))
                .color(if c.missed { style::HIGH } else { p.ink }),
            );
        }
    });
}

fn ines(ui: &mut Ui, s: &Site, st: &mut St) {
    let o = &s.off;
    let p = st.pal;
    widgets::header(ui, &p, &t!("INES PROVISIONAL RATING"));
    let now = o.ines_suggested(s.ines_plants(), &s.u.env);
    ui.horizontal(|ui| {
        ui.label(tf!("suggested now: level {}   (highest so far {})", now, o.ines_max));
        ui.label(RichText::new(t!(ines_name(now))).color(p.ink2));
    });
    ui.horizontal(|ui| {
        for l in 0..=7u8 {
            if ui.selectable_label(st.ines_sel == l, tf!("{l}")).on_hover_text(t!(ines_name(l))).clicked() {
                st.ines_sel = l;
            }
        }
        if ui.button(t!("REPORT TO THE REGULATOR")).clicked() {
            let l = st.ines_sel;
            off(st, OffCommand::ReportInes(l));
        }
    });
    if let Some((l, t0)) = o.ines_reported {
        ui.label(RichText::new(tf!("reported: level {} at {}", l, s.tok.plant_clock(t0))).font(style::mono(10.5)));
    }
}

/// INES level names.
pub fn ines_name(l: u8) -> &'static str {
    match l {
        0 => "below scale / no safety significance",
        1 => "anomaly",
        2 => "incident",
        3 => "serious incident",
        4 => "accident with local consequences",
        5 => "accident with wider consequences",
        6 => "serious accident",
        _ => "major accident",
    }
}

fn transport(ui: &mut Ui, s: &Site, st: &St) {
    let o = &s.off;
    let p = st.pal;
    widgets::header(ui, &p, &t!("FERRIES, BUSES AND ROADS"));
    for f in &o.ferries {
        let state = match f.state {
            FerryState::Loading => t!("loading at the island port"),
            FerryState::Outbound => tf!("to the mainland {:.0} %", f.progress(s.t()) * 100.0),
            FerryState::Mainland => t!("at the mainland port"),
            FerryState::Inbound => tf!("returning {:.0} %", (1.0 - f.progress(s.t())) * 100.0),
            FerryState::Called(_) => t!("chartered, on its way"),
        };
        ui.label(
            RichText::new(tf!(
                "{}  {}  {} {}  {}",
                place_name(&f.name, &f.ja),
                state,
                f.aboard_n(),
                t!("aboard"),
                if f.suspended { t!("SUSPENDED") } else { String::new() }
            ))
            .font(style::mono(10.5))
            .color(if f.suspended { style::HIGH } else { p.ink }),
        );
    }
    ui.label(RichText::new(tf!("waiting: Ryotsu {}  Ogi {}   off the island {}", o.port_waiting[0], o.port_waiting[1], o.off_island)).font(style::mono(10.5)));
    let buses_on_road = o.vehicles.iter().filter(|v| v.kind == toksim_core::offsite::VehicleKind::Bus).count();
    ui.label(
        RichText::new(tf!("buses free {}  on the road {}  due {}", o.buses_free, buses_on_road, o.buses_due.iter().map(|b| b.1).sum::<u32>()))
            .font(style::mono(10.5)),
    );
    let cars = o.vehicles.iter().filter(|v| v.kind == toksim_core::offsite::VehicleKind::Car).count();
    let slow = o.vehicles.iter().filter(|v| v.kmh < 10.0).count();
    ui.label(
        RichText::new(tf!(
            "evacuee car platoons {}  in queues {}  road sections closed {}  snow {:.0} cm{}",
            cars,
            slow,
            o.closures.len(),
            o.snow_cm,
            if o.traffic_control_at.is_some_and(|t0| s.t() >= t0) { t!("  police traffic control") } else { String::new() }
        ))
        .font(style::mono(10.5)),
    );
}

fn projection(ui: &mut Ui, s: &Site, st: &mut St) {
    let p = st.pal;
    widgets::header(ui, &p, &t!("PROJECTED 7-DAY DOSE (present release and weather)"));
    let n = 48;
    let (grid, (x0, x1, y0, y1)) = OffsiteResponse::projection_grid(&s.u.env, n);
    let w = ui.available_width().min(420.0);
    let h = w * ((y1 - y0) / (x1 - x0)) as f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let pt = ui.painter_at(rect);
    pt.rect_filled(rect, 0.0, Color32::from_rgb(0x1C, 0x3A, 0x5A));
    let to = |x: f64, y: f64| egui::pos2(rect.left() + ((x - x0) / (x1 - x0)) as f32 * w, rect.top() + ((y1 - y) / (y1 - y0)) as f32 * h);
    let g = geo::geo();
    for ring in &g.coast {
        let pts: Vec<egui::Pos2> = ring.iter().map(|(x, y)| to(*x, *y)).collect();
        if pts.len() > 2 {
            pt.add(egui::Shape::closed_line(pts, Stroke::new(1.0, Color32::from_rgb(0xB0, 0xC4, 0x90))));
        }
    }
    let (cw, chh) = (w / n as f32, h / n as f32);
    for j in 0..n {
        for i in 0..n {
            let d = f64::from(grid[j * n + i]);
            if d < 0.01 {
                continue;
            }
            // mSv over 7 days: blue 0.01, yellow 1, orange 20 (relocation), red 100
            let c = if d > 100.0 {
                Color32::from_rgba_unmultiplied(0xD7, 0x19, 0x1C, 170)
            } else if d > 20.0 {
                Color32::from_rgba_unmultiplied(0xF2, 0x9E, 0x2E, 150)
            } else if d > 1.0 {
                Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0x8C, 130)
            } else {
                Color32::from_rgba_unmultiplied(0x00, 0xCC, 0xBC, 90)
            };
            pt.rect_filled(
                egui::Rect::from_min_size(egui::pos2(rect.left() + i as f32 * cw, rect.top() + j as f32 * chh), Vec2::new(cw + 0.5, chh + 0.5)),
                0.0,
                c,
            );
        }
    }
    let site = to(geo::SITE.0, geo::SITE.1);
    let px = |m: f64| (m / (x1 - x0)) as f32 * w;
    pt.circle_stroke(site, px(geo::PAZ), Stroke::new(1.5, style::EMERG));
    pt.circle_stroke(site, px(geo::UPZ), Stroke::new(1.0, style::HIGH));
    pt.circle_filled(site, 3.0, style::EMERG);
    for c in &s.off.communities {
        let q = to(c.x, c.y);
        pt.circle_filled(q, 3.0, dose_color(c.post_usv_h));
        pt.text(q + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, place_name(&c.name, &c.ja), style::prop(8.5), Color32::WHITE);
    }
    ui.label(
        RichText::new(t!("cyan < 1 mSv, yellow 1-20 mSv, orange 20-100 mSv (relocation), red > 100 mSv; rings: PAZ 5 km, UPZ 30 km"))
            .font(style::prop(10.0))
            .color(p.ink2),
    );
}
