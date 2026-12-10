# Code standards

- `cargo fmt` (configuration in `rustfmt.toml`).
- Clippy pedantic with warnings as errors; the justified allow-list is in the
  workspace `Cargo.toml` ([ADR 0008](adr.md)).
- No `unwrap`, `expect`, `panic!` or `unreachable!` outside tests.
- Errors are types (`thiserror`): `Refused` for commands, `LoadError`,
  `ScenarioError`, `SaveError`, `ConfigError`, `ProtoError`.
- Identifiers that cross the save or network boundary are enums or newtypes
  (`EccTask`, `SurvTest`, `AlarmTag`), serialised in their historic form.
- Every public item of `toksim-core` has rustdoc (`#![deny(missing_docs)]`);
  rustdoc builds with `-D warnings`.
- No source file over 800 lines; split by responsibility
  (`tools/split_module.py` helps).
- `unsafe` is denied workspace-wide; the one Windows console call carries a
  local allow with its safety argument.
