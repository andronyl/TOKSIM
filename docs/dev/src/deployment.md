# Configuration and deployment

`toksim.toml` ([ADR 0007](adr.md)) configures the dedicated server; the
annotated defaults are in `packaging/toksim.example.toml` and the JSON Schema in
`docs/toksim.schema.json`. Environment variables override the file:
`TOKSIM_SERVER_PORT=47100`, `TOKSIM_LIMITS_MAX_CLIENTS=8`,
`TOKSIM_LOGGING_LEVEL=debug`.

| deployment | files |
|------------|-------|
| systemd | `packaging/systemd/toksim.service` (hardened; `systemctl stop` saves) |
| Windows service | `toksim service install --config C:\toksim\toksim.toml` |
| container | `Dockerfile`, `packaging/docker-compose.yml` |

Health: `GET /health` on `server.health_port` answers JSON with the status
(`ok` or `degraded` when the simulation lags or saving fails), stations, plant
time and the age of the last save; `GET /ready` answers 503 until the server
listens. `toksim health host:port` is the probe the container image uses.

Shutdown: SIGINT, SIGTERM or a service stop saves the site and exits 0; a
second signal during the save exits at once.
