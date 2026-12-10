# ADR 0002: One authoritative site, mirrored to stations

Status: accepted (2.0.0)

## Context
Several operators share one site, each at a desk with different permissions.

## Decision
One process owns the site and runs the simulation. Stations send commands
tagged with the operator's identity (name, role, desk); the host checks
permissions and executes them. The host sends the site state to every
station, which keeps a read-only mirror for its displays.

## Consequences
There is no divergence between stations and no lock-step simulation. A
station that disconnects loses nothing. Bandwidth grows with the state size,
so historians are sent incrementally.
