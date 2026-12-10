# ADR 0004: Real geography from open data, compiled into the program

Status: accepted (2.2.0)

## Context
The off-site response needs real roads, towns, ports and terrain; the
broadcast bar needs a map of Japan. The bundles must work offline.

## Decision
Build compact text and binary files once with scripts in `tools/` from
OpenStreetMap (ODbL), terrain tiles and Natural Earth (public domain), commit
them, and include them in the binary.

## Consequences
No network access at run time and no map server. Attribution is shown on the
map and in CREDITS.txt. Updating the geography is a matter of re-running the
scripts.
