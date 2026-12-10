# The network protocol

The wire format is documented in the code (`crates/toksim/src/net/proto.rs`)
and decided in [ADR 0005](adr.md). In short:

1. The host sends `Challenge { nonce, protocol_min, protocol_max, version }`.
2. The station answers `Hello { name, role, desk, team, proof, protocol_min,
   protocol_max, version, resume }` with `proof = HMAC-SHA256(password, nonce
   || 0 || name)`.
3. The host answers `Welcome { id, site, version, protocol }` or `Refused(why)`,
   then sends the historians (frame kind 2) and site states (kind 1) about five
   times a second, the roster and simulator status every second, and a
   `Result` for each command.

| limit | default | config key |
|-------|---------|------------|
| stations | 32 | `limits.max_clients` |
| failed logins before lock-out | 5 | `limits.max_failures` |
| lock-out | 60 s | `limits.lockout_secs` |
| commands per second | 20 (burst 40) | `limits.cmd_rate`, `limits.cmd_burst` |
| idle timeout | 30 s | `limits.idle_timeout_secs` |
| frame from a station | 64 KiB | fixed |

A station that loses the connection retries with exponential backoff (0.5 s to
10 s), resumes its session id and replaces its mirror with the host's state and
history. Commands given while disconnected are refused locally, never queued.
