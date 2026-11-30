---
type: "Reference"
title: "Ride Engine: State Machine, Readings and Power Trace"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-faf3c25a5bff4928437670b3
    resource: repo://crates/flywheel-core/src/power_trace.rs
  - id: openwiki-source-337d6024ab15d256d40addf8
    resource: repo://crates/flywheel-core/src/readings.rs
  - id: openwiki-source-7e5106018a08d240e49008cd
    resource: repo://crates/flywheel-core/src/reconnect.rs
  - id: openwiki-source-d650ee1a9f9bee02af98146b
    resource: repo://crates/flywheel-core/src/ride.rs
  - id: openwiki-source-383d86f1cad33a19bd06d4d9
    resource: repo://crates/flywheel-core/src/viewport.rs
  - id: openwiki-source-08eefb2fda53b8bbf6496e83
    resource: repo://crates/flywheel-core/tests/reconnect.rs
  - id: openwiki-source-76347e81e885ad752ccc23fb
    resource: repo://crates/flywheel-core/tests/ride_out_of_turn.rs
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---


# Ride Engine: State Machine, Readings and Power Trace

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/trainer/trainer-abstraction.md] link "/openwiki/trainer/trainer-abstraction.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/domain/workout-model.md] link "/openwiki/domain/workout-model.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/domain/ftp-and-tests.md] link "/openwiki/domain/ftp-and-tests.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Everything a ride decides lives in `flywheel-core` as plain values and pure functions. Nothing in it reads a clock or talks to a trainer. Time is pushed in as durations, and every call that changes the ride returns the `RideCommand`s the trainer must be sent. The app's `Session` in `ride.rs` owns the real clock and the trainer queue and maps each command to a `Trainer` call; see [Ride Screen](/openwiki/app/ride-screen.md) for that side and [Trainer Abstraction](/openwiki/trainer/trainer-abstraction.md) for the trait behind it. The blocks a ride is planned from are described in [Workout and Block Model](/openwiki/domain/workout-model.md), and the scoring of FTP tests that rides these plans is in [FTP and FTP Tests](/openwiki/domain/ftp-and-tests.md).

## From workout to plan

`plan(&Workout)` turns the blocks into a `Plan`: a list of `PlannedBlock`s, each holding its source `Block` and its `PlannedPart`s in ride order. An empty workout is the only planning failure (`PlanError::Empty`, "Nothing to ride: this workout has no blocks."). A part has a `PartTarget`:

- `Hold(percent)` for a steady block, each step of a stepped ramp, and each work, rest or pattern part;
- `Ramp { start, end }` for a ramp block, one part that moves in a straight line from its start percent to its end percent;
- `Free` for a free-ride block, which has no target at all.

<!-- openwiki: broken internal link [/openwiki/app/composer-and-library.md] link "/openwiki/app/composer-and-library.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Intervals blocks plan a work part then a rest part per repetition (a rest of 0 s is left out, and the last repetition still ends with its rest). Pattern blocks plan every part once per repetition. Both label each part with a `PartLabel` that prints as "Work 2 of 4", "Rest 2 of 4" or "Part 1 of 3, repetition 2 of 4". `Plan::total()` sums the blocks, and `Plan::needs_simulation()` is true when any part is `Free`, which is what the library and composer use to require a trainer with simulation mode (see [Workout Library and Composer](/openwiki/app/composer-and-library.md)).

## The `Ride` state machine

A `Ride` is a plan, an `Ftp`, a phase and a few counters. It is created with `Ride::new` for a normal ride or `Ride::test` for an FTP test, which is the same except that intensity changes and skipping are refused so the test is ridden as written. The phases the rider sees are `RideState`: `Ready`, `Countdown`, `Riding`, `Paused`, `Complete` and `Stopped`. Internally a running or paused ride keeps a stage, either the countdown with its elapsed time, or a block, part and time into that part.

| Call | What it does | Commands returned |
| --- | --- | --- |
| `start` | Begins the 5 s countdown. Only from `Ready`; a second call does nothing. | `Start` |
| `advance(by)` | Moves the clock through the countdown and every part it reaches. Does nothing unless the ride is running. | the first part's target when the countdown ends, a target at each part change, `Stop` at the end |
| `pause` | Freezes the clock. Only while running. | `Pause` |
| `resume` | Unfreezes. Only while paused. | `Resume`, and in a part the part's target again, because the trainer may have lost it |
| `stop` | Ends the ride. | `Stop` from running or paused; nothing from `Ready` (the ride goes to `Stopped` without telling the trainer) or after the end |
| `skip_block` | Jumps to the start of the next block, past the rest of an intervals or pattern block. | the next target while running; nothing while paused (the resume sends it); `Stop` and `Complete` when the last block is skipped |

Out-of-turn calls are inert by design: pausing a ride that has not started, resuming a running one, starting twice, or stopping an ended ride all return no commands and keep the ride's place (`tests/ride_out_of_turn.rs`).

### Time accounting

`advance` is the only thing that moves the clock, and it moves it only while the phase is running. So paused time and the countdown never count: `elapsed()` is the riding time so far, and `position()` is the ride's place on the workout's own axis (the time of the blocks and parts before it plus the time into the current one), which is zero during the countdown and after a stop, the plan's total once complete, and does not move while paused. A skip moves `position` to the start of the next block but adds nothing to `elapsed`, which is why the two differ. A single large `advance` crosses any number of part boundaries and emits their commands in order (`one_big_advance_emits_every_block_change_in_order`).

### What the trainer is told

`command` is the single place a part becomes a `RideCommand`: a `Free` part is `SetSimulationGrade(grade)` and any other part is `SetTargetWatts(w)`. The watts come from `resolve`, which is the only place the ride-wide intensity is applied, so what the trainer is sent and what the rider is shown cannot disagree:

- watts are `FTP × target% × intensity%` in integer arithmetic, rounded half up, and a ramp's target is interpolated linearly between its start and end over the part's duration;
- the percent shown is the plan's percent (rounded half up for a ramp), not scaled by intensity;
- a ramp part sends a new `SetTargetWatts` at **every whole second**, so a ramp reaches the trainer as a staircase of one-second targets, and a hold or free part sends once on entry.

### Intensity and grade

Intensity ("nudge") starts at 100% and moves in steps of 5 within 50 to 150. A nudge scales every target of the ride, past and future, but sends the active target again only while running; in the countdown or while paused it sends nothing and the next resume sends the new level. Intensity is refused in a free-ride part (there is no target to scale), after the ride is over, and always in an FTP test. `intensity_history` records each change with the position at which it was made, starting with the starting 100% at position zero; a change at the same position replaces the last entry, so positions are strictly increasing. The ride page uses this history to draw the profile "as sent": already-ridden parts keep what was sent and only the future follows a later nudge.

Grade applies only inside a free-ride part, from -10% to +20% in steps of 1. Every free ride starts at grade 0 (`enter` resets it), a change is sent as `SetSimulationGrade` only while running, and a paused change waits for the resume.

### Describing the ride

The state machine also answers what the rider reads: `countdown_secs_left` (rounded up), `block_index`, `time_left_in_block` and `time_left_in_workout` (the rest of the part plus every later part and block), `purpose`, `part_label`, `target_percent` and `target_watts` (none in a free ride), and `next_text`, the "Next: Steady 60% (120 W), 5:00" line, which says "Next: Finish" on the last block and shows a steady block's watts at the ride's current intensity.

## Live readings

`LiveReadings` is what the ride page asks for each tick, with every time a ride-clock time so it runs on a hand-moved clock in tests:

- **Power** is the mean of the samples in the last 3 s, rounded half up to whole watts (integer maths, no floats). A sample is dropped from memory once it is more than 3 s older than the newest, so the buffer is bounded however long the ride is. No sample in the window gives `None`.
- **Cadence and heart rate** are the latest values and go stale after 5 s. `heart_rate_reported` stays true once a heart rate has ever arrived, so the page can keep showing the field (as a dash) after it goes stale, and never shows it for a trainer that never reported one.

## Reconnect delay

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`retry_delay(retry)` gives the wait before reconnect attempt `retry`, counting from 0: 1 s, 2 s, 4 s and 8 s, then 10 s for every later attempt, however large the count. The ride page holds the failure count, calls this function for the next attempt time, and asks the trainer link to reconnect (see [Ride Screen](/openwiki/app/ride-screen.md)). The core only supplies the schedule.

## Power trace

`PowerTrace` is the rider's power over the ridden part of the workout, kept as **runs** of `TracePoint { position, watts }` so a gap is never drawn as a line.

- `sample(ride, readings, now)` records only while the ride is `Riding` and a power average exists. Any other sample ends the open run. A negative average is recorded as 0 W. The point's place is `ride.position()`, so the trace shares the profile's axis.
- A point joins the open run only if it is no more than `MAX_JOIN_GAP` (2 s) after the run's last point, otherwise it starts a new run. Within one whole second a point replaces the last, so a run holds about one point per second.
- `end_run` is called by the ride page at pause, resume and skip, because the position can move by less than the join gap across those and the trace must still break.

## Viewport and the Now marker

`Viewport` is the stretch of workout time the ride screen shows: 600 s wide, with the Now marker 150 s (a quarter) after its start, held inside the workout so it never starts before it or ends after it, and a workout of 600 s or less shows whole. `ViewControl` adds the rider's scrolling on top:

- the view follows the ride until `scroll_by` or `scroll_to` moves it, after which it is "away" at a held start (kept as a float so small trackpad steps add up, a NaN start counts as 0);
- a scroll that would leave a following view where it was does nothing and keeps following; a view already away stays away and each scroll restarts the wait;
- `tick(at)` returns the view to following once `RETURN_AFTER` (10 s) has passed since the last scroll, and `restart_wait` lets a held drag keep it away; `back_to_now` returns at once;
- times are passed in as ride-clock durations, which keep counting through a pause, so the return is not suspended by one;
- `Viewport::seconds_for_pixels` converts a pixel offset to seconds through the plot width, and answers 0 for a zero-width plot rather than dividing by zero.

## Tests

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`crates/flywheel-core/tests/ride.rs` (the largest, about 2,100 lines) pins command order for every block kind, ramps sent each second, half-up rounding of watts, intervals and pattern labelling, nudge and skip in each phase, free-ride grade, the next line and position. `ride_out_of_turn.rs` covers calls made in the wrong state, `reconnect.rs` the retry schedule up to `u32::MAX`, `readings.rs` and `power_trace.rs` the windows and runs, and `viewport.rs` the geometry, scrolling and return rule. All run without GTK. See [Test Strategy](/openwiki/testing/test-strategy.md).
