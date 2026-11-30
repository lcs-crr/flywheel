---
type: persistence
title: Workout File Import and Export (MRC, ERG, ZWO)
description: How Flywheel reads and writes Zwift ZWO, MRC and ERG workout files in flywheel-core, how each block kind maps to elements or points, how ERG watts become whole percent of the rider's current FTP, how out-of-range values are held at the limits and reported as import notes, and how the app drives the file choosers, name clashes and the import summary.
tags: [import, export, zwo, mrc, erg, formats, import-notes, quick-xml, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-29a58202efe8ffeb3eec398b
    resource: repo://crates/flywheel-core/src/formats/mod.rs
  - id: openwiki-source-aea19485f557d93c4e1be261
    resource: repo://crates/flywheel-core/src/formats/points.rs
  - id: openwiki-source-6454f2b298a829b3cd2271f9
    resource: repo://crates/flywheel-core/src/formats/zwo.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-6a9f60eaa25cf8ce24d96ce2
    resource: repo://crates/flywheel/src/library.rs
  - id: openwiki-source-c4014d3c3aac3428b4dbbd51
    resource: repo://crates/flywheel/src/transfer.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# Workout File Import and Export (MRC, ERG, ZWO)

<!-- openwiki: broken internal link [/openwiki/persistence/settings-and-workout-store.md] link "/openwiki/persistence/settings-and-workout-store.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/app/composer-and-library.md] link "/openwiki/app/composer-and-library.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Besides its own JSON store ([Settings and Workout Persistence](/openwiki/persistence/settings-and-workout-store.md)), Flywheel exchanges workouts through three foreign file formats. The conversion lives in `flywheel-core::formats` (`mod.rs`, `points.rs`, `zwo.rs`) and is pure: text goes in and a `Workout` or text comes out, with no file access and no GTK. The app side (`crates/flywheel/src/transfer.rs` and the workspace) owns file choosers, saving and the summary dialog ([Workout Library and Composer](/openwiki/app/composer-and-library.md)).

| Format | Extension | Kind | How power is given |
| --- | --- | --- | --- |
| Zwift workout | `.zwo` | XML, one element per block | a fraction of FTP, so 55% is `0.55` |
| MRC | `.mrc` | text, points of minutes and power | percent of FTP |
| ERG | `.erg` | text, points of minutes and power | watts, at the FTP named in its header |

<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/domain/workout-model.md] link "/openwiki/domain/workout-model.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`Format` has `extension()`, a `label()` for the menus and `from_extension()`, which compares without case, so `MRC` and `mrc` are the same format and an unknown extension gives none. Two functions are the whole public surface: `import_workout(format, text, fallback_name, ftp)` returns an `ImportedWorkout` or an `ImportError`, and `export_workout(format, workout, ftp)` returns the file text or an `ExportError`. The rider's current FTP is passed in as an `Option<Ftp>` because only the ERG format needs it. Targets in the model are whole percent of FTP only (ADR 0001, [Workspace Architecture](/openwiki/architecture/workspace-overview.md)), so an ERG file is the one place where watts are converted, at the current FTP, in both directions ([Workout and Block Model](/openwiki/domain/workout-model.md)).

## Rules shared by every import

- A file over `MAX_FILE_BYTES` (2 MiB) is refused before its text is read or parsed.
- The result is an `ImportedWorkout`: a workout with a **new id**, so it can be saved beside the existing ones, and a list of `ImportNote`s.
- Everything read is checked against the same limits as an edited workout (targets 1 to 300%, block and workout length 1 s to 6 hours, repetitions 1 to 99, name at most 100 characters). A value outside a limit is **held at the nearest limit and counted** instead of refusing the file. A block that cannot be read at all is **left out and counted**. A file with nothing left is refused (`NoBlocks`).
- The name is the one the file gives, trimmed and cut to 100 characters, or the fallback (the file's name without its extension) when the file gives none, and `Imported workout` when even that is empty.
- Numbers are read as digits, never as floats. A power of `0.755` read in hundredths is 76 and `1.005` is 101, rounded half up, so no float rounding can move a half.

### Import notes

An `ImportNote` is only produced for a kind of change that happened at least once, and most carry a count. Their `Display` text is the line the rider reads, with the right singular or plural ("1 block was", "2 blocks were"):

- name missing (the file name is used) or cut to 100 characters;
- power targets held within 1% to 300% of FTP, durations held within 1 second to 6 hours, repeat counts held within 1 to 99 and within six hours;
- cadence settings and text events left out; unreadable elements, unknown sections, unreadable lines, points that go back in time and segments shorter than half a second left out; blocks that would take the workout past six hours left out;
- for ERG, "Converted watts to percent of your FTP of N W." and, if the header names a different FTP, "The file was written for an FTP of N W."

`ImportError` messages are likewise the rider-facing line for a refused file: too large, not well-formed XML, not UTF-8 text, nested too deeply, has a DOCTYPE, the root is not `workout_file`, no readable blocks, fewer than two points, a decimal comma (naming the line), and "Set your FTP in Preferences to import an ERG file, because its targets are in watts." A limit error from building the workout also passes through.

### Name clashes

`unique_name(name, taken)` compares without case and gives a clashing name the first free number in brackets ("Name (2)"). The name is cut first so the result with the number is still at most 100 characters.

## ZWO: XML in and out

### Writing

`zwo::write` produces an indented XML document with a declaration, `<workout_file>`, `<name>`, a `<description>` only when there is one, `<sportType>bike</sportType>` and a `<workout>` element with one child per block. Each block kind becomes:

| Block | Element |
| --- | --- |
| Steady | `SteadyState` with `Duration` and `Power` |
| Ramp | `Warmup` if it rises or is flat, `Cooldown` if it falls, with `PowerLow` as the start power and `PowerHigh` as the end power (the order Zwift's own files use) |
| Intervals | `IntervalsT` with `Repeat`, `OnDuration`, `OffDuration`, `OnPower`, `OffPower` (also with no rest) |
| Stepped ramp | one `SteadyState` per step at the step's level |
| Pattern | one `SteadyState` per part, repeated for every repetition in ridden order, because Zwift has no pattern element |
| Free ride | `FreeRide` with `Duration` |

A percent is written as a fraction with at most two decimals (55 is `0.55`, 50 is `0.5`, 100 is `1`, 105 is `1.05`), and names and descriptions are escaped. Purpose labels are not written, and ZWO is the only format that can hold a free-ride block.

### Reading

`zwo::read` strips a byte-order mark, builds a small element tree with `quick-xml`, and requires the root to be `workout_file`. The parser is deliberately strict:

- A **DOCTYPE is refused**, so no entity it declares is ever read, and only the five predefined entities and character references are resolved.
- Nesting deeper than 32 elements is refused, text or CDATA outside the root is not XML, and a document with no root or two roots is not XML.
- Elements map to blocks like this: `SteadyState` and `SolidState` become steady blocks, `Warmup`, `Cooldown` and `Ramp` become ramps from `PowerLow` to `PowerHigh` (a missing `PowerHigh` makes a flat ramp), `IntervalsT` becomes intervals (a missing `Repeat` is one repetition) and `FreeRide` a free ride.
- Repetitions are held within 1 to 99 and shortened to what fits in six hours; one repetition that alone passes six hours drops the element as too long.
- `textevent` elements, including those nested in a block, are counted as text events and dropped; other children are counted as unreadable elements; a block with a `Cadence...` attribute is kept and the cadence is counted as dropped.
- An element of an unknown kind, or one whose needed attribute is missing, non-numeric or negative, is dropped and counted while the rest of the file is kept.

## MRC and ERG: points on a line

Both formats hold a workout as points of time and power: each data row gives a minute and the power from then on. The module's own documentation records the layout written, from community documentation, and states that it was not checked against the documentation itself, so files from other software may differ in details such as header lines or decimal places. The import is therefore tolerant of those details.

### Writing

The writer expands the workout into stretches in order (intervals into work and rest, with a 0 s rest left out; a stepped ramp into one level per step; a pattern into its parts in every repetition) and then into points. Where one stretch ends at the power the next starts, the point is written once, and where the power changes at one time both points are kept, which makes a step. Minutes are written with two decimals, rounded half up from whole seconds, and the header names are written on one line, with tabs and line breaks replaced by spaces:

- header: `[COURSE HEADER]`, `VERSION = 2`, `UNITS = ENGLISH`, `DESCRIPTION = <name>`, `FILE NAME = <name>.<extension>`, then `MINUTES PERCENT` for MRC or `FTP = <watts>` and `MINUTES WATTS` for ERG, then `[END COURSE HEADER]`;
- data: `[COURSE DATA]`, one `minutes<TAB>power` row per point, `[END COURSE DATA]`.

MRC power is percent with two decimals (`50.00`). ERG power is whole watts, converted from percent at the rider's current FTP rounded half up, and the header names that FTP. Two refusals exist (`ExportError`): a workout with a **free-ride block** cannot be held by MRC or ERG ("Use ZWO to export it."), and an **ERG export needs an FTP**. The free-ride refusal is reported first, because it is about the workout itself.

### Reading

The reader treats `KEY = value` lines as header lines (`DESCRIPTION`, `FILE NAME` and `FTP` are used, in any order and case, first one wins), a line of two numbers as a point, lines starting with `;` as comments, and skips blank lines and the `MINUTES PERCENT` or `MINUTES WATTS` column line. Unknown `[SECTION]` blocks are skipped up to their `[END ...]` line and counted, as are any other lines that cannot be read. Tabs or spaces both separate columns, and CRLF line endings are fine. A number with a **decimal comma** is refused with its line number, because reading it as a point would silently change the workout. Numbers are fixed-point values with at most 18 digits, so a longer number is not read and its line is counted.

The name is the `DESCRIPTION`, else the stem of `FILE NAME`, else the fallback. A file needs at least two points. The conversion then runs in this order:

1. A point that goes back in time is left out and counted, along with the segment it would start.
2. Power is converted to whole percent: MRC power is rounded half up, and ERG watts become percent of the **rider's current FTP**, rounded half up, with the "converted" note and, if the header's FTP is different, a second note naming it. An ERG file with no FTP set is refused. Power outside 1 to 300% is held at the limit and counted, so a power of 0 W becomes 1%.
3. The spans between consecutive points become blocks: equal ends make a steady block and different ends a ramp. A step (two points at one time) makes no span. A span that rounds to no whole second is left out and counted, and a span over six hours is held at six hours and counted. A steady span at the same power as the steady span before it is merged into it, unless the result would pass six hours.
4. Blocks are added in order until one would take the workout past six hours, and that block and every one after it are left out with one count.

Because an interval is written as its expanded steady stretches, **intervals do not round-trip as intervals**: they come back as steady blocks (and an intervals block with no rest as one merged steady block), a stepped ramp comes back as steady blocks at its levels, and a ramp with equal ends comes back steady. Steady and ramp blocks round-trip unchanged through MRC. ERG round-trips only for percents that are whole watts at the FTP in use.

## How the app drives it

- **Import** is the library header menu item "Import…" (after Preferences), which opens a multi-select file chooser with a "Workout files" filter (the ZWO, MRC and ERG suffixes) and an "All files" filter, so a file with another extension can still be picked and is then reported as an unknown type. The window forwards the chosen paths to the workspace.
- `Workspace::import` handles each file on its own, so one broken file never stops the others. `import_file` picks the format from the extension (without case; no format is "Unknown file type."), reads it with `transfer::read_workout_file`, imports it with the rider's current FTP, gives it a name no other workout has (names saved earlier in the same batch count as taken) and saves it through the workout store. Then the library reloads and a summary is shown.
- `read_workout_file` reads at most the size limit plus one byte, so an oversize file is refused without being loaded, and a file that is not UTF-8 is reported as not well-formed XML for ZWO and as not plain UTF-8 text for MRC and ERG.
- The **summary dialog** ("Import finished") has one row per file with the file name and either `Imported as "<name>".` followed by the notes, or the reason the file was not imported. Rows show plain text with no markup, since the names and reasons come from files.
- **Export** is a menu on each workout's library row offering the three formats. `choose_export` checks that the format can hold the workout **before** it asks where to save: a free-ride block shows a dialog with the message, and a missing FTP for ERG shows a toast. The suggested file name is the workout's name (with `/` replaced by `-`) and the format's extension. The chosen path comes back as `ExportTo`, and `export` writes the text with `fs::write`, shows a toast "Exported ..." or, if the file cannot be written, logs a warning and shows "Could not write the file."

## Tests

- `crates/flywheel-core/tests/formats.rs` (about 820 lines) pins the ZWO writer for every block kind, the exact fractions, escaping, the round trip with no notes, each element kind read, every clamp and note with its count, half-up rounding of power and duration, repeat shortening, dropped cadence and text events and unknown elements, six-hour limits, name cutting, and the refusals (too large, not XML, wrong root, DOCTYPE, nesting depth, BOM handling, entity references).
- `point_formats.rs` (about 760 lines) pins MRC and ERG writing and reading together: expanded intervals, steps, free-ride and missing-FTP refusals and their order, header keys in any order, comments, CRLF, unknown sections, decimal commas, backwards points, rounding, six-hour limits, ERG conversion at the current FTP and the second note when the header differs, the name order, and the round trips described above.
- `import_notes.rs` pins the sentence for every note kind and its count.
<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- `crates/flywheel/tests/import_export_ui.rs` drives the real window under Broadway: the menu order, importing good files while saying why a broken one was not, name clashes, an uppercase and an unknown extension, ERG summaries naming the conversion, the export menu and its three formats, the exported text, a free-ride workout refused by MRC and ERG with no file, an export to a missing folder creating nothing, and ERG export with no FTP set ([Test Strategy](/openwiki/testing/test-strategy.md)).
