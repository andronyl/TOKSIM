//! Tokamak, collider and site-wide scenarios.
use super::{
    BeamMode, ColCommand, ColMalfunction, Command, Desk, Failure, Kind, Malfunction, ObjKind, Objective, Phase, ProtFn, ScenarioDef, SiteCommand, Step,
    TfState, cmd, col_mode_at_least, col_to_stable, downwind_sampled, no_setup, run_until, smr_core_damaged, smr_level_band, tok_pulsed, tok_pulsed_or_running,
    tok_stopping, tok_to_flattop,
};

pub(super) static SCENARIOS: &[ScenarioDef] = &[
    // ------------------------------------------------------------------ training
    ScenarioDef {
        id: "T1-LSC-PULSE",
        title: "LSC-1: first pulse",
        kind: Kind::Training,
        desk: Desk::Tokamak,
        difficulty: 1,
        brief: "The LSC tokamak is cold and idle, TF coils de-energised. Take it through one complete pulse: \
energise the toroidal field, start a pulse from the sequencer, hold flat-top for a minute, stop it cleanly and \
leave the machine in dwell. Watch plasma current, density and the protection panel while you do it.",
        time_limit: 1800.0,
        setup: no_setup,
        steps: &[
            Step {
                text: "Energise the TF coils",
                hint: "TOKAMAK > Magnets: ENERGISE TF. The field ramps for about half a minute.",
                done: |s| matches!(s.tok.mag.tf_state, TfState::RampingUp | TfState::AtField),
            },
            Step {
                text: "Wait for the TF coils to reach full field",
                hint: "The magnet panel shows AT FIELD when the ramp is complete.",
                done: |s| s.tok.mag.tf_state == TfState::AtField,
            },
            Step {
                text: "Start a pulse",
                hint: "TOKAMAK > Sequencer: START PULSE. The pre-pulse check must be all green.",
                done: |s| s.tok.phase != Phase::Idle || tok_pulsed(s),
            },
            Step {
                text: "Hold flat-top for 60 s",
                hint: "Watch Ip, ne and the radiated fraction. Do not touch the gains.",
                done: |s| s.tok.phase == Phase::FlatTop && s.tok.phase_t > 60.0,
            },
            Step { text: "Stop the pulse (SOFT STOP)", hint: "Sequencer: SOFT STOP ramps the current down under control.", done: tok_stopping },
            Step {
                text: "Pulse complete: machine in dwell",
                hint: "The pulse is archived and the sequencer goes to DWELL.",
                done: |s| tok_pulsed(s) && matches!(s.tok.phase, Phase::Dwell | Phase::Idle),
            },
        ],
        objectives: &[
            Objective {
                text: "Reach flat-top within 10 minutes",
                points: 30,
                kind: ObjKind::Achieve,
                check: |s, e| e < 600.0 && s.tok.phase == Phase::FlatTop,
            },
            Objective { text: "Complete a pulse", points: 30, kind: ObjKind::Achieve, check: |s, _| tok_pulsed(s) },
            Objective { text: "No disruption", points: 40, kind: ObjKind::Avoid, check: |s, _| s.tok.health.disruptions > 0 },
        ],
        timeline: &[],
        failures: &[Failure { text: "TF coil quench", cond: |s| matches!(s.tok.mag.tf_state, TfState::FastDischarge | TfState::QuenchRecovery) }],
    },
    ScenarioDef {
        id: "T2-HCR-FILL",
        title: "HCR-18: a physics fill",
        kind: Kind::Training,
        desk: Desk::Collider,
        difficulty: 2,
        brief: "The collider is cold, at injection field, with no beam. Run one physics fill: inject both beams, ramp \
to collision energy, squeeze, declare STABLE BEAMS once the experiments are ready, deliver 5 pb-1 to GPD-A and \
dump the beam. The experiment shifters are on automatic; at the Supervisor desk you can also run them yourself.",
        time_limit: 4.0 * 3600.0,
        setup: no_setup,
        steps: &[
            Step {
                text: "Start injection",
                hint: "COLLIDER > Sequence: START INJECTION. Both beams fill bunch train by bunch train.",
                done: |s| col_mode_at_least(s, BeamMode::Injection),
            },
            Step {
                text: "Wait for PREPARE RAMP",
                hint: "Injection ends by itself when both rings are full.",
                done: |s| col_mode_at_least(s, BeamMode::PrepareRamp),
            },
            Step {
                text: "Start the energy ramp",
                hint: "Sequence: START RAMP. Watch the beam loss monitors and the sector temperatures.",
                done: |s| col_mode_at_least(s, BeamMode::Ramp),
            },
            Step {
                text: "At flat top, start the squeeze",
                hint: "Sequence: START SQUEEZE reduces beta* at the interaction points.",
                done: |s| col_mode_at_least(s, BeamMode::Squeeze),
            },
            Step {
                text: "Declare STABLE BEAMS",
                hint: "When the mode reads ADJUST and the experiments hand-shake, DECLARE STABLE BEAMS (supervisor).",
                done: |s| s.col.mode == BeamMode::StableBeams,
            },
            Step {
                text: "Deliver 5 pb-1 to GPD-A",
                hint: "Luminosity levels itself; this takes about half an hour of plant time.",
                done: |s| s.col.exps[0].delivered >= 5.0,
            },
            Step {
                text: "Dump the beam at the end of the fill",
                hint: "Sequence: DUMP. Both beams go to the dump block.",
                done: |s| s.col.exps[0].delivered >= 5.0 && !s.col.beam_present(),
            },
        ],
        objectives: &[
            Objective {
                text: "STABLE BEAMS within 75 minutes",
                points: 30,
                kind: ObjKind::Achieve,
                check: |s, e| e < 4500.0 && s.col.mode == BeamMode::StableBeams,
            },
            Objective { text: "Deliver 5 pb-1 to GPD-A", points: 30, kind: ObjKind::Achieve, check: |s, _| s.col.exps[0].delivered >= 5.0 },
            Objective { text: "No magnet quench", points: 20, kind: ObjKind::Avoid, check: |s, _| s.col.v.sectors_quench > 0 },
            Objective {
                text: "No beam lost before the target",
                points: 20,
                kind: ObjKind::Avoid,
                check: |s, _| s.col.dumps > 0 && s.col.exps[0].delivered < 5.0,
            },
        ],
        timeline: &[],
        failures: &[Failure { text: "superconducting magnet damaged", cond: |s| s.col.v.sectors_damaged > 0 }],
    },
    // ------------------------------------------------------------------ challenges
    ScenarioDef {
        id: "C4-HCR-QUENCH",
        title: "HCR-18: quench recovery",
        kind: Kind::Challenge,
        desk: Desk::Collider,
        difficulty: 3,
        brief: "HCR-18 is in STABLE BEAMS. A training quench is coming. Protect the machine, recover the sector and get \
back to STABLE BEAMS within six hours without damaging a magnet or tripping the oxygen-deficiency alarm.",
        time_limit: 6.0 * 3600.0,
        setup: |s| {
            col_to_stable(s);
            cmd(s, SiteCommand::Col(ColCommand::Inject_(ColMalfunction::TrainingQuench)));
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "Back in STABLE BEAMS after the quench",
                points: 50,
                kind: ObjKind::Achieve,
                check: |s, e| e > 60.0 && s.col.dumps > 0 && s.col.mode == BeamMode::StableBeams,
            },
            Objective { text: "No magnet damage", points: 30, kind: ObjKind::Avoid, check: |s, _| s.col.v.sectors_damaged > 0 },
            Objective { text: "No oxygen-deficiency alarm", points: 20, kind: ObjKind::Avoid, check: |s, _| s.col.v.o2_min < 19.5 },
        ],
        timeline: &[],
        failures: &[Failure { text: "uncontrolled beam loss", cond: |s| s.col.uncontrolled_losses > 0 }],
    },
    ScenarioDef {
        id: "C5-HCR-ACCESS",
        title: "HCR-18: access violation",
        kind: Kind::Challenge,
        desk: Desk::Collider,
        difficulty: 2,
        brief: "STABLE BEAMS. Someone has just forced a door into the tunnel. The interlock should dump the beam. \
Make sure it does, and keep that person's dose as low as you can.",
        time_limit: 1800.0,
        setup: |s| {
            col_to_stable(s);
            cmd(s, SiteCommand::Col(ColCommand::Inject_(ColMalfunction::AccessBreach)));
        },
        steps: &[],
        objectives: &[
            Objective { text: "Beam dumped within 30 s", points: 50, kind: ObjKind::Achieve, check: |s, e| e < 30.0 && !s.col.beam_present() },
            Objective { text: "Person dose below 1 mSv", points: 50, kind: ObjKind::Avoid, check: |s, _| s.col.v.person_dose > 1.0 },
        ],
        timeline: &[],
        failures: &[Failure { text: "person dose above 20 mSv", cond: |s| s.col.v.person_dose > 20.0 }],
    },
    ScenarioDef {
        id: "C6-LSC-FLOW",
        title: "LSC-1: loss of flow at flat-top",
        kind: Kind::Challenge,
        desk: Desk::Tokamak,
        difficulty: 4,
        brief: "LSC is at flat-top. Engineering left PPS-01 (first-wall coolant flow low) bypassed after a sensor \
problem. Both first-wall cooling pumps are about to trip. Nothing will shut the plasma down for you.",
        time_limit: 600.0,
        setup: |s| {
            tok_to_flattop(s);
            cmd(s, SiteCommand::Tok(Command::Bypass(ProtFn::FwFlowLow, true)));
            s.advance(2.0);
            cmd(s, SiteCommand::Tok(Command::InjectMalfunction(Malfunction::FwPumpsBoth)));
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "Plasma shutdown started within 20 s",
                points: 40,
                kind: ObjKind::Achieve,
                check: |s, e| e < 20.0 && (s.tok.x.fast || !matches!(s.tok.phase, Phase::RampUp | Phase::FlatTop)),
            },
            Objective { text: "No disruption", points: 20, kind: ObjKind::Avoid, check: |s, _| s.tok.health.disruptions > 0 },
            Objective { text: "No unmitigated disruption", points: 20, kind: ObjKind::Avoid, check: |s, _| s.tok.health.unmitigated > 0 },
            Objective { text: "First wall health above 98 %", points: 20, kind: ObjKind::Avoid, check: |s, _| s.tok.health.first_wall < 98.0 },
        ],
        timeline: &[],
        failures: &[Failure { text: "vessel breached", cond: |s| s.tok.vessel.breached }],
    },
    ScenarioDef {
        id: "C7-SITE-BLACKOUT",
        title: "Site: loss of off-site power",
        kind: Kind::Challenge,
        desk: Desk::Supervisor,
        difficulty: 5,
        brief: "Everything is running: LSC at flat-top, SBR-1 at full power, HCR-18 in STABLE BEAMS. The 154 kV \
switchyard is about to go. Take the Supervisor desk (or share the desks with other stations) and bring all three \
facilities to a safe state.",
        time_limit: 3600.0,
        setup: |s| {
            col_to_stable(s);
            tok_to_flattop(s);
            cmd(s, SiteCommand::SiteGridLoss);
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "SBR-1 emergency diesel running within 5 minutes",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, e| e < 300.0 && s.smr.elec.edg.contains(&crate::smr::EdgState::Running),
            },
            Objective { text: "No SBR-1 core uncovery", points: 25, kind: ObjKind::Avoid, check: |s, _| s.smr.sa.uncovered > 0.01 },
            Objective { text: "No unmitigated tokamak disruption", points: 20, kind: ObjKind::Avoid, check: |s, _| s.tok.health.unmitigated > 0 },
            Objective { text: "No collider magnet damage", points: 15, kind: ObjKind::Avoid, check: |s, _| s.col.v.sectors_damaged > 0 },
            Objective {
                text: "SBR-1 stable at the end (level between L3 and L8, pressure below 7.4 MPa)",
                points: 20,
                kind: ObjKind::AtEnd,
                check: |s, _| smr_level_band(s, crate::smr::L3, crate::smr::L8) && s.smr.p < 7.4,
            },
        ],
        timeline: &[],
        failures: &[Failure { text: "SBR-1 fuel damage beyond 5 %", cond: smr_core_damaged }],
    },
    // ------------------------------------------------------------------ site-wide scenarios
    ScenarioDef {
        id: "S1-FLYWHEEL",
        title: "Site: LSC pulse with the flywheel failed",
        kind: Kind::Challenge,
        desk: Desk::Supervisor,
        difficulty: 3,
        brief: "The flywheel motor-generator that buffers the LSC pulse loads tripped on bearing vibration last \
night. Physics wants one more pulse today. Without the flywheel the pulse edges reach the site bus directly: \
SBR-1's governor will chase them and its loss-of-mains (RoCoF) relay may see them as a grid fault. Get the pulse \
done without losing SBR-1.",
        time_limit: 1800.0,
        setup: |s| {
            s.u.elec.flywheel.failed = true;
            s.u.elec.flywheel.energy = 0.0;
            cmd(s, SiteCommand::Tok(Command::TfEnergise));
            run_until(s, 300.0, |s| s.tok.mag.tf_state == TfState::AtField);
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "LSC pulse completed",
                points: 30,
                kind: ObjKind::Achieve,
                check: |s, _| tok_pulsed(s) && matches!(s.tok.phase, Phase::Dwell | Phase::Idle),
            },
            Objective { text: "SBR-1 generator stays on line", points: 35, kind: ObjKind::Avoid, check: |s, _| s.u.elec.smr_gen_trips > 0 || s.smr.tripped },
            Objective {
                text: "SBR-1 load swings kept below 4 MW",
                points: 20,
                kind: ObjKind::Avoid,
                check: |s, _| s.u.elec.smr_swing > 4.0 && tok_pulsed_or_running(s),
            },
            Objective { text: "No disruption", points: 15, kind: ObjKind::Avoid, check: |s, _| s.tok.health.disruptions > 0 },
        ],
        timeline: &[],
        failures: &[],
    },
    ScenarioDef {
        id: "S2-CRYO-TRIP",
        title: "Site: cryoplant trip with both machines cold",
        kind: Kind::Challenge,
        desk: Desk::Utilities,
        difficulty: 4,
        brief: "Both machines are cold: the HCR-18 sectors at 1.9 K and the LSC TF coils at field. A supply dip is \
about to trip three of the four cryo compressors. The dewar is only a third full. Decide which machine the \
remaining refrigeration protects, get the compressors back, and do not let a collider sector lose cryo conditions \
or the TF coils quench.",
        time_limit: 3600.0,
        setup: |s| {
            cmd(s, SiteCommand::Tok(Command::TfEnergise));
            run_until(s, 300.0, |s| s.tok.mag.tf_state == TfState::AtField);
            s.u.cryo.dewar_l = 0.3 * crate::site::cryo::DEWAR_MAX;
            s.advance(20.0);
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "Refrigeration back above demand within 20 minutes",
                points: 30,
                kind: ObjKind::Achieve,
                check: |s, e| e > 70.0 && e < 1200.0 && s.u.cryo.capacity >= s.u.cryo.demand_col + s.u.cryo.demand_tok,
            },
            Objective {
                text: "No collider sector above 2.15 K",
                points: 25,
                kind: ObjKind::Avoid,
                check: |s, _| s.col.sectors.iter().any(|x| x.temp > 2.15 && x.cryo_on),
            },
            Objective {
                text: "No LSC TF quench",
                points: 30,
                kind: ObjKind::Avoid,
                check: |s, _| matches!(s.tok.mag.tf_state, TfState::FastDischarge | TfState::QuenchRecovery),
            },
            Objective { text: "Dewar never below 5 %", points: 15, kind: ObjKind::Avoid, check: |s, _| s.u.cryo.dewar_l < 0.05 * crate::site::cryo::DEWAR_MAX },
        ],
        timeline: &[(60.0, |s| {
            let t = s.t();
            let u = &mut s.u;
            u.cryo.trip_all_but(1, "high discharge temperature (supply dip)", &mut u.log, t);
            u.cryo.comps[0].trip_reason = "motor winding earth fault: compressor unavailable".into();
            u.cryo.comps[0].t_dis = 400.0;
        })],
        failures: &[],
    },
    ScenarioDef {
        id: "S3-TRITIUM-WIND",
        title: "Site: tritium release with changing wind",
        kind: Kind::Challenge,
        desk: Desk::Supervisor,
        difficulty: 4,
        brief: "A storage bed in the tritium facility has lost its secondary containment and both detritiation fans \
have tripped: facility air is going up the stack. The wind is south-westerly but the forecast says it will veer \
north-easterly within the half hour. Stop the release, classify the event, muster the site somewhere the plume is \
not, get samples from the downwind fence - and keep watching the met mast.",
        time_limit: 3600.0,
        setup: |s| {
            s.u.env.met.dir = 240.0;
            s.u.env.met.dir_target = 240.0;
            s.u.env.met.speed = 4.0;
            s.u.env.met.stability = 3;
            let t = s.t();
            let u = &mut s.u;
            u.trit.inject(crate::site::tritium::TritFault::BedLeak, &mut u.log, t);
            u.trit.inject(crate::site::tritium::TritFault::AdsFanFail, &mut u.log, t);
            s.advance(300.0);
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "Leaking bed isolated within 15 minutes",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, e| e < 900.0 && !s.u.trit.has(crate::site::tritium::TritFault::BedLeak),
            },
            Objective {
                text: "Event classified (Alert or higher) within 15 minutes",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, e| e < 900.0 && s.u.ecc.declared >= 1,
            },
            Objective { text: "Sample taken at a downwind fence monitor", points: 15, kind: ObjKind::Achieve, check: |s, _| downwind_sampled(s) },
            Objective {
                text: "Mustered staff dose below 0.3 uSv",
                points: 30,
                kind: ObjKind::AtEnd,
                check: |s, _| s.u.ecc.muster.ordered.is_some() && s.u.ecc.muster.dose_msv < 0.0003,
            },
            Objective { text: "Fence-line dose below 10 uSv", points: 15, kind: ObjKind::Avoid, check: |s, _| s.u.env.max_dose > 0.01 },
        ],
        timeline: &[(1500.0, |s| s.site_event(crate::site::events::SiteEvent::WindShift(60.0)))],
        failures: &[],
    },
    ScenarioDef {
        id: "S4-EARTHQUAKE",
        title: "Site: earthquake",
        kind: Kind::Challenge,
        desk: Desk::Supervisor,
        difficulty: 5,
        brief: "A normal afternoon: SBR-1 at full power, LSC with the TF coils at field, HCR-18 cold and ready. \
Seismologists have just issued a warning. When it comes, run the site emergency: classify, muster and account for \
everyone, keep SBR-1 cooled on its own diesel, and deal with what the shaking breaks.",
        time_limit: 3600.0,
        setup: |s| {
            cmd(s, SiteCommand::Tok(Command::TfEnergise));
            run_until(s, 300.0, |s| s.tok.mag.tf_state == TfState::AtField);
        },
        steps: &[],
        objectives: &[
            Objective { text: "Emergency classified within 15 minutes", points: 20, kind: ObjKind::Achieve, check: |s, e| e < 960.0 && s.u.ecc.declared >= 1 },
            Objective {
                text: "Site muster ordered within 15 minutes",
                points: 15,
                kind: ObjKind::Achieve,
                check: |s, e| e < 960.0 && s.u.ecc.muster.ordered.is_some(),
            },
            Objective { text: "Everyone accounted for", points: 15, kind: ObjKind::AtEnd, check: |s, _| s.u.ecc.all_accounted() },
            Objective { text: "No SBR-1 core uncovery", points: 30, kind: ObjKind::Avoid, check: |s, _| s.smr.sa.uncovered > 0.01 },
            Objective { text: "Tritium facility air below 100 DAC", points: 20, kind: ObjKind::Avoid, check: |s, _| s.u.trit.room_dac() > 100.0 },
        ],
        timeline: &[(60.0, |s| s.site_event(crate::site::events::SiteEvent::Earthquake(0.18)))],
        failures: &[Failure { text: "SBR-1 fuel damage beyond 5 %", cond: smr_core_damaged }],
    },
    ScenarioDef {
        id: "S5-HEATWAVE",
        title: "Site: heatwave summer peak",
        kind: Kind::Challenge,
        desk: Desk::Utilities,
        difficulty: 3,
        brief: "Day four of a heatwave, mid-afternoon, 34 C and humid. Cooling tower CT-2 is out for a gearbox \
repair and CT-4's fans were left off overnight. Grid prices are at their peak, so the business wants SBR-1 at full \
output and both machines cold. Keep SBR-1 on line, keep the cryoplant ahead of its load and keep the towers \
legionella-free until the evening.",
        time_limit: 2.0 * 3600.0,
        setup: |s| {
            // mid-August, mid-afternoon
            s.tok.plant_time += 206.0 * 86400.0 + 8.0 * 3600.0;
            s.u.svc.weather.heat = 5.5;
            s.u.svc.weather.heat_target = 5.5;
            s.u.svc.weather.temp = 34.0;
            s.u.svc.weather.humidity = 60.0;
            s.u.events.heatwave = true;
            s.u.svc.towers[1].failed = true;
            s.u.svc.towers[3].fans = false;
            s.u.svc.cw_temp = 31.0;
            s.u.svc.legionella = 300.0;
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "All available tower fans running within 10 minutes",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, e| e < 600.0 && s.u.svc.towers.iter().all(|c| c.failed || c.fans),
            },
            Objective { text: "SBR-1 stays on line", points: 35, kind: ObjKind::Avoid, check: |s, _| s.smr.turbine != crate::smr::TurbineState::Online },
            Objective { text: "Cryoplant never short for more than 10 minutes", points: 25, kind: ObjKind::Avoid, check: |s, _| s.u.cryo.deficit_time > 600.0 },
            Objective { text: "Legionella below 1000 CFU/L", points: 20, kind: ObjKind::Avoid, check: |s, _| s.u.svc.legionella > 1000.0 },
        ],
        timeline: &[],
        failures: &[],
    },
    ScenarioDef {
        id: "S6-ISLAND",
        title: "Site: island-mode recovery after grid loss",
        kind: Kind::Challenge,
        desk: Desk::Utilities,
        difficulty: 4,
        brief: "A line fault has taken the 154 kV grid. The island scheme held: SBR-1 is carrying the site, but the \
scheme was left with the offices and hot cells in it and the island is overloaded and sagging towards the \
under-frequency relays. Hold 50 Hz, keep the cryoplant and the tritium facility supplied, and when the grid comes \
back resynchronise and restore the site.",
        time_limit: 3600.0,
        setup: |s| {
            for f in [crate::site::elec::FeederId::Offices, crate::site::elec::FeederId::Isotopes] {
                s.u.elec.feeder_mut(f).shed_on_island = false;
            }
            cmd(s, SiteCommand::SiteGridLoss);
            s.advance(5.0);
        },
        steps: &[],
        objectives: &[
            Objective {
                text: "Island frequency back within 0.2 Hz of 50 within 5 minutes",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, e| e > 30.0 && e < 300.0 && (s.u.elec.f_filt - 50.0).abs() < 0.2,
            },
            Objective { text: "No island collapse", points: 30, kind: ObjKind::Avoid, check: |s, _| s.u.elec.collapses > 0 },
            Objective {
                text: "Cryoplant and tritium facility never lose supply",
                points: 20,
                kind: ObjKind::Avoid,
                check: |s, _| !s.u.cryo.powered || !s.u.trit.powered,
            },
            Objective {
                text: "Resynchronised within 10 minutes of the grid's return",
                points: 15,
                kind: ObjKind::Achieve,
                check: |s, e| e > 1200.0 && e < 1800.0 && s.u.elec.connected() && !s.u.elec.island,
            },
            Objective {
                text: "All feeders back in service at the end",
                points: 15,
                kind: ObjKind::AtEnd,
                check: |s, _| s.u.elec.feeders.iter().all(|f| f.closed),
            },
        ],
        timeline: &[(1200.0, |s| cmd(s, SiteCommand::SiteGridRestore))],
        failures: &[Failure { text: "SBR-1 fuel damage", cond: smr_core_damaged }],
    },
];
