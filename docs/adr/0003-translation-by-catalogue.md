# ADR 0003: English source text, Japanese catalogue with templates

Status: accepted (2.2.0)

## Context
Every display, alarm, procedure, scenario and report must be available in
Japanese and switch live. Much text is produced by the simulation core
(alarm texts, log lines), which must not depend on the UI language.

## Decision
The core keeps English text. The workstation translates at display time:
literals through `t!`, format strings through `tf!` (looked up by their
template), and core text through `tr()`, which matches exact entries and
templates with `{}` placeholders. The catalogue is a TSV file. A test
collects every user-visible string from the sources and the core and fails
if one has no translation.

## Consequences
Saved plants and recordings are language-neutral. A new string without a
translation fails CI. Template matching costs a lookup per string per frame,
cached per language.
