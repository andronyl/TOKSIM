# Architecture

```text
crates/
  toksim-core/   the site model: no UI, no audio, no network
    physics/     1.5-D plasma transport, reactivity, radiation, scalings
    plant/       tokamak plant systems (magnets, cooling, vessel, heating ...)
    control/     alarms, event log, PID loops, plasma control system
    engine/      the LSC-1 tokamak: step, commands, protection, historian
    collider/    HCR-18 hadron collider and its experiments
    smr/         SBR-1 boiling water reactor (kinetics, ECCS, containment, SAMG)
    rr/          SRR-1 pool research reactor
    site/        the site: utilities, grid, cryoplant, tritium, ECC, operations
    offsite/     PAZ/UPZ protective actions, calls, traffic, ferries
    broadcast.rs the emergency broadcast generator
    scenario/    training scenarios and their scoring
    aar/         after-action recording and reports
  toksim/        the program
    app/         egui workstation: displays, mimics, charts, menus
    audio/       synthesised plant sounds, alarms, Piper voices
    net/         multi-station protocol, server and client
    persist/     versioned, atomic save files
    appconfig.rs the toksim.toml configuration
    service.rs   the dedicated server
    logging.rs, crash.rs, i18n.rs, cli.rs
```

## Time and determinism
The site steps at a fixed 10 ms (`Site::step`). Slow subsystems run on
decimated ticks inside that step. All randomness comes from seeded streams
(`rng.rs`), one per purpose, so a seed and a command sequence reproduce a run
exactly; the golden scenario traces depend on this.

## Views
Each facility computes a *view* (`Snapshot`, `ColView`, `SmrView`, `UtilView`,
`RrView`) after its step. Displays, alarms and the historian read only views, so
nothing outside the core reaches into plant internals and the network can ship
the views to other stations.

## Commands
Every operator action is a command (`SiteCommand` and its per-facility enums).
`Site::command` checks the operator's desk and role, applies point-and-call when
required, executes it and answers `Ok(message)` or `Err(Refused)`. Commands are
the only way the UI changes the plant, which is what makes the audit trail,
multiplayer and after-action replay possible.
