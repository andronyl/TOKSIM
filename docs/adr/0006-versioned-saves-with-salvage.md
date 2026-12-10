# ADR 0006: Versioned save envelope, atomic writes and partial salvage

Status: accepted (2.3.0)

## Context
Saves were bare serialisations of the plant. A change to any type made old
saves unreadable as a whole; a crash during a write could leave a torn file;
NaN values became JSON `null` and could not be read back; and several parts of
the site (SRR-1, off-site response, broadcast, a running scenario) were not
saved at all.

## Decision
Every file is a JSON envelope `{format, version, toksim, data}`. Loading
migrates older versions step by step and refuses newer ones with the version
that wrote them. Writes go to a temporary file, are synced, rotate three
backups and are renamed into place; a damaged file falls back to its newest
readable backup. When one part of a site cannot be read it alone starts fresh
and the operator is told which. Numbers saved as `null` are found by their path
and repaired. Floats are parsed exactly (serde_json `float_roundtrip`).

## Consequences
Format changes need a migration function and a test with an old file. Saves
are slightly larger. Losing a whole site now requires losing the file and all
three backups.
