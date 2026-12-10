# ADR 0001: Simulation core without UI, egui workstation

Status: accepted (2.0.0)

## Context
TOKSIM 1.x was a Python/Qt program in which the model and the screens were
intertwined; it could not run headless and was slow at high speed-ups.

## Decision
Split the program into `toksim-core` (the whole site model, no UI, no I/O
beyond explicit save/load) and `toksim` (CLI, egui workstation, audio,
network). The core steps at a fixed 10 ms. The workstation draws everything
with the egui painter, including mimics, charts and the 3D map, so there is
no GPU code to port.

## Consequences
Headless runs, servers and tests use the same model as the workstation.
Displays cannot reach into the plant except through commands, which makes
multiplayer and audit trails straightforward.
