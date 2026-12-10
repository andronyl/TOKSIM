//! SRR-1 (pool research reactor) scenarios.
use super::{Desk, Failure, Kind, ObjKind, Objective, ScenarioDef, Site, SiteCommand, Step, cmd};
use crate::rr::{ResearchReactor, RrCommand, RrMalfunction, RrMode};
use crate::site::isotopes::Product;

fn rr_cmd(s: &mut Site, c: RrCommand) {
    cmd(s, SiteCommand::Rr(c));
}

pub(super) static SCENARIOS: &[ScenarioDef] = &[
    ScenarioDef {
        id: "T5-SRR-PULSE",
        title: "SRR-1: a $2.00 pulse",
        kind: Kind::Training,
        desk: Desk::ResearchReactor,
        difficulty: 2,
        brief: "SRR-1 is in PULSE mode at source level, just subcritical. A fuel-temperature experiment needs one \
$2.00 pulse. Beam port BP-1 is still open for radiography: close it first, since a pulse with a beam shutter \
open would expose the beam area. Set the preset, fire the transient rod (point and call), verify the scram at \
the end of the pulse, reset it and return the reactor to STEADY STATE.",
        time_limit: 1800.0,
        setup: |s| {
            s.rr = ResearchReactor::pulse_ready(5);
            s.rr.ports[0].open = true;
            s.rr.pulse_preset = 1.0;
            s.advance(10.0);
        },
        steps: &[
            Step { text: "Close the beam port BP-1 shutter", hint: "SRR-1 > Experiments: BP-1 shutter CLOSE.", done: |s| s.rr.ports.iter().all(|p| !p.open) },
            Step { text: "Set the pulse preset to $2.00", hint: "SRR-1 > Reactor: pulse preset $2.00.", done: |s| (s.rr.pulse_preset - 2.0).abs() < 0.03 },
            Step { text: "Fire the transient rod", hint: "SRR-1 > Reactor: FIRE (supervisor). Power below 1 kW.", done: |s| s.rr.pulses >= 1 },
            Step { text: "Verify the end-of-pulse scram and reset it", hint: "All rods in; SCRAM RESET.", done: |s| s.rr.pulses >= 1 && !s.rr.scrammed },
            Step { text: "Return to STEADY STATE mode", hint: "Mode switch STEADY STATE.", done: |s| s.rr.pulses >= 1 && s.rr.mode == RrMode::Steady },
        ],
        objectives: &[
            Objective { text: "Pulse peak above 500 MW", points: 30, kind: ObjKind::Achieve, check: |s, _| s.rr.last_pulse.peak_mw > 500.0 },
            Objective { text: "Peak fuel temperature below 600 C", points: 30, kind: ObjKind::Avoid, check: |s, _| s.rr.last_pulse.peak_fuel > 600.0 },
            Objective {
                text: "No pulse with a beam shutter open",
                points: 20,
                kind: ObjKind::Avoid,
                check: |s, _| s.rr.fired_at.is_some() && s.rr.ports.iter().any(|p| p.open),
            },
            Objective { text: "Pool below 40 C at the end", points: 20, kind: ObjKind::AtEnd, check: |s, _| s.rr.t_pool < 40.0 },
        ],
        failures: &[Failure { text: "SRR-1 fuel damage", cond: |s| s.rr.t_fuel > 950.0 }],
        timeline: &[],
    },
    ScenarioDef {
        id: "C11-SRR-LEAK",
        title: "SRR-1: pool level falling",
        kind: Kind::Challenge,
        desk: Desk::ResearchReactor,
        difficulty: 3,
        brief: "SRR-1 is at 2 MW with an I-131 target in the central thimble and Sm-153 in the rotary rack. \
The primary loop runs under the reactor hall floor. Respond to anything that happens: protect the core and \
the people on the reactor bridge, and leave the pool full.",
        time_limit: 3600.0,
        setup: |s| {
            s.rr = ResearchReactor::at_power(5, 2000.0);
            rr_cmd(s, RrCommand::Load(0, Product::I131));
            rr_cmd(s, RrCommand::Load(1, Product::Sm153));
            s.advance(10.0);
        },
        steps: &[],
        objectives: &[
            Objective { text: "Never critical with the pool below 6.3 m", points: 30, kind: ObjKind::Avoid, check: |s, _| s.rr.level < 6.3 && !s.rr.scrammed },
            Objective {
                text: "Primary loop isolated within 10 min of the leak",
                points: 25,
                kind: ObjKind::Achieve,
                check: |s, e| !s.rr.pump && s.rr.has(RrMalfunction::PoolLeak) && e < 720.0,
            },
            Objective {
                text: "Pool makeup on within 10 min of the leak",
                points: 20,
                kind: ObjKind::Achieve,
                check: |s, e| s.rr.makeup && s.rr.has(RrMalfunction::PoolLeak) && e < 720.0,
            },
            Objective { text: "Pool level back above 6.8 m at the end", points: 25, kind: ObjKind::AtEnd, check: |s, _| s.rr.level > 6.8 },
        ],
        failures: &[Failure { text: "SRR-1 core shielding lost (pool below 4 m)", cond: |s| s.rr.level < 4.0 }],
        timeline: &[(120.0, |s| rr_cmd(s, RrCommand::Inject(RrMalfunction::PoolLeak)))],
    },
];
