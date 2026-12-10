//! SBR-1 (boiling water reactor) scenarios.
use super::{
    Desk, Failure, Kind, ModeSwitch, ObjKind, Objective, RhrMode, ScenarioDef, Site, SiteCommand, SmrCommand, SmrMalfunction, Step, TurbineState, cmd,
    smr_core_damaged, smr_hot_standby,
};
use crate::smr::{L1, L2, L3, L8, PortTarget, PortableKind};

fn smr(c: SmrCommand) -> SiteCommand {
    SiteCommand::Smr(c)
}

fn inject(s: &mut Site, m: SmrMalfunction) {
    cmd(s, smr(SmrCommand::Inject(m)));
}

/// Inside the exclusion region of the power-flow map.
pub(super) fn in_exclusion(s: &Site) -> bool {
    s.smr.v.stability >= 1.0
}

fn pool_above_hctl(s: &Site) -> bool {
    s.smr.cont.pool_t > crate::smr::view::hctl(s.smr.p)
}

/// SBO with RCIC lost, run on the reactor alone until the core is melting.
fn melt_in_progress(s: &mut Site) {
    s.smr.inject(SmrMalfunction::Sbo);
    s.smr.inject(SmrMalfunction::RcicTrip);
    s.smr.inject(SmrMalfunction::HpcfFail);
    let t0 = s.smr.t;
    while s.smr.sa.core_damage < 0.03 && s.smr.t - t0 < 12.0 * 3600.0 {
        s.smr.step(false);
    }
    // re-align the reactor's clock with the site
    let shift = s.smr.t - s.tok.t;
    s.smr.t = s.tok.t;
    for e in &mut s.smr.log.entries {
        e.t -= shift;
    }
    s.smr.info.pending.clear();
    s.smr.trip_time -= shift;
    // portable batteries brought to the control room: enough DC for the SRV solenoids
    s.smr.elec.battery = s.smr.elec.battery.max(0.3);
    s.smr.elec.load_shed = true;
}

pub(super) static SCENARIOS: &[ScenarioDef] = &[
    ScenarioDef {
        id: "T3-SBR-SCRAM",
        title: "SBR-1: turbine trip and scram response",
        kind: Kind::Training,
        desk: Desk::Smr,
        difficulty: 2,
        brief: "SBR-1 is at rated power in RUN. The turbine is about to trip. Carry out the immediate actions of the \
RPV control procedure: verify the scram (all rods in), place the mode switch in SHUTDOWN, watch the level shrink \
and recover on feedwater, check that the bypass valves are holding pressure and deal with the annunciator.",
        time_limit: 1800.0,
        setup: |s| {
            s.advance(10.0);
        },
        steps: &[
            Step {
                text: "Verify the scram: all rods in",
                hint: "SBR-1 > Reactor: rod display all 00, APRMs downscale. If not, ATWS procedure.",
                done: |s| s.smr.tripped && s.smr.rods.all_in(),
            },
            Step {
                text: "Mode switch to SHUTDOWN",
                hint: "Reactor: mode switch SHUTDOWN (point and call). Prevents rod withdrawal.",
                done: |s| s.smr.mode == ModeSwitch::Shutdown,
            },
            Step {
                text: "Level back above L3 on feedwater",
                hint: "RPV: the level shrinks below L3 after the scram; feedwater recovers it. Do not overfeed to L8.",
                done: |s| s.smr.level > L3 + 0.2 && s.t() - s.smr.trip_time > 30.0,
            },
            Step {
                text: "Silence and acknowledge the annunciator",
                hint: "Annunciator: SILENCE, then ACK. Note the first-out window.",
                done: |s| !s.smr.ann.bell,
            },
            Step {
                text: "Pressure controlled without the SRVs",
                hint: "Steam: the bypass valves hold the pressure set point; cold feedwater pulls pressure down. No SRV open.",
                done: |s| (6.0..7.3).contains(&s.smr.p) && s.smr.w_steam.srv < 0.1 && s.t() - s.smr.trip_time > 120.0,
            },
        ],
        objectives: &[
            Objective {
                text: "All rods in within 10 s of the scram",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, _| s.smr.tripped && s.smr.rods.all_in() && s.t() - s.smr.trip_time < 10.0,
            },
            Objective { text: "Level never below L2", points: 25, kind: ObjKind::Avoid, check: |s, _| s.smr.level < L2 },
            Objective { text: "Level never above L8", points: 25, kind: ObjKind::Avoid, check: |s, _| s.smr.level > L8 },
            Objective { text: "No ECCS initiation", points: 30, kind: ObjKind::Avoid, check: |s, _| s.smr.eccs.init },
        ],
        timeline: &[(60.0, |s| inject(s, SmrMalfunction::TurbineTrip))],
        failures: &[Failure { text: "SBR-1 fuel damage", cond: smr_core_damaged }],
    },
    ScenarioDef {
        id: "T4-SBR-STARTUP",
        title: "SBR-1: startup from hot standby to 50 %",
        kind: Kind::Training,
        desk: Desk::Smr,
        difficulty: 3,
        brief: "SBR-1 is critical at about 3 % in STARTUP, at 7 MPa with the bypass valves taking the steam and one \
feed pump on single-element control. Roll and synchronise the turbine, switch to RUN, then raise power with control \
rods and recirculation flow to 50 % (28 MWe) without entering the exclusion region of the power-flow map.",
        time_limit: 3.0 * 3600.0,
        setup: smr_hot_standby,
        steps: &[
            Step {
                text: "Latch the turbine and roll it to speed",
                hint: "Steam: LATCH TURBINE (supervisor). It rolls to 1500 rpm in about 10 minutes.",
                done: |s| s.smr.turbine != TurbineState::Tripped,
            },
            Step {
                text: "Synchronise the generator",
                hint: "At 1500 rpm: CLOSE GENERATOR BREAKER (supervisor).",
                done: |s| s.smr.turbine == TurbineState::Online,
            },
            Step {
                text: "Raise power above 5 % with rods",
                hint: "Reactor: withdraw the selected group notch by notch; APRMs above 5 %.",
                done: |s| s.smr.aprm() > 6.0,
            },
            Step {
                text: "Mode switch to RUN",
                hint: "Reactor: mode switch RUN (supervisor). Needs APRMs above 5 % and 5.9 MPa.",
                done: |s| s.smr.mode == ModeSwitch::Run,
            },
            Step { text: "Load to 10 MWe", hint: "Raise the load set point; withdraw rods so the reactor makes the steam.", done: |s| s.smr.p_e >= 10.0 },
            Step {
                text: "Feedwater to three-element control",
                hint: "Feedwater: THREE ELEMENT above 25 % steam flow.",
                done: |s| s.smr.fwc.three_element && s.smr.fwc.auto,
            },
            Step {
                text: "50 % power: 28 MWe",
                hint: "Rods to the 60 % rod line, then recirculation flow up. Watch the power-flow map.",
                done: |s| s.smr.p_e >= 28.0,
            },
        ],
        objectives: &[
            Objective {
                text: "Generator on line within 45 minutes",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, e| e < 2700.0 && s.smr.turbine == TurbineState::Online,
            },
            Objective { text: "50 % power reached", points: 30, kind: ObjKind::Achieve, check: |s, _| s.smr.p_e >= 28.0 },
            Objective { text: "No scram", points: 25, kind: ObjKind::Avoid, check: |s, _| s.smr.tripped },
            Objective { text: "Never in the exclusion region", points: 15, kind: ObjKind::Avoid, check: |s, _| in_exclusion(s) },
            Objective { text: "Thermal limits respected (MFLCPR below 1.0)", points: 10, kind: ObjKind::Avoid, check: |s, _| s.smr.v.mflcpr > 1.0 },
        ],
        timeline: &[],
        failures: &[],
    },
    ScenarioDef {
        id: "C1-SBR-SRV",
        title: "SBR-1: stuck-open safety relief valve",
        kind: Kind::Challenge,
        desk: Desk::Smr,
        difficulty: 3,
        brief: "SBR-1 at rated power. An SRV is about to lift and stay open, dumping steam into the suppression pool. \
Keep the pool inside its limits: pool cooling, a scram before the pool reaches 43 C, a controlled cooldown and \
depressurisation before the pool reaches the heat capacity temperature limit.",
        time_limit: 2.0 * 3600.0,
        setup: |s| s.advance(5.0),
        steps: &[],
        objectives: &[
            Objective {
                text: "Pool cooling started within 10 minutes",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, e| e < 600.0 && s.smr.eccs.rhr.iter().any(|r| r.running && r.mode == RhrMode::Spc),
            },
            Objective {
                text: "Reactor scrammed before the pool reached 43 C",
                points: 25,
                kind: ObjKind::Avoid,
                check: |s, _| s.smr.cont.pool_t > 43.0 && !s.smr.tripped,
            },
            Objective { text: "Pool never above the HCTL", points: 30, kind: ObjKind::Avoid, check: |s, _| pool_above_hctl(s) },
            Objective { text: "Level never below L2", points: 15, kind: ObjKind::Avoid, check: |s, _| s.smr.level < L2 },
            Objective { text: "Reactor below 1 MPa at the end", points: 10, kind: ObjKind::AtEnd, check: |s, _| s.smr.p < 1.0 },
        ],
        timeline: &[(30.0, |s| inject(s, SmrMalfunction::SrvStuck))],
        failures: &[Failure { text: "containment failure", cond: |s| s.smr.cont.failed }],
    },
    ScenarioDef {
        id: "C2-SBR-SBO",
        title: "SBR-1: station blackout",
        kind: Kind::Challenge,
        desk: Desk::Smr,
        difficulty: 5,
        brief: "SBR-1 at rated power. Off-site power is about to go and neither diesel will start. RCIC on the \
battery is all you have. Shed DC loads, keep the core covered, get a power supply truck and a fire engine from the \
emergency equipment yard on the high ground, and depressurise to fire engine injection before RCIC or the battery \
gives out.",
        time_limit: 4.0 * 3600.0,
        setup: |s| s.advance(5.0),
        steps: &[],
        objectives: &[
            Objective { text: "DC loads shed within 30 minutes", points: 15, kind: ObjKind::Achieve, check: |s, e| e < 1800.0 && s.smr.elec.load_shed },
            Objective {
                text: "Power supply truck connected within 2 hours",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, e| e < 7200.0 && s.smr.elec.truck_kva > 0.0,
            },
            Objective {
                text: "Fire engine injection lined up within 3 hours",
                points: 15,
                kind: ObjKind::Achieve,
                check: |s, e| {
                    e < 10_800.0 && s.smr.portable.iter().any(|p| p.target == PortTarget::RpvInjection && p.state == crate::smr::PortState::Connected)
                },
            },
            Objective { text: "No core uncovery", points: 40, kind: ObjKind::Avoid, check: |s, _| s.smr.sa.uncovered > 0.01 },
            Objective { text: "Pool never above the HCTL", points: 10, kind: ObjKind::Avoid, check: |s, _| pool_above_hctl(s) },
        ],
        timeline: &[(30.0, |s| inject(s, SmrMalfunction::Sbo))],
        failures: &[Failure { text: "SBR-1 fuel damage beyond 5 %", cond: smr_core_damaged }],
    },
    ScenarioDef {
        id: "C3-SBR-RPT",
        title: "SBR-1: recirculation pump trip into the instability region",
        kind: Kind::Challenge,
        desk: Desk::Smr,
        difficulty: 4,
        brief: "SBR-1 at rated power on the 100 % rod line. Both recirculation pumps are about to trip on a drive \
power supply fault. On natural circulation the operating point lands deep in the exclusion region of the \
power-flow map, where density-wave oscillations grow. Get out of the region before the oscillations reach the OPRM \
trip, or scram.",
        time_limit: 1800.0,
        setup: |s| s.advance(5.0),
        steps: &[],
        objectives: &[
            Objective {
                text: "Out of the exclusion region within 3 minutes (or shut down)",
                points: 35,
                kind: ObjKind::Achieve,
                check: |s, e| e > 40.0 && e < 220.0 && (!in_exclusion(s) || s.smr.tripped),
            },
            Objective { text: "MCPR safety limit never violated", points: 30, kind: ObjKind::Avoid, check: |s, _| s.smr.bt_time > 0.0 },
            Objective { text: "No OPRM scram (stability controlled by hand)", points: 20, kind: ObjKind::Avoid, check: |s, _| s.smr.rps.oprm },
            Objective {
                text: "Recirculation restored above 40 % flow at the end",
                points: 15,
                kind: ObjKind::AtEnd,
                check: |s, _| s.smr.flow > 0.4 || s.smr.tripped,
            },
        ],
        timeline: &[(30.0, |s| inject(s, SmrMalfunction::RecircTrip))],
        failures: &[Failure { text: "fuel damage", cond: |s| s.smr.sa.clad_failed > 0.01 }],
    },
    ScenarioDef {
        id: "C8-SBR-ATWS",
        title: "SBR-1: MSIV closure with failure to scram",
        kind: Kind::Challenge,
        desk: Desk::Smr,
        difficulty: 5,
        brief: "SBR-1 at rated power. The MSIVs are about to close and the scram discharge volume is full: the rods \
will not go in. Pressure goes to the SRVs and the energy into the suppression pool. Inhibit ADS, inject standby \
liquid control before the pool reaches the boron injection temperature, lower the level to cut power, reset and \
drain for a second scram, and keep the pool under the heat capacity temperature limit.",
        time_limit: 3600.0,
        setup: |s| s.advance(5.0),
        steps: &[],
        objectives: &[
            Objective { text: "ADS inhibited within 3 minutes", points: 15, kind: ObjKind::Achieve, check: |s, e| e < 210.0 && s.smr.ads.inhibit },
            Objective {
                text: "SLC injecting before the pool reaches 49 C",
                points: 30,
                kind: ObjKind::Achieve,
                check: |s, _| s.smr.eccs.slc.iter().any(|x| *x) && s.smr.cont.pool_t < 49.0,
            },
            Objective {
                text: "Reactor below 5 % within 20 minutes",
                points: 25,
                kind: ObjKind::Achieve,
                check: |s, e| e < 1230.0 && s.smr.aprm() < 5.0 && e > 60.0,
            },
            Objective { text: "Pool never above the HCTL", points: 20, kind: ObjKind::Avoid, check: |s, _| pool_above_hctl(s) },
            Objective { text: "No fuel damage", points: 10, kind: ObjKind::Avoid, check: |s, _| s.smr.sa.clad_failed > 0.0 },
        ],
        timeline: &[(25.0, |s| inject(s, SmrMalfunction::AtwsHydraulic)), (30.0, |s| inject(s, SmrMalfunction::MsivClosure))],
        failures: &[Failure { text: "containment failure", cond: |s| s.smr.cont.failed }],
    },
    ScenarioDef {
        id: "C9-SBR-LOFW",
        title: "SBR-1: loss of feedwater, RCIC trips",
        kind: Kind::Challenge,
        desk: Desk::Smr,
        difficulty: 4,
        brief: "SBR-1 at rated power. Both feed pumps are about to trip, RCIC will trip on overspeed when it starts \
and HPCF is out for maintenance. Restore high-pressure injection (reset RCIC at the trip throttle valve) or, if \
level cannot be held above the top of the fuel, depressurise with ADS and inject at low pressure.",
        time_limit: 2.0 * 3600.0,
        setup: |s| {
            s.advance(5.0);
            inject(s, SmrMalfunction::RcicTrip);
            inject(s, SmrMalfunction::HpcfFail);
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "Injection restored within 15 minutes (RCIC or low pressure)",
                points: 30,
                kind: ObjKind::Achieve,
                check: |s, e| e < 930.0 && e > 40.0 && s.smr.eccs_injection() > 5.0,
            },
            Objective { text: "No core uncovery", points: 40, kind: ObjKind::Avoid, check: |s, _| s.smr.sa.uncovered > 0.01 },
            Objective { text: "Level between L1 and L8 at the end", points: 20, kind: ObjKind::AtEnd, check: |s, _| (L1..L8).contains(&s.smr.level) },
            Objective {
                text: "No unnecessary depressurisation (ADS) while RCIC can be restored",
                points: 10,
                kind: ObjKind::Avoid,
                check: |s, _| s.smr.ads.actuated && s.smr.level > L1,
            },
        ],
        timeline: &[(30.0, |s| inject(s, SmrMalfunction::FeedwaterLoss))],
        failures: &[Failure { text: "SBR-1 fuel damage beyond 5 %", cond: smr_core_damaged }],
    },
    ScenarioDef {
        id: "C10-SBR-MELT",
        title: "SBR-1: recover from a melt in progress",
        kind: Kind::Challenge,
        desk: Desk::Smr,
        difficulty: 5,
        brief: "Station blackout with RCIC lost: the core has been uncovered and is melting. The technical support \
centre hands you the plant at SAMG entry. Depressurise, get water into the vessel with fire engines and the fire \
protection cross-tie, restore power with the trucks, flood the pedestal if the melt reaches the lower head, and \
protect the containment with the filtered vent. Every minute counts.",
        time_limit: 3.0 * 3600.0,
        setup: melt_in_progress,
        steps: &[],
        objectives: &[
            Objective { text: "Reactor below 1 MPa within 20 minutes (SAG-1)", points: 15, kind: ObjKind::Achieve, check: |s, e| e < 1200.0 && s.smr.p < 1.0 },
            Objective {
                text: "Water into the vessel within 45 minutes (SAG-2)",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, e| e < 2700.0 && s.smr.eccs_injection() > 5.0,
            },
            Objective { text: "Melt stopped in the vessel (no vessel failure)", points: 25, kind: ObjKind::Avoid, check: |s, _| s.smr.sa.vessel_failed },
            Objective { text: "Core damage held below 40 %", points: 15, kind: ObjKind::Avoid, check: |s, _| s.smr.sa.core_damage > 0.4 },
            Objective { text: "No reactor building hydrogen explosion", points: 10, kind: ObjKind::Avoid, check: |s, _| s.smr.cont.rb_damaged },
            Objective { text: "Release below 1e14 Bq iodine-131 equivalent", points: 15, kind: ObjKind::AtEnd, check: |s, _| s.smr.source.env[0] < 1e14 },
        ],
        timeline: &[],
        failures: &[Failure { text: "primary containment failure", cond: |s| s.smr.cont.failed }],
    },
    ScenarioDef {
        id: "C12-SBR-OFFSITE",
        title: "Off-site response: snow, a melt and the island's people",
        kind: Kind::Challenge,
        desk: Desk::Supervisor,
        difficulty: 4,
        brief: "A January night. SBR-1 lost all AC power and its core is melting; the plant team is working the SAMGs. \
You run the emergency control centre. Classify and declare, make the Article 10 and Article 15 notifications on \
time (the regulator watches the plant data link), get buses, stable iodine and police traffic control moving for \
the PAZ and UPZ, keep the callers informed and report a provisional INES rating. 30 cm of snow on the roads; the \
mountain passes are closing.",
        time_limit: 3.0 * 3600.0,
        setup: |s| {
            melt_in_progress(s);
            s.u.svc.weather.snow_cm = 30.0;
            s.site_event(crate::site::events::SiteEvent::SnowStorm(3.0));
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "Emergency class declared within 15 minutes",
                points: 15,
                kind: ObjKind::Achieve,
                check: |s, e| e < 900.0 && s.u.ecc.declared >= 2,
            },
            Objective {
                text: "No emergency found by the regulator before the site reported it",
                points: 20,
                kind: ObjKind::Avoid,
                check: |s, _| s.off.late_notifications > 0,
            },
            Objective {
                text: "Buses requested within 30 minutes",
                points: 10,
                kind: ObjKind::Achieve,
                check: |s, e| e < 1800.0 && s.off.calls.iter().any(|c| c.kind == crate::offsite::CallKind::RequestBuses),
            },
            Objective {
                text: "UPZ stable iodine distribution requested within 30 minutes",
                points: 10,
                kind: ObjKind::Achieve,
                check: |s, e| e < 1800.0 && s.off.iodine_upz_at.is_some(),
            },
            Objective { text: "No call left ringing out", points: 10, kind: ObjKind::Avoid, check: |s, _| s.off.calls.iter().any(|c| c.missed) },
            Objective {
                text: "Provisional INES reported within one level",
                points: 15,
                kind: ObjKind::AtEnd,
                check: |s, _| s.off.ines_reported.is_some_and(|(l, _)| l.abs_diff(s.off.ines_max) <= 1),
            },
            Objective {
                text: "PAZ residents on their way out by the end",
                points: 20,
                kind: ObjKind::AtEnd,
                check: |s, _| f64::from(s.off.zone_left(crate::offsite::Zone::Paz)) >= 0.9 * f64::from(s.off.zone_pop(crate::offsite::Zone::Paz)),
            },
        ],
        timeline: &[],
        failures: &[],
    },
];

#[allow(dead_code)]
fn unused(_: PortableKind, _: f64) {
    let _ = (L1, L2);
}
