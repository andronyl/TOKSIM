# Save files

See [ADR 0006](adr.md). Files live in the data directory:

| file | format | contents |
|------|--------|----------|
| `plants/<scenario>.toksim` | `toksim-plant` | the tokamak plant of one scenario |
| `plants/site.toksim` | `toksim-site` | collider, reactors, utilities, off-site, comms, scenario |
| `plants/*.hist` | binary | historians |
| `ics/*.site` | `toksim-ic` | instructor initial conditions |
| `settings.json` | `toksim-settings` | workstation preferences |
| `*.1` .. `*.3` | | rotating backups |
| `crash/` | | crash reports and emergency saves |

## Changing a saved type
1. Prefer additive changes with `#[serde(default)]`: no version bump needed.
2. For renames or restructuring, bump `persist::format::VERSION`, add a
   `vN_to_vN1` step to `migrate` working on `serde_json::Value`, and add a test
   that loads a file of the old version.
3. Never reuse a field name for a different meaning.
