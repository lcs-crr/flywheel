---
type: domain
title: Workout Model and Validation
description: Workout blocks, custom steps and FTP-relative targets, their validation and conversion rules, and the drawable profile derived from them.
tags: [workout, block, limits, validation, profile, target-percent, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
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
  - id: openwiki-source-b6c85e8c18c457665d170ce0
    resource: repo://crates/flywheel-core/tests/legacy_conversion.rs
  - id: openwiki-source-c33c80c5664360d615d2339e
    resource: repo://crates/flywheel-core/tests/workout_edit_misses.rs
  - id: openwiki-source-c2688ad299a10d5ef511a644
    resource: repo://crates/flywheel-core/tests/workout.rs
  - id: openwiki-source-950467406b4239e6a221984f
    resource: repo://crates/flywheel/src/chart.rs
  - id: openwiki-source-d3f3a719942d74b60964d4c4
    resource: repo://crates/flywheel/src/composer.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---

# Workout Model and Validation

The workout model is shared vocabulary in `flywheel-core`, independent of GTK. The [composer and library](../app/composer-and-library.md) edit it, the [ride engine](ride-engine.md) plans it, and the [stores](../persistence/settings-and-workout-store.md) and [file converters](../persistence/workout-file-formats.md) persist or translate it. Built-in [FTP tests](ftp-and-tests.md) use the same workout model.

## Workouts and blocks

`Workout` contains a UUID, name, description and ordered `Vec<Block>`. Its UUID is also the stem of its file name. The name is trimmed by the constructors and rename method and must contain 1–100 characters; the description accepts any text. Total planned duration is the sum of the block durations. A workout contains no FTP: targets are stored relative to the rider's FTP, which is supplied when displaying watts or riding. An empty workout is valid, although the ride planner refuses to plan it.

```mermaid
erDiagram
    WORKOUT ||--o{ BLOCK : contains
    BLOCK ||--o{ WORKOUT_STEP : holds
    WORKOUT_STEP ||--|| STEP_TARGET : has
    STEP_TARGET o|--|| POWER_TARGET : may_contain
    BLOCK ||--o{ PATTERN_PART : contains
```

A workout contains ordered blocks; custom `Step` and `Repeat` blocks hold steps, while a legacy `Pattern` holds parts. Only a power step target contains a `PowerTarget`.

`Block` is a `Clone` enum tagged `kind` in JSON, with eight variants. The original six remain supported alongside the custom-step forms:

| Kind | Contents | Planned length |
| --- | --- | --- |
| `Step` | One `WorkoutStep` | Its planned duration |
| `Repeat` | Repetitions and 2–8 ordered custom steps | Repetitions × sum of step durations |
| `Steady` | Target percent, duration, optional purpose | Its duration |
| `Ramp` | Start and end percent, duration, optional purpose; ends may rise, fall or be equal | Its duration |
| `SteppedRamp` | Start and end percent, step count, duration per step | Steps × step duration |
| `Intervals` | Repetitions and work and rest target/duration | Repetitions × (work + rest), including the last rest |
| `Pattern` | Repetitions and 2–8 target/duration parts | Repetitions × sum of part durations |
| `FreeRide` | Duration, no target | Its duration |

Legacy `Purpose` (`WarmUp`, `Active`, `Recovery`, `CoolDown`) is an optional label on steady and ramp blocks; it does not change how they are ridden. Older files without a purpose still load, and an absent purpose is omitted on serialization. `PatternParts` stores its parts inline with consistent unused filler and serializes as an array; equality and debug output use only the actual parts. `Block` itself is no longer `Copy` because custom steps and repeats own strings and vectors.

### Custom steps and targets

A `WorkoutStep` has a name, notes, target, optional cadence target, planned duration and `open_ended` flag. Notes default to empty, cadence to none, and open-ended to false when absent in JSON. Its `StepTarget` is power, a continuous ramp, a stepped ramp, or free ride. A power target is either a single whole percent, a range, or a zone snapshot with a name and FTP-relative bounds. Zone bounds are stored in the workout, so later changes to configured zones or FTP do not rewrite the target.

Power bounds must each be 1–300% and the lower bound cannot exceed the upper; a zone name must not be blank. For a range or zone, the profile draws the midpoint rounded half up to a whole percent, while the ride retains the bounds. ERG midpoint watts are calculated from the **exact** midpoint of the bounds and then rounded half up, rather than converting an already-rounded midpoint percent. For example, 100–101% at 200 W gives 201 W. `target_watts(ftp, percent)` converts a single percent to watts, also rounding half up. `stepped_level(start, end, steps, index)` gives evenly spaced whole-percent levels, rounded half up, from the start to the end; an index past the last gives the end, and fewer than two steps gives the start.

Open-ended steps still contribute their planned duration to the workout and profile. During a ride they can continue past that duration until the rider advances; for a stepped ramp only the final stage is open-ended. See [Ride Engine](ride-engine.md) for execution and skip behavior.

## Limits and validation

`limits.rs` owns the shared limits and field-specific `LimitError` messages used by the composer.

| Limit | Value |
| --- | --- |
| Target and range bounds | 1–300% FTP |
| Legacy block duration | 1 second–6 hours (21,600 seconds) |
| Custom step planned duration | 5 seconds–6 hours |
| Workout total | At most 6 hours; zero is allowed for an empty workout |
| Repetitions | 1–99 |
| Stepped-ramp steps | 2–99 |
| Pattern parts or repeat steps | 2–8 |
| Workout name | 1–100 characters after trimming |

An interval work duration must be at least one second; rest may be zero. A custom stepped ramp's duration must divide evenly by its number of steps, and cadence must be absent or positive. Errors distinguish, for example, an invalid start, end, work or rest target, an invalid range, blank zone name, unequal stepped duration, invalid cadence, and block or workout totals that are too long.

Constructors and the `Block::check` used by `Workout::validate` enforce the same rules for constructed and deserialized blocks. Compound blocks check their fields and then their total length. Length arithmetic uses `u64` and saturating multiplication where needed; `duration_secs()` saturates at `u32::MAX` for oversized values rather than overflowing. `validate` checks the name, each block and the total. Because workout and step fields are public, callers can bypass constructors and edit methods: validate untrusted or directly modified values rather than assuming the type alone guarantees validity.

### Typed text

Core readers return a field-specific `LimitError`: `parse_target_percent`, `parse_repetitions` and `parse_steps` accept digits only after trimming. `parse_block_duration`, `parse_work_duration` and `parse_rest_duration` use `parse_mm_ss`, which requires exactly one colon and digits, permits minutes above 59, and requires seconds from 0 to 59. It rejects zero with a distinct `Zero` error, which the rest reader maps to 0. `format_mm_ss` writes at least two digits for minutes and seconds; `format_total` writes `m:ss` below an hour and `h:mm:ss` from an hour on.

## Editing and conversions

The `Workout` edit methods check proposed changes before writing, so a refused edit leaves the workout unchanged when starting from a valid workout. `add_block` checks both block and total; `duplicate_block` checks the new total. Move and delete ignore missing indices. Interval, stepped-ramp and pattern field edits reconstruct the block and check the total before replacing it. `update_custom_step` edits a clone, checks the resulting block and total, then replaces it; custom repeats can also change repetitions and add a copy of the last step or remove a step, within the 2–8 limit.

Legacy field setters generally check the supplied value even when the index is missing or the block is of another kind; a valid value on such a miss is a successful no-op. The composer relies on no-op misses when a row is removed while its field still has focus. Custom-step updates instead locate the requested step before applying and validating the change, so a missing step is also a no-op.

Legacy kind switches have specific length rules. `make_rising` turns a steady warm-up into a warm-up ramp ending 30 percentage points higher, capped at 300%; `make_steady` reverses it at the start target. `make_stepped` converts a purposeless ramp to four equal steps: it discards up to three remainder seconds, but a ramp shorter than four seconds becomes four seconds and is subject to the workout total check. `make_continuous` converts a stepped ramp to a ramp with the same total duration. Pattern parts are added by copying the last part and cannot go below two or above eight.

When the composer opens a workout it calls `convert_legacy_steps`; `Block::into_custom_steps` also converts individual legacy blocks. Steady, ramp, stepped ramp and free ride become custom steps; intervals and patterns become repeats when all resulting steps are valid. Purpose labels become step names. Unconvertible blocks remain unchanged, including steps or parts shorter than five seconds and intervals with zero rest, since a repeat needs two steps. Conversion is idempotent; the legacy conversion tests check that supported exports remain the same or remain refused.

## File shape and ordering

`to_json` writes pretty-printed JSON with a final newline and `{ version, id, name, description, blocks }`. The current format is version **2**; versions 1 and 2 are read. `from_json` reads the version first, reporting `NewerVersion` even if a future block shape cannot be parsed, or `UnsupportedVersion` for a version older than 1. It then deserializes and validates the workout; malformed and invalid contents are distinct errors. The store also reports unreadable files and a file-name/inner-id mismatch; see [Settings and Workout Persistence](../persistence/settings-and-workout-store.md).

`sort_workouts` sorts by lowercased name and then by UUID, giving equal names a deterministic order.

## Profile: what the chart draws

`profile(&Workout)` walks blocks in time order and produces `Segment`s with whole-second boundaries, a total and a peak percent. A segment's `Shape` is either `Level { start_percent, end_percent }` (equal ends make a flat level) or `Free`. Steady and ramp blocks produce one level; intervals expand to work and rest per repetition, omitting a zero rest; stepped ramps produce a level per stage; patterns repeat their parts; and free rides produce free bands. Custom steps use their planned duration and repeat blocks expand each step in order. Power ranges and zones draw at their rounded percent midpoint; the app, not core, turns the result into pixels.

`Profile::as_sent(history)` redraws the planned profile using intensity changes recorded by the ride. Changes are floored to whole seconds; consecutive changes in the same second use the later value. Each segment is split at cuts and scaled by the intensity for its stretch; a ramp's cut uses its exact interpolated base level before scaling and rounding half up. Free bands remain free, total duration is unchanged, and the peak is recomputed. Empty history leaves the profile unchanged. The [ride screen](../app/ride-screen.md) uses this representation for targets sent to the trainer.

Core also provides chart and accessibility helpers: `axis_max_percent` rounds the peak up to a multiple of 25 with a minimum of 100; `level_ticks` marks every 25 up to 200 and every 50 above it. `time_ticks` and `time_ticks_between` select the finest step from a fixed ladder that keeps at most eight marks; an empty-width interval has no marks. `summary` supplies a sentence per block, including watts when FTP is known, or “Empty workout. Add a block to see its profile.” for an empty workout.

## Focused tests

`crates/flywheel-core/tests/workout.rs` covers edit refusal and totals, versioned JSON, range midpoint watts, custom step duration, cadence and repeats. `workout_edit_misses.rs` checks missing-index and wrong-kind no-ops; `legacy_conversion.rs` checks conversion, idempotence and export fidelity. `profile.rs` covers segments, intensity history, axes and summaries, while `block_shapes.rs` and `duration.rs` cover block helpers and time parsing. These core tests run without GTK; see [Test Strategy](../testing/test-strategy.md).
