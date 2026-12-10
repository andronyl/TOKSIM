# Building and running

The compiler version is pinned in `rust-toolchain.toml`; rustup installs it on
first use.

```bash
cargo run --release                       # the workstation
cargo run --release -- server             # a headless site server
cargo run --release -- list               # built-in scenarios
cargo run --release -- config check       # validate toksim.toml
```

Linux needs `libasound2-dev` and the usual X11/Wayland development headers.
`packaging/make-release.sh` builds the Linux and Windows bundles (Windows via
`cargo-zigbuild` or MinGW) with the voices and fonts; `nix build` builds from the
flake.

Developer environment variables:

| variable | effect |
|----------|--------|
| `TOKSIM_DATA` | data directory (saves, logs, settings) |
| `TOKSIM_LOG` | log filter, e.g. `debug` or `info,toksim_app::net=trace` |
| `TOKSIM_EXERCISE=<id>` | start a scenario at launch |
| `TOKSIM_ADVANCE=<s>` | run the site on before the window opens |
| `TOKSIM_AAR_LOAD=<file>` | open a recording in the after-action review |
| `TOKSIM_SHOW=<title>` | open a display by title |
