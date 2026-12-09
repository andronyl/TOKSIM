# TOKSIM 2: Rust rewrite — design

Status: draft for approval · 2026-12-03

## 1. Intent

TOKSIM is an integrated tokamak fusion power plant simulator with a control-room
operator console. The current version is Python + PySide6. It is to be rewritten
entirely in Rust and made much more complete.

What the user wants: **the software the plant runs**, not a game and nothing
close to one. It should be indistinguishable in look, vocabulary and behaviour
from the operator interface of a real fusion plant's distributed control system
(DCS/SCADA). The plant behind it sounds like one, can go wrong in every way a
real plant can, and alarms and a plant PA make it felt when it does.

The model for this is the **full-scope training simulator** used for nuclear
plants: the operator workstation is a replica of the plant's own HMI, and
everything that only a simulator can do (freeze, run speed, malfunctions,
initial conditions, fast time) lives on a separate **Instructor Station**.
The operator side never shows a simulator control.

Why the rewrite:

- **Performance.** The user saw the console get slower over time. Measured cause
  (Python version): chart drawing takes 260–440 ms per refresh on a 100 ms
  timer, on the same thread as the simulation, so the simulation stalls. The
  physics itself is a steady ~0.5 ms per 10 ms step.
- **A native application** without Python.
- **More complete:** reactor sound, disasters, "everything which can happen
  should be able to happen", harsher alarms, and a realistic voice.

## 2. Goals

1. Full feature parity with the Python version (§5 lists what that covers).
2. **No lag, ever.** The console renders at display rate (≥ 60 fps) on a
   2020-era laptop with integrated graphics, with every tab open and a
   full-length trend record. The simulation never waits for the UI.
3. **Plant soundscape** synthesised live from plant state (§7).
4. **Disasters and failures** grounded in published fusion safety analyses,
   plus random component failures at realistic rates and consequences of
   operator error (§6).
5. **Harsher alarms**, escalating to an evacuation siren (§7.2).
6. **Plant announcer voice** that sounds real: short, clipped PA calls, with an
   optional explanatory "narrator" mode (§8).
7. **Persistent plant**: damage, wear, inventories and outages persist between
   launches; repairs take simulated time that can be fast-forwarded. **Reset
   anytime** to a factory-fresh plant (§9).
8. Packaged as a Nix flake (`nix run`, overlay, devShell), offline at run time.

## 3. Non-goals

- Events that are physically impossible in a fusion plant: no runaway chain
  reaction, no "meltdown", no nuclear explosion. The plasma terminates itself
  within milliseconds when anything goes badly wrong. Disasters are damage,
  contamination, injury-scale hazards and long outages.
- Design-grade physics. The model stays plant-level (factor ~1.5 of published
  design points), now with a wider set of systems.
- Multi-user or networked operation, VR, or mobile.
- Scoring, campaigns or objectives (designer's call: not asked for; the
  persistent plant already gives stakes. Easy to add later.)
- Windows/macOS packaging (Linux first; code should stay portable).

## 4. Anti-goals (failure even if it "works")

- Anything game-like: no scores, objectives, achievements, "game over",
  cut-scenes, music, cheerful wording or decorative effects. No simulator
  controls (speed, reset, fast-forward, fault injection) on operator displays;
  they exist only on the Instructor Station.
- Vocabulary that is not plant vocabulary: displays use the terms an operating
  organisation would (trip, interlock, permissive, work order, LCO, event
  report), never "health bars", "disasters" or "levels".
- Robotic voice, or a voice that talks over itself, repeats itself, or chatters
  so much it gets switched off.
- Disasters that feel random or unfair: every serious event must have a
  traceable cause chain visible in the event log and post-event report.
- A dead end: the persistent plant must never become unusable (reset is always
  available).
- Any frame or audio dropout caused by simulation load.

## 5. Parity baseline (carried over from the Python version)

Physics, plant and control as in the Python model reference (`toksim/ui/docs.py`,
`MODEL_REFERENCE`):

- 1.5-D implicit n_e/T_e/T_i transport on 41 points; stiff core normalised to
  IPB98(y,2)·H with slow k_cal trim; H-mode pedestal; Martin08 L-H with
  hysteresis.
- Bosch-Hale reactivities; alpha slowing-down; He ash; brems/line/synchrotron
  radiation (He, Be, N, Ne, Ar, Kr, W).
- Current circuit, bootstrap/NBCD/ECCD, li, CS flux.
- ELMs (peeling-ballooning with q95 shear factor, RMP, pellet pacing),
  sawteeth, NTMs + ECCD suppression + locking, vertical stability, disruptions
  with TQ/CQ/runaways, DMS.
- NBI/ECRH/ICRH state machines and interlocks; fuelling, pumping, seeding;
  divertor (Eich λ_q, detachment, W source, surface T); magnets and cryo;
  primary heat transport, turbine, recirculating power; tritium plant;
  component health.
- PCS loops (IP, NE with τ_E-scaled gains, FT, PFUS, QDIV) with AUTO/MAN and
  live gains; supervisory NTM/sawtooth control; DMS auto-fire.
- Pulse sequencer, pre-pulse checks, auto-cycle; ISA-18.2 alarms (ACK, ACK ALL,
  SHELVE, SILENCE); event log; pulse archive (JSON + CSV, same columns);
  instructor fault injection (all 14 faults); diagnostics with noise.
- The four scenario TOML files load unchanged (same schema, strict
  validation); `list`, `show`, `run` CLI commands keep their behaviour.
- All ten console tabs, key-parameter column, alarm/event/archive dock,
  keyboard shortcuts (F5–F9, Space, Ctrl+1..0), dark/light themes, CSV export.

**Acceptance for parity:** for each built-in scenario, a 100 s flat-top pulse
with the same seed lands inside the bands in the current README results table
(P_fus, Q, W, termination), and the Python test suite's assertions have Rust
equivalents that pass. Bit-identical numerics are **not** required (different
RNG and float order).

## 6. Failures and disasters

### 6.1 Principle

Everything is a **cause → mechanism → consequence chain** inside the model.
Nothing is a scripted cut-scene. Each failure is either:

- **random** (component reliability: wear-out plus random failure at realistic
  rates),
- **induced** by plant conditions (e.g. a disruption drives halo currents that
  crack a port weld), or
- **operator-caused** (e.g. firing beams into a low-density plasma, ramping TF
  with a cryo trip unaddressed),
- or injected by the instructor (all of these remain injectable).

### 6.2 New plant systems needed to carry the consequences

| System | State it adds |
|---|---|
| Vacuum vessel & vacuum | vessel pressure, base pressure, leak rate, pumps, impurity (O, N, H2O) partial pressures affecting breakdown and plasma |
| In-vessel cooling loops | first-wall/blanket and divertor loops: flow, pressure, temperature, inventory; decay-heat removal |
| Vacuum vessel pressure suppression | suppression tank, rupture disks, burst setpoint |
| Cryostat & magnets | cryostat vacuum, helium inventory, quench detection/dump, arc and insulation damage, structural loads |
| Electrical | grid, main transformers, emergency diesels, batteries/UPS, load shedding, station blackout |
| Confinement & detritiation | room/building zones, detritiation system, stack release, tritium in air |
| Tritium inventories by location | storage beds, in-vessel (co-deposits, dust), cooling water (HTO), processing; mobilisable fraction |
| Dust & hydrogen | in-vessel W/Be dust inventory, hydrogen produced by hot-metal–steam reaction, explosion risk |
| Radiation & dose | activation (decay heat source), area dose rates, off-site dose estimate for releases |
| Fire | cable rooms, oil-filled transformer, with detection and suppression |

### 6.3 Disaster catalogue (minimum set)

Drawn from ITER / EU-DEMO safety analyses (the plant software calls them
events, accidents and initiating events, never "disasters"). Each has cause
chains, a consequence model and a recovery path.

| Event | Typical causes | Consequences in the model |
|---|---|---|
| In-vessel coolant leak (ex-vessel LOCA, in-vessel LOCA) | first-wall pipe fatigue, runaway burn-through, disruption loads | steam ingress, plasma termination, vessel pressurisation, suppression tank / rupture disk, hydrogen generation, HTO contamination, long outage |
| Loss of vacuum / air ingress | port window crack, bellows failure, operator error during maintenance venting | breakdown impossible, oxidation of hot W, dust mobilisation, tritium mobilisation |
| Loss of flow / loss of heat sink | pump trip, station blackout | decay-heat temperature rise, passive cooling, component limits |
| Station blackout | grid loss + diesel failure | everything trips; batteries; magnets dump; decay heat |
| TF / CS magnet quench with arc | quench detection failure, insulation fault | arc damage to coils/cryostat, helium release into cryostat, months-long outage |
| Cryostat helium release | quench, cryo line rupture | cryostat pressurisation, burst disk, oxygen-deficiency hazard in building |
| Runaway electron beam strike | unmitigated disruption at high current | localised first-wall melt/burn-through, possible in-vessel LOCA |
| Vertical displacement event with large halo currents | VS failure, high li, mitigation failure | vessel/port structural damage, cracked welds, leaks |
| Hydrogen / dust deflagration | steam + hot W/Be producing H2 with air ingress and dust | vessel/port damage, tritium and dust mobilisation |
| Tritium release | any confinement breach, detritiation failure, processing fault | stack release, building contamination, off-site dose estimate, regulatory shutdown |
| Fire | transformer, cable fire | loss of power trains, smoke, possible blackout |
| Divertor cassette / first-wall failure | erosion, recrystallisation, melt events, ELM fatigue | reduced limits, water leak risk, replacement outage |

### 6.4 Component reliability

- Each component has failure modes with a base rate and wear-out (hours, cycles,
  fluence, thermal cycles). Rates are order-of-magnitude values from public
  fusion/accelerator/industrial reliability sources. Exact numbers are the
  builder's, recorded in a data file with the source of each.
- Instructor setting: reliability multiplier (0 = no random failures,
  1 = realistic, 10 = training stress).
- Common-cause and cascade coupling, e.g. a fire takes out a cable route, which
  takes out a power train.

### 6.5 Post-event report

After any serious event, an auto-generated report (viewable in the console,
saved with the archive) lists the timeline, the cause chain, the damage done,
the estimated repair time, and releases/doses if any.

## 7. Sound

### 7.1 Plant soundscape

Synthesised live (no sample libraries needed, though recorded samples may be
added for realism if licences allow — builder's call) and driven by plant
state, for example:

| Source | Driven by |
|---|---|
| 50 Hz transformer/power-supply hum and harmonics | TF/CS/PF current, H&CD wall-plug power |
| Cryo compressors, cold boxes | cryo load |
| Primary coolant pumps, steam turbine | flow, turbine state and load |
| Gyrotron/klystron high-voltage whine, NBI ion source and vacuum pumping | heating state and power |
| Pellet injector shots, gas valve hiss | fuelling |
| Building structure thump/rumble | disruption forces, VDEs, quench dump |
| HVAC, ventilation | always, rising in emergencies (detritiation fans) |
| Alarm horns, sirens, PA chime | §7.2 and §8 |

The listener sits in the control room: plant sources come through the walls
(filtered, quieter); the control room has its own HVAC and equipment.

### 7.2 Alarms (harsher)

- Square- and saw-wave, dissonant two-tone signals, louder and more insistent
  than now, still distinct per priority (HIGH / MED / LOW), and repeating until
  acknowledged or silenced.
- New top tier, **EMERGENCY**: an evacuation siren for building-scale events
  (tritium release, fire, oxygen-deficiency hazard, explosion).
- SILENCE / ACK semantics unchanged (SILENCE re-arms on a new alarm).

### 7.3 Mixer

Buses for plant ambience, alarms and voice, with per-bus volume and mute in
settings. Alarms and voice duck the ambience. Output through cpal
(PipeWire/PulseAudio/ALSA). If no audio device is available, the app runs
silently and says so in the status bar.

## 8. Plant announcer

- **Mode (user's choice):** plant-announcer PA style. Short, clipped calls:
  "Attention. Divertor heat flux high." / "Plasma disruption. Plasma
  terminated." / "Attention all personnel. Tritium release, zone two. Evacuate
  zone two." An optional **narrator** mode gives explanatory sentences.
- **Engine:** Piper neural TTS (offline, nixpkgs `piper-tts`), invoked from the
  Rust side as a subprocess or library; voice model fetched by Nix as a
  fixed-output derivation. Default voice: a natural British or US male/female
  "high" or "medium" model (builder picks the most natural-sounding; the user
  can switch in settings). The builder checks the voice's licence permits this
  use.
- **PA treatment:** band-limited, light room reverb and a chime before calls,
  so it sounds like a building PA rather than a speaker beside you.
- **Discipline:** priority queue; EMERGENCY interrupts; deduplication and
  rate limiting (the same call is not repeated within a hold-off unless it
  escalates); fixed phrases pre-rendered and cached at start-up so calls are
  instant; dynamic values (zone numbers, pulse numbers) rendered on demand.
- Announcer has its own volume and mute; text of every call goes to the event
  log.

## 9. Persistent plant

- The plant state (component health and wear, damage, inventories including
  tritium by location, activation, work orders, calendar, counters, settings) is
  saved automatically to `$XDG_DATA_HOME/toksim/plants/<scenario>.toksim`:
  on every pulse end, every N minutes, and on exit. It is crash-safe (write to a
  temp file, then rename).
- One persistent plant per scenario/machine.
- Versioned serialisation (serde); **no pickle-style code execution** on load.
- **Plant calendar** in simulated time. Outages and repairs are **work orders**
  with durations (e.g. divertor cassette exchange: days; vessel weld repair:
  months). The operator can fast-forward through an outage; the plant evolves
  during it (decay heat, tritium decay, recharge).
- **Reset anytime:** on the Instructor Station, load **IC-0 (plant as built)**
  with a confirmation; the previous state is kept as a backup file. Instructor
  snapshots and the IC library use the same safe format.

## 10. Architecture

Cargo workspace:

| Crate | Responsibility |
|---|---|
| `toksim-core` | physics, plant, failures, control, sequencer, alarms, trend store, archive, persistence; no UI or audio dependencies; deterministic given seed + commands |
| `toksim-audio` | mixer, soundscape and alarm synthesis, cpal output |
| `toksim-voice` | announcer logic, Piper integration, phrase cache |
| `toksim` (binary) | egui/eframe console and CLI (`gui`, `list`, `show`, `run`) |

Threads:

- **Simulation thread:** fixed 10 ms steps at the selected speed. Receives
  commands over a channel; publishes a read-only snapshot (latest-value swap)
  at ≥ 60 Hz; owns the trend store.
- **UI thread:** egui, reads the latest snapshot and trend views. It never
  blocks on the simulation.
- **Audio thread:** cpal callback, fed parameter updates lock-free.
- **Voice worker:** renders speech off-thread, then hands PCM to the mixer.

Trend store: fixed-capacity ring buffer per channel with a **min/max pyramid**,
so a chart of any time window is drawn from about 2 × pixel-width points.
Retention: the full current session at 10 Hz in memory, plus the archive on
disk.

Performance targets:

- simulation ≥ 200× real time headless on one core for the large-tokamak
  scenario;
- UI ≥ 60 fps with the most expensive tab open after 2 h of simulated time;
- audio buffers never underrun at normal desktop load.

## 11. Operator workstation (HMI)

### 11.1 HMI standards

- **ISA-101 high-performance HMI:** muted grey displays; colour reserved for
  abnormal state and alarms; analogue indicators that show the normal operating
  range and limits around the value; no 3-D or decorative graphics.
- **Display hierarchy:** Level 1 plant overview (one screen, whole plant);
  Level 2 system displays; Level 3 detail displays (mimics with every valve,
  pump and breaker); Level 4 diagnostics and support (trends, interlock logic,
  procedures).
- **Faceplates:** clicking any device or controller opens its faceplate:
  state, mode (AUTO/MAN/CASCADE/OOS), setpoint/output, interlocks and
  permissives with their current status, maintenance status, and recent
  alarms.
- **Command discipline:** select, then execute (two-step); confirmation for
  safety-relevant commands; every operator action audit-logged with user,
  time, old and new values.
- **Alarm management (ISA-18.2 / EEMUA 191):** priorities, a rationalised
  alarm database (cause, consequence, operator response per alarm shown in the
  alarm detail), shelving with reason and expiry, suppression by plant state
  (e.g. no plasma alarms with the TF de-energised), flood detection, and alarm
  rate statistics per shift.

### 11.2 Plant software functions

- **User accounts and roles:** Operator, Shift Supervisor, Engineer (tuning,
  bypasses, overrides), Instructor. A local login with role-based permissions
  (realism, not security: it does not claim to protect anything).
- **Shift log:** operator logbook entries, shift handover summary generated
  from the period's events, alarms and actions.
- **Procedures:** normal operating procedures, alarm response procedures and
  emergency operating procedures written for this plant, opened in context
  from an alarm or a display; step sign-off recorded to the shift log.
- **Technical specifications:** limiting conditions for operation (LCOs) for
  the safety-relevant systems, with action statements and completion times
  tracked automatically when a condition is entered.
- **Historian:** long-term storage of all tagged process values, configurable
  trend groups, comparison against previous pulses, export.
- **Interlocks and permissives:** a logic view per protected system showing
  each condition, live, and which one is blocking.
- **Bypasses and overrides:** Engineer role only, logged, with alarms while
  active.
- **Work management:** work orders, isolation/permit-to-work state shown on
  mimics (tagged-out equipment cannot be operated), outage schedule.
- **Event reports:** after a trip or a significant event, an automatically
  drafted event report (sequence of events from the first-out data, cause
  chain, equipment affected, releases, required actions).
- **Sequence-of-events recorder** with first-out indication on trips.

### 11.3 Instructor Station

A separate window (Instructor role): freeze/run, run speed and fast time,
initial-condition (IC) library including "IC-0: plant as built" (the reset),
snapshots, malfunction catalogue with ramp and delay, component reliability
multiplier, remote functions (field-operator actions such as local valve
positioning), and a session log. Fast-forward through an outage is an
Instructor function.

### 11.4 Displays

Existing displays carried over and restyled to ISA-101, plus:

- **VACUUM & CONTAINMENT** — vessel, cryostat, suppression system, rupture
  disks, leak detection.
- **COOLING** — in-vessel loops, decay heat.
- **ELECTRICAL** — single-line diagram: grid, transformers, diesels, batteries,
  load shedding.
- **SAFETY** — tritium by location, detritiation, stack, area dose, off-site
  dose estimate, fire detection.
- **MAINTENANCE** — component health and wear, failure history, work orders,
  outage calendar, fast-forward.
- **PLANT OVERVIEW** (Level 1): the whole plant on one screen with key
  values and their normal ranges.
- **Event reports**, **Shift log**, **Procedures**, **Tech specs**,
  **Historian** and **Interlocks** displays (§11.2).
- **Settings**: audio buses and the announcer voice and mode.

## 12. Constraints

- Linux x86_64 and aarch64; Rust stable (1.97+); egui/eframe (0.38-era) with
  the glow or wgpu backend (builder's call); cpal for audio; Piper for speech.
- Fully offline at run time; the Nix build fetches everything, including the
  voice model.
- The Nix flake keeps the current interface: `packages.default`, `apps.default`,
  `overlays.default`, `devShells.default`, `checks`.
- Respect existing user data: the new version reads the existing pulse archive
  directory; the Python snapshots (pickle) are **not** loaded, by design.

## 13. Approaches considered

Options for the Rust console:

- **egui (chosen by the user).** GPU-drawn immediate-mode UI built for live
  dashboards. Charts are cheap, the dense utilitarian look comes naturally and
  Nix packaging is simple. Trade-off: non-native widgets and weaker
  screen-reader support.
- **GTK4 (gtk4-rs).** Native GNOME look, but CPU Cairo chart drawing
  reintroduces the cost that caused the lag, and needs more code per screen.
- **Slint.** Polished declarative UI, but many live charts would be per-frame
  images, which is clumsy at around 40 charts.
- **Ruled out:** Qt through Rust bindings (C++ toolchain in the build, for a
  look GTK already offers); iced (lacks mature tables and docking).
- **Language:** the user first asked for C and Rust, then chose Rust only. A
  second language would add a boundary with no speed gain.

## 14. Decisions made by the user

- It must be **plant software, not a game**, and "quite advanced".
- Rewrite fully in Rust (not C, not a hybrid).
- egui for the interface.
- Reactor noise, disasters, "everything which can happen can happen".
- Harsher alarms; a realistic voice in **plant-announcer** style.
- **Persistent plant** plus the ability to **reset anytime**.

## 15. Designer's calls (open to correction)

- Persistent by default, one plant per scenario, automatic saving, backup on
  reset.
- Disasters limited to physically possible fusion-plant events (§3).
- Piper for speech; PA treatment; narrator mode as an option.
- Synthesised soundscape from plant state; EMERGENCY siren tier.
- No scoring/campaign layer.
- Python version moved to `legacy/python/` once the Rust version reaches
  parity, not deleted (it is not committed to git, and commits are left to the
  user).
- Parity judged by result bands, not bit-identical numerics.
- Plant time advances only while the program runs (or during an explicit
  fast-forward); nothing happens to the plant while the app is closed.
- Reset restores the plant to factory-fresh state but keeps the pulse archive
  and post-event reports, which are history rather than plant state.
- Build order follows value and dependency: core parity → console (fixes the
  lag) → soundscape and alarms → announcer → new plant systems and disasters →
  persistence and maintenance. Each stage leaves a working program.

## 16. Left to the builder

The user handed all of these to the designer/builder ("go wild, but make it
quite advanced"): crate choices beyond those named; reliability data and its
sources; synthesis recipes and mix levels; announcer phrase wording; display
layouts; the egui render backend; serialisation details; procedure and
tech-spec content; module structure; test layout. They are decided during
implementation and recorded in the plan.
