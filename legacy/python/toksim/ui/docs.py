"""In-application documentation (rendered as Markdown in the Help dialogs)."""

ABOUT = """<b>TOKSIM {version}</b><br>
Integrated tokamak fusion power plant simulator.<br><br>
1.5-D core transport, plant systems, plasma control system, alarm management
and pulse archive. Intended for operator training, control-room procedure
development and education. Not a design code: model accuracy is plant-level."""

OPERATOR_GUIDE = """
# TOKSIM operator guide

## 1. Console layout

| Area | Content |
|---|---|
| Toolbar | Run/pause, simulation speed, sequencer commands, horn silence, alarm acknowledge, sim time, sequencer phase, confinement mode, alarm summary |
| Tabs | OVERVIEW, PROFILES, EQUILIBRIUM, PULSE/PCS, H&CD, FUELLING & EXHAUST, MAGNETS & CRYO, POWER PLANT, STABILITY, DIAGNOSTICS |
| Right column | Key parameters with limit state (OK / WARN / TRIP) |
| Bottom dock | Alarm summary, event log, pulse archive |

Every chart shows a crosshair readout on hover. The trend time window is set under
*View > Trend window*. Setpoint traces are dashed grey; operating limits are
dashed red and always labelled.

## 2. Keyboard

| Key | Action |
|---|---|
| Space | Run / pause simulation |
| Ctrl+Right | Single 10 ms step (pauses) |
| Ctrl+Shift+Right | Advance 1 s (pauses) |
| F5 | Start pulse |
| F6 | Soft stop (programmed ramp-down) |
| F7 | Fast shutdown (4x ramp-down rate, heating off) |
| F8 | Fire disruption mitigation system (confirmation required) |
| F9 | Silence horn |
| Shift+F9 | Acknowledge all alarms |
| Ctrl+1 ... Ctrl+0 | Select tab |
| F1 | This guide |

## 3. Starting a pulse

1. *Plant > Energise TF coils* (or **TF ON**). Ramp time is set by the scenario
   (typically 30-60 s simulated). Wait for **TF coils at field** in the event log.
2. Check the pre-pulse checklist on the PULSE/PCS tab. All items must be OK.
3. **START (F5)**. The sequencer runs: PRE-PULSE CHECK, GAS PREFILL, BREAKDOWN,
   CURRENT RAMP-UP, FLAT-TOP, CURRENT RAMP-DOWN, DWELL / CS RECHARGE.
4. Breakdown can fail (lower probability without ECRH pre-ionisation). The
   sequencer aborts to DWELL; wait for the CS to recharge and restart.
5. *Plant > Automatic pulse cycling* repeats pulses unattended.

During ramp-up the density is held at reduced Greenwald fraction so that the
L-H power threshold can be crossed. After the L-H transition the density
reference is raised at 0.02 n/n_GW per second to the programmed value.

## 4. Plasma control system

| Loop | Controlled variable | Actuator |
|---|---|---|
| IP | Plasma current | CS loop voltage |
| NE | Line-average density | Gas valves / pellet injector |
| FT | Tritium fraction | D2/T2 fuelling ratio |
| PFUS | Fusion power (optional) | Auxiliary heating scale |
| QDIV | Divertor peak heat flux | Impurity seeding |

Each loop can be put in MAN (bumpless transfer: the manual output is initialised
at the present output). Gains are editable live. Supervisory functions:

* **NTM suppression**: when a 3/2 or 2/1 tearing mode is detected the ECRH mirrors
  are steered to the rational surface and full EC power is applied.
* **Sawtooth pacing**: ECCD steered to q = 1.
* **DMS auto-fire**: the disruption predictor (0-1) above threshold, or a locked
  mode older than 0.8 s, fires massive material injection.

## 5. Alarms and the audible horn

Alarms follow the ISA-18.2 life cycle: ACTIVE/UNACK, ACTIVE/ACK, RTN/UNACK
(returned to normal but not yet acknowledged), SHELVED. Priorities HIGH, MED, LOW.

The horn sounds a distinct pattern per priority:

| Signal | Pattern | Repeats |
|---|---|---|
| HIGH | 10-pulse burst (3+2, twice), 880 Hz | every 4 s while any HIGH alarm is unacknowledged |
| MED | 3-pulse burst, 660 Hz | every 10 s while any MED alarm is unacknowledged |
| LOW | 2-tone chime | once per new alarm |
| DISRUPTION | rising klaxon, 3 sweeps | once per disruption |
| TRIP | short falling double tone | once per interlock or heating trip |

**SILENCE (F9)** stops the horn without acknowledging; a new alarm re-arms it.
**ACK / ACK ALL** acknowledges; repeats stop once nothing is unacknowledged.
Shelved alarms do not sound. The horn can be muted and its volume set under
*Alarms*; *Alarms > Test horn* plays each signal. Audio uses QtMultimedia, or
falls back to `pw-play`, `paplay` or `aplay`, then the system bell; the
back-end in use is shown next to the alarm buttons.

## 6. Operating limits

| Limit | Consequence |
|---|---|
| n/n_GW > ~1.1 for 0.4 s | Density-limit disruption (MARFE / radiative collapse) |
| q95 < 2 | External kink, disruption |
| beta_N above machine limit | Ideal MHD, disruption |
| 2/1 NTM growing to lock | Locked mode, disruption after ~1.2 s |
| Elongation above controllable limit, or VS supply fault | Vertical displacement event |
| P_rad > P_heat | Radiative collapse |
| P_sep < P_LH (with hysteresis) | H-L back transition, loss of confinement |
| Divertor q > design limit | Recrystallisation, then melting; health loss |
| ELM heat impact > 40 MJ m^-2 s^-0.5 | W melt per ELM |
| TF temperature margin < 0 | Quench and fast discharge |
| CS flux below reserve | Automatic soft stop |

Unmitigated disruptions and runaway beams reduce first-wall, divertor and vessel
health (POWER PLANT tab). Below 20 % the pre-pulse check blocks further pulses
until *Simulation > Maintenance* is run.

## 7. Instructor functions

*Simulation > Inject fault* provides NBI, ECRH, ICRH, vertical stability, interferometer,
gas valve, pellet, cryoplant, coolant pump, TF quench, grid, tritium plant and
tungsten-flake faults. *Clear injected faults* restores the plant.

## 8. Data

* Each pulse is archived as JSON (summary) and CSV (10 Hz trend) under
  `$XDG_DATA_HOME/toksim/pulses` (default `~/.local/share/toksim/pulses`).
* *File > Save plant snapshot* writes the full plant state; restoring a snapshot
  resumes exactly. Snapshots are pickle files: only load your own.
* Scenarios are TOML files; `toksim show <scenario>` prints a complete one to
  start from.
"""

MODEL_REFERENCE = """
# TOKSIM model reference

## Core plasma (1.5-D)

* 41-point radial grid in normalised minor radius; finite-volume, fully implicit
  (backward Euler) diffusion for n_e, T_e and T_i with Thomas-algorithm solves.
* Geometry: Miller-parameterised flux surfaces, ITER q95 formula, elliptical
  <|grad rho|^2>.
* Transport: stiff core diffusivity chi(rho) = chi_0 (0.4 + 1.8 rho^2) normalised
  to H x tau_E(IPB98(y,2)), with a slowly trimmed profile calibration. H-mode
  pedestal transport barrier for rho >= 0.92. D = 0.3 chi, inward pinch.
* Fusion: Bosch-Hale reactivities (D-T, D-D both branches, D-3He); alpha heating
  with slowing-down delay and Stix electron/ion split; helium ash with
  tau_He* / tau_E ratio and pumping.
* Radiation: bremsstrahlung, coronal line radiation for He, Be, N, Ne, Ar, Kr, W
  (fitted L_z(T_e) curves), synchrotron with wall reflection.
* Current: circuit equation with Spitzer/neoclassical resistivity, bootstrap,
  NBCD and ECCD; internal inductance relaxation; q profile from q0 and q95.

## H-mode and MHD

* L-H threshold: Martin 2008 scaling with isotope factor and low-density branch;
  hysteresis on back-transition.
* Type-I ELMs from a peeling-ballooning criterion on the normalised pedestal
  pressure gradient alpha, with shaping and edge-shear dependence; RMP
  mitigation; pellet ELM pacing.
* Sawteeth (q0 relaxation, fast-alpha stabilisation, ECCD pacing).
* NTMs (3/2, 2/1) seeded by sawtooth crashes at high beta_N, modified Rutherford
  evolution, ECCD suppression, mode locking.
* Vertical stability: controllable elongation decreasing with li; VS supply fault.
* Disruptions: thermal quench, current quench, runaway
  electron beam formation, mitigation by massive material injection.

## Plant

* Heating: NBI (energy, shine-through interlock, deposition), ECRH (frequency,
  cut-off, resonance, mirror steering, gyrotron units, stray radiation), ICRH
  (coupling, arcs). State machines with trips and resets; wall-plug efficiency.
* Fuelling: D2/T2 valves, pellet injector (size, speed, deposition depth,
  adiabatic cooling), cryopumps, recycling, impurity seeding.
* Divertor: Eich lambda_q, wetted area, seeding-driven radiative detachment,
  target T_e, surface temperature, W sputtering source, erosion, ELM heat impact.
* Magnets: TF ramp / fast discharge / quench, temperature margin with nuclear
  heating, CS flux consumption and recharge, cryoplant heat balance.
* Power conversion: primary coolant thermal inertia, turbine minimum load and
  steam bypass, recirculating power breakdown, Q_eng.
* Tritium: storage, in-vessel retention, exhaust processing, blanket breeding.

## Known limitations

Fixed-boundary prescribed shape (no Grad-Shafranov solution); no SOL transport
code; transport is scaling-based rather than first-principles; neutronics are
0-D. Numbers are representative of plant-level behaviour, typically within a
factor of ~1.5 of published design points.
"""
