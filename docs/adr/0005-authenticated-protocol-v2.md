# ADR 0005: Challenge-response authentication and limits in protocol 2

Status: accepted (2.3.0)

## Context
Protocol 1 sent the session password in the hello message and accepted any
frame up to 64 MiB in either direction. A station on the network could read the
password, exhaust the host's memory with one frame, or flood it with commands.

## Decision
Protocol 2 starts with a server challenge carrying a random nonce and the
versions the server speaks. The station proves the password with
HMAC-SHA256(password, nonce || name); the host checks it in constant time. Both
sides negotiate the newest shared version and refuse clearly when there is
none. Frames have per-kind limits checked before allocation (64 KiB from
stations), commands are rate-limited per station, failed logins lock an address
out for a minute, the number of stations is capped and silent stations time out.
Stations reconnect by themselves and are resynchronised with a full state and
history.

## Consequences
2.3 stations cannot join 2.2 hosts and vice versa; the refusal says which
versions each side speaks. Traffic is still not encrypted: TLS would need
certificates on every training network, so the guidance remains a VPN or SSH
tunnel beyond the local network. The codec is pure and fuzzed.
