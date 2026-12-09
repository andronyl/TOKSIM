TOKSIM @VERSION@ - research site simulator
==========================================

A control-room simulator of a research site: the LSC-1 superconducting
tokamak, the HCR-18 hadron collider with its experiments, the SMR-1 small
pressurised-water reactor (an older plant with known weaknesses) and the
shared site utilities that tie them together: the site electrical network
with SMR-1 as the site power station, the central helium cryoplant, the
tritium facility, isotope production, cooling water and fire services,
environmental monitoring and the emergency control centre.

The full operator manual is MANUAL.md in this folder (plain text, readable
in any text editor): every plant, display, alarm, sound, scenario and setting.

Starting
--------
Linux:    ./toksim          (or double-click toksim)
Windows:  double-click toksim.exe

The main menu offers: continue the site, a fresh site, training exercises and
scored scenarios, hosting or joining a multiplayer session, and settings
(interface scale, theme, volumes, operator name, team and desk).

Command line (both systems; on Windows run from a terminal):
  toksim --help
  toksim gui --desk utilities --role supervisor --name Ada --team blue
  toksim server --port 47031 --password secret     (dedicated server)
  toksim join HOST:47031 --desk smr --name Bob     (join a session)
  toksim audio-check                               (test sound and voice)

Multiplayer uses TCP port 47031 by default; open it on the hosting machine's
firewall.

Desks
-----
SHIFT SUPERVISOR (everything), TOKAMAK, COLLIDER, EXPERIMENTS, SMR-1,
SITE UTILITIES and INSTRUCTOR. The instructor station (Ctrl+Shift+I) inserts
malfunctions and site events (storms, earthquakes, heatwaves, floods, SCADA
outages) and starts scenarios.

Your data
---------
Linux:    ~/.local/share/toksim   (or $XDG_DATA_HOME/toksim)
Windows:  %APPDATA%\toksim
Set TOKSIM_DATA to keep everything somewhere else (for example on a USB
stick). The plant is saved automatically and when you leave.

Sound
-----
The plant announcer uses the bundled Piper speech engine (piper/) and the
voice in voices/. To use another Piper voice put its .onnx and .onnx.json in
voices/ (the first one alphabetically is used) or set TOKSIM_VOICE.

Requirements
------------
@OS@ x86_64, OpenGL 2.0 or newer. Linux builds need glibc 2.28 or newer
and ALSA (libasound.so.2), present on all mainstream desktop distributions.

See CREDITS.txt and licenses/ for third-party software and its licences.
