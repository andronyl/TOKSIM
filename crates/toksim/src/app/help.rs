//! F1 context help for every display, and the built-in manual viewer (the
//! README in English and Japanese, compiled into the program).
use eframe::egui::{self, Align2, RichText, Ui, Vec2};

use super::style;
use super::{Disp, St};
use crate::i18n::{Lang, lang, t, tr};

/// The English manual (README.md).
pub const MANUAL_EN: &str = include_str!("../../../../README.md");
/// The Japanese manual (README.ja.md).
pub const MANUAL_JA: &str = include_str!("../../../../README.ja.md");

/// Help text for a display: what it shows and what you can do there.
pub fn context(d: Disp) -> &'static str {
    use Disp::{
        Aar, Alarms, ColAlarms, ColBeam, ColExperiments, ColHistorian, ColLog, ColMagnets, ColOverview, ColPhysics, ColProtection, ColReports, ColSns, Comms,
        Cooling, Diagnostics, Ecc, Electrical, Equilibrium, Fuel, Hcd, Historian, Logs, Magnets, Maintenance, Manual, Map3d, Offsite, Ops, Overview, Pcs,
        Plasma, Power, Procedures, Profiles, Protection, Reports, RrAlarms, RrExperiments, RrHistorian, RrLog, RrOverview, Safety, Settings, SiteOverview,
        SmrAnnunciator, SmrEccs, SmrElectrical, SmrFuel, SmrHistorian, SmrLog, SmrOverview, SmrProcedures, SmrRcs, SmrReactor, SmrReports, SmrSamg,
        SmrSecondary, Stability, TechSpecs, Training, UtilAlarms, UtilCryo, UtilElectrical, UtilEnvironment, UtilHistorian, UtilIsotopes, UtilLog,
        UtilServices, UtilTritium, Vacuum,
    };
    match d {
        SiteOverview => {
            "The whole site at a glance: each facility's state, the site electrical network, the emergency class and the environment. Click a block to open its facility."
        }
        Comms => "Intercom and stations: messages to one desk, a team or everyone, and the site PA. In multiplayer the roster shows who is at which desk.",
        Ecc => {
            "Emergency control centre: the conditions call for a class (alert, site area emergency, general emergency); declare it, work through the notification checklist against its deadlines and order the site muster against the wind."
        }
        Offsite => {
            "Off-site response: PAZ (5 km) and UPZ (30 km) communities with their protective actions, monitoring posts and doses; answer the telephone, ask the prefecture for buses and stable iodine, the police for traffic control, the ferry operator for a charter, and report a provisional INES rating."
        }
        Map3d => {
            "3D map of Sado Island: terrain, roads (closed sections in red), the plume, evacuees' cars and buses, emergency vehicles and the ferries. Drag to orbit, right-drag to pan, scroll to zoom; FOLLOW locks the camera onto a vehicle."
        }
        Ops => {
            "Operations: maintenance plan (hold the KY danger prediction before releasing a job), experiment schedule, budget and the shift handover meeting."
        }
        Training => "Training and scenarios: start a guided exercise or a scored challenge; steps, hints, objectives and the score appear here while it runs.",
        Aar => {
            "After-action review: every scenario run is recorded. Scrub the timeline, compare with the ideal response and export the shift report as Markdown in the display language."
        }
        Manual => "The manual: the README, in English or Japanese.",
        Diagnostics => {
            "Diagnostics: build, data files and their backups, simulation timing, network health and the recent log. Include this page in a bug report."
        }
        UtilElectrical => {
            "Site electrical network: the 154 kV incomer, SBR-1 as the site power station, the flywheel MG for tokamak pulses, feeders, island mode and under-frequency load shedding. 50 Hz."
        }
        UtilCryo => {
            "Central cryoplant: four compressors and cold boxes shared by the tokamak and the collider; allocation priority, dewar support and the hall oxygen."
        }
        UtilTritium => "Tritium facility: storage beds, the isotope separation system, detritiation, accountancy (MUF) and the radioactive waste store.",
        UtilIsotopes => "Isotope laboratory: targets from SBR-1 and SRR-1, the hot cell, decay and dispatch to the hospitals.",
        UtilServices => "Water, fire and flood: cooling towers, makeup, fire brigade, sumps and flood barriers.",
        UtilEnvironment => "Environment: met mast (wind, stability), fence-line monitors, the plume map and environmental samples.",
        UtilAlarms | ColAlarms | Alarms | RrAlarms => {
            "Alarm list (ISA-18.2): priority, time, tag and text. Select an alarm for its cause, consequence and response. Acknowledge with ACK or Shift+F9."
        }
        UtilLog | ColLog | Logs | SmrLog | RrLog => "Event log of the facility, with a severity filter and shift log entries.",
        UtilHistorian | ColHistorian | Historian | SmrHistorian | RrHistorian => "Historian: choose up to eight tags and a time window to trend them.",
        SmrOverview => {
            "SBR-1 plant mimic (Japanese convention: red = running or open, green = stopped or closed): reactor, recirculation, steam to the turbine, feedwater, ECCS and containment."
        }
        SmrAnnunciator => {
            "SBR-1 hard-wired annunciator: red windows are major faults, amber minor, white status. SILENCE stops the bell, ACK steadies the windows, RESET clears those whose condition has gone. The first-out window shows the trip cause."
        }
        SmrReactor => {
            "SBR-1 reactor: control rods (RWM and RSCS sequence), SRM, IRM, APRM and LPRM monitoring with range switching, the power-flow map with rod lines and the instability exclusion region, OPRM and the thermal limits (MCPR, LHGR, MAPLHGR)."
        }
        SmrRcs => "RPV, recirculation and feedwater: level (L1 to L8) and pressure, recirculation pumps and jet pumps, 3-element feedwater control.",
        SmrSecondary => "Steam and turbine: MSIVs, turbine control and bypass valves, SRVs and ADS, condenser and generator.",
        SmrEccs => {
            "ECCS and containment: RCIC, HPCF, core spray, RHR (LPCI, shutdown cooling, pool cooling, sprays), SLC, the drywell and the nitrogen-inerted suppression pool, and the filtered vent."
        }
        SmrElectrical => {
            "SBR-1 electrical and RPS: off-site supply, the 1E divisions and their diesels, DC batteries, the reactor protection system logic and the mode switch."
        }
        SmrSamg => {
            "Severe accident management: SAMG status (SAG-1 to SAG-6, SCG-1), portable fire engines and power trucks, containment flooding, filtered venting and hydrogen control."
        }
        SmrFuel => "Fuel cycle and outage: burnup, cycle length, refuelling outage steps and shutdown cooling.",
        SmrProcedures => "SBR-1 operating and emergency procedures with their steps.",
        SmrReports | ColReports | Reports => "Event reports written automatically after trips and significant events.",
        RrOverview => {
            "SRR-1 research reactor: mode switch (shutdown, steady state, pulse), rods and the automatic power controller, the wide-range power meter and period, the pulse panel (fire from below 1 kW) and the pool cooling mimic."
        }
        RrExperiments => {
            "SRR-1 experiments: beam ports with their area interlock and shutters, the irradiation positions for I-131 and Sm-153 targets (sent to the isotope laboratory when unloaded) and the pneumatic rabbit."
        }
        Overview => "LSC tokamak plant overview: the machine, its supplies and the pulse cycle.",
        Plasma | Profiles | Equilibrium | Stability | Pcs => {
            "Tokamak plasma displays: current, shape, profiles, stability margins and the plasma control system."
        }
        Hcd | Fuel | Magnets | Vacuum | Cooling | Electrical | Safety | Power => {
            "Tokamak plant systems: heating and current drive, fuelling and exhaust, magnets and cryogenics, vacuum, cooling, electrical supplies, confinement and the power plant."
        }
        Protection | TechSpecs | Procedures | Maintenance => "Tokamak protection, technical specifications, procedures and maintenance work orders.",
        Settings => "Display, accessibility and audio settings.",
        ColOverview | ColBeam | ColMagnets | ColProtection | ColExperiments | ColPhysics | ColSns => {
            "HCR-18 collider displays: ring overview, beams, superconducting magnets, machine protection, the experiments and the HSN-1 neutron source."
        }
    }
}

/// The F1 help window.
pub fn window(ctx: &egui::Context, st: &mut St) {
    let Some(d) = st.help else { return };
    let mut open = true;
    let mut manual = false;
    egui::Window::new(t!("HELP"))
        .id(egui::Id::unique("help_window"))
        .open(&mut open)
        .collapsible(false)
        .default_width(460.0)
        .anchor(Align2::RIGHT_TOP, Vec2::new(-340.0, 90.0))
        .show(ctx, |ui| {
            ui.label(RichText::new(t!(d.title())).font(style::prop(15.0)).strong());
            ui.add_space(4.0);
            ui.label(tr(context(d)));
            ui.add_space(8.0);
            ui.label(RichText::new(t!("Keys: F1 help, F9 silence, Shift+F9 acknowledge, Ctrl+F2..F7 facilities, Tab / Shift+Tab move between controls, Enter or Space to press, Esc closes dialogs.")).font(style::prop(10.5)).color(st.pal.ink2));
            if ui.button(t!("OPEN THE MANUAL")).clicked() {
                manual = true;
            }
        });
    if manual {
        st.disp = Disp::Manual;
        st.help = None;
    } else if !open {
        st.help = None;
    }
}

/// Sections of a Markdown document: (title, body lines).
pub fn sections(md: &str) -> Vec<(String, Vec<&str>)> {
    let mut out: Vec<(String, Vec<&str>)> = Vec::new();
    let mut code = false;
    for line in md.lines() {
        if line.trim_start().starts_with("```") {
            code = !code;
        }
        if !code && (line.starts_with("# ") || line.starts_with("## ")) {
            out.push((line.trim_start_matches('#').trim().to_string(), Vec::new()));
            continue;
        }
        if out.is_empty() {
            out.push((String::new(), Vec::new()));
        }
        if let Some(last) = out.last_mut() {
            last.1.push(line);
        }
    }
    out
}

fn inline(s: &str) -> String {
    s.replace("**", "").replace('`', "")
}

/// Render a small Markdown subset: headings, bullets, code blocks, tables.
fn render(ui: &mut Ui, lines: &[&str]) {
    let mut code = false;
    for l in lines {
        if l.trim_start().starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            ui.label(RichText::new(*l).font(style::mono(11.5)));
        } else if let Some(h) = l.strip_prefix("### ") {
            ui.add_space(6.0);
            ui.label(RichText::new(inline(h)).font(style::prop(14.0)).strong());
        } else if let Some(b) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            ui.horizontal_wrapped(|ui| {
                ui.label("•");
                ui.label(inline(b));
            });
        } else if l.starts_with('|') {
            if !l.contains("---") {
                ui.label(RichText::new(inline(l)).font(style::mono(11.0)));
            }
        } else if l.trim().is_empty() {
            ui.add_space(4.0);
        } else {
            ui.label(inline(l));
        }
    }
}

/// The manual viewer.
pub fn manual(ui: &mut Ui, st: &mut St) {
    let md = if lang() == Lang::Ja { MANUAL_JA } else { MANUAL_EN };
    let secs = sections(md);
    st.manual_sec = st.manual_sec.min(secs.len().saturating_sub(1));
    ui.columns(2, |c| {
        let (a, b) = c.split_at_mut(1);
        let a = &mut a[0];
        let b = &mut b[0];
        a.label(RichText::new(t!("CONTENTS")).strong());
        egui::ScrollArea::vertical().id_salt("man_toc").show(a, |ui| {
            for (i, (title, _)) in secs.iter().enumerate() {
                let t = if title.is_empty() { t!("Introduction") } else { title.clone() };
                if ui.selectable_label(st.manual_sec == i, t!(t)).clicked() {
                    st.manual_sec = i;
                }
            }
        });
        if let Some((title, body)) = secs.get(st.manual_sec) {
            b.label(RichText::new(t!(title)).font(style::prop(17.0)).strong());
            egui::ScrollArea::vertical().id_salt("man_body").show(b, |ui| {
                render(ui, body);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manuals_have_matching_sections() {
        let en = sections(MANUAL_EN);
        let ja = sections(MANUAL_JA);
        assert!(en.len() >= 8, "{}", en.len());
        assert_eq!(en.len(), ja.len(), "the Japanese manual follows the English one section by section");
    }
}
