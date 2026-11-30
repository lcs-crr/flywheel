---
type: persistence
title: Workout Import and Export Formats
description: How Flywheel imports and exports ZWO, MRC and ERG workouts, enforces representation fidelity, and reports refusals and omitted step metadata.
tags: [import, export, zwo, mrc, erg, formats, workout-fidelity]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-29a58202efe8ffeb3eec398b
    resource: repo://crates/flywheel-core/src/formats/mod.rs
  - id: openwiki-source-aea19485f557d93c4e1be261
    resource: repo://crates/flywheel-core/src/formats/points.rs
  - id: openwiki-source-6454f2b298a829b3cd2271f9
    resource: repo://crates/flywheel-core/src/formats/zwo.rs
  - id: openwiki-source-9deef22a95c94660f95966a6
    resource: repo://crates/flywheel-core/tests/export_fidelity.rs
  - id: openwiki-source-da5c773b8b2df6f0749bb4d6
    resource: repo://crates/flywheel-core/tests/import_fidelity.rs
  - id: openwiki-source-d3f3a719942d74b60964d4c4
    resource: repo://crates/flywheel/src/composer.rs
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
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# Workout Import and Export Formats

Besides its own JSON store ([Settings and Workout Persistence](settings-and-workout-store.md)), Flywheel exchanges workouts through three foreign formats. `flywheel-core::formats` converts text and [workout models](../domain/workout-model.md) without file or GTK access; the workspace and `transfer` handle the chooser, files, store and feedback ([Workout Library and Composer](../app/composer-and-library.md)). `Format::from_extension` is case-insensitive; each format also supplies a menu label and extension.

| Format | Representation | Power |
| --- | --- | --- |
| ZWO (`.zwo`) | XML elements | fraction of FTP, e.g. `0.55` |
| MRC (`.mrc`) | time and power points | percent of FTP |
| ERG (`.erg`) | time and power points | watts, converted using the rider's current FTP |

`import_workout(format, text, fallback_name, ftp)` returns an `ImportedWorkout` with a new workout id and notes, or `ImportError`. `export_workout(format, workout, ftp)` returns `ExportedWorkout { text, left_out }` or `ExportError`. ZWO dispatches to the XML implementation; MRC and ERG share the point implementation. Only ERG needs the current FTP for conversion.

```mermaid
flowchart TD
    A["Library import chooser"] --> B["Workspace processes each path"]
    B --> C["Bounded read and format detection"]
    C --> D["Core import and fidelity checks"]
    D -->|success| E["Unique name and workout store"]
    D -->|failure| F["Per-file result"]
    E --> F
    F --> G["Reload library and show summary"]
    H["Library export menu"] --> I["Core export preflight"]
    I -->|refused| J["Dialog or FTP toast"]
    I -->|accepted| K["Choose destination"]
    K --> L["Recheck export and write file"]
    L --> M["Success toast with omissions or write error"]
```
*Import and export flow through the workspace, conversion boundary, store and rider feedback.*

## Import fidelity and errors

A file over `MAX_FILE_BYTES` (2 MiB) is refused. The app reads at most that limit plus one byte, and distinguishes invalid UTF-8 as `NotXml` for ZWO and `NotText` for point files. Open and read failures have their own messages. Names are trimmed, limited to 100 characters and, if missing, taken from the fallback filename stem or `Imported workout`; name changes produce `NameMissing` or `NameCut`. `unique_name` compares case-insensitively and adds the first available suffix such as ` (2)`, cutting the base to fit.

The format readers tally clamps and dropped data internally, but the **public import rejects behavioral loss** rather than returning a modified workout. After parsing, `import_workout` turns the first note about clamped power, duration or repetitions, or dropped cadence, text, elements, excess blocks, sections, lines, backwards points or short segments into `ImportError::Unrepresentable`. A file with no readable blocks can instead fail earlier with `NoBlocks`. Name notes and ERG conversion/FTP-difference notes remain allowed. The note types have rider-facing, count-sensitive `Display` sentences, which also become the reason for a fidelity refusal.

Limits include 1–300% power, a six-hour block/workout maximum and 1–99 repetitions. Custom steps require at least five seconds, but legacy blocks shorter than five seconds can still import in their original form. A ZWO cadence setting can cause creation of a custom step; a too-short one can be rejected as `NoBlocks` if nothing else is readable. Numerical precision is checked rather than silently rounded: power must represent a whole percent and durations whole seconds. Error messages also cover malformed XML, excessive nesting, DOCTYPE, wrong root, too few points, decimal commas with line numbers, missing ERG FTP, and model limit errors.

## Export fidelity and reported omissions

Export refuses settings the destination cannot preserve, rather than silently changing how the workout rides. In every format these include open-ended steps, power ranges or zones, stepped ramps, patterns, and zero cadence. Point formats additionally refuse workout descriptions, free ride, cadence, repeats/intervals, flat ramps, adjacent equal-power steady blocks whose boundary would merge, and durations whose point timestamps cannot be represented exactly at the writer's two-decimal minute precision. ERG also requires FTP. A ZWO repeat is supported only for two fixed percent-power steps without cadence; legacy intervals are supported. Ordinary ZWO steps can preserve a positive cadence target. Other export errors may precede the free-ride or FTP check; for an otherwise suitable point workout, free ride is checked before missing FTP.

Step **names and notes are different**: they do not prevent a successful export. `left_out` counts names that will not come back and nonempty step notes separately, with singular/plural messages. Default `Step` and `Ramp` names come back; ZWO also recovers `Free ride`, repeat `Work` and `Recovery`, and ramp `Warm-up` and `Cool-down`. A legacy purpose is counted as a lost name except for ZWO warm-up/cool-down ramps. The successful-write toast reports omissions; a failed write never claims anything was left out. This policy is recorded in [ADR 0004](../../docs/adr/0004-export-leaves-out-step-names-and-notes-and-says-so.md).

## ZWO: XML in and out

The writer emits an indented `workout_file` with escaped name, optional description, `sportType` of `bike`, and a `workout` element. Power is an FTP fraction with at most two decimals. Supported blocks map as follows:

| Model | ZWO element |
| --- | --- |
| Steady or percent-power step | `SteadyState` with `Duration` and `Power` |
| Ramp | `Warmup` or `Cooldown` when named or labelled for that purpose, otherwise `Ramp`; `PowerLow` is the start and `PowerHigh` the end regardless of direction |
| Legacy intervals or supported two-step repeat | `IntervalsT` with repeat, on/off duration and power |
| Free ride | `FreeRide` with `Duration` |

The low-level writer has expansion code for stepped ramps and patterns, but the public export preflight refuses them; callers must not rely on that expansion as a supported export. A positive cadence on a standalone step is written as `Cadence`.

The reader strips a BOM, requires the `workout_file` root, reads its name and description, and refuses multiple workouts or a non-cycling `sportType`. It rejects a DOCTYPE, nesting beyond 32, text or CDATA outside the root and multiple or missing roots; only predefined entities and character references are resolved. `SteadyState`/`SolidState`, `Warmup`/`Cooldown`/`Ramp`, `IntervalsT` and `FreeRide` map to their corresponding legacy blocks. A missing `PowerHigh` gives a flat ramp; a missing `Repeat` means one. Warm-up and cool-down retain their purpose. A single positive whole `Cadence` on steady, ramp or free ride is retained in a custom step; unsupported cadence, text events, unknown elements or unrecognized settings lead to refusal, not a partially imported file. ZWO also refuses non-whole seconds, non-whole repeat counts and power fractions that cannot be expressed as whole percent, though trailing zeroes are accepted.

## MRC and ERG: points on a line

The writer uses a `[COURSE HEADER]` with `VERSION = 2`, `UNITS = ENGLISH`, `DESCRIPTION` as the workout name, `FILE NAME`, and the column line, plus `FTP` for ERG. `[COURSE DATA]` contains `minutes<TAB>power` rows. The layout derives from community documentation that the module author could not check directly, so other software may differ. Header tabs and line breaks are replaced by spaces; minutes have two decimals. MRC writes power with two decimal places; ERG writes exact watts at the current FTP, including hundredths where necessary (55% of 255 W is `140.25`).

The writer turns accepted blocks into stretches, then points. It emits a shared endpoint only once and emits two points at the same time for a power step. Public preflight prevents flattening repeats and stepped ramps. The point writer also refuses flat ramps, equal-power steady boundaries and timestamps not divisible by three seconds: rounding to hundredths of a minute would otherwise alter the workout. ERG's fractional watts allow a representable whole-percent target to reopen at the same FTP.

The reader accepts header keys in any order and case, taking the first description and file name and first valid FTP; it skips blank lines, semicolon comments and matching column lines, and parses two-number rows with spaces or tabs. Unknown sections and unreadable lines are tallied and thus cause public import refusal; mismatched watt/percent columns are refused directly. Decimal commas produce a line-numbered error. Fixed-point parsing uses integer arithmetic with up to 18 significant whole/fraction digits after leading whole zeroes.

A name comes from `DESCRIPTION`, then the `FILE NAME` stem, then the fallback. At least two points are required; the first must start at zero, every timestamp must be an exact whole second, and each power must be a whole percent at the current FTP. ERG without FTP is refused; successful ERG import reports the conversion and, if different, the file header's FTP. Consecutive point spans become steady blocks when their endpoints match and ramps otherwise; same-time points represent a step without a span, and consecutive equal-power steady spans merge. Backwards points, out-of-range targets, overlong spans or blocks beyond six hours cause a fidelity refusal if parsing reaches the public note check.

Imports may initially contain legacy blocks. When the composer opens a workout it calls `convert_legacy_steps`; fidelity tests compare reopened workouts after that conversion, not by assuming identical legacy and custom representations. Plain short legacy blocks are deliberately exempt from the custom-step five-second rule.

## App workflow and feedback

The library header's **Import…** opens a multi-select chooser with workout-suffix and all-files filters. The workspace handles paths independently: it detects format by extension, reads and imports with the current FTP, chooses a unique name including names saved earlier in the batch, and saves through the workout store. It reloads the library and shows an **Import finished** row per file with the saved name and allowed notes, or the failure reason. File-derived text is displayed without markup.

Each library workout row offers the three export formats. `choose_export` runs the conversion before opening the save chooser: behavior-loss errors show a dialog and missing FTP shows a toast. The suggested filename replaces `/` with `-` and adds the format extension. After selection, the workspace rechecks conversion and uses `fs::write`; success shows `Exported` plus any omission counts. Failure is logged and shows `Could not write the file.`, without creating a missing folder or showing omission notices.

## Focused tests

- `crates/flywheel-core/tests/import_fidelity.rs` covers non-cycling or multiple ZWO workouts, unsupported elements and settings, precision refusals, cadence preservation and the short legacy/custom distinction.
- `crates/flywheel-core/tests/export_fidelity.rs` covers refusal of unrepresentable behavior, fractional ERG watts, point precision and boundaries, supported ZWO cadence/repeats, metadata notices and round trips after legacy conversion.
- `formats.rs`, `point_formats.rs` and `import_notes.rs` exercise the format details and note text; fidelity tests clarify which internal parsing changes are refused by the public API.
- `crates/flywheel/tests/import_export_ui.rs` drives the window under Broadway, including batch import, name clashes, format menus, export refusals, success notices and failed writes ([Test Strategy](../testing/test-strategy.md)).
