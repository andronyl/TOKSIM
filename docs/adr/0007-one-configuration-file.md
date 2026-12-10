# ADR 0007: One configuration file with schema and environment overrides

Status: accepted (2.3.0)

## Context
The dedicated server was configured by command-line flags only, which suits
neither services (systemd, Windows) nor containers, and typos went unnoticed.

## Decision
`toksim.toml` holds the operational settings in three sections (server,
limits, logging). Defaults, then the file, then `TOKSIM_<SECTION>_<KEY>`
environment variables; command-line flags override all three for `toksim
server`. Unknown keys and out-of-range values are errors that list every
problem at once. A JSON Schema generated from the types is committed
(`docs/toksim.schema.json`) and a test fails when it is stale. Workstation
preferences stay in the settings file the menu writes.

## Consequences
Container and service deployments need no flags. The schema must be
regenerated (`UPDATE_SCHEMA=1`) when a key changes, which the test enforces.
