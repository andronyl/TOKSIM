# Changelog

All notable changes to TOKSIM are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [2.3.0] - 2026-12-11

An engineering release: no new plant features. The site behaves exactly as in
2.2.0 (the golden scenario traces prove it); what changed is how safely it
runs, saves, networks, deploys and is built.

### Added
- Dedicated server mode for real deployments: `toksim.toml` configuration with
  a JSON Schema, validation that lists every problem, and
  `TOKSIM_<SECTION>_<KEY>` environment overrides (`toksim config
  check|show|schema|path`); an HTTP health endpoint (`/health`, `/ready`) and
  `toksim health`; graceful shutdown that saves on SIGINT/SIGTERM; a hardened
  systemd unit, a Windows service (`toksim service install`), a container image
  with a health check and a compose example.
- Structured logging: daily rotating log files (14 kept), `--log-level` and
  `TOKSIM_LOG`.
- A DIAGNOSTICS display: build, data files and backups, simulation timing,
  network health and the recent log, for bug reports.
- A crash handler: a report with a backtrace and the recent log, and an
  emergency save of the running site.
- Compact controls setting (the default now meets the WCAG 2.2 target size).

### Changed
- Network protocol 2: the session password is proven with HMAC-SHA256 over a
  server nonce instead of being sent; versions are negotiated; frames are size
  limited, commands rate limited, failed logins locked out, stations capped and
  idle stations timed out. Stations reconnect by themselves and resynchronise.
  2.3 stations and hosts do not talk to 2.2 ones.
- Saves are versioned envelopes written atomically with three rotating backups;
  older saves are migrated, a damaged file falls back to a backup, and a part of
  the site that cannot be read restarts alone instead of losing the site.
- Controls are at least 24 px tall (WCAG 2.2 AA target size).
- Source files are split to at most 800 lines; every public item of the core is
  documented; errors and identifiers are typed; clippy pedantic with no panics.
- chrono replaced with jiff (chrono is unmaintained).

### Fixed
- The site file did not save SRR-1, the off-site response, the emergency
  broadcast or a running scenario.
- A value that became NaN was saved as `null` and made the save unreadable.
- Floats lost their last bit through JSON (exact parsing now).
- A forged historian record could make the decoder read past its buffer
  (found by fuzzing).
- serde and serde_json updated past yanked versions and three advisories.

### Engineering
- Tests: property tests, golden traces of all 23 scenarios, headless snapshots
  of every display, five fuzz targets, an eight-station one-hour soak (passed:
  12,104 commands, no drops), coverage gate, criterion benchmarks with a 10 %
  regression gate.
- Supply chain: cargo-deny and cargo-audit, CycloneDX SBOM, SHA-256 sums,
  minisign/Authenticode/codesign hooks, SLSA provenance, reproducible builds
  with a pinned toolchain.
- Release: Linux tar.gz and AppImage, Windows zip and MSI, macOS bundle; CI on
  Linux, Windows and macOS; Nix flake check.
- Documentation: mdBook developer guide, ADRs 0005-0008, the user manual from
  one bilingual source, updated SECURITY and CONTRIBUTING.

## [2.2.0] - 2026-12-10

### Added
- The site moves to Sado Island: real coastline, terrain, towns, roads and
  ports (OpenStreetMap), Japan Standard Time, Sado's climate (winter monsoon
  snow, salt spray, typhoons, wave height), JMA seismic intensity, tsunami
  advisories and warnings, a 50 Hz grid and a 154 kV connection.
- SBR-1, a 180 MWt boiling water reactor, replaces SMR-1: 6-group kinetics
  with void, Doppler, xenon and samarium feedback, the power-flow map with the
  instability exclusion region and the OPRM, thermal limits, SRM/IRM/APRM/LPRM,
  RWM and RSCS, scram accumulators, ARI, SLC, recirculation with jet pumps,
  three-element feedwater, MSIVs, SRVs and ADS, RCIC, HPCF, core spray, RHR,
  a pressure-suppression containment with filtered venting, severe accidents
  with SAMG, portable fire engines and power trucks; a cold startup.
- SRR-1, a 2 MW pool-type research reactor with steady-state and pulse modes,
  beam ports, isotope irradiation for the isotope laboratory, its own desk,
  displays, alarms and sounds, eleven malfunctions and two scenarios.
- Off-site emergency response: PAZ and UPZ, notifications (Articles 10 and
  15), protective actions with OIL1/OIL2, stable iodine, doses, calls with the
  (generic) authorities, a provisional INES rating, evacuation by car, bus and
  ferry on the island's roads, slowed by traffic, snow, earthquake damage and
  tsunami flooding; a projected 7-day dose map and a 3D island map.
- The emergency broadcast bar of the fictional broadcaster TSB: a Japan map
  strip, bilingual ticker, an original chime and a newsreader voice.
- Japanese operating practice: point-and-call prompts, KY (danger prediction)
  before work, the shift handover meeting, Japanese mimic colours.
- After-action review: automatic recording, timeline replay, comparison with
  the ideal response, Markdown shift reports in English or Japanese.
- Full Japanese translation of every display, alarm, procedure, scenario,
  report and menu, switchable live; Noto Sans JP bundled; Japanese subtitles
  for spoken calls; README.ja.md.
- F1 context help and a built-in manual viewer; high-contrast theme,
  colour-blind-safe colours, WCAG contrast checks.
- New scenarios: SBR-1 startup, turbine trip, stuck SRV, station blackout,
  recirculation pump trip into instability, MSIV closure with ATWS, loss of
  feedwater, melt in progress; SRR-1 pulse and pool leak; the off-site
  response in snow. Each has a scripted-operator test.
- GitHub Actions: tests, clippy and format on every push; release bundles on
  tags.

### Changed
- The collider and the research reactor have their own Japanese-style alarm
  voices; the site utilities, SBR-1 and the broadcaster their own sounds.

### Removed
- SMR-1 (the 1994 two-loop PWR) and its PWR scenarios.

## [2.1.1] - 2026-12-09

### Changed
- Japanese-style alarms are the default for the tokamak; the harsh alarm set
  was removed.

## [2.1.0]

Releases before 2.1.1 were not published to this repository; their dates
were not recorded.

### Added
- Place-dependent sound: the facility on display is heard in full, the rest
  through the walls.

## [2.0.0]

### Added
- The research site: LSC-1, HCR-18, SMR-1, HSN-1 and the site utilities, in
  Rust with an egui workstation, multiplayer and scored scenarios.

[2.2.0]: https://github.com/andronyl/TOKSIM/compare/1d5914f...v2.2.0
[2.1.1]: https://github.com/andronyl/TOKSIM/commit/1d5914f
