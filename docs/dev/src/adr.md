# Decision records

Architecture decision records live in `docs/adr/`:

- 0001 Simulation core without UI, egui workstation
- 0002 Multiplayer by state mirroring
- 0003 Translation by catalogue
- 0004 Island geography from open data
- 0005 Challenge-response authentication and limits in protocol 2
- 0006 Versioned save envelope, atomic writes and partial salvage
- 0007 One configuration file with schema and environment overrides
- 0008 Clippy pedantic, no panics in shipped code

A new record states the context, the decision and its consequences, and is
never rewritten afterwards: a later decision supersedes it with a new number.
