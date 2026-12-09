# TOKSIM 2

Simulator of a research site, built as the site's own control-room software
rather than a game. Three machines and the plant they share make one facility:

- **LSC-1**, a large superconducting tokamak (fusion power plant prototype)
- **HCR-18**, an 18 km superconducting hadron collider with four experiments
- **SMR-1**, an older (1994) small pressurised water reactor with the safety
  weaknesses of its generation, which is also the **site power station**
- **HSN-1**, a pulsed spallation neutron source with six instruments, fed by
  the collider's injector
- the **site utilities**: the site electrical network with a flywheel
  motor-generator and island operation on SMR-1, one central helium cryoplant
  for both machines, the tritium facility that fuels the tokamak, medical
  isotope production at SMR-1, cooling towers and water treatment, fire
  services, flooding, environmental monitoring with a plume model, and the
  emergency control centre

Each has an ISA-101 grey process HMI with protection systems, alarms, event
reports, a historian and an instructor station, plus a plant soundscape and a
PA announcer. The site is persistent: running state, history, damage and open
work orders stay between sessions until you reset them. Several workstations
can share one site over the network, each at its own desk, in teams. Training
exercises and scored scenarios come with it.

![Site overview](docs/screenshots/site.png)

## Download and run (no install)

Standalone builds include the Piper speech engine and a British English voice
for the plant announcer:

- **Linux** (x86_64, glibc 2.28 or newer): `toksim-2.1.1-linux-x86_64.tar.gz`,
  unpack and run `./toksim`
- **Windows** (x86_64): `toksim-2.1.1-windows-x86_64.zip`, unpack and run
  `toksim.exe`

They are built by `packaging/make-release.sh` into `dist/`. Data lives in
`~/.local/share/toksim` (Linux) or `%APPDATA%\toksim` (Windows); set
`TOKSIM_DATA` to keep it elsewhere, for example on a USB stick.

Started without arguments, TOKSIM opens the **main menu**: continue the site,
start a fresh site, training and scenarios, host or join a multiplayer session,
settings (interface scale, day/night theme, volumes, announcer mode, start
speed, tokamak configuration, operator name, team, desk and role) and quit.
MAIN MENU in the status bar saves the site and returns there.

![Main menu](docs/screenshots/menu.png)

## Command line

```
toksim                               main menu
toksim gui [SCENARIO] [--fresh]      workstation straight away; SCENARIO picks the tokamak plant
         [--desk D] [--role R] [--name N] [--team T]
toksim gui --host [--port P] [--password W]
                                     workstation that also serves the site to others
toksim join HOST[:PORT] --desk D --name N [--role R] [--team T] [--password W]
                                     workstation joining a hosted site
toksim server [SCENARIO] [--port P] [--password W]
                                     headless site server (autosaves, logs to stdout)
toksim run SCENARIO [options]        headless tokamak pulse(s): summary table, event reports, CSV
toksim list                          built-in tokamak scenarios
toksim show SCENARIO                 fully resolved scenario as TOML (start a new one from this)
toksim malfunctions                  instructor malfunction catalogue (all facilities)
toksim audio-check [--out F.wav]     audio system check: renders signals, ambience, PA test call
```

Desks: `supervisor` (everything), `tokamak`, `collider`, `experiments`, `smr`,
`utilities`, `instructor`. Roles: `operator`, `supervisor`, `engineer`, `instructor`.
Built-in tokamak scenarios: `large-sc-tokamak` (LSC-1, default), `compact-hts`
(CHF-1), `demo-class` (DPP-1), `pilot-plant-hts` (PPH-1). Any `.toml` path
works too.

## Install on NixOS

```bash
nix run .                       # from a checkout
nix run .#toksim-lite           # without the bundled Piper voice (espeak-ng announcer)
nix run .#toksim-python         # the original Python/Qt version (legacy/python)
```

`nix run .` compiles TOKSIM's own Rust code once (a few minutes); everything
else comes from the NixOS binary cache. The test suite is not run unless you
ask for it (`nix flake check`). Run `nix flake lock` once so the flake stays on
one nixpkgs revision; adding `--override-input nixpkgs nixpkgs` instead reuses
your system's nixpkgs, so nothing is downloaded twice.

**Without compiling anything**, wrap the prebuilt release tarball (about 30
seconds, all downloads from the cache):

```bash
nix-build nix/bin.nix --arg tarball ./toksim-2.1.1-linux-x86_64.tar.gz
./result/bin/toksim
# or keep it installed:
nix-env -f nix/bin.nix --arg tarball ./toksim-2.1.1-linux-x86_64.tar.gz -i
```

Through the overlay, in a system or Home Manager configuration:

```nix
# flake.nix
inputs.toksim.url = "path:/home/you/src/toksim";      # or a git URL

# configuration.nix / home.nix
nixpkgs.overlays = [ inputs.toksim.overlays.default ];
environment.systemPackages = [ pkgs.toksim ];          # or home.packages
```

The package wraps `toksim` with Piper (`piper-tts`) and a British English voice
(`en_GB-northern_english_male-medium`, CC BY-SA 4.0, fetched from the
rhasspy/piper-voices release), puts
espeak-ng on the path as a fallback, and installs a desktop entry and icon. It
needs a working OpenGL driver (`hardware.graphics.enable = true`, the NixOS
default on desktops) and runs on Wayland or X11. Sound goes to the default
ALSA device; PipeWire and PulseAudio provide one.

Use a different voice by overriding the package:

```nix
pkgs.toksim.override {
  voice = { name = "en_US-ryan-high"; model = fetchurl { ... }; config = fetchurl { ... }; };
}
```

or at run time: `TOKSIM_VOICE=/path/to/voice.onnx toksim`. Without Nix, put
any Piper `.onnx` voice (with its `.onnx.json`) in `~/.local/share/toksim/voices/`
and `piper` on the `PATH`.

Development shell (Rust toolchain, ALSA, Piper, espeak-ng, GL libraries):

```bash
nix develop
cargo run --release -- gui
cargo test --release
```

## Several workstations (multiplayer)

One machine runs the site; the others join it. Every station sees the whole
site live. Commands run on the host under the identity of the station that
issued them, so the desks decide who may do what: the SMR desk can trip the
reactor, the experiments desk can only run its detectors, the shift supervisor
can do everything.

```bash
# on the machine that runs the site (a workstation, or headless)
toksim gui --host --password tmi
toksim server --password tmi

# on the other machines
toksim join 192.168.1.20 --desk smr --name alice --password tmi
toksim join 192.168.1.20 --desk collider --name bob --password tmi
toksim join 192.168.1.20 --desk experiments --name carol --password tmi
toksim join 192.168.1.20 --desk instructor --role instructor --name dave --password tmi
```

The default port is 47031 (TCP). On NixOS, open it on the host:
`networking.firewall.allowedTCPPorts = [ 47031 ];`. Traffic is not encrypted:
use it on a local network, or over a VPN or SSH tunnel.

Give each station a team with `--team` (or in the menu): the roster shows the
teams and the intercom can address your own team only. The stations share an
intercom (to all desks, one desk or your team), and the shift
supervisor can make typed site PA announcements, which the announcer reads out
on every station. Each station hears its own facility at full level and the
others through the walls. Hosting can also be started from the INTERCOM /
STATIONS display. Simulator controls (speed, freeze, initial conditions,
malfunctions) need a station joined with `--role instructor`.

The collider is built for teamwork. Before every fill the experiments must put
their detectors in a safe state and answer the injection handshake (the beam
interlock refuses injection otherwise). Detector high voltage goes on only in
STABLE BEAMS. An experiment's AUTO shifter does this when nobody is at its desk.

## The site

![SMR-1 annunciator](docs/screenshots/smr_annunciator.png)

**SMR-1 (1994, 160 MWt / 48 MWe, two-loop PWR).** Six-group point kinetics
with Doppler, boron-dependent moderator, void, rod and xenon feedback;
decay heat; a two-phase reactor coolant system with pressuriser, flashing,
steam voids, natural circulation and reflux condensation; two steam
generators, turbine, condenser, main and auxiliary feedwater; HPI, accumulators,
LPI and containment spray; a lumped containment with steam, hydrogen and burns;
core uncovery, zirconium oxidation, melt, relocation and vessel failure; a
fission-product source term to the site boundary, with an INES estimate. It
starts at full power.

It is an old plant, deliberately:

- a hard-wired lightbox **annunciator** with an **alarm bell** and a ringback
  buzzer: no priorities, no time stamps, no shelving, some standing and
  nuisance windows, and an alarm response procedure binder instead of on-screen
  advice
- the PORV light shows the solenoid **demand**, not the valve position, and the
  PORV can stick open (with known seat leakage keeping its tailpipe warm)
- pre-1980 safety injection logic: low pressure **and** low pressuriser level,
  so steam voids that push the level up keep SI from actuating
- a positive moderator temperature coefficient at high boron
- one emergency diesel, a 2 h battery, RCP seals that fail without cooling
- trip breakers with a common-mode failure (ATWS); no automatic mitigation
- feedwater control unstable in AUTO below 15 % power; a turbine-driven AFW
  pump that trips on overspeed one start in five
- no hydrogen recombiners or igniters, an unfiltered vent, manual switchover of
  ECCS suction to the containment sump

28 SMR malfunctions include a stuck PORV, SG tube rupture, small, medium and
large LOCAs, steam line break, loss of feedwater, ATWS, boron dilution, rod
ejection, seal LOCA, loss of off-site power and station blackout.

![HCR-18 ring overview](docs/screenshots/collider.png)

**HCR-18 (18 km, 0.45 to 4.7 TeV per beam).** Beam modes from injection
through ramp, squeeze and adjust to STABLE BEAMS, beam dump and ramp down;
filling schemes; luminosity from the beam parameters with burn-off, emittance
growth and levelling; pile-up. Eight sectors with powering, 1.9 K
cryogenics, quench protection, energy extraction and interconnect splices.
Machine protection: a beam interlock system with maskable inputs, beam loss
monitors with settable thresholds, UFO loss spikes, orbit and tune feedback,
and a beam dump system with asynchronous dumps and an extraction absorber. Also
the tunnel access system, oxygen deficiency after helium releases, and four
experiments (two general-purpose detectors, a heavy-ion and a forward
experiment) with HV, DAQ, solenoids, delivered and recorded luminosity. Online
physics shows a dimuon Z peak within minutes, and a diphoton Higgs signal that
needs weeks of running (as it did in reality).

18 collider malfunctions include a bad busbar splice that burns through on the
ramp, undetected quenches, a beam dump that does not fire, an access door
forced with beam, UFO storms, RF and cryo trips and detector faults.

![Physics](docs/screenshots/physics.png)

![HSN-1 spallation source](docs/screenshots/spallation.png)

**HSN-1 (1 MW, 25 Hz, 1.2 GeV).** The collider's linac and booster feed a
water-cooled tungsten target whenever HCR-18 is not taking beam for a fill
(HSN-1 pauses during injection and comes back afterwards). A 20 K liquid
hydrogen moderator, refrigerated first by the central cryoplant, and a water
moderator serve six instrument beamlines (SANS, reflectometry, diffraction,
backscattering, imaging, irradiation). Machine protection trips the beam on
target temperature or cooling flow, a warm moderator, hall access or loss of
the injector. The target ages with integrated beam and can breach, venting
spallation products from the cooling water to its own stack (and the plume
model). Faults: target cooling trip, moderator circulator failure, a stuck
shutter (with the hall-access interlock as the last line) and a target leak.

**Site.** Loss of off-site power hits all three facilities at once. The site
overview shows the switchyard, every facility's state, the site boundary dose
and the emergency classification (ALERT, SITE AREA EMERGENCY, GENERAL
EMERGENCY). The alarm banner and summary cover the whole site. The SMR's
annunciator windows are re-transmitted there without time stamps, as an old
plant's would be.

## The site utilities

![Site electrical network](docs/screenshots/site_electrical.png)

**Electrical network.** One 33 kV site bus fed by the 400 kV grid and by
SMR-1. Nine feeders (LSC pulsed power, LSC auxiliaries, HCR-18 powering, the
experiment halls, the cryoplant, the tritium facility, services, hot cells,
offices) carry their facility's real load, about 120 MW with everything cold
and 270 MW during a pulse. SMR-1 runs at a manual set point or **load-follows**
site demand against a contracted import. The LSC's pulsed loads go through a
**flywheel motor-generator** (220 MW, 3.2 GJ); with it out of service the pulse
edges reach the bus, SMR-1's governor swings with them and its loss-of-mains
(RoCoF) relay can trip the generator, which trips the reactor. When the grid is
lost with the island scheme armed, the pre-selected feeders are shed and SMR-1
carries the site as an **island**, with isochronous governor, three-stage
under-frequency load shedding and generator protection; if the frequency
collapses the site bus goes dead. The one-line display has the load-shedding
panel (breakers, island selection, UFLS stage per feeder), synchro-checked
resynchronisation, governor and RoCoF settings, energy and cost accounting.

![Cryoplant](docs/screenshots/cryoplant.png)

**Cryoplant.** Four screw compressors, a cold box and purifier, gas storage, a
liquid-helium dewar and the magnet circuit inventory. It serves the collider
sectors (1.9 K) and the tokamak coils (4.5 K). When capacity drops below the
combined demand the shift chooses which machine to protect: BALANCED, PROTECT
HCR-18 or PROTECT LSC; the other one warms up (collider slow aborts, tokamak TF
margin and quench). Faults: compressor trips, cold box contamination, helium
leaks (oxygen deficiency in the hall) and a blocked purifier.

**Tritium facility.** Three storage beds, isotope separation of the LSC
exhaust, the fuel supply line that keeps the LSC storage topped up, and
atmospheric detritiation. SMR-1 makes a little tritium in its coolant. A book
inventory carried forward from measured transfers is compared with the
measured inventory every hour; the difference (MUF) raises an accountancy
alarm. Bed leaks, column upsets, detritiation fan failures, calorimetry drift
and hidden permeation. The **radioactive waste store** collects arisings from
all facilities and ships consignments.

**Isotopes.** Mo-99, Lu-177 and Ir-192 targets in four SMR-1 reflector
positions on an automatic schedule; production follows reactor power, then pool
cooling, hot-cell processing and shipment with decay-corrected yield and
revenue. Target cladding failures raise SMR-1 coolant activity; a dropped
target contaminates the hot cell.

**Services.** Weather (diurnal temperature, humidity, heatwaves), four
cooling tower cells whose cold-water temperature sets SMR-1 condenser
performance and the cryoplant aftercoolers, water chemistry and legionella,
fire water, fire pumps and the site fire brigade (which also attends LSC fires
the fixed systems could not put out), and four low areas with sump pumps and
flood barriers (a flooded SMR-1 basement takes out its AFW pump and diesel).

![Environment](docs/screenshots/environment.png)

**Environment.** A met mast (wind speed and direction, Pasquill stability)
drives a Gaussian plume model from four stacks onto a ring of twelve fence-line
monitors and three off-site stations (gamma, tritium and iodine in air,
deposition, dose) and onto a live dose-rate map. Environmental samples (air
filters, grass, milk, water) come back from the lab hours later.

![Emergency control centre](docs/screenshots/ecc.png)

**Emergency control centre.** Conditions from all plants and the environment
give a recommended classification; the shift supervisor declares it, works
through the timed notification checklist and orders the site muster to an
assembly point, preferably one the plume is not on. Missing persons are found
by the search teams; the dose at the assembly point is recorded.

**Site events** (instructor and scenarios): thunderstorms with lightning (grid
dips, line trips with auto-reclose, a transformer flashover), earthquakes
(seismic trips, cryo and cooling tower trips, switchyard damage, tritium bed
leaks, fires, missing persons, a small LOCA at high acceleration), heatwaves,
flash floods, SCADA outages that blank one desk's displays (the SMR's hard-wired
annunciator still works) and wind shifts.

**Operations.** SMR-1 burns its fuel: a cycle counter, burn-up in EFPD,
automatic boron letdown and a full **refuelling outage** (shutdown, borate,
cooldown on the steam dumps, RHR, vent, 19 fuel moves, reassembly and heat-up
to a fresh core in hot standby). A cross-facility **maintenance plan** (the LSC
jobs raise real LSC work orders), written **shift handover** reports, a weekly
**experiment schedule** (pulses, luminosity, energy, isotope deliveries) and a
**site budget** (electricity, helium, waste, staff, maintenance, isotope
revenue).

## Training and scenarios

From the main menu or SITE / TRAINING: four guided exercises and thirteen
scored challenges. Each prepares its own plant (your site is saved first and
untouched), shows the brief, the steps and hints, scores objectives as they are
met or lost, and grades the run A to F; best scores are kept.

| | |
|---|---|
| Training | LSC-1 first pulse; HCR-18 physics fill; SMR-1 reactor trip response; SMR-1 start-up from hot standby |
| SMR-1 | stuck-open PORV; station blackout; steam generator tube rupture |
| HCR-18 / LSC-1 | quench recovery; access violation; loss of flow at flat-top |
| Site | loss of off-site power; LSC pulse with the flywheel failed; cryoplant trip with both machines cold; tritium release with changing wind; earthquake; heatwave summer peak; island-mode recovery after grid loss |

Every challenge has a test with a scripted crew that passes it, and most have
one showing that doing nothing fails.

## The tokamak

![LSC-1 plant overview at flat-top](docs/screenshots/overview.png)

### Model

**Plasma.** 1.5-D implicit transport on 41 radial nodes (electron and ion
energy, density), stiff transport normalised to IPB98(y,2), H-mode pedestal
with ELMs, sawteeth, neoclassical tearing modes, impurity radiation (W, Ne, Ar,
N, O) and tungsten accumulation, bootstrap, beam, EC and ohmic current, Bosch-Hale
D-T reactivity. Disruptions with thermal and current quench, halo currents,
runaway electron beams and vertical displacement events. Disruption predictor
and mitigation system (massive gas / shattered pellet).

**Machine.** NBI, ECRH and ICRH with their own trips and failures; gas,
pellets and impurity seeding; superconducting TF and CS with quench detection,
fast discharge and arcing if detection fails; cryoplant and cryostat with quench
line and burst disk; divertor with detachment, surface temperature,
recrystallisation, melting and fatigue.

**Balance of plant.** First wall/blanket and divertor cooling loops (pumps,
pressuriser, inventory, in-vessel and ex-vessel breaks with choked flow,
isolation valves), heat sink and turbine where installed; electrical system
(400 kV grid, main transformers, class IV, III and II buses, emergency diesels
with fail-to-start, station batteries, station blackout); vacuum vessel with
steam, hydrogen from steam-metal reactions, air ingress, dust, deflagration,
and the vessel pressure suppression system with its rupture disk; tritium plant;
confinement zones with detritiation trains, stack release and off-site dose;
activation and decay heat; fire zones with suppression; reliability models for
32 components with latent failures.

**Things that can go wrong**, on their own or from the instructor station (33
malfunctions): loss of coolant in-vessel and ex-vessel, loss of flow, air
ingress, quench with and without detection, helium release into the cryostat,
loss of off-site power, station blackout, fires, tritium leaks, detritiation
failure, heating trips, valve and pellet failures, runaway electron beams,
tungsten flakes, loss of heat sink and more. Accidents progress through the
plant: a cooling pipe rupture in the vessel pressurises it, trips the plasma,
isolates the loop and can burst the rupture disk; a station blackout drops the
plant onto batteries and loses vault confinement if the diesels fail.

### Workstation

![Ex-vessel loss of coolant](docs/screenshots/accident.png)

- **Displays** (ISA-101 hierarchy): Level 1 plant overview; plasma, profiles
  (with simulated Thomson scattering), equilibrium, stability, pulse/PCS; H&CD,
  fuel and exhaust, magnets and cryo, vacuum, cooling, electrical,
  confinement, power plant; protection, tech specs, procedures; maintenance,
  shift log, event reports, historian, alarms, settings. Grey when normal,
  colour only for abnormal conditions. Day and night themes.
- **Faceplates** for pumps, valves, heating systems, diesels, the vessel and
  more: click the equipment on a mimic.
- **Alarm management** (ISA-18.2 / EEMUA 191): 68 rationalised alarms in four
  priorities, each with cause, consequence, operator response and procedure;
  first-up banner, acknowledge, shelving with expiry, flood detection,
  return-to-normal handling.
- **Protection**: plasma protection functions PPS-01..07 and safety-important
  functions SIC-01..03 with bypasses and first-out recording.
- **Technical specifications**: 10 LCOs with operating modes 1-4, completion
  times and entry/exit records.
- **Procedures**: NOP-01..06 (start-up, pulse, dwell, shutdown, surveillance,
  outage) and EOP-01..09 (vacuum loss, LOCA, loss of flow, disruption,
  tritium, quench, helium release, blackout, fire), with step tracking.
- **Maintenance**: work orders with the plant conditions they need (vessel
  vented, TF off ...), surveillance tests, equipment reliability.
- **Event reports** drafted automatically after trips and accidents, with the
  sequence of events and required actions.
- **Roles** (Operator, Supervisor, Engineer, Instructor) with an audit trail,
  shift log, select-then-execute confirmation for safety-relevant commands.
- **Instructor station** (Ctrl+Shift+I): speed, freeze, fast time,
  malfunctions, initial conditions (IC-0 reset, save/load named ICs),
  reliability multiplier, scenario load.

Keys: F5 start pulse, F6 soft stop, F7 fast shutdown, F8 fire DMS, F9 silence,
Shift+F9 acknowledge all, F1 procedures, Ctrl+Shift+I instructor station.

![Event report](docs/screenshots/reports.png)

## Sound

All plant sound is synthesised from the plant state: transformer hum (follows
the TF and heating load), cryoplant compressors, coolant pumps, turbine,
high-voltage whine from the heating supplies, gas injection hiss, ventilation,
UPS inverter whine. It changes as the plant does and goes nearly silent in a
station blackout. Events are heard as well: pellet injection, a structure-borne
thump on disruptions, a deep rumble for a TF dump, steam release or
deflagration. The SMR adds its reactor coolant pumps and turbine hall, steam
roaring through relief valves, the clunk of a reactor trip and hydrogen burns;
the collider its klystron buzz and cryo compressors, beam dumps and quenches.

Each facility has its own alarm voice. The **tokamak** control room annunciates
Japanese-style: soft struck-bell tones by priority (a single chime for low, a
two-note "pin-pon" for medium, rising arpeggios repeated for high, a quick
triple chime for a protection trip), a fast alternating high-low chime run on
disruptions, its PA calls framed by a rising four-note chime before and a
falling one after, and a slow wail siren (long rise, hold, long fall) for its
emergencies. The **collider** keeps the harsh square-wave patterns by priority
and a klaxon; **site utilities** use their own industrial tones (a pulsed
two-tone warble for high, a wavering tone for medium, a short upward blip for
low); a site-wide emergency sounds the fast rising and falling siren everywhere.
The SMR control room keeps its original electric **alarm bell** (a clapper on a
gong) that rings until silenced or acknowledged, a ringback buzzer when windows
clear, and a containment evacuation horn. The PA announcer reads emergency
announcements through a band-limited, compressed, reverberant chain with a
chime, in plant-announcer style ("Attention all personnel..."), repeating
emergency calls every 45 s until acknowledged; narrator mode (settings) adds the
consequence and the expected control room response to each call.

The sound follows where you are working. The facility on display (tokamak,
collider, SMR or utilities) is heard in full and the rest of the site comes
through the walls: its machinery at a third of the level, and its alarms
low-passed and quiet, so you still notice trouble next door without it drowning
your own annunciator. The site overview, ECC and operations displays put you in
the site control room, where everything is heard at about three-quarters level.

Volumes, mute and narrator mode are under SETTINGS; `toksim gui --mute` or
`TOKSIM_AUDIO=off` disable audio.

`toksim audio-check --out check.wav` renders the whole signal set and a PA test
call to a WAV file and prints levels, to check a workstation's audio and voice
without running the plant.

## Persistence

The site is saved in the data directory's `plants/` (normally
`~/.local/share/toksim/plants/`, `%APPDATA%\toksim\plants` on Windows): one tokamak plant per scenario
(`<plant>.toksim` plus its historian `<plant>.hist`) and the rest of the site
(`site.toksim`: collider, SMR, site utilities, intercom; `collider.hist`,
`smr.hist`, `site.hist`). Settings and best scenario scores are kept in
`settings.json` and `scores.json`; scenario runs are never saved over the site. The
station that runs the site (or `toksim server`) saves every 5 minutes of plant
time, every 2 minutes of wall time, after each tokamak pulse, on exit and on
SIGINT/SIGTERM. Joined stations save nothing.

Reset at any time from the instructor station: **IC-0** for the tokamak, the
collider, the SMR, the site utilities or the whole site replaces it with an as-built one (the old
state is kept as a timestamped `.bak`). `toksim gui --fresh` starts a fresh site.
Named site initial conditions go to `~/.local/share/toksim/ics/`. Pulse archives
(CSV per pulse) go to `~/.local/share/toksim/pulses/`.

## Headless runs

```bash
toksim run large-sc-tokamak --pulses 3 --flattop 300 --csv trend.csv
toksim run compact-hts --malfunction loca_in_l --max-time 400
toksim run demo-class --save-state ~/.local/share/toksim/plants/demo-class.toksim
```

`--malfunction` inserts a malfunction at flat-top; `--save-state` writes a
plant state (and its historian) that the workstation or the instructor station
can load. Event reports are printed at the end of a run.

## Source

```
crates/toksim-core   simulation, no UI: tokamak (physics, plant, control, safety, engine),
                     collider/, smr/, site.rs
crates/toksim        CLI, egui workstation, instructor station, audio, persistence,
                     net.rs (multi-station protocol, server and client)
scenarios/           built-in scenario files
nix/package.nix      Nix package
legacy/python/       TOKSIM 1.x (Python/Qt), kept for reference
```

The whole site runs at several hundred times real time on one core (about
20-100 us per 10 ms step; the collider and the SMR add a few microseconds).
Tests cover the tokamak reference bands, SMR transients (trip, stuck PORV, large
LOCA, station blackout to core damage), collider fills and machine protection,
site coupling and a two-station network session. Its plasma model reproduces the Python
version's flat-top results (tests in `crates/toksim-core/tests/bands.rs`).
