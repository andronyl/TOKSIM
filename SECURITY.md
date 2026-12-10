# Security policy

## Supported versions

Only the latest minor release receives fixes. Older releases are not patched.

| Version | Supported |
|---------|-----------|
| 2.x (latest) | yes |
| < 2.x | no |

## Reporting a vulnerability

Please do **not** open a public issue for a security problem. Use GitHub's
private vulnerability reporting instead (*Security* tab of the repository,
*Report a vulnerability*). Include:

- the version (`toksim --version`) and platform,
- what an attacker can do and how (steps, a proof of concept if you have one),
- whether it needs network access to a hosted site or local access.

You will get an acknowledgement within seven days. Fixes are released as a
patch version with a note in CHANGELOG.md; reporters are credited unless they
ask not to be.

## Scope

TOKSIM is a training simulator. The parts with a real attack surface are:

- the multiplayer protocol (`crates/toksim/src/net/`) of a station started
  with `--host` or `toksim server`, which listens on TCP, and the server's HTTP
  health endpoint (`/health`, `/ready`; localhost by default);
- the loaders for saved plants, settings, configuration and recordings, which
  read files that may come from elsewhere.

What protects them (2.3.0):

- the session password is never sent: stations prove it with HMAC-SHA256 over
  a fresh server nonce, checked in constant time;
- frame sizes are limited per kind before any allocation, commands are
  rate-limited per station, an address that fails to log in five times is
  locked out for a minute, the number of stations is capped and silent
  stations time out;
- every decoder that reads untrusted bytes (protocol, saves, historians,
  configuration) is fuzzed in CI and covered by property tests;
- saves are versioned, written atomically with backups, and a damaged part is
  replaced rather than trusted;
- dependencies are checked by cargo-deny and cargo-audit on every push.

The protocol is not encrypted. Use it on a trusted network or over a VPN or
SSH tunnel: anyone who can read the traffic sees the plant state and commands,
though not the password.

## Release integrity

Each release publishes, for every bundle:

- `toksim-<version>-SHA256SUMS.txt`: verify a download with
  `sha256sum -c --ignore-missing toksim-<version>-SHA256SUMS.txt`;
- a minisign signature of the checksums (`.minisig`) when the project's key is
  configured: `minisign -Vm toksim-<version>-SHA256SUMS.txt -P <public key>`;
- SLSA build provenance signed by GitHub: `gh attestation verify <file> --repo andronyl/TOKSIM`;
- a CycloneDX software bill of materials (`toksim-<version>-sbom.cdx.json`).

Builds are reproducible: the same commit, built with the pinned toolchain
(`packaging/make-release.sh`), gives byte-identical binaries, so anyone can
check a release against the source.
