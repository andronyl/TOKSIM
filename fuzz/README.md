# Fuzz targets

Needs a nightly compiler and `cargo install cargo-fuzz`.

```bash
cargo +nightly fuzz run protocol_client -- -max_total_time=60
```

| target | what it feeds |
|--------|---------------|
| `protocol_client` | frames and messages a server reads from a station |
| `protocol_server` | frames, messages and site state a station reads from a host |
| `save_loader` | plant, site, initial-condition and settings files |
| `historian` | binary historian records |
| `config_toml` | plant configuration files |

CI runs every target for a minute on each push to `main` (`.github/workflows/fuzz.yml`).
Crashes land in `fuzz/artifacts/<target>/`; add the input to the matching
property test before fixing it.
