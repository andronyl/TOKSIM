# Testing

| suite | where | what it guards |
|-------|-------|----------------|
| unit tests | next to the code | local invariants |
| integration tests | `crates/*/tests` | facility behaviour, scenarios, multiplayer |
| property tests | `tests/props.rs`, `net/proto.rs`, `persist/format.rs` | invariants for any input (proptest) |
| golden scenario traces | `crates/toksim-core/tests/golden.rs` | plant behaviour of every scenario, to 6 significant figures |
| display snapshots | `crates/toksim/src/app/snapshots.rs` | text and layout of every display, rendered headlessly |
| translation check | `i18n_keys.rs` | every visible string has Japanese text |
| fuzzing | `fuzz/` | protocol, save loader, historian and config parsers |
| soak | `crates/toksim/tests/soak.rs` | eight stations for an hour |
| coverage | `cargo llvm-cov` | at least 80 % of lines in CI |
| benchmarks | `benches/` | no hot path more than 10 % slower than `main` |

```bash
cargo test --workspace --release
UPDATE_GOLDEN=1 cargo test --release -p toksim-core --test golden    # re-record
UPDATE_SNAPSHOTS=1 cargo test -p toksim display_snapshots            # re-record
cargo +nightly fuzz run protocol_client -- -max_total_time=60
TOKSIM_SOAK_SECS=3600 cargo test --release -p toksim --test soak -- --ignored --nocapture
cargo llvm-cov --workspace --fail-under-lines 80
```

Re-recording goldens or snapshots is a decision, not a fix: review the diff of
the recorded files in the same commit as the change that caused it.

Golden traces compare exactly on Linux; transcendental functions come from the
platform maths library, so other platforms run every test except that one.
