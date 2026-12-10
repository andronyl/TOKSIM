# Contributing to TOKSIM

Thank you for helping. This file says how the project is built, tested and
released, and what a change needs before it is merged.

## Building

```bash
cargo build --release          # the workstation: target/release/toksim
cargo test --workspace --release
```

On Linux the workstation needs ALSA and X11 or Wayland development libraries
(see `.github/workflows/ci.yml` for the package list); `nix develop` provides
everything. Use the release profile for tests: the scenario tests simulate
hours of plant time.

## What a change needs

Every pull request must pass the same checks CI runs:

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace --release`, including the translation coverage test
  (`every_ui_string_has_a_japanese_translation`): new user-visible text needs
  a line in `crates/toksim/i18n/ja.tsv`.

Plant model changes need a test showing the new behaviour (a steady state that
stays steady, a transient that ends where it should, values that stay finite
under every malfunction). New scenarios need a scripted-operator test that
passes them and, where it makes sense, one showing that doing nothing fails.

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/)
(`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`, with a scope such
as `feat(smr):`); the changelog is written from them.

## Organisations and names

Every organisation, broadcaster and plant in the simulator is fictional or
generic. Do not add real company names, real broadcasters, real alert systems
or their sounds, logos or wording.

## Branch protection (maintainers)

Protect `main` in the repository settings:

- require a pull request before merging, with at least one approval;
- require the status checks of the `CI` workflow (`tests, clippy and format`)
  to pass, and require branches to be up to date before merging;
- require linear history; do not allow force pushes or deletions;
- include administrators.

## Releases

1. Update `CHANGELOG.md` (move *Unreleased* under the new version) and the
   version in the workspace `Cargo.toml` (semantic versioning: a new feature
   is a minor version, a fix a patch).
2. Commit, then tag: `git tag v2.x.y && git push origin v2.x.y`.
3. The `Release` workflow builds the bundles and attaches them with their
   checksums. `packaging/make-release.sh` builds the same bundles locally.

## Design decisions

Architecture decisions are recorded in `docs/adr/`. Add a record when a change
alters one of them or makes a new decision of the same weight.
