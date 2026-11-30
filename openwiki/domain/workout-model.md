---
type: domain
title: Workout and Block Model
description: Workout blocks, custom steps and FTP-relative power targets, including validation, legacy conversion, JSON versions and chart profiles.
tags: [workout, block, limits, validation, profile, target-percent, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-67748ca4004ed7957fb9ec6e
    resource: repo://crates/flywheel-core/src/block.rs
  - id: openwiki-source-a469455b4906ebdd64be11c0
    resource: repo://crates/flywheel-core/src/duration.rs
  - id: openwiki-source-29a58202efe8ffeb3eec398b
    resource: repo://crates/flywheel-core/src/formats/mod.rs
  - id: openwiki-source-ecec217f0bcddfec5e508d03
    resource: repo://crates/flywheel-core/src/limits.rs
  - id: openwiki-source-1cc311f56c8ffab993c1b070
    resource: repo://crates/flywheel-core/src/profile.rs
  - id: openwiki-source-d650ee1a9f9bee02af98146b
    resource: repo://crates/flywheel-core/src/ride.rs
  - id: openwiki-source-a73b5d326c57ca7a9d7360c0
    resource: repo://crates/flywheel-core/src/workout.rs
  - id: openwiki-source-9deef22a95c94660f95966a6
    resource: repo://crates/flywheel-core/tests/export_fidelity.rs
  - id: openwiki-source-b6c85e8c18c457665d170ce0
    resource: repo://crates/flywheel-core/tests/legacy_conversion.rs
  - id: openwiki-source-73ec30728355e87e80d01946
    resource: repo://crates/flywheel-core/tests/ride.rs
  - id: openwiki-source-c33c80c5664360d615d2339e
    resource: repo://crates/flywheel-core/tests/workout_edit_misses.rs
  - id: openwiki-source-c2688ad299a10d5ef511a644
    resource: repo://crates/flywheel-core/tests/workout.rs
  - id: openwiki-source-d3f3a719942d74b60964d4c4
    resource: repo://crates/flywheel/src/composer.rs
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# Workout and Block Model

The workout model lives in `flywheel-core`, without a GTK dependency. The [composer](../app/composer-and-library.md) edits it, the [ride engine](ride-engine.md) plans it, the [workout store](../persistence/settings-and-workout-store.md) saves it, and [importers and exporters](../persistence/workout-file-formats.md) convert it. The built-in [FTP tests](ftp-and-tests.md) use the same workout vocabulary.

## Workout, blocks and targets

`Workout` is `{ id: Uuid, name, description, blocks: Vec<Block> }`. The id is also the stem of its file name. Constructors and the name setter trim the name and require 1 to 100 characters; the description accepts any text. Total planned length is the sum of block durations. A workout has no FTP of its own: FTP is supplied when values are shown or ridden; see [Workspace Architecture](../architecture/workspace-overview.md).

```mermaid
erDiagram
    Workout ||--o{ Block : contains
    Block ||--o{ WorkoutStep : holds
    WorkoutStep ||--|| StepTarget : has
    StepTarget o|--o| PowerTarget : may_contain
    Workout ||--|| Profile : projects_to
    Profile ||--o{ Segment : contains
```

*The workout contains ordered blocks; custom step targets and the derived chart profile are separate representations.*

`Block` is a cloneable, `kind`-tagged JSON enum. It is no longer `Copy`: custom repeats own a vector of steps. The six legacy kinds remain readable alongside `Step` and `Repeat`:

| Kind | Content | Planned length |
| --- | --- | --- |
| `Step` | One `WorkoutStep` | Step duration |
| `Repeat` | 2–8 ordered custom steps and repetitions | Repetitions × sum of step durations |
| `Steady` | Percent, duration, optional purpose | Duration |
| `Ramp` | Start and end percent, duration, optional purpose | Duration |
| `SteppedRamp` | Start and end percent, step count and step duration | Steps × step duration |
| `Intervals` | Repetitions, work and rest targets and durations | Repetitions × (work + rest), including the final rest |
| `Pattern` | Repetitions and 2–8 percent-and-duration parts | Repetitions × sum of part durations |
| `FreeRide` | Duration, no target | Duration |

Legacy `Purpose` (`WarmUp`, `Active`, `Recovery`, `CoolDown`) is an optional label only on steady and ramp blocks; it does not change how they are ridden. Absent purposes are omitted in JSON. Legacy pattern parts are stored inline in a fixed array and serialize as an array; unused slots have a common filler, and equality and debug output use the actual parts.

### Custom steps

A `WorkoutStep` has a name, notes, `StepTarget`, optional cadence target, planned duration and `open_ended` flag. Notes, cadence and the flag default to empty, none and false when absent from JSON. The planned duration remains in totals and profiles even when an open-ended step continues past its estimate until the rider advances it. For a stepped ramp, only its final stage is open-ended in the ride plan.

`StepTarget` is power, continuous ramp, stepped ramp or free ride. A power target is either a whole FTP percent, an inclusive `Range` of percent bounds, or a `Zone` snapshot containing a name and bounds. Choosing a configured zone in the composer copies these values into the workout rather than retaining a live reference to settings. The bounds must each be 1–300 and lower must not exceed upper; a zone name must not be blank. The ride plan retains range bounds, while the chart uses the midpoint rounded half up to a whole percent. `PowerTarget::midpoint_watts` instead uses the exact midpoint before rounding watts half up; rounding the midpoint percent first can give a different result. `target_watts` converts a single FTP percent to watts half up. `stepped_level` evenly interpolates stages from start to end, rounded half up; indices past the end clamp to the last stage and fewer than two steps return the start.

## Limits and validation

`limits.rs` owns the limits and the messages shown beside composer fields:

| Limit | Value |
| --- | --- |
| Target percent, including range endpoints | 1 to 300 |
| Legacy block length | 1 s to 6 hours (21,600 s) |
| Custom step planned length | 5 s to 6 hours |
| Workout length | At most 6 hours; an empty workout is valid |
| Repetitions | 1 to 99 |
| Stepped-ramp stages | 2 to 99 |
| Pattern parts or custom repeat steps | 2 to 8 |
| Workout name | 1 to 100 characters after trimming |

An intervals work duration must be at least 1 s; rest may be zero. A custom stepped ramp's planned duration must divide evenly by its number of stages, and a cadence target, if present, must be positive. `LimitError` identifies the failed constraint, including range ordering, blank zone names, unequal stages and invalid cadence; messages describe the allowed values. Start, end, work and rest target errors are relabelled for their fields.

Constructors and `Block::check`, used by `Workout::validate`, share the same checks for values built in code and loaded from files. Composite blocks check their fields and parts before the whole block duration; `validate` checks the name, every block, then the total. Composite durations use `u64` calculations and saturating multiplication where needed; `duration_secs()` caps oversized results at `u32::MAX`. These APIs validate edits, but the model's fields are public, so direct field mutation must be followed by validation before relying on its invariants.

### Typed text in, typed text out

The composer uses core readers returning field-specific `LimitError`s: `parse_target_percent`, `parse_repetitions`, `parse_steps`, `parse_block_duration`, `parse_work_duration` and `parse_rest_duration`. Numeric targets and counts require digits after trimming. Durations go through `parse_mm_ss`: exactly one colon, digits only, minutes may exceed 59, seconds are 0–59, and zero is refused with a distinct `Zero` error that the rest reader maps to 0. `format_mm_ss` writes two-digit minutes and seconds; `format_total` writes `m:ss` below an hour and `h:mm:ss` from an hour on.

## Editing and legacy conversion

`Workout` edit methods check the proposed changes before writing: a refused edit leaves the workout unchanged. `add_block` checks the block and total, while `duplicate_block` checks the total; move and delete ignore missing indices. Legacy intervals, stepped-ramp and pattern edits rebuild a block and recheck the total before replacement. `update_custom_step` clones the block, applies the change to a single step, checks the resulting block and total, then replaces it. Repeat operations similarly rebuild and validate; adding a step copies the last, and removal cannot leave fewer than two.

For the legacy field setters and `set_repetitions`, an invalid scalar is rejected even at a missing or wrong-kind index; a valid edit there is an `Ok` no-op. Custom step update instead finds the step before applying and validating its closure, so a missing step or wrong block is a no-op. This behavior helps the composer when a row disappears while a field retains focus.

Legacy kind switches have specific duration behavior. `make_rising` converts a steady warm-up to a warm-up ramp ending 30 points higher, capped at 300%; `make_steady` uses its starting target. `make_stepped` turns an unlabelled ramp into four stages of at least one second each: it drops up to three remainder seconds for durations of at least four seconds, but can lengthen a shorter ramp to four seconds, subject to the workout limit. `make_continuous` makes a ramp lasting the total stage duration. Legacy pattern `add_part` copies the last part and the part count remains 2–8.

When a workout enters the composer, `convert_legacy_steps` attempts `Block::into_custom_steps` on each block. Steady, ramp, stepped ramp and free ride become single custom steps; intervals with work and rest and patterns become repeats. Purpose labels become step names. Already-custom blocks stay unchanged, as do legacy blocks that cannot pass custom validation—for example a part shorter than five seconds, or an intervals block with zero rest, since a repeat requires two steps. Conversion returns whether anything changed and is idempotent. The legacy conversion tests compare ZWO, MRC and ERG export results before and after: successful exports must match, while refusals must remain refusals. These formats can refuse features such as ranges, open-ended steps or unsupported repeats rather than silently flattening them.

## File shape and ordering

`to_json` writes pretty-printed JSON with a final newline: `{ version, id, name, description, blocks }`, currently version 2. `from_json` checks the version **first**: versions 1 and 2 are read, newer files yield `NewerVersion { found, supported }` even if their blocks changed shape, and versions below 1 yield `UnsupportedVersion`. It then parses the full structure and validates it against the model limits. Missing description defaults to empty. `WorkoutError` also distinguishes `Unreadable`, `Malformed`, `Invalid` and `IdMismatch` (file name and inner id disagree); the store uses these when reporting skipped files. See [Settings and Workout Persistence](../persistence/settings-and-workout-store.md).

`sort_workouts` sorts by lowercased name and then id, keeping equal names in a deterministic order; the workspace uses this order on reload.

## Profile: what the chart draws

`profile(&Workout)` walks blocks in time order and produces whole-second `Segment`s, a total and a peak percent. A `Shape` is either `Level { start_percent, end_percent }` or `Free`. Steady and continuous ramps produce one level; intervals expand work and nonzero rest per repetition; stepped ramps expand into flat stages; patterns and custom repeats expand in order. Custom power ranges and zones draw at their rounded midpoint, custom ramps follow their shapes and free rides draw as free bands. Only the app turns these values into pixels.

`Profile::as_sent(history)` redraws the profile as the trainer was sent its targets. Each `IntensityChange` applies from its position, floored to whole seconds, until the next change, and the last applies to the end. A segment cut by a change is split at that second and each piece is scaled by its stretch's percent; a ramp keeps its slope, a free band stays free, scaled levels round half up, and the length is unchanged. Empty history leaves the profile unchanged. The [ride screen](../app/ride-screen.md) uses this to show already-ridden targets.

Core also provides `axis_max_percent` (peak rounded up to a multiple of 25, at least 100), `level_ticks` (every 25 up to 200, then every 50), `time_ticks` and `time_ticks_between` (the finest step from a fixed ladder keeping at most eight marks), `format_axis_time`, and `summary`. The summary gives a sentence per block, includes watts when FTP is known and describes range bounds and zone names; for no blocks it says “Empty workout. Add a block to see its profile.” The chart exposes this text to screen readers.

## Focused tests

`crates/flywheel-core/tests/workout.rs` covers edit refusal and totals, JSON version and round-trip rules, range midpoint watts, step duration and cadence checks, and repeat duration. `legacy_conversion.rs` covers conversion, idempotence and export fidelity; `workout_edit_misses.rs` covers no-op edits; `block_shapes.rs` and `duration.rs` cover block and time helpers; `profile.rs` covers segments, intensity history, ticks and summaries. Ride tests cover open-ended execution, and export fidelity tests cover unsupported custom features. These core tests run without GTK; see [Test Strategy](../testing/test-strategy.md).
