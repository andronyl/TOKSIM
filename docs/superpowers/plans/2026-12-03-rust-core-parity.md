# TOKSIM 2 — Plan 1: Rust simulation core at parity — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Rust workspace whose `toksim-core` crate reproduces the Python simulator's physics, plant, control, sequencer, alarms, trend and archive. A `toksim` binary provides the headless `list` / `show` / `run` commands at ≥ 200× real time.

**Architecture:** Port module by module from the Python package (which stays in place as the reference oracle). Small Python generator scripts produce golden fixtures and replay traces; the Rust tests compare against them, so numerical parity is proven per module rather than assumed. The engine is single-threaded and deterministic given a seed and command sequence; threading and the console arrive in Plan 2.

**Tech Stack:** Rust 2024 edition (rustc ≥ 1.97), serde + toml + serde_json, rand + rand_chacha + rand_distr, clap 4, thiserror, serde-big-array; Nix flake (`rustPlatform.buildRustPackage`).

**Spec:** `docs/superpowers/specs/2026-12-03-rust-rewrite-design.md` (§5 parity baseline, §10 architecture, §12 constraints).

**Series:** this is Plan 1 of 6, following the spec's build order:
1. core parity + CLI (this plan)
2. egui operator workstation + Instructor Station skeleton (fixes the lag; Python moves to `legacy/python/`)
3. soundscape and alarms
4. plant announcer
5. new plant systems, reliability, accidents, event reports
6. persistence, ICs, maintenance, shift log, procedures, tech specs, historian

Each later plan is written when its predecessor is done, against the interfaces actually built.

## Global Constraints

- Rust stable ≥ 1.97, edition 2024; Linux x86_64 and aarch64.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` are clean at the end of every task.
- The four scenario TOML files load **unchanged**. Same schema and strict validation: unknown section, unknown key or wrong type is an error; an integer is accepted where a float is expected. Error text has the form `<source>: unknown key '<k>' in [<section>]` / `<source>: [<section>].<k> expects float, got string`.
- Defaults of every config field equal those in `toksim/config.py`.
- Trend CSV header is `time_s` followed by the 63 channel names, in the exact order of `TREND_CHANNELS` in `toksim/engine.py`. Values are formatted `%.6g`, time `%.3f`.
- Pulse archive: `$XDG_DATA_HOME/toksim/pulses/pulse_<NNNNN>_<YYYYMMDDTHHMMSS>.{json,csv}` (default `~/.local/share/toksim/pulses`), with JSON keys identical to the Python pulse dict.
- CLI subcommands, options, defaults and printed formats identical to `toksim/cli.py`. Exit code 2 for configuration errors.
- Determinism: the same config, seed and command sequence give bit-identical results on the same build.
- Every simulation-state type derives `Clone, Debug, serde::Serialize, serde::Deserialize` (Plan 6 persists them). Function pointers and closures are rebuilt from config on load, never serialised.
- No panics on user input (scenario files, CLI arguments, commands); errors are values.
- User-facing text uses plant vocabulary (trip, interlock, permissive, pulse, event), as in the Python messages.
- The Python package under `toksim/` is not modified by this plan; it is the reference.
- **Do not create git commits** (the user has not asked for any). Checkpoint steps stage files with `git add` only.

## Review Focus

1. **Malformed or hostile scenario files** (bad TOML syntax, unknown keys, strings for numbers, negative or zero sizes such as `a = 0`) must give a one-line error and exit code 2, never a panic or NaN plant. → Task 1, `rejects_nonphysical_geometry`.
2. **Extreme actuator inputs** (500 MW of ECRH into a nearly empty plasma, zero density, B0 → 0) must keep every profile finite; the plasma ends through a modelled termination, never NaN. → Task 4, `extreme_inputs_stay_finite`.
3. **Commands in the wrong phase** (start during a pulse, TF de-energise during a pulse, DMS fire with no plasma, unknown fault) are rejected with a log entry and change nothing. → Task 7, `commands_rejected_in_wrong_phase`.
4. **Very long runs** (`--max-time 1e5`, auto-cycling) keep memory bounded: the trend store halves resolution and keeps its first sample, and the event log is capped. → Task 7, `trend_memory_bounded_and_keeps_start`.
5. **Unwritable archive directory** (read-only `XDG_DATA_HOME`): the pulse completes and a WARN `pulse archive write failed: …` is logged. → Task 7, `archive_failure_is_logged_not_fatal`.

---

## File Structure

```
Cargo.toml                         workspace; [profile.test] / [profile.dev.package."*"] opt-level = 2
crates/toksim-core/
  Cargo.toml
  src/lib.rs                       pub mod config, physics, plant, control, engine, rng
  src/config.rs                    Config + sections, defaults, strict loader, builtin scenarios, dump_toml
  src/rng.rs                       seeded independent random streams
  src/physics/{mod,constants,reactivity,radiation,geometry,scalings,transport}.rs
  src/physics/plasma/mod.rs        Plasma struct, new/initiate/step
  src/physics/plasma/types.rs      Actuators, Pellet, Mode, PlasmaEvent, DisruptionInfo, PlasmaOut, Profiles
  src/physics/plasma/mhd.rs        sawtooth, ELM, NTM, alpha_ped/alpha_crit
  src/physics/plasma/disruption.rs trigger, TQ/CQ/RE phases
  src/plant/{mod,heating,fuelling,magnets,divertor,pht,tritium,health}.rs
  src/control/{mod,pid,pcs,alarms,eventlog}.rs
  src/engine/mod.rs                Engine struct, new/reset/step/advance
  src/engine/{commands,sequencer,pcs_wiring,diagnostics,snapshot,channels,trend,archive,faults,stats}.rs
  tests/{config,physics,transport,plasma_replay,plant,control,engine,bands,perf}.rs
  tests/fixtures/                  generated JSON/CSV fixtures (checked in)
scenarios/*.toml                   copied verbatim from toksim/scenarios/, embedded with include_str!
crates/toksim/
  Cargo.toml                       binary "toksim"
  src/main.rs, src/cli.rs
tools/golden/gen_fixtures.py       physics/transport/plant fixture generator (imports the Python package)
tools/golden/gen_plasma_traces.py  plasma replay traces
nix/toksim-rs.nix                  Rust package derivation
flake.nix                          adds packages.toksim-cli, Rust tools in devShell
```

---

### Task 1: Workspace and configuration

**Files:**
- Create: `Cargo.toml`, `crates/toksim-core/{Cargo.toml,src/lib.rs,src/config.rs}`, `scenarios/*.toml` (copies), `crates/toksim-core/tests/config.rs`
- Modify: `flake.nix` devShell: add `cargo rustc clippy rustfmt rust-analyzer`

**Interfaces:**
- Produces:
  - `pub struct Config { pub machine: MachineCfg, pub magnets: MagnetCfg, pub heating: HeatingCfg, pub fuelling: FuellingCfg, pub blanket: BlanketCfg, pub site: SiteCfg, pub pulse: PulseCfg, pub source: String }`, with every section's fields named exactly as in `config.py` (`R0` stays `R0` via `#[serde(rename)]`, Rust field `r0`).
  - `seed_species` and `lowz_species` are typed as `physics::radiation::Species` (defined in Task 2; in this task define `Species` in `radiation.rs` with only the enum and `FromStr`/serde as the strings `"He","Be","N","Ne","Ar","Kr","W"`). `fuel_mode` is `FuelMode { Gas, Pellet, Mixed }`, serialised `"gas"|"pellet"|"mixed"`.
  - `pub enum ConfigError` (thiserror), Display = the Python message text.
  - `pub fn from_toml_str(text: &str, source: &str) -> Result<Config, ConfigError>`
  - `pub fn load(path: &Path) -> Result<Config, ConfigError>`
  - `pub fn builtin_scenarios() -> Vec<(&'static str, &'static str)>` (name, toml text), sorted by name
  - `pub fn resolve(name_or_path: &str) -> Result<Config, ConfigError>`: a `.toml` path that exists → load; else a builtin name; else `scenario '<x>' not found (built-in: a, b, c, d)`
  - `pub fn dump_toml(cfg: &Config) -> String`: same layout as Python (sections in order, `key = value`)
  - `Config::validate(&self) -> Result<(), ConfigError>`: physical sanity, called by every loader

- [ ] **Step 1: Write the failing tests** in `tests/config.rs`:

```rust
#[test] fn builtin_scenarios_load() {
    let names: Vec<_> = builtin_scenarios().iter().map(|s| s.0).collect();
    assert_eq!(names, ["compact-hts", "demo-class", "large-sc-tokamak", "pilot-plant-hts"]);
    for (n, _) in builtin_scenarios() { let c = resolve(n).unwrap(); assert!(c.machine.r0 > c.machine.a && c.machine.a > 0.0); }
}
#[test] fn unknown_key_rejected() {
    let e = from_toml_str("[machine]\nR0 = 6.2\nmajor_radius_typo = 1.0\n", "x.toml").unwrap_err();
    assert_eq!(e.to_string(), "x.toml: unknown key 'major_radius_typo' in [machine]");
}
#[test] fn unknown_section_rejected() { assert!(from_toml_str("[reactor]\nx=1\n", "x").is_err()); }
#[test] fn wrong_type_rejected() {
    let e = from_toml_str("[machine]\nR0 = \"six\"\n", "x.toml").unwrap_err();
    assert_eq!(e.to_string(), "x.toml: [machine].R0 expects float, got string");
}
#[test] fn int_accepted_for_float() { assert_eq!(from_toml_str("[machine]\nR0 = 6\n", "x").unwrap().machine.r0, 6.0); }
#[test] fn defaults_match_python() {
    let c = from_toml_str("", "x").unwrap();
    assert_eq!((c.machine.r0, c.machine.alpha_crit, c.magnets.cs_flux, c.pulse.density_fg), (6.2, 1.10, 300.0, 0.85));
}
#[test] fn dump_roundtrip() {
    let c = resolve("compact-hts").unwrap();
    let c2 = from_toml_str(&dump_toml(&c), "rt").unwrap();
    assert_eq!(dump_toml(&c), dump_toml(&c2));
}
#[test] fn rejects_nonphysical_geometry() {
    for bad in ["[machine]\na = 0\n", "[machine]\nR0 = 1.0\na = 2.0\n", "[machine]\nkappa = -1\n", "[pulse]\nip_flattop = 0\n"] {
        assert!(from_toml_str(bad, "x").is_err(), "{bad}");
    }
}
```

- [ ] **Step 2: Run** `cargo test -p toksim-core --test config`. Expected: compile failure (module missing).
- [ ] **Step 3: Implement `config.rs`.** Parse with `toml::Table` first to produce the exact error texts (serde's own messages differ), then convert each section field by field. `validate` requires `a > 0`, `R0 > a`, `kappa ≥ 1`, `0 ≤ delta < 1`, `b0 > 0`, `ip_flattop > 0`, `ip_max ≥ ip_flattop`, all powers/rates/time constants ≥ 0, with the message `<source>: [<section>].<k> out of range (<value>)`.
- [ ] **Step 4: Run** `cargo test -p toksim-core --test config`. Expected: 8 passed.
- [ ] **Step 5: Checkpoint:** `git add Cargo.toml crates scenarios flake.nix`

---

### Task 2: Physics primitives with golden fixtures

**Files:**
- Create: `tools/golden/gen_fixtures.py`, `crates/toksim-core/tests/fixtures/physics.json`, `src/physics/{mod,constants,reactivity,radiation,geometry,scalings}.rs`, `tests/physics.rs`

**Interfaces:**
- Produces (all `pub fn … -> f64` unless stated; argument order as the Python functions, scalars only):
  - `constants`: `MU0, KEV_J, MEV_J, NT_TO_MJ, E_DT, E_DT_ALPHA, E_DT_NEUTRON, E_DD_T, E_DD_HE3, E_DD_HE3_NEUTRON, SECONDS_PER_YEAR` (values from `constants.py`)
  - `reactivity`: `sigv_dt(t_kev)`, `sigv_dd_pt`, `sigv_dd_nhe3`, `sigv_dhe3` [m³/s]
  - `radiation`: `Species` with `z() -> u32`, `mass() -> f64`, `name() -> &'static str`; `SEED_SPECIES: [Species; 4]`; `cooling_rate(sp, te)`, `mean_charge(sp, te)`, `bremsstrahlung(ne20, te, zeff)`, `line_radiation(ne20, conc, sp, te, t_floor)`; `synchrotron_into(ne: &[f64], te: &[f64], b_t, a, refl, out: &mut [f64])` (uses the profile mean of `ne`, as in Python)
  - `geometry`: `plasma_volume, plasma_surface, cross_section_area, poloidal_circumference, q95, greenwald_density, poloidal_field, plasma_inductance, grad_rho_sq`; `flux_surface(r0,a,kappa,delta,rho,shift,n,zoff) -> (Vec<f64>, Vec<f64>)`; `separatrix(r0,a,kappa,delta,n,double_null,zoff) -> (Vec<f64>, Vec<f64>)`
  - `scalings`: `tau_ipb98y2(ip,b0,p,nbar19,m,r0,eps,kappa_a)`, `p_lh_martin08(nbar,b0,surf,m_i,ip,a,r0) -> (f64, f64)`, `stix_ion_fraction(e_kev, ec)`, `critical_energy(te, a_fast, f_t)`, `coulomb_log(ne, te)`, `spitzer_resistivity(te, zeff, ne)`, `alpha_slowing_time(tavg, nbar)`, `eich_lambda_q(bp)`

- [ ] **Step 1: Write `tools/golden/gen_fixtures.py`** (run with `python3 tools/golden/gen_fixtures.py`, importing the Python package from the repo root). It evaluates every function above on a fixed input set and writes `physics.json` as `{"<fn>": [{"in": [...], "out": ...}, ...]}`. Inputs: temperatures `[0.001, 0.05, 0.5, 2, 5, 10, 20, 35, 50, 100]` keV for every species and reactivity; for multi-argument functions, the cartesian product of three representative values per argument taken from the four scenarios.
- [ ] **Step 2: Write the failing tests** in `tests/physics.rs`: one test per function, iterating the fixture entries:

```rust
fn close(a: f64, b: f64) -> bool { (a - b).abs() <= 1e-12 * b.abs().max(1e-300) + 1e-300 }
#[test] fn reactivity_matches_python() { for c in fixture("sigv_dt") { assert!(close(sigv_dt(c.input[0]), c.out), "{c:?}"); } /* …same for the other three */ }
#[test] fn dt_reactivity_bosch_hale_reference() { assert!((sigv_dt(10.0) / 1.136e-22 - 1.0).abs() < 0.02); }
#[test] fn ipb98_iter_baseline() { let t = tau_ipb98y2(15.0, 5.3, 87.0, 10.1, 2.5, 6.2, 2.0/6.2, 1.7); assert!(t > 3.0 && t < 4.3); }
#[test] fn tungsten_dominates_neon() { assert!(line_radiation(1.0, 1e-5, Species::W, 10.0, 0.05) > 10.0 * line_radiation(1.0, 1e-5, Species::Ne, 10.0, 0.05)); }
// plus one fixture-driven test each for radiation, geometry, scalings, flux_surface, separatrix
```

- [ ] **Step 3: Run** `cargo test -p toksim-core --test physics`. Expected: FAIL to compile.
- [ ] **Step 4: Implement the five modules** as direct ports. Tolerance 1e-12 relative means the same formula in the same operation order; where Python uses numpy reductions, sum left to right.
- [ ] **Step 5: Run** `cargo test -p toksim-core --test physics`. Expected: all pass.
- [ ] **Step 6: Checkpoint:** `git add tools crates`

---

### Task 3: Radial grid and implicit transport solver

**Files:**
- Create: `src/physics/transport.rs`, `tests/transport.rs`
- Modify: `tools/golden/gen_fixtures.py` (adds a `transport` section to `physics.json`)

**Interfaces:**
- Produces: `pub const NR: usize = 41; pub type Prof = [f64; NR]; pub type FaceProf = [f64; NR - 1];`
  - `pub struct RadialGrid { pub rho: Prof, pub dr: f64, pub rho_f: FaceProf, pub vol_frac: Prof }` with `new() -> Self`, `volumes(&self, vtot) -> Prof`, `face_geom(&self, vtot, g1) -> FaceProf`, `integrate(&self, f: &Prof, vtot) -> f64`, `face_avg(&self, f: &Prof) -> FaceProf`
  - `pub fn thomas(a: &[f64], b: &[f64], c: &[f64], d: &[f64], x: &mut [f64])`
  - `pub fn solve_energy(g: &RadialGrid, vtot: f64, g1: f64, n_old: &Prof, n_new: &Prof, t_old: &Prof, chi_f: &FaceProf, q_src: &Prof, k_imp: &Prof, t_edge: f64, dt: f64, c_nt: f64) -> (Prof, f64)`
  - `pub fn solve_density(g: &RadialGrid, vtot: f64, g1: f64, n_old: &Prof, d_f: &FaceProf, pinch: f64, src: &Prof, n_edge: f64, dt: f64) -> (Prof, f64)`
  - No heap allocation inside the solvers (stack arrays).

- [ ] **Step 1: Extend the generator.** Three fixed solver cases: a peaked profile with a flat source, a hollow profile with a strong sink, and a density case with a pinch. Each records inputs and `(T_new, P_edge)` / `(n_new, Γ_edge)`.
- [ ] **Step 2: Write the failing tests:** `thomas_solves_tridiagonal` (n = 20, diagonal 4, off-diagonals −1, known solution `linspace(1,2)` within 1e-12); `energy_relaxes_without_source` (400 steps of 0.05 s, χ = 1, g1 = 0.2, V = 800: all T > 0 and max T < 0.5); `density_conserves_particles_without_edge_loss_or_source` (`n_edge` equal to the edge value, pinch 0, no source: the volume integral changes by < 1e-9 relative per step); `solvers_match_python` (fixture cases, 1e-10 relative).
- [ ] **Step 3: Run** `cargo test -p toksim-core --test transport`. Expected: FAIL.
- [ ] **Step 4: Implement `transport.rs`** (port of `transport.py`).
- [ ] **Step 5: Run.** Expected: 4 passed.
- [ ] **Step 6: Checkpoint:** `git add tools crates`

---

### Task 4: Plasma model with replay parity

**Files:**
- Create: `src/physics/plasma/{mod,types,mhd,disruption}.rs`, `src/rng.rs`, `tools/golden/gen_plasma_traces.py`, `tests/fixtures/plasma_{lmode_ramp,hmode_rmp,mitigated_disruption}.csv`, `tests/plasma_replay.rs`

**Interfaces:**
- Consumes: Tasks 1–3.
- Produces:
  - `rng::stream(seed: u64, stream_id: u64) -> rand_chacha::ChaCha8Rng` (`seed_from_u64(seed)` then `set_stream(stream_id)`); stream ids are constants in `rng.rs`: `SEQUENCER=1, DIAGNOSTICS=2, ICRH=3, PLASMA=4, RELIABILITY=5` (5 reserved for Plan 5).
  - `types.rs`: `Actuators` (fields and defaults as Python `Actuators`, with `pellets: Vec<Pellet { atoms, tfrac, speed }>` and `seed_species: Species`); `enum Mode { L, H, Dis }`; `enum Severity { Info, Warn, Alarm }`; `enum PlasmaEventKind { LH, HL, Ntm, Lock, Disruption, RunawayBeam, End }`; `PlasmaEvent { kind, message: String, severity, disruption: Option<DisruptionInfo> }`; `DisruptionInfo { cause: String, t0, w_tq, ip0, tcq, vde: bool, mitigated: bool, re: bool, i_re, phase: DisruptionPhase { Tq, Cq, Re } }`; `PlasmaOut` with one field per key of the Python `out` dict, except `ntm: Option<(u8, u8)>`, `mode: Mode`, `locked: bool`, and `rho_q1/rho_q32/rho_q21` as `f64` (0.0 = none); `Profiles { rho, te, ti, ne, q, p_alpha, p_aux, p_ohm, p_rad, chi_e, chi_i, p_fus: Prof }`.
  - `pub struct Plasma` with public read access to `alive, t, t_init, ip, li, q0, f_t, mode, te, ti, ne, n_w, disrupt: Option<DisruptionInfo>, terminated_reason: String, elm_count, elm_dump_energy, last_elm_hif, dms_fired, out: PlasmaOut, has_out: bool, profiles: Profiles, vol, a, r0`.
  - `Plasma::new(cfg: &Config, seed: u64) -> Self`; `initiate(&mut self, ip0, ne_avg, b0, f_t, sp: Species)`; `step(&mut self, dt, act: &Actuators) -> Vec<PlasmaEvent>`; `trigger_disruption(&mut self, cause: &str, ev: &mut Vec<PlasmaEvent>, vde: bool, mitigated: bool)`; `rho_of_q(&self, q, q95) -> Option<f64>`; `set_w_source(&mut self, rate)`; `set_marfe(&mut self, on: bool)`.
  - Event message texts identical to the Python ones (the engine logs them verbatim).

- [ ] **Step 1: Write `gen_plasma_traces.py`.** It drives the **Python** `Plasma` directly. Every 10 ms step it writes one CSV row: actuator inputs `t,v_loop,p_nbi,e_nbi,p_ec,rho_ec,f_ec,p_ic,gas,gas_tfrac,pellet_atoms,pellet_tfrac,pellet_speed,seed,pump,rmp,b0,vs_ok,dms_fire`, then outputs `ip,w_th,te0,ti0,nbar,li,q0,p_fus,q95,zeff,mode,elm_count,saw_count,alive`. Its own simple PI control chooses `v_loop` and gas. Three cases, chosen so that no Python random draw affects the result:
  - `lmode_ramp`: large-sc-tokamak config, initiate(0.5 MA, 0.3 n_G, 5.3 T, 0.5, Ne); current ramp 0.25 MA/s to 8 MA; ECRH 10 MW from t = 10 s; 40 s; stays in L-mode.
  - `hmode_rmp`: compact-hts config, initiate(8.7 MA, 0.3 n_G, 12.2 T, 0.5, Ne); ICRH 25 MW; `rmp = true` (mitigated ELMs have a fixed size); a 3 × 10²⁰ pellet every 0.25 s from t = 10 s; Ne seeding 0.5 × 10²⁰/s; 30 s; reaches H-mode with ELMs and sawteeth.
  - `mitigated_disruption`: as `hmode_rmp`, then `dms_fire = true` at t = 12 s (mitigated, so no runaway draw); ends with `alive = 0`.
- [ ] **Step 2: Write the failing tests** in `tests/plasma_replay.rs`: one per case, replaying the actuator columns into the Rust `Plasma` and comparing every 10th row:

```rust
// continuous outputs: |rust - python| <= 0.02 * |python| + abs_tol, abs_tol = {ip: 0.01, w_th: 0.05, te0: 0.02, ti0: 0.02, nbar: 0.002, li: 0.005, q0: 0.02, p_fus: 0.5, q95: 0.02, zeff: 0.01}
// mode: equal on every compared row more than 0.5 s from a mode change in the Python trace
// elm_count, saw_count at the end: |rust - python| <= max(2, 5 % of python)
// mitigated_disruption: Rust emits a Disruption event within ±0.02 s of Python's, alive == false at the end, terminated_reason == "disruption: DMS triggered shutdown"
```

and `extreme_inputs_stay_finite` (Review Focus 2): initiate(1 MA, 0.01, 5.3, 0.5, Ne), then 300 steps with `p_ec = 500`, `p_nbi = 200`, `gas = 0`, `b0` ramped to 0.05: every value in `profiles` and every `f64` in `out` is finite, and if the plasma ends, `terminated_reason` is non-empty.
- [ ] **Step 3: Run** `cargo test -p toksim-core --test plasma_replay`. Expected: FAIL.
- [ ] **Step 4: Implement the plasma model** as a port of `toksim/physics/plasma.py`. Split it as the file structure says: `mod.rs` for `step` up to the regime logic; `mhd.rs` for `_sawtooth`, `_elm`, `_elm_freq`, `_start_ntm`, `_ntm_step`, `_alpha_ped`, `_alpha_crit`, `_flatten`; `disruption.rs` for the trigger, phases and end. Python's `random.Random` draws become draws from `rng::stream(seed, PLASMA)`, in the same order. Per-step temporaries are stack `Prof` arrays.
- [ ] **Step 5: Run.** Expected: 4 passed.
- [ ] **Step 6: Checkpoint:** `git add tools crates`

---

### Task 5: Plant subsystems

**Files:**
- Create: `src/plant/{mod,heating,fuelling,magnets,divertor,pht,tritium,health}.rs`, `tests/plant.rs`
- Modify: `tools/golden/gen_fixtures.py` (adds `plant.json`: deterministic input sequences through the Python `MagnetSystem`, `Divertor`, `PrimaryHeatTransport`, `TritiumPlant`, `GasValve`, `PelletInjector`, recording state every step)

**Interfaces:**
- Consumes: `Config`, `Species`, `rng::stream`.
- Produces (ports of the Python classes; method names snake_case as in Python; Python string states become enums):
  - `heating.rs`: `enum HcdState { Off, Standby, Ready, Injecting, Tripped }` with `label() -> &'static str` = the Python strings; `struct HeatingSystem { name, p_max, units, units_ok, ramp_rate, eff, standby_frac, reset_time, enabled, manual, p_manual, p_request, p, state, trip_timer, trip_reason, trip_count, energy }`, methods `available()`, `setpoint()`, `trip(&mut self, reason: &str) -> bool`, `step(&mut self, dt, plasma_ok) -> Vec<String>`, `wallplug()`; `Nbi { sys, energy_kev, shine_limit, shine, … }` + `check(dt, shine) -> Option<String>`; `Ecrh { sys, freq, rho_target, rho, rho_auto: Option<f64>, absorb, … }` + `steer(dt)`, `check(dt, absorb)`; `Icrh { sys, … }` + `check(&mut self, dt, coupling, rng: &mut ChaCha8Rng)`
  - `fuelling.rs`: `PA_M3_TO_ATOMS20 = 4.95`; `GasValve`, `PelletInjector`, `Fuelling` with `step(dt) -> FuelOut { gas_atoms, tfrac, seed_atoms, pellets: Vec<Pellet> }`, `pump() -> f64`
  - `magnets.rs`: `enum TfState { DeEnergised, RampingUp, AtField, RampingDown, FastDischarge, QuenchRecovery }` with labels = the Python strings; `MagnetSystem` with `energise() -> bool`, `deenergise() -> bool`, `force_quench()`, `b0()`, `cs_remaining()`, `cs_frac()`, `tf_margin()`, `step(dt, p_neutron, v_cs, recharge)`, `electric_power() -> (f64, f64)`, `events: Vec<(Severity, String)>`
  - `divertor.rs`: `Divertor::step(&mut self, dt, p_sep, ip, n_sep, seed_rate, sp: Species, elm_energy, elm_hif) -> Vec<(Severity, String)>`, `enum DetachState { Attached, Partial, Detached }`
  - `pht.rs`: `PrimaryHeatTransport::step(dt, p_th) -> Vec<(Severity, String)>`, `pump_power()`, `enum TurbineState { NotInstalled, TurningGear, Online, SteamBypass, Tripped }`
  - `tritium.rs`: `TritiumPlant::step(dt, t_feed_atoms20, s_fus20, tbr)`, `total()`; `T_GRAM_PER_1E20`
  - `health.rs`: `ComponentHealth { first_wall, divertor, vessel, tf_coils, fluence, disruptions, unmitigated, runaways }`, `apply_disruption(&DisruptionInfo, a_fw, w_th)`, `clamp()`, `dpa()`

- [ ] **Step 1: Extend the generator** with the plant sequences: a TF ramp, an at-field period with a quench at t = 60 s and recovery; divertor steps over a grid of P_sep, seed rate and n_sep values; a PHT power step 0 → design → 0; tritium feed and burn steps; valve command steps; pellet frequency command steps.
- [ ] **Step 2: Write the failing tests:** `magnets_match_python`, `divertor_matches_python`, `pht_matches_python`, `tritium_matches_python`, `fuelling_matches_python` (1e-10 relative to the fixtures); `heating_state_machine` (STANDBY → READY when the plasma is ok → INJECTING at a ramp of `ramp_rate`; `trip` → TRIPPED for `reset_time`, then STANDBY; `p_max = 0` → OFF); `nbi_shine_interlock_trips` (shine above the limit for the Python hold time returns the Python message); `melt_alarm_emitted_once_per_excursion` (a divertor held above 3420 °C emits the steady-state melt message exactly once).
- [ ] **Step 3: Run** `cargo test -p toksim-core --test plant`. Expected: FAIL.
- [ ] **Step 4: Implement the seven modules.**
- [ ] **Step 5: Run.** Expected: 8 passed.
- [ ] **Step 6: Checkpoint:** `git add tools crates`

---

### Task 6: Control: PID, PCS, alarms, event log

**Files:**
- Create: `src/control/{mod,pid,pcs,alarms,eventlog}.rs`, `tests/control.rs`

**Interfaces:**
- Consumes: `Config`, `Severity`, and `engine::snapshot::Snapshot` (Task 7 defines it; in this task create `snapshot.rs` with the struct and its fields — see the Task 7 Interfaces — so the alarm conditions compile).
- Produces:
  - `pid.rs`: `enum LoopMode { Auto, Man }`; `struct Pid { tag, description, kp, ki, kd, out_min, out_max, pv_unit, out_unit, normalise, reverse, mode, active, sp, pv, out, man_out, integ, prev_err }`; `Pid::update(&mut self, dt, sp, pv, ff) -> f64`, `reset()` (port of `pcs.py` `PID`)
  - `pcs.rs`: `enum LoopTag { Ip, Ne, Ft, Pfus, Qdiv }`; `struct Pcs { pub loops: [Pid; 5] (indexed by LoopTag), ntm_control, saw_control, dms_armed, dms_auto, dms_threshold, dms_fired, tau_nom }`; `Pcs::new(cfg, lp_nominal)` with the τ_E-scaled NE gains (`kp = 5.5·V/τ_nom`, `ki = 4.0·V/τ_nom²`, `τ_nom` clamped to [0.2, 4.0]); `loop_mut(tag) -> &mut Pid`; `reset_pulse()`
  - `eventlog.rs`: `struct LogEntry { t, severity, source: String, text: String }`; `EventLog { entries: VecDeque<LogEntry>, serial: u64, maxlen: usize (5000) }`, `add(t, sev, source, text)`
  - `alarms.rs`: `enum Priority { High = 1, Med = 2, Low = 3 }`; `struct AlarmDef { tag: &'static str, priority, group: &'static str, text: &'static str, delay, cond: Box<dyn Fn(&Snapshot) -> bool + Send + Sync> }`; `enum AlarmState { ActiveUnack, ActiveAck, RtnUnack, Shelved }` with labels `ACTIVE/UNACK`, `ACTIVE/ACK`, `RTN/UNACK`, `SHELVED`; `struct Alarm { tag, t_raised, active, acked, shelved, t_cleared: Option<f64> }`; `AlarmManager { defs (serde skip, rebuilt by default_alarms), alarms: BTreeMap<String, Alarm>, pending: BTreeMap<String, f64>, serial }`, methods `evaluate(t, &Snapshot, dt, &mut EventLog)`, `ack(tag)`, `ack_all()`, `shelve(tag, on)`, `sorted() -> Vec<(&AlarmDef, &Alarm)>`, `counts() -> (usize, usize, usize)`, `rebuild_defs(&Config)`; `default_alarms(cfg) -> Vec<AlarmDef>` = all definitions in `alarms.py` with identical tags, priorities, groups, texts, delays and conditions.

- [ ] **Step 1: Write the failing tests:** `pid_matches_python_sequence` (a fixture from `gen_fixtures.py` that runs the Python `PID` through steps with saturation, AUTO → MAN → AUTO: outputs equal within 1e-12); `ne_gains_scale_with_confinement_time` (tau_nom for the four scenarios equals the Python values 3.59, 0.82, 4.0, 1.31 within 0.01); `alarm_lifecycle` (raise after delay → ACTIVE/UNACK; ack → ACTIVE/ACK; clear → removed; clear before ack → RTN/UNACK, then ack → removed; shelve → SHELVED and does not count as unacknowledged); `alarm_messages_logged` (raising logs `[TAG] text` at ALARM for HIGH and WARN otherwise; returning logs `[TAG] returned to normal` at INFO); `alarm_catalogue_complete` (tags equal to the Python list in the same order); `eventlog_capped` (6000 adds keep 5000 entries, the newest last, and `serial == 6000`).
- [ ] **Step 2: Run** `cargo test -p toksim-core --test control`. Expected: FAIL.
- [ ] **Step 3: Implement the four modules.**
- [ ] **Step 4: Run.** Expected: 6 passed.
- [ ] **Step 5: Checkpoint:** `git add tools crates`

---

### Task 7: Engine: sequencer, PCS wiring, diagnostics, snapshot, trend, archive

**Files:**
- Create: `src/engine/{mod,commands,sequencer,pcs_wiring,diagnostics,snapshot,channels,trend,archive,faults,stats}.rs`, `tests/engine.rs`, `tests/bands.rs`

**Interfaces:**
- Consumes: Tasks 1–6.
- Produces:
  - `channels.rs`: `enum Channel` with the 63 variants in `TREND_CHANNELS` order; `Channel::ALL: [Channel; 63]`; `name() -> &'static str` = the Python channel string.
  - `snapshot.rs`: `struct Snapshot` with one field per key of the Python `v` dict, same names. Strings become enums where Task 4/5 defined one (`mode`, `phase`, `detach`, `turbine`, `tf_state`, heating states). `recirc` becomes `Recirc { hcd, cryo, magnets, pumps, tritium, base }`. `Snapshot::channel(&self, Channel) -> f64` (booleans as 0/1).
  - `trend.rs`: `struct Trend { cap: usize (24000), stride, t: Vec<f64>, y: Vec<[f64; 63]> … }`; `append(t, &Snapshot)` with the halving rule of the Python `Trend`; `get(ch, t_from: Option<f64>) -> (Vec<f64>, Vec<f64>)`; and, for Plan 2, `envelope(ch, t0, t1, buckets: usize) -> Vec<(f64, f64, f64)>` returning (t, min, max) per bucket in O(buckets · log n) via a min/max pyramid maintained on append.
  - `commands.rs`: `enum Command { TfEnergise, TfDeenergise, StartPulse, SoftStop(String), FastShutdown(String), DmsFire, DmsArm(bool), InjectFault(Fault), ClearFaults, Maintenance, SetAutoCycle(bool) }`; `Engine::command(&mut self, Command) -> bool` (false = rejected, with a WARN log entry carrying the Python text).
  - `faults.rs`: `enum Fault` with the 14 Python keys; `key()`, `description()` = the Python strings, `FromStr` from the key.
  - `mod.rs`: `struct Engine { pub cfg, pub t, pub phase: Phase, pub phase_t, pub pulse_no, pub plasma: Option<Plasma>, pub nbi, ecrh, icrh, fuel, mag, div, pht, trit, health, pcs, log: EventLog, alarms: AlarmManager, trend: Trend, faults: BTreeSet<Fault>, auto_cycle, pulses: Vec<PulseRecord>, refs: Refs, prog: Prog, v_cs, meas: Measurements, v: Snapshot, wall_time_per_step, … }`; `Engine::new(cfg: Config, seed: u64, archive: bool) -> Self`; `reset(cfg)`; `step()`; `advance(seconds)`; `precheck() -> Vec<(&'static str, bool)>`; `export_csv(path, t_from: Option<f64>) -> io::Result<()>`.
  - `enum Phase { Idle, PrePulseCheck, GasPrefill, Breakdown, RampUp, FlatTop, RampDown, Termination, PostDisruption, Dwell }` with `label()` = the Python phase strings.
  - `stats.rs`: `struct PulseRecord` with the Python pulse-dict keys (serde to the same JSON keys); `max_q` uses the 1 s-averaged Q during flat-top only.
  - `archive.rs`: `data_dir() -> PathBuf` (XDG rule as in Python), `write_pulse(&PulseRecord, &Trend) -> io::Result<PathBuf>`.
  - DT = 0.01 s, TREND_HZ = 10.

- [ ] **Step 1: Write the failing tests** in `tests/engine.rs` (ports of `tests/test_engine.py` plus the Review Focus items):

```rust
#[test] fn compact_pulse_completes_with_burning_plasma()  // flattop 8 s, seed 3; pulse ends without "disruption"; max_pfus > 50, h_mode_time > 1, max_q > 1
#[test] fn precheck_blocks_without_field()                // command(StartPulse) == false; precheck has "TF coils at field" == false
#[test] fn vs_fault_causes_vde_disruption()               // flat-top + 1 s, InjectFault(VsPs), advance 5 s → plasma disrupted or ended
#[test] fn faults_inject_and_clear()                      // all 14: inject → listed; ClearFaults → empty
#[test] fn serde_roundtrip_resumes_identically()          // energise, advance 5 s, serialise (serde_json), deserialise + rebuild_defs, advance both 1 s: identical t, b0, log serial
#[test] fn csv_export_header_and_rows()                   // header == "time_s," + the 63 names joined by ","; > 10 rows after 2 s
#[test] fn commands_rejected_in_wrong_phase()             // StartPulse during flat-top, TfDeenergise during a pulse, DmsFire with no plasma → false, WARN logged, phase unchanged
#[test] fn trend_memory_bounded_and_keeps_start()         // 10^6 appends: len <= 24000, first t == 0.0, stride a power of two
#[test] fn archive_failure_is_logged_not_fatal()          // XDG_DATA_HOME = a read-only temp dir; pulse completes; log has "pulse archive write failed"
#[test] fn envelope_matches_brute_force()                 // random data; envelope(…, 500) min/max equal the brute-force bucket min/max
#[test] fn deterministic_same_seed()                      // two engines, same seed and commands, 300 s: identical Snapshot
```

and `tests/bands.rs`: for each scenario and seeds 3, 4, 5, run with `flattop = 100`. If breakdown fails, issue `StartPulse` again after the dwell (at most 3 attempts). Average over the second half of the flat-top, sampled every 0.1 s. Assert against the Python reference (late flat-top means, seeds 3–5):

| scenario | P_fus [MW] ±10 % | median Q ±15 % | W [MJ] ±8 % | n̄ [10²⁰ m⁻³] ±3 % | T_e0 [keV] ±8 % | termination |
|---|---|---|---|---|---|---|
| large-sc-tokamak | 456 | 9.7 | 319 | 1.010 | 21.1 | programmed end of flat-top |
| compact-hts | 143 | 5.4 | 23.0 | 3.165 | 26.7 | CS flux exhausted, flat-top 60–85 s |
| demo-class | 1389 | 13.8 | 1031 | 0.580 | 35.7 | programmed end of flat-top |
| pilot-plant-hts | 233 | 4.6 | 92.1 | 1.270 | 26.6 | programmed end of flat-top |

No pulse may end in a disruption.
- [ ] **Step 2: Run** `cargo test -p toksim-core --test engine --test bands`. Expected: FAIL.
- [ ] **Step 3: Implement the engine** as a port of `toksim/engine.py`, split as listed: `sequencer.rs` ← `_sequencer` and `_abort_no_plasma`; `pcs_wiring.rs` ← `_pcs`; `diagnostics.rs` ← `_diagnostics` (noise from `rng::stream(seed, DIAGNOSTICS)`); `snapshot.rs` ← `_update_snapshot`; `stats.rs` ← `_pulse_stats` / `_finish_pulse`; `faults.rs` ← `cmd_inject_fault` / `cmd_clear_faults`. Breakdown draws use `rng::stream(seed, SEQUENCER)`; ICRH arcs use `ICRH`. The Python step order is kept exactly.
- [ ] **Step 4: Run.** Expected: all pass. If a band fails, the cause is a porting error; compare against the Python engine step by step with `gen_plasma_traces.py`-style dumps. Do not change model constants.
- [ ] **Step 5: Checkpoint:** `git add crates`

---

### Task 8: `toksim` binary, performance, Nix package

**Files:**
- Create: `crates/toksim/{Cargo.toml,src/main.rs,src/cli.rs}`, `crates/toksim-core/tests/perf.rs`, `nix/toksim-rs.nix`
- Modify: `flake.nix` (adds `packages.toksim-cli` and `checks.toksim-cli`; `packages.default` stays the Python package until Plan 2)

**Interfaces:**
- Consumes: `Engine`, `Command`, `config::{resolve, builtin_scenarios, dump_toml}`.
- Produces: binary `toksim` with `list`, `show SCENARIO`, `run SCENARIO [--pulses N] [--flattop S] [--tritium F] [--max-time S] [--interval S] [--csv PATH] [--seed N] [--quiet] [--no-archive]`, and `--version` printing `toksim 2.0.0-alpha.1`. Output lines, the summary table and the final `simulated … (…x real time)` line are byte-identical in format to `cli.py`. `toksim` with no subcommand (and `gui`) prints `toksim: operator workstation not built in this version (Plan 2)` and exits 2.

- [ ] **Step 1: Write the failing tests** (`crates/toksim/tests/cli.rs`, run with `assert_cmd`): `list_prints_four_scenarios` (4 lines, the first starting `compact-hts`); `show_roundtrips` (the `show large-sc-tokamak` output re-parses with `from_toml_str`); `run_compact_quiet_prints_summary` (`run compact-hts --flattop 5 --quiet --no-archive` exits 0 and stdout contains `controlled termination (soft landing)`); `bad_scenario_exit_2` (`run nope` exits 2 with stderr `toksim: scenario 'nope' not found`). And `tests/perf.rs` (`#[ignore]`): `large_tokamak_at_least_200x` (100 s flat-top pulse, release build: simulated time / wall time ≥ 200).
- [ ] **Step 2: Run** `cargo test -p toksim`. Expected: FAIL.
- [ ] **Step 3: Implement `cli.rs`** with clap derive.
- [ ] **Step 4: Run** `cargo test --workspace`, then `cargo test --release -p toksim-core --test perf -- --ignored`. Expected: all pass, with the ratio printed and ≥ 200.
- [ ] **Step 5: Write `nix/toksim-rs.nix`** (`rustPlatform.buildRustPackage`, `cargoLock.lockFile = ../Cargo.lock`, `cargoBuildFlags = ["-p" "toksim"]`, the default check phase running `cargo test --workspace`, `meta.mainProgram = "toksim"`). Wire it into `flake.nix`.
- [ ] **Step 6: Verify:** `nix build .#toksim-cli -L --override-input nixpkgs path:<local nixpkgs>` (the session cannot reach GitHub; on the user's machine plain `nix build .#toksim-cli`), then `./result/bin/toksim run large-sc-tokamak --flattop 20 --quiet --no-archive`. Expected: build OK, tests pass in the sandbox, run ends with `programmed end of flat-top` at ≥ 200× real time.
- [ ] **Step 7: Checkpoint:** `git add Cargo.lock crates nix flake.nix`
