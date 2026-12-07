---
type: persistence
title: Workout Import and Export
description: How Flywheel converts MRC, ERG and ZWO workouts, enforces fidelity, reports omissions, and handles file transfer in the UI.
tags: [import, export, zwo, mrc, erg, formats, import-notes, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
sources:
  - id: openwiki-source-29a58202efe8ffeb3eec398b
    resource: repo://crates/flywheel-core/src/formats/mod.rs
  - id: openwiki-source-aea19485f557d93c4e1be261
    resource: repo://crates/flywheel-core/src/formats/points.rs
  - id: openwiki-source-6454f2b298a829b3cd2271f9
    resource: repo://crates/flywheel-core/src/formats/zwo.rs
  - id: openwiki-source-9deef22a95c94660f95966a6
    resource: repo://crates/flywheel-core/tests/export_fidelity.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-6a9f60eaa25cf8ce24d96ce2
    resource: repo://crates/flywheel/src/library.rs
  - id: openwiki-source-c4014d3c3aac3428b4dbbd51
    resource: repo://crates/flywheel/src/transfer.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
  - id: openwiki-source-8bfa5eff3df0906efe1ed383
    resource: repo://crates/flywheel/tests/import_export_ui.rs
  - id: openwiki-source-0c529840ea5fcce732b32279
    resource: repo://docs/adr/0004-export-leaves-out-step-names-and-notes-and-says-so.md
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---

# Workout Import and Export

Flywheel exchanges workouts through ZWO, MRC and ERG in addition to its own [JSON workout store](settings-and-workout-store.md). Conversion is pure code in `flywheel-core::formats`; the [library and workspace](../app/composer-and-library.md) own file access and presentation. The [workout model](../domain/workout-model.md) stores targets as whole percentages of FTP, so ERG conversion uses the rider's current FTP.

| Format | File | Representation | Power |
| --- | --- | --- | --- |
| Zwift workout | `.zwo` | XML elements | Fraction of FTP, e.g. `0.55` |
| MRC | `.mrc` | Time and power points | Percent of FTP |
| ERG | `.erg` | Time and power points | Watts, interpreted at the current FTP |

`Format::from_extension` is case-insensitive; each format also supplies an extension and menu label. `import_workout(format, text, fallback_name, ftp)` returns an `ImportedWorkout` or `ImportError`. `export_workout(format, workout, ftp)` returns an `ExportedWorkout` containing `text` and `left_out` notices, or an `ExportError`. Only ERG requires FTP for conversion.

## Fidelity and import notes

The public import entrypoint does **not** silently accept a changed workout. Format readers can tally clamps or discarded content internally, but `import_workout` rejects the result as `Unrepresentable` if it includes a power, duration or repetition clamp, dropped cadence or text, unreadable elements, sections or lines, backwards points, short segments, or blocks exceeding the six-hour workout limit. The error gives the first such note as its reason. If no readable blocks remain, the reader can instead return `NoBlocks`. Custom steps and repeat steps shorter than five seconds are also refused; shorter legacy blocks retain their original form. Name fallback and truncation and ERG conversion notices are allowed on successful imports.

All imports reject files over `MAX_FILE_BYTES` (2 MiB). A successful import has a new workout ID. Names are trimmed and limited to 100 characters: a missing name uses the fallback file stem, or `Imported workout` if that too is empty. `unique_name` compares case-insensitively and appends the first available suffix such as ` (2)`, shortening the base as needed.

`ImportNote` has kinds for name fallback and cutting, clamped power, duration and repetitions, dropped cadence, text, elements, overlong blocks, sections, lines, points and short segments, and ERG conversion and differing FTP. Notes with counts have singular or plural rider-facing sentences. Most loss-related notes now become refusal reasons rather than successful-import summaries. `ImportError` also covers size, malformed XML or UTF-8, excessive XML nesting, DOCTYPE, wrong root, no blocks, too few points, decimal commas with line numbers, missing FTP and model limit errors.

## Export restrictions and omission notices

Export refuses settings the chosen format cannot preserve rather than silently flattening them:

- All formats reject stepped ramps, arbitrary patterns, open-ended steps, power ranges or zones, and zero cadence. ZWO accepts a two-step repeat only when both steps have fixed percent-power targets, no cadence and no open end; legacy intervals also fit ZWO. MRC and ERG reject repeats and intervals.
- MRC and ERG reject workout descriptions, free rides and cadence targets. They also reject flat ramps, adjacent equal-power steady blocks whose boundary would merge on re-import, and stretch boundaries not divisible by three seconds: hundredths of a minute cannot exactly encode other whole-second durations.
- ZWO can preserve a positive cadence on a single steady, ramp or free-ride step, but not on a repeat. ERG additionally needs an FTP. A free ride is checked before missing FTP in the point writer, although other fidelity checks may fail earlier.

Step names and notes are different: they do not decide whether a workout is exportable. When these cannot be recovered, the file is written and `left_out` counts names and notes separately. Implied names such as `Step`, `Ramp`, ZWO `Free ride`, repeat `Work` and `Recovery`, and ZWO ramp `Warm-up` or `Cool-down` are not reported when they come back. A legacy purpose that does not survive is counted as a name. See [ADR 0004](../../docs/adr/0004-export-leaves-out-step-names-and-notes-and-says-so.md) for the distinction.

## ZWO: XML conversion

The writer emits an indented `workout_file` with escaped name, optional description, `sportType` of `bike` and a workout list. Steady and free-ride blocks become `SteadyState` and `FreeRide`; ramps become `Warmup`, `Cooldown` or `Ramp` according to their purpose or step name, not the direction of the slope. `PowerLow` is the start and `PowerHigh` the end. Intervals and eligible two-step repeats become `IntervalsT`. Power fractions have at most two decimal places. Although the private writer contains expansion code for stepped ramps and patterns, the public export check rejects those shapes before it is reached.

The reader strips a BOM, requires one `workout_file` root, reads its name and description, rejects multiple workout elements and a non-bike sport, and uses `quick-xml` to build a small tree. It rejects DOCTYPE, depth beyond 32, multiple roots and text or CDATA outside the root; only predefined entities and character references are resolved.

`SteadyState` and `SolidState` read as steady, `Warmup`, `Cooldown` and `Ramp` as ramps (missing `PowerHigh` means a flat ramp), `IntervalsT` as intervals (missing `Repeat` means one), and `FreeRide` as free ride. Positive whole-number `Cadence` on a steady, ramp or free ride becomes a custom step with cadence; unsupported cadence, text events and unknown or unreadable elements trigger loss notes and hence public import refusal. Unknown settings on known elements are refused directly. Nonzero excess decimal digits in power, duration or repeat count are refused rather than rounded into different behavior. The internal reader checks power and duration limits and fits repetitions within 1–99 and six hours, but any resulting clamp or dropped block causes the public import to fail.

## MRC and ERG: points on a line

The writer produces a `[COURSE HEADER]` with `VERSION = 2`, `UNITS = ENGLISH`, `DESCRIPTION`, `FILE NAME`, and the appropriate column line, then `[COURSE DATA]` rows of minutes and power. ERG also names the FTP. Header names replace tabs and line breaks with spaces. Minutes use two decimals; MRC power uses two decimals and ERG uses watts with hundredths where needed, preserving e.g. 55% of 255 W as `140.25`. The layout was recorded from community documentation but was not checked against that documentation itself, so other software may differ.

For accepted steady and ramp shapes, the writer emits stretch endpoints. A shared endpoint is written once, but a power change at the same time retains both points to encode a step. Private expansion code for intervals, stepped ramps and patterns is not a promise of public export support: the fidelity checks reject those shapes before point writing.

The parser accepts case-insensitive header keys, spaces or tabs, CRLF, comments beginning with `;`, and the matching column line. It uses `DESCRIPTION`, then the `FILE NAME` stem, then the fallback as the workout name. Unknown sections and unreadable lines are counted; the public entrypoint refuses their loss. A decimal comma produces an error with its line number. Fixed-point parsing uses integer arithmetic and at most 18 significant whole/fraction digits after leading whole-number zeroes.

At least two points are required. The first must start at zero; each timestamp must be an exact whole number of seconds, and each target must be an exact whole percent at the current FTP. A column unit inconsistent with the selected format is refused. ERG requires the current FTP, adds a conversion notice, and adds a differing-FTP notice if the header names another FTP; the header does not override the rider's FTP. Backwards points, out-of-range targets and excessive duration are tallied by the reader but cause public refusal. Consecutive points at the same time make a power step without a span; other spans become steady blocks when their powers match, or ramps otherwise. Equal-power steady spans merge on import, which is why their separate boundary is rejected at export.

## App workflow

```mermaid
flowchart TD
    ChooseImport["Choose workout files"] --> Read["Workspace reads each file with size and UTF-8 checks"]
    Read --> Convert["Core import and fidelity checks"]
    Convert -->|success| Save["Choose unique name and save to workout store"]
    Convert -->|failure| Summary["Per-file import summary"]
    Save --> Summary
    ChooseExport["Choose format in library row"] --> Preflight["Workspace checks core export"]
    Preflight -->|refused| Refusal["Show dialog or FTP toast"]
    Preflight -->|accepted| Path["Choose destination"]
    Path --> Recheck["Recompute export"]
    Recheck -->|accepted| Write["Write file"]
    Recheck -->|refused| Refusal
    Write --> Result["Success with omission notices or write error"]
```

The workspace coordinates import and export; conversion itself does not perform file I/O.

The main menu's **Import…** chooser supports multiple files, a workout-extension filter and an all-files filter. Each selected path is handled independently: the workspace determines the format from its extension, reads at most the size limit plus one byte via `transfer::read_workout_file`, converts using current FTP, assigns a unique name including earlier successful batch imports, and saves through `WorkoutStore`. Unknown extensions and file errors become individual failures. Non-UTF-8 ZWO is reported as malformed XML; non-UTF-8 MRC or ERG as non-text. The library reloads and the **Import finished** dialog shows one plain-text row per file with the saved name and notes or the reason for refusal.

Each library row has an export menu. `choose_export` checks conversion before opening the save chooser: lost behavior shows a dialog and missing FTP a toast. The suggested name replaces `/` with `-` and adds the extension. After a path is chosen, the workspace recomputes the export, writes with `fs::write`, and only on success shows the exported toast and omission notices. Write failure is logged and shows `Could not write the file.`; it neither creates missing folders nor reports omissions as if a file were written.

## Focused tests

- [`export_fidelity.rs`](../../crates/flywheel-core/tests/export_fidelity.rs) checks refusal of behavioral loss, exact fractional ERG watts, boundaries and duration precision, supported cadence and repeat round trips, and counted name and note omissions.
- [`import_fidelity.rs`](../../crates/flywheel-core/tests/import_fidelity.rs), [`formats.rs`](../../crates/flywheel-core/tests/formats.rs), [`point_formats.rs`](../../crates/flywheel-core/tests/point_formats.rs) and [`import_notes.rs`](../../crates/flywheel-core/tests/import_notes.rs) exercise format parsing, exactness, failure reasons and note text.
- [`import_export_ui.rs`](../../crates/flywheel/tests/import_export_ui.rs) drives the real window under Broadway for batch import, summaries, name clashes, export text, refusals, omission notices and write failures. See also [Test Strategy](../testing/test-strategy.md).
