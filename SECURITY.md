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

- the multiplayer protocol (`crates/toksim/src/net.rs`) of a station started
  with `--host` or `toksim server`, which listens on TCP;
- the loaders for saved plants, settings and recordings, which read files
  that may come from elsewhere.

The multiplayer protocol is not encrypted. Use it on a trusted network or over
a VPN or SSH tunnel; the session password is a guard against mistakes, not
against an attacker who can read the traffic.

## Release integrity

Each release publishes a `SHA256SUMS` file for its bundles. Verify a download
with `sha256sum -c toksim-<version>-SHA256SUMS.txt`.
