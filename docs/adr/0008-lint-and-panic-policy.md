# ADR 0008: Clippy pedantic, no panics in shipped code

Status: accepted (2.3.0)

## Context
A plant simulator that crashes mid-exercise loses the exercise. Before 2.3 a
handful of `unwrap`/`expect` calls relied on invariants that a corrupted save or
a hostile network peer could break.

## Decision
The workspace enables `clippy::pedantic` and denies `unwrap_used`,
`expect_used`, `panic`, `unreachable`, `todo`, `unimplemented` and `dbg_macro`
outside tests; CI fails on any warning. The allow-list in `Cargo.toml` names
each pedantic lint that does not fit (numeric casts in the physics, physics
notation, plant flags) with its reason. Tables keyed by enums keep one entry per
variant by construction and are repaired on load. The toolchain is pinned in
`rust-toolchain.toml` so the lint set only changes on purpose.

## Consequences
New code handles every failure explicitly. A panic that still happens writes a
crash report and an emergency save (`crash.rs`).
