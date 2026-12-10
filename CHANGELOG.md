# Changelog

All notable changes to TOKSIM are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
