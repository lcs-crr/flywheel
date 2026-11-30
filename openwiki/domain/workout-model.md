---
type: domain
title: Workout and Block Model
description: How a Workout is a named, ordered list of Blocks of exactly six kinds, how targets are whole percent of FTP resolved to watts, the validation limits and the typed-text readers behind them, the edit API that keeps every workout valid, the JSON file shape, the library sort order, and the Profile derived from blocks for drawing.
tags: [workout, block, limits, validation, profile, target-percent, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-67748ca4004ed7957fb9ec6e
    resource: repo://crates/flywheel-core/src/block.rs
  - id: openwiki-source-a469455b4906ebdd64be11c0
    resource: repo://crates/flywheel-core/src/duration.rs
  - id: openwiki-source-ecec217f0bcddfec5e508d03
    resource: repo://crates/flywheel-core/src/limits.rs
  - id: openwiki-source-1cc311f56c8ffab993c1b070
    resource: repo://crates/flywheel-core/src/profile.rs
  - id: openwiki-source-a73b5d326c57ca7a9d7360c0
    resource: repo://crates/flywheel-core/src/workout.rs
  - id: openwiki-source-8992f42ef8c64f0e7a5969e4
    resource: repo://crates/flywheel-core/tests/block_shapes.rs
  - id: openwiki-source-c33c80c5664360d615d2339e
    resource: repo://crates/flywheel-core/tests/workout_edit_misses.rs
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# Workout and Block Model

<!-- openwiki: broken internal link [/openwiki/app/composer-and-library.md] link "/openwiki/app/composer-and-library.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/domain/ride-engine.md] link "/openwiki/domain/ride-engine.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/persistence/settings-and-workout-store.md] link "/openwiki/persistence/settings-and-workout-store.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/persistence/workout-file-formats.md] link "/openwiki/persistence/workout-file-formats.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/domain/ftp-and-tests.md] link "/openwiki/domain/ftp-and-tests.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The workout model is the vocabulary the rest of the app shares, and it lives entirely in `flywheel-core` (`workout.rs`, `block.rs`, `limits.rs`, `duration.rs`, `profile.rs`) with no GTK dependency. The composer edits it ([Workout Library and Composer](/openwiki/app/composer-and-library.md)), the ride engine plans it ([Ride Engine](/openwiki/domain/ride-engine.md)), the stores save it ([Settings and Workout Persistence](/openwiki/persistence/settings-and-workout-store.md)) and the importers and exporters convert it ([Workout File Import and Export](/openwiki/persistence/workout-file-formats.md)). The built-in FTP tests are ordinary `Workout`s built from the same blocks; see [FTP and FTP Tests](/openwiki/domain/ftp-and-tests.md).

## A workout is a name and an ordered list of blocks

<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`Workout` is `{ id: Uuid, name, description, blocks: Vec<Block> }`. The id is also the stem of the workout's file name. A name is trimmed and must be 1 to 100 characters (`NAME_CHARS_MAX`), the description accepts any text, and the total length is the sum of the blocks' durations. A workout has no FTP of its own: FTP enters only when something is shown in watts or ridden (ADR 0001, see [Workspace Architecture](/openwiki/architecture/workspace-overview.md)).

### Six block kinds

`Block` is a `Copy` enum tagged `kind` in JSON (snake_case), so a later release can add kinds that this one reads as unknown:

| Kind | Fields | Length |
| --- | --- | --- |
| `Steady` | target percent, duration, optional purpose | its duration |
| `Ramp` | start percent, end percent, duration, optional purpose (ends may rise, fall or be equal) | its duration |
| `SteppedRamp` | start percent, end percent, steps, step duration | steps × step duration |
| `Intervals` | repetitions, work percent and duration, rest percent and duration (rest may be 0) | repetitions × (work + rest), the last repetition's rest included |
| `Pattern` | repetitions, two to eight parts of (target percent, duration) | repetitions × the sum of the parts |
| `FreeRide` | duration only: no target, the rider chooses the effort | its duration |

All targets are whole percent of FTP, never watts. `target_watts(ftp, percent)` is the one conversion, rounded half up to a whole watt, and is worked out only when a value is shown or ridden. `stepped_level(start, end, steps, index)` gives the level of one step: even stages from the start at step 0 to the end at the last step, rounded half up, the end for an index past the last, and just the start for fewer than two steps.

`Purpose` (`WarmUp`, `Active`, `Recovery`, `CoolDown`) is only a label the rider reads ("Warm-up", "Cool-down"). It is carried by steady and ramp blocks alone, is optional (files written before purposes existed have none, and a none is not written), and changes nothing about how a block is ridden. A pattern is stored inline in a fixed array so `Block` can stay `Copy`; the unused slots always hold the same filler, so two patterns with the same parts compare equal and debug output shows only the real parts.

## Limits live in the core

`limits.rs` is the single home of the numbers and of the messages the composer shows next to a field:

| Limit | Value |
| --- | --- |
| Target percent | 1 to 300 |
| Block and workout length | 1 s to 6 hours (21,600 s), for a block and for the whole workout |
| Repetitions | 1 to 99 |
| Stepped-ramp steps | 2 to 99 |
| Pattern parts | 2 to 8 |
| Name length | at most 100 characters |

`LimitError` names which field broke which limit (`InvalidTarget`, `InvalidStartTarget`, `InvalidEndTarget`, `InvalidWorkTarget`, `InvalidRestTarget`, `InvalidRepetitions`, `InvalidSteps`, `TooFewParts`, `TooManyParts`, `InvalidWorkDuration`, `InvalidRestDuration`, `InvalidDuration`, `BlockTooLong`, `WorkoutTooLong`, `NameEmpty`, `NameTooLong`), and its message says what is allowed. A target refused for a ramp's start or a rest part is re-labelled so the message names the field. Work duration must be at least 0:01 but a rest duration may be 0:00.

Blocks are validated in one place whether they are built in code or read from a file: the public constructors (`Block::steady`, `ramp`, `intervals`, `pattern`, `stepped_ramp`, `free_ride`, and the `labelled_*` variants) and the internal `Block::check` used by `Workout::validate` share the same checkers. Field ranges are checked first and the length of the whole block last. Block lengths are computed in `u64` with saturating multiplication, and `duration_secs()` saturates at `u32::MAX`, so a malicious or corrupt file cannot overflow.

### Typed text in, typed text out

The composer turns what the rider typed into values with readers that return a `LimitError` naming the field: `parse_target_percent` (digits only after trimming: no sign, no decimal point), `parse_repetitions`, `parse_steps`, `parse_block_duration`, `parse_work_duration` and `parse_rest_duration`. Durations go through `parse_mm_ss`: exactly one colon, digits only, minutes may pass 59, seconds 0 to 59, and zero is refused (with a distinct `Zero` error that the rest reader maps to 0). `format_mm_ss` writes two-digit minutes and seconds, and `format_total` writes `m:ss` below an hour and `h:mm:ss` from an hour on.

## Editing keeps the workout valid

All mutation goes through `Workout` methods that validate before writing, so a refused edit changes nothing and the composer never holds an invalid workout.

- **Add, duplicate, move, delete**: `add_block` checks the block and the new total (over six hours is refused); `duplicate_block` inserts a copy after the original and checks the total; `move_block_up/down` and `delete_block` ignore a missing index.
- **Field setters**: `set_steady_target`, `set_start`, `set_end`, `set_steps`, `set_step_duration`, `set_repetitions`, `set_work_target`, `set_work_duration`, `set_rest_target`, `set_rest_duration`, `set_part_target`, `set_part_duration`, `set_duration`. Intervals, stepped-ramp and pattern edits rebuild the block through its constructor (`replace_intervals`, `replace_stepped`, `replace_pattern`), so the new block is validated as a whole and the workout total re-checked before the slot is written.
- **A block that is missing or of another kind is not an error**: the call changes nothing and returns `Ok`. The composer relies on this when a row is removed while its field still has focus. But a value outside its range is refused whatever the block at the index is.
- **Kind switches that keep length**: `make_rising` turns a steady warm-up into a warm-up ramp ending 30 points higher (capped at 300%) and `make_steady` turns it back; `make_stepped` turns a purposeless ramp into four equal steps (losing up to 3 s when the length is not a multiple of four, never lengthening it), and `make_continuous` turns a stepped ramp into a ramp lasting as long as its steps.
- **Pattern parts**: `add_part` copies the last part and is refused at 8 parts; `remove_part` is refused at 2 parts.

## File shape and ordering

<!-- openwiki: broken internal link [/openwiki/persistence/settings-and-workout-store.md] link "/openwiki/persistence/settings-and-workout-store.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`to_json` writes pretty-printed JSON with a final newline: `{ version, id, name, description, blocks }`, with version 1 (`FORMAT_VERSION`). `from_json` reads the version **first**, so a newer file is reported as newer (`NewerVersion { found, supported }`) even when its blocks have changed shape, a different older version is `UnsupportedVersion`, and a file that parses is then checked with `validate`, so a stored workout is held to the same limits as an edited one. `WorkoutError` also names `Unreadable`, `Malformed`, `Invalid` and `IdMismatch` (file name and inner id disagree), which the stores use to build the line that tells the rider about a skipped file; see [Settings and Workout Persistence](/openwiki/persistence/settings-and-workout-store.md).

`sort_workouts` orders a list by lowercased name and then by id, so two workouts with the same name always keep the same order. The workspace calls it on every reload.

## Profile: what the chart draws

`profile(&Workout)` walks the blocks in time order and produces a `Profile` of `Segment`s with whole-second times, a total and a peak percent. A segment's `Shape` is either `Level { start_percent, end_percent }` (equal ends make a flat level) or `Free` (a free-ride band with no level). Steady and ramp blocks are one level; intervals expand to a work and a rest level per repetition (a 0 s rest is left out); a stepped ramp becomes one flat level per step via `stepped_level`; a pattern repeats its parts; a free-ride block is a free band. Everything is whole seconds and whole percents, and only the app turns these into pixels.

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`Profile::as_sent(history)` re-draws the profile as the trainer was actually sent its targets. Each `IntensityChange` applies from its position, floored to whole seconds, until the next change, and the last applies to the end. A segment that a change cuts is split at that second, each piece is scaled by the percent of its own stretch, a ramp keeps its slope (the level at the cut is the base ramp's value at that second), a cut free band stays free, scaled levels round half up, and the length is unchanged. An empty history leaves the profile as it is. The ride page uses this so that already-ridden parts keep what was sent ([Ride Screen](/openwiki/app/ride-screen.md)).

The same file holds the axis and accessibility helpers that the chart shares with the tests: `axis_max_percent` (the peak rounded up to a multiple of 25, never below 100), `level_ticks` (every 25 up to 200 and every 50 above), `time_ticks` and `time_ticks_between` (the finest step from a fixed ladder, from 1 s to 6 h, that keeps at most eight marks), `format_axis_time`, and `summary`, one sentence per block (with watts when the FTP is known, and "Empty workout. Add a block to see its profile." when there are no blocks) that screen readers receive.

## Tests

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`crates/flywheel-core/tests/workout.rs` (about 2,100 lines) pins the edit API: refused edits leave the workout unchanged, totals past six hours, duplicate, move and delete for every kind, and the file round trip and version rules. `workout_edit_misses.rs` pins the "wrong index or kind changes nothing" rule, `block_shapes.rs` the small block rules, `duration.rs` the mm:ss reader and writers, and `profile.rs` the segments, `as_sent`, ticks and summary. All run without GTK; see [Test Strategy](/openwiki/testing/test-strategy.md).
