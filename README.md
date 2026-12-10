# TOKSIM 2

Simulator of a research site on Sado Island, Japan, built as the site's own
control-room software rather than a game. Four machines and the plant they
share make one facility, and the island around it is part of the simulation:

- **LSC-1**, a large superconducting tokamak (fusion power plant prototype)
- **HCR-18**, an 18 km superconducting hadron collider with four experiments
- **SBR-1**, a small boiling water reactor (180 MWt / 56 MWe), which is also
  the **site power station**
- **SRR-1**, a 2 MW pool-type research reactor that pulses to over a gigawatt
- **HSN-1**, a pulsed spallation neutron source fed by the collider's injector
- the **site utilities**: the 154 kV / 33 kV site network with a flywheel
  motor-generator and island operation on SBR-1, the central helium cryoplant,
  the tritium facility, medical isotope production, cooling towers, fire
  services, flooding, environmental monitoring with a plume model, and the
  emergency control centre
- the **island**: its real coastline, terrain, towns, roads and ports; Sado's
  climate with winter monsoon snow and typhoons; JMA seismic intensities and
  tsunami warnings; and an off-site emergency response with evacuation by
  road and ferry

Each facility has an ISA-101 grey process HMI (with Japanese mimic conventions
where Japanese practice differs) with protection systems, alarms, event
reports, a historian and an instructor station, plus a plant soundscape and a
PA announcer. Every display, alarm, procedure, scenario and report is
available in English and Japanese, switchable at any time. The site is
persistent; several workstations can share it over the network; training
exercises and scored scenarios come with it, and every run can be replayed in
an after-action review.

All organisations in the simulator are fictional or generic ("the prefectural
government", "the national nuclear regulator", the broadcaster "TSB Tokisora
Broadcasting"); plant names are invented.

![Site overview](docs/screenshots/site.png)

## Download and run (no install)

Standalone builds include the Piper speech engine with two British English
voices (the plant announcer and the broadcaster's newsreader), the Noto Sans JP
font for Japanese text, and the manual in both languages (`MANUAL.md`,
`MANUAL.ja.md`):

- **Linux** (x86_64, glibc 2.28 or newer): `toksim-2.3.0-linux-x86_64.tar.gz`,
  unpack and run `./toksim`, or the single-file
  `toksim-2.3.0-linux-x86_64.AppImage`
- **Windows** (x86_64): `toksim-2.3.0-windows-x86_64.zip`, unpack and run
  `toksim.exe`, or install `toksim-2.3.0-windows-x86_64.msi`
- **macOS**: `toksim-2.3.0-macos-<arch>.tar.gz` from the GitHub release

Every release lists SHA-256 checksums, a software bill of materials and signed
build provenance; see SECURITY.md for how to verify a download.

They are built by `packaging/make-release.sh` into `dist/`. Data lives in
`~/.local/share/toksim` (Linux) or `%APPDATA%\toksim` (Windows); set
`TOKSIM_DATA` to keep it elsewhere, for example on a USB stick.

Started without arguments, TOKSIM opens the **main menu**: continue the site,
start a fresh site, training and scenarios, host or join a multiplayer session,
settings (language, interface scale, day/night/high-contrast theme,
colour-blind-safe colours, point-and-call prompts, volumes, announcer mode,
start speed, tokamak configuration, operator name, team, desk and role) and
quit.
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

Desks: `supervisor` (everything, including the ECC and the off-site
response), `tokamak`, `collider`, `experiments`, `smr` (SBR-1), `rr` (SRR-1),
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
nix-build nix/bin.nix --arg tarball ./toksim-2.3.0-linux-x86_64.tar.gz
./result/bin/toksim
# or keep it installed:
nix-env -f nix/bin.nix --arg tarball ./toksim-2.3.0-linux-x86_64.tar.gz -i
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
rhasspy/piper-voices release; the newsreader uses `en_GB-cori-medium`, public domain, when
it is installed next to it), puts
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
issued them, so the desks decide who may do what: the SBR-1 desk can scram the
reactor, the experiments desk can only run its detectors, the shift supervisor
can do everything.

```bash
# on the machine that runs the site (a workstation, or headless)
toksim gui --host --password tmi
toksim server --password tmi

# on the other machines
toksim join 192.168.1.20 --desk smr --name alice --password tmi
toksim join 192.168.1.20 --desk rr --name erin --password tmi
toksim join 192.168.1.20 --desk collider --name bob --password tmi
toksim join 192.168.1.20 --desk experiments --name carol --password tmi
toksim join 192.168.1.20 --desk instructor --role instructor --name dave --password tmi
```

The default port is 47031 (TCP). On NixOS, open it on the host:
`networking.firewall.allowedTCPPorts = [ 47031 ];`. The password never crosses
the network (stations prove they know it), but the traffic itself is not
encrypted: use it on a local network, or over a VPN or SSH tunnel. A station
that loses its connection keeps trying, shows *reconnecting*, and comes back in
step with the host; commands given meanwhile are refused, never queued. All
stations must run the same minor version (2.3 talks to 2.3).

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

## Hosting a site server

`toksim server` runs the site without a window for a training centre or a
long-running exercise. It reads `toksim.toml` from the data directory (or
`--config <file>`); every key is optional, the annotated defaults are in
`packaging/toksim.example.toml`, and environment variables override the file
(`TOKSIM_SERVER_PORT=47100`, `TOKSIM_SERVER_PASSWORD_FILE=/run/secrets/pw`).

```bash
toksim config check          # validate the file and the environment
toksim config show           # the effective configuration (password hidden)
toksim server                # run; Ctrl+C or SIGTERM saves and stops
toksim health 127.0.0.1:47032
```

The server answers `GET /health` (status, stations, plant time, real-time
factor, age of the last save) and `GET /ready` on port 47032 (localhost by
default) for monitoring. It saves every two minutes and on shutdown, and logs
to the terminal and to daily files in the data directory's `logs/` (14 days
kept; `--log-level debug` or `TOKSIM_LOG=debug` for more detail). Ready-made
deployments: `packaging/systemd/toksim.service` (Linux), `toksim service
install` (a Windows service) and the `Dockerfile` with
`packaging/docker-compose.yml` (a container with a health check).

## Sado Island

The site stands on the west coast of Kosado, the southern lobe of Sado Island
in the Sea of Japan, at 12 m above sea level behind a 15 m seawall. The map
data (coastline, trunk to tertiary roads, towns, ports, the ferry routes from
Ryotsu and Ogi) come from OpenStreetMap (© OpenStreetMap contributors, ODbL)
and the terrain from a 200 m elevation model; `tools/build_sado_geo.py`
rebuilds them.

- **Time.** The plant clock shows Japan Standard Time; dates are written
  2031年1月14日 in Japanese and 2031-01-14 in English.
- **Climate.** Monthly normals for Sado; the winter monsoon brings north-
  westerly gales, snow on the ground and salt spray on the insulators
  (flashovers on the 154 kV line); summer typhoons; the wave height in the
  strait decides whether the ferries sail.
- **Earthquakes and tsunamis.** Ground motion is reported in JMA seismic
  intensity (shindo 0 to 7); SBR-1 and SRR-1 trip at 80 gal. Tsunamis come
  with advisories, warnings and major warnings, arrive after a delay, flood
  the coastal roads and can overtop the seawall.
- **Electricity** is 50 Hz, as in eastern Japan.

## The site

![SBR-1 plant mimic](docs/screenshots/sbr_mimic.png)

**SBR-1 (180 MWt / 56 MWe boiling water reactor).** Six-group point kinetics
with void, Doppler, xenon and samarium feedback; a two-node vessel (liquid and
dome steam) with flashing and condensation; recirculation pumps with jet pumps,
separators and dryers; the **power-flow map** with rod lines, natural
circulation and the **instability exclusion region**, where density-wave
oscillations grow until the **OPRM** trips the reactor; thermal limits MCPR,
LHGR and MAPLHGR. Nuclear instrumentation from source to power range (SRM,
IRM with range switching, APRM, LPRM), the rod worth minimiser and the rod
sequence control system, scram accumulators, CRD hydraulics, alternate rod
insertion and standby liquid control. A mode switch with its interlocks;
three-element feedwater control; MSIVs, turbine bypass, six SRVs (three on
ADS). ECCS: RCIC, HPCF, core spray and RHR (LPCI, shutdown cooling, pool
cooling, sprays). A pressure-suppression containment: drywell and wetwell with
a nitrogen-inerted suppression pool, vacuum breakers, the heat capacity
temperature limit and filtered venting through the wetwell. A realistic
startup from cold shutdown to the grid.

**Severe accidents and SAMG.** Core uncovery, heat-up, zirconium oxidation and
hydrogen, melt, relocation, vessel failure and core-concrete interaction;
hydrogen in the drywell, wetwell and reactor building (recombiners, burns, a
building explosion); a source term to the environment with an INES estimate.
The SAMG display tracks SAG-1 to SAG-6 and SCG-1; fire engines and power
supply trucks come from the emergency equipment yard on high ground and
connect to the vessel, the drywell spray and the division I bus.

27 SBR-1 malfunctions include recirculation pump trips into the instability
region, MSIV closure with failure to scram, loss of feedwater with RCIC
trips, a stuck-open SRV, LOCAs, station blackout and SLC failure.

![SBR-1 reactor: power-flow map and rods](docs/screenshots/sbr_reactor.png)

![SRR-1 research reactor](docs/screenshots/rr.png)

**SRR-1 (2 MW pool-type research reactor).** Uranium-zirconium-hydride fuel
with a strong prompt temperature coefficient. Steady state up to 2 MW under an
automatic power controller on the regulating rod, and **pulse mode**: the
transient rod is fired out by compressed air from below 1 kW, the power rises
on a millisecond period to over a gigawatt and the fuel temperature turns it
round (a $2.00 pulse peaks at about 1.2 GW with an 11 ms width). Pool cooling
with a primary pump, heat exchanger and N-16 diffuser; four beam ports with
shutters and beam-area interlocks; irradiation positions for I-131 and Sm-153
targets that go to the isotope laboratory; a pneumatic rabbit for activation
analysis. Eleven malfunctions (a pool liner leak, pump and diffuser trips, a
stuck transient rod or shutter, a fuel element failure, loss of supply).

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
EMERGENCY). The alarm banner and summary cover the whole site. SBR-1's
hard-wired annunciator windows are re-transmitted there.

## The site utilities

![Site electrical network](docs/screenshots/site_electrical.png)

**Electrical network.** One 33 kV site bus fed by the 154 kV grid and by
SBR-1. Nine feeders (LSC pulsed power, LSC auxiliaries, HCR-18 powering, the
experiment halls, the cryoplant, the tritium facility, services, hot cells,
offices) carry their facility's real load, about 120 MW with everything cold
and 270 MW during a pulse. SBR-1 runs at a manual set point or **load-follows**
site demand against a contracted import. The LSC's pulsed loads go through a
**flywheel motor-generator** (220 MW, 3.2 GJ); with it out of service the pulse
edges reach the bus, SBR-1's governor swings with them and its loss-of-mains
(RoCoF) relay can trip the generator, which trips the reactor. When the grid is
lost with the island scheme armed, the pre-selected feeders are shed and SBR-1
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
atmospheric detritiation. SBR-1 makes a little tritium in its coolant. A book
inventory carried forward from measured transfers is compared with the
measured inventory every hour; the difference (MUF) raises an accountancy
alarm. Bed leaks, column upsets, detritiation fan failures, calorimetry drift
and hidden permeation. The **radioactive waste store** collects arisings from
all facilities and ships consignments.

**Isotopes.** Mo-99, Lu-177 and Ir-192 targets in four SBR-1 reflector
positions on an automatic schedule, and I-131 and Sm-153 from SRR-1; production follows reactor power, then pool
cooling, hot-cell processing and shipment with decay-corrected yield and
revenue. Target cladding failures raise SBR-1 coolant activity; a dropped
target contaminates the hot cell.

**Services.** Weather (diurnal temperature, humidity, heatwaves), four
cooling tower cells whose cold-water temperature sets SBR-1 condenser
performance and the cryoplant aftercoolers, water chemistry and legionella,
fire water, fire pumps and the site fire brigade (which also attends LSC fires
the fixed systems could not put out), and four low areas with sump pumps and
flood barriers (a flooded SBR-1 basement takes out its HPCF pump and a diesel).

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
flash floods, heavy snow, typhoons, tsunamis, SCADA outages that blank one
desk's displays (SBR-1's hard-wired annunciator still works) and wind shifts.

**Operations.** SBR-1 burns its fuel: a cycle counter, burn-up in EFPD, a rod
pattern that is withdrawn as the cycle goes on, and a full **refuelling
outage** (shutdown, cooldown on the bypass valves, shutdown cooling on RHR,
head removal and reactor well flooding, fuel moves, reassembly and a fresh
core). A cross-facility **maintenance plan** (the LSC
jobs raise real LSC work orders), written **shift handover** reports, a weekly
**experiment schedule** (pulses, luminosity, energy, isotope deliveries) and a
**site budget** (electricity, helium, waste, staff, maintenance, isotope
revenue).

## Off-site emergency response

![Off-site response](docs/screenshots/offsite.png)

The **PAZ** (5 km) and the **UPZ** (30 km) around the site hold most of the
island's towns. The authorities (all generic: the city office, the prefectural
government, the national nuclear regulator, the national emergency response
headquarters, the police, the island fire headquarters, the coast guard, the
ferry operator, the press) act on what the site tells them: an Article 10
notification for a site area emergency, an Article 15 report for a general
emergency. If the site does not report, the regulator finds the class on the
plant data link half an hour later and says so.

- **Protective actions.** At a site area emergency the PAZ prepares to
  evacuate; at a general emergency the PAZ evacuates and takes stable iodine
  and the UPZ shelters. Monitoring posts in every town trigger evacuation at
  OIL1 (500 uSv/h) and relocation at OIL2 (20 uSv/h). Sheltering and iodine
  cut the doses; every community's dose and the collective dose are tracked.
- **The telephone.** Incoming calls ring and must be answered; the ECC asks
  the prefecture for buses and UPZ iodine, the police for traffic control,
  the ferry operator for a chartered ship and the fire headquarters for an
  ambulance, and reports a provisional **INES** rating.
- **Evacuation.** Cars (in platoons) and buses drive the real road network
  to reception centres in the north or to the ports; ferries carry people off
  the island from Ryotsu and Ogi. Congestion, snow (and closed mountain
  passes), earthquake damage and tsunami flooding slow them down. Fire
  engines and power trucks drive to the site on the same roads.
- **Projected dose.** A 7-day projection over the island from the present
  release and weather.

![3D island map](docs/screenshots/map3d.png)

**3D map.** Terrain, coastline, roads (closed sections in red), the plume,
town dose rates, every vehicle and the ferries, drawn with the workstation's
own renderer (no extra software). Drag to orbit, right-drag to pan, scroll to
zoom, or follow a vehicle.

![Emergency broadcast](docs/screenshots/broadcast.png)

**Emergency broadcast bar.** During a general emergency, a tsunami warning or
an earthquake of JMA intensity 6- or stronger, the fictional broadcaster TSB
(ときそら放送) goes on air across the top of every station: a map strip that
zooms from all of Japan to Sado and Niigata (tsunami warning coasts in JMA
colours, seismic intensity squares, the PAZ and UPZ rings, the plume and the
monitoring posts on a dose-rate scale; map data from Natural Earth, public
domain), a ticker of Japanese headlines with English underneath, an original
alert chime and a newsreader voice reading bulletins at intervals with
Japanese subtitles. It clears when the emergency ends.

## Japanese operating practice

- **Point and call (指差呼称).** Critical operations (scram reset, mode
  switch, SRV and ADS, firing a pulse, opening a beam shutter ...) show a
  prompt with the phrase to call; the confirmation is recorded and skipped
  calls are counted for the review. Prompts can be turned off in the settings.
- **KY (危険予知) before work.** A maintenance job cannot be released until
  its team has held a danger prediction check: name the hazards and the
  countermeasure. Hazards nobody named lead to near misses (ヒヤリハット) and,
  sometimes, injuries while the work runs.
- **Shift handover meeting (引継ぎ).** The outgoing supervisor opens the
  meeting; plant status, abnormal conditions, limits, work, alarms, schedule
  and safety are each confirmed by the incoming shift, who then takes the
  watch.
- **Mimics** follow Japanese convention: red is running, open or energised,
  green is stopped or closed; annunciator windows are red for major faults
  (重故障), amber for minor (軽故障) and white for status.

## Training and scenarios

From the main menu or SITE / TRAINING: five guided exercises and twenty
scored challenges. Each prepares its own plant (your site is saved first and
untouched), shows the brief, the steps and hints, scores objectives as they are
met or lost, and grades the run A to F; best scores are kept.

| | |
|---|---|
| Training | LSC-1 first pulse; HCR-18 physics fill; SBR-1 turbine trip and scram; SBR-1 startup to 50 %; SRR-1 $2.00 pulse |
| SBR-1 | stuck-open SRV; station blackout; recirculation pump trip into the instability region; MSIV closure with failure to scram; loss of feedwater with RCIC trips; melt in progress (SAMG) |
| SRR-1 | pool level falling |
| Off-site | snow, a melt and the island's people (ECC, notifications, evacuation, INES) |
| HCR-18 / LSC-1 | quench recovery; access violation; loss of flow at flat-top |
| Site | loss of off-site power; LSC pulse with the flywheel failed; cryoplant trip with both machines cold; tritium release with changing wind; earthquake; heatwave summer peak; island-mode recovery after grid loss |

Every challenge has a test with a scripted crew that passes it, and most have
one showing that doing nothing fails.

## After-action review

![After-action review](docs/screenshots/aar.png)

Every scenario run is recorded (free play on request): key parameters every
five seconds, every log entry and operator command, the scenario's progress.
SITE / AFTER-ACTION REVIEW replays a recording with a timeline scrubber and
charts, lists what happened around the cursor, compares the run with the
scenario's **ideal response** (each action, when it should have been done and
when it was) and exports a Markdown **shift report** in the display language.
Recordings are kept in `recordings/` in the data directory.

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
(154 kV grid, main transformers, class IV, III and II buses, emergency diesels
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

![First-wall coolant flow lost, ending in an in-vessel break](docs/screenshots/accident.png)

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
Shift+F9 acknowledge all, F1 help, Ctrl+Shift+I instructor station.

![Event report](docs/screenshots/reports.png)

## Sound

All plant sound is synthesised from the plant state: transformer hum (follows
the TF and heating load), cryoplant compressors, coolant pumps, turbine,
high-voltage whine from the heating supplies, gas injection hiss, ventilation,
UPS inverter whine. It changes as the plant does and goes nearly silent in a
station blackout. Events are heard as well: pellet injection, a structure-borne
thump on disruptions, a deep rumble for a TF dump, steam release or
deflagration. SBR-1 adds its recirculation pumps and turbine hall, steam roaring through
the SRVs and the filtered vent, the clunk of a scram and hydrogen burns; SRR-1
its pool pump and N-16 diffuser and the crack and thud of a pulse; the
collider its klystron buzz and cryo compressors, beam dumps and quenches.

Each facility has its own alarm voice. The **tokamak** control room annunciates
Japanese-style: soft struck-bell tones by priority (a single chime for low, a
two-note "pin-pon" for medium, rising arpeggios repeated for high, a quick
triple chime for a protection trip), a fast alternating high-low chime run on
disruptions, its PA calls framed by a rising four-note chime before and a
falling one after, and a slow wail siren (long rise, hold, long fall) for its
emergencies. The **collider** plays dry marimba motifs by priority and
announces serious alarms ("Collider alarm ..."); **SRR-1** uses slow
descending vibraphone bells and its own spoken calls; **site utilities** use their own industrial tones (a pulsed
two-tone warble for high, a wavering tone for medium, a short upward blip for
low); a site-wide emergency sounds the fast rising and falling siren everywhere.
The SBR-1 control room has a hard-wired annunciator with an electric **alarm
bell** that rings until silenced or acknowledged, a ringback buzzer when
windows clear, and a containment evacuation horn. The broadcaster has its own
alert chime and newsreader. The PA announcer reads emergency
announcements through a band-limited, compressed, reverberant chain with a
chime, in plant-announcer style ("Attention all personnel..."), repeating
emergency calls every 45 s until acknowledged; narrator mode (settings) adds the
consequence and the expected control room response to each call.

The sound follows where you are working. The facility on display (tokamak,
collider, SBR-1, SRR-1 or utilities) is heard in full and the rest of the site comes
through the walls: its machinery at a third of the level, and its alarms
low-passed and quiet, so you still notice trouble next door without it drowning
your own annunciator. The site overview, ECC and operations displays put you in
the site control room, where everything is heard at about three-quarters level.

Volumes, mute and narrator mode are under SETTINGS; `toksim gui --mute` or
`TOKSIM_AUDIO=off` disable audio.

`toksim audio-check --out check.wav` renders the whole signal set and a PA test
call to a WAV file and prints levels, to check a workstation's audio and voice
without running the plant.

## Language, help and accessibility

- **Japanese and English.** SETTINGS > language switches every display,
  alarm, procedure, scenario, report and menu at once (a pseudo-locale shows
  untranslated text). Japanese text uses the bundled Noto Sans JP (SIL Open
  Font License). Plant tags and units stay as they are. The voices speak
  English; every spoken call and bulletin is subtitled in Japanese. The
  catalogue is `crates/toksim/i18n/ja.tsv`; a test checks that every
  user-visible string has a translation.
- **Help.** F1 opens help for the display you are on; SITE / MANUAL shows
  this manual in the display language.
- **Accessibility.** A high-contrast theme, colour-blind-safe (Okabe-Ito)
  alarm and trend colours, text contrast checked against WCAG 2.2 AA, alarm
  priorities always shown as text as well as colour, visible keyboard focus,
  full keyboard operation (Tab, Shift+Tab, Enter, Space, Esc, F-keys) and
  controls at least 24 px tall (WCAG 2.2 target size; SETTINGS > compact
  controls gives the denser layout of earlier versions).
- **Diagnostics.** SITE / DIAGNOSTICS shows the version, the data files and
  their backups, simulation timing, the network connection and the recent
  log. Include it when you report a problem.

![Diagnostics](docs/screenshots/diagnostics.png)

## Persistence

The site is saved in the data directory's `plants/` (normally
`~/.local/share/toksim/plants/`, `%APPDATA%\toksim\plants` on Windows): one tokamak plant per scenario
(`<plant>.toksim` plus its historian `<plant>.hist`) and the rest of the site
(`site.toksim`: collider, SBR-1, SRR-1, site utilities, the off-site
response, intercom; `collider.hist`, `smr.hist`, `site.hist`). Settings and best scenario scores are kept in
`settings.json` and `scores.json`; scenario runs are never saved over the site. The
station that runs the site (or `toksim server`) saves every 5 minutes of plant
time, every 2 minutes of wall time, after each tokamak pulse, on exit and on
SIGINT/SIGTERM. Joined stations save nothing.

Every save is written in full before it replaces the previous one, and the
three previous versions are kept (`site.toksim.1` .. `.3`); a damaged save is
replaced by its newest readable backup automatically. Saves from older
versions are converted when they load. If one part of the site cannot be read,
only that part starts fresh and the message says which. Should TOKSIM ever
crash, it writes a report and an emergency save of the site to `crash/` in the
data directory.

Reset at any time from the instructor station: **IC-0** for the tokamak, the
collider, SBR-1, SRR-1, the site utilities or the whole site replaces it with an as-built one (the old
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

## Continuous integration and releases

GitHub Actions check every push on Linux, Windows and macOS
(`.github/workflows/ci.yml`): formatting, clippy, documentation, the tests
(including golden scenario traces, display snapshots and the translation check),
80 % coverage, licences and advisories, a multiplayer soak, the container image
and the Nix flake; fuzzing runs weekly and an hour-long soak nightly. A tagged
release (`v*`) builds the Linux tarball and AppImage, the Windows zip and MSI
and the macOS bundle with Piper, both voices, the Japanese font and the
manuals, with checksums, an SBOM and build provenance
(`.github/workflows/release.yml`). The developer guide is in `docs/dev`
(`mdbook serve docs/dev`).

## Source

```
crates/toksim-core   simulation, no UI: tokamak (physics, plant, control, safety, engine),
                     collider/, smr/ (SBR-1), rr/ (SRR-1), site/, offsite/, broadcast.rs,
                     aar/, geo.rs (Sado), clock.rs (JST)
crates/toksim        CLI, egui workstation, instructor station, audio, persistence,
                     net.rs (multi-station protocol, server and client), i18n
tools/               map data builders (Sado, Japan), i18n wrapper
scenarios/           built-in scenario files
nix/package.nix      Nix package
legacy/python/       TOKSIM 1.x (Python/Qt), kept for reference
```

The whole site runs at several hundred times real time on one core (about
20-100 us per 10 ms step; the collider and the reactors add a few microseconds).
Tests cover the tokamak reference bands, SBR-1 transients and its startup
from cold, SRR-1 steady state and pulses, collider fills and machine
protection, the off-site response and evacuation, the broadcast bar, the
after-action recorder, site coupling, a two-station network session and the
Japanese translation coverage. Its plasma model reproduces the Python
version's flat-top results (tests in `crates/toksim-core/tests/bands.rs`).
