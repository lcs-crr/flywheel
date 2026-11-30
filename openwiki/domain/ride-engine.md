---
type: concept
title: Ride Engine
description: Workout planning and the pure ride state machine, including time, target, trainer command, and power trace invariants.
tags: [ride, workout, state-machine, trainer, power]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-67748ca4004ed7957fb9ec6e
    resource: repo://crates/flywheel-core/src/block.rs
  - id: openwiki-source-faf3c25a5bff4928437670b3
    resource: repo://crates/flywheel-core/src/power_trace.rs
  - id: openwiki-source-1cc311f56c8ffab993c1b070
    resource: repo://crates/flywheel-core/src/profile.rs
  - id: openwiki-source-337d6024ab15d256d40addf8
    resource: repo://crates/flywheel-core/src/readings.rs
  - id: openwiki-source-7e5106018a08d240e49008cd
    resource: repo://crates/flywheel-core/src/reconnect.rs
  - id: openwiki-source-d650ee1a9f9bee02af98146b
    resource: repo://crates/flywheel-core/src/ride.rs
  - id: openwiki-source-383d86f1cad33a19bd06d4d9
    resource: repo://crates/flywheel-core/src/viewport.rs
  - id: openwiki-source-a73b5d326c57ca7a9d7360c0
    resource: repo://crates/flywheel-core/src/workout.rs
  - id: openwiki-source-08eefb2fda53b8bbf6496e83
    resource: repo://crates/flywheel-core/tests/reconnect.rs
  - id: openwiki-source-76347e81e885ad752ccc23fb
    resource: repo://crates/flywheel-core/tests/ride_out_of_turn.rs
  - id: openwiki-source-73ec30728355e87e80d01946
    resource: repo://crates/flywheel-core/tests/ride.rs
  - id: openwiki-source-753d65ea4ae0effea3b86422
    resource: repo://crates/flywheel/src/ride_screen.rs
  - id: openwiki-source-db91a674a2eae93b0b85ac22
    resource: repo://crates/flywheel/src/ride.rs
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---


# Ride Engine: State Machine, Readings and Power Trace

Everything a ride decides lives in `flywheel-core` as plain values and pure functions. Nothing in it reads a clock or talks to a trainer. Time is pushed in as durations, and every call that changes the ride returns the `RideCommand`s the trainer must be sent. The app's `Session` in `ride.rs` owns the real clock and the trainer queue and maps each command to a `Trainer` call; see [Ride Screen](../app/ride-screen.md) for that side and [Trainer Abstraction](../trainer/trainer-abstraction.md) for the trait behind it. The blocks a ride is planned from are described in [Workout and Block Model](workout-model.md), and the scoring of FTP tests that rides these plans is in [FTP and FTP Tests](ftp-and-tests.md).

## From workout to plan

`plan(&Workout)` turns the blocks into a `Plan`: a list of `PlannedBlock`s, each holding its source `Block` and its `PlannedPart`s in ride order. An empty workout is the only returned planning error (`PlanError::Empty`, "Nothing to ride: this workout has no blocks."). Planning assumes valid blocks rather than calling workout validation itself; callers constructing or editing workouts must preserve the model's constraints. A part has a `PartTarget`:

- `Hold(percent)` for a steady block, each stage of a stepped ramp, and each work, rest or pattern part;
- `Range { lower, upper }` for a custom power step with distinct bounds;
- `Ramp { start, end }` for a continuous ramp, one part that moves in a straight line from its start percent to its end percent;
- `Free` for a free ride, which has no power target.

Custom `Step` blocks plan their step's power, ramp, stepped ramp or free-ride target. `Repeat` expands its child steps for each repetition, retaining a label for each logical step; a stepped-ramp step has several planned parts sharing that label. For an open-ended stepped ramp, only its last part is marked open-ended.

Intervals blocks plan a work part then a rest part per repetition (a rest of 0 s is left out, and the last repetition still ends with its rest). Pattern blocks plan every part once per repetition. Both label each part with a `PartLabel` that prints as "Work 2 of 4", "Rest 2 of 4" or "Part 1 of 3, repetition 2 of 4". `Plan::total()` sums the blocks, and `Plan::needs_simulation()` is true when any part is `Free`, which is what the library and composer use to require a trainer with simulation mode (see [Workout Library and Composer](../app/composer-and-library.md)).

## The `Ride` state machine

A `Ride` is a plan, an `Ftp`, a phase and a few counters. It is created with `Ride::new` for a normal ride or `Ride::test` for an FTP test, which is the same except that intensity changes and skipping are refused so the test is ridden as written. The phases the rider sees are `RideState`: `Ready`, `Countdown`, `Riding`, `Paused`, `Complete` and `Stopped`. Internally a running or paused ride keeps a stage, either the countdown with its elapsed time, or a block, part and time into that part.

```mermaid
stateDiagram-v2
    [*] --> Ready
    Ready --> Countdown: start
    Ready --> Stopped: stop
    Countdown --> Riding: countdown ends
    Countdown --> Paused: pause
    Riding --> Paused: pause
    Paused --> Countdown: resume countdown
    Paused --> Riding: resume part
    Riding --> Complete: plan ends or final advance
    Paused --> Complete: final skip or step advance
    Countdown --> Stopped: stop
    Riding --> Stopped: stop
    Paused --> Stopped: stop
```

The visible states and principal transitions of a ride; pause retains its countdown or riding stage.

| Call | What it does | Commands returned |
| --- | --- | --- |
| `start` | Begins the 5 s countdown. Only from `Ready`; a second call does nothing. | `Start` |
| `advance(by)` | Moves the clock through the countdown and parts until the plan ends or an open-ended part holds at its estimate. Does nothing unless the ride is running. | the first part's target when the countdown ends, targets at part changes and ramp events, `Stop` at the end |
| `pause` | Freezes the clock. Only while running. | `Pause` |
| `resume` | Unfreezes. Only while paused. | `Resume`, and in a part the part's target again, because the trainer may have lost it |
| `stop` | Ends the ride. | `Stop` from running or paused; nothing from `Ready` (the ride goes to `Stopped` without telling the trainer) or after the end |
| `skip_block` | Jumps to the start of the next block, past the rest of an intervals or pattern block. | the next target while running; nothing while paused (the resume sends it); `Stop` and `Complete` when the last block is skipped |
| `advance_step` | Leaves an open-ended custom step for the next logical step, even before its estimate. | the next target while running; nothing while paused until resume; `Stop` and `Complete` at the end |

Out-of-turn calls are inert by design: pausing a ride that has not started, resuming a running one, starting twice, or stopping an ended ride all return no commands and keep the ride's place (`tests/ride_out_of_turn.rs`).

### Time accounting

`advance` is the only thing that moves the clock, and it moves it only while the phase is running. Paused time and the countdown do not count toward `elapsed()` or `position()`: elapsed is riding time so far, while position is the place on the workout's planned axis (the time of earlier blocks and parts plus time into the current part). Position is zero during the countdown and after a stop, the plan's total once complete, and does not move while paused. A skip moves position to the start of the next block but adds nothing to elapsed. A single large `advance` crosses successive part boundaries and emits their commands in order, unless it reaches an open-ended part.

An open-ended part continues beyond its estimated duration until explicitly advanced: elapsed continues growing, but position is capped at the part's planned end, and planned time left in that part saturates at zero. A continuous ramp reaches and holds its endpoint without further per-second commands during overrun; a stepped ramp holds its final stage, and a free ride retains simulation mode. The fixed plan axis means overrun does not shift later blocks or make the graph move backwards.

`advance_step` is distinct from `skip_block`: in a repeat it moves to the next logical child step or repetition, skipping any remaining stages of the current stepped ramp rather than the whole repeat. It is allowed for an open-ended current step while running or paused, including before the estimate, but not in a locked FTP test. The ride screen chooses it instead of block skip for such a step and ends the current trace run.

### What the trainer is told

`command` is the single place a part becomes a `RideCommand`: a `Free` part is `SetSimulationGrade(grade)` and any other part is `SetTargetWatts(w)`. The watts come from `resolve`, the common calculation for commanded and displayed targets:

- watts are `FTP × target% × intensity%` in integer arithmetic, rounded half up; a ramp interpolates linearly over its duration, and a range uses its exact midpoint before watts are rounded;
- the percent shown is the plan's resolved percent (rounded half up), not scaled by intensity; the custom step itself retains its range;
- a ramp sends `SetTargetWatts` on entry, at each whole second and at its endpoint before entering the next part or stopping. During open-ended overrun it holds the endpoint without more timed commands. Hold, range and free parts send on entry; resume and rider adjustments can resend the active target or grade.

The app's `Session` synchronizes elapsed clock time before pause, resume and rider adjustments, then queues the returned commands in order. The queue maps `Start` and `Resume` to trainer start, clamps watts to `u16`, and logs a refused command without stopping the ride. Before launch, `blocked_reason` checks for a trainer, a plan, simulation support if needed, and FTP in that order.

### Intensity and grade

Intensity ("nudge") starts at 100% and moves in steps of 5 within 50 to 150. It scales resolved targets and resends the active target only while riding; a countdown change waits for the first part, and a paused change waits for resume. Intensity is refused in a free-ride part (there is no target to scale), after the ride is over, and always in an FTP test. `intensity_history` records each change with the position at which it was made, starting with the starting 100% at position zero; a change at the same position replaces the last entry, so positions are strictly increasing. The ride page uses this history to draw the profile "as sent": each change applies from its position, floored to a whole second, until the next change. Changes at the same capped overrun position cannot be distinguished on that axis.

Grade applies only inside a free-ride part, from -10% to +20% in steps of 1. Every free ride starts at grade 0 (`enter` resets it), a change is sent as `SetSimulationGrade` only while running, and a paused change waits for the resume.

### Describing the ride

The state machine also answers what the rider reads: `countdown_secs_left` (rounded up), `block_index`, `time_left_in_block` and `time_left_in_workout` (the rest of the part plus every later part and block), `purpose`, `part_label`, `target_percent` and `target_watts` (none in a free ride), and `next_text`, the "Next: Steady 60% (120 W), 5:00" line, which says "Next: Finish" on the last block and shows a steady block's watts at the ride's current intensity.

## Live readings

`LiveReadings` is what the ride page asks for each tick, with every time a ride-clock time so it runs on a hand-moved clock in tests:

- **Power** is the mean of the samples in the last 3 s, rounded half up to whole watts (integer maths, no floats). On a new sample, samples more than 3 s older are dropped; storage covers a time window rather than a fixed maximum sample count. No sample in the window gives `None`.
- **Cadence and heart rate** are the latest values and go stale after 5 s. `heart_rate_reported` stays true once a heart rate has ever arrived, so the page can keep showing the field (as a dash) after it goes stale, and never shows it for a trainer that never reported one.

## Reconnect delay

`retry_delay(retry)` gives the wait before reconnect attempt `retry`, counting from 0: 1 s, 2 s, 4 s and 8 s, then 10 s for every later attempt, however large the count. The ride page holds the failure count, calls this function for the next attempt time, and asks the trainer link to reconnect (see [Ride Screen](../app/ride-screen.md)). The core only supplies the schedule.

## Power trace

`PowerTrace` is the rider's power over the ridden part of the workout, kept as **runs** of `TracePoint { position, watts }` so a gap is never drawn as a line.

- `sample(ride, readings, now)` records only while the ride is `Riding` and a power average exists. Any other sample ends the open run. A negative average is recorded as 0 W. The point's place is `ride.position()`, so the trace shares the profile's axis.
- A point joins the open run only if its position is not behind the last point and is no more than `MAX_JOIN_GAP` (2 s) ahead; otherwise it starts a new run. Within one whole second a point replaces the last, so a run holds about one point per second of the plan axis.
- `end_run` is called by the ride page at pause, resume, block skip and step advance, because the position can move by less than the join gap across those and the trace must still break.
- During an open-ended overrun, position remains at the estimate, so successive samples replace the point there. The trace cannot show overrun as a line without a separate timeline.

## Viewport and the Now marker

`Viewport` is the stretch of workout time the ride screen shows: 600 s wide, with the Now marker 150 s (a quarter) after its start, held inside the workout so it never starts before it or ends after it, and a workout of 600 s or less shows whole. `ViewControl` adds the rider's scrolling on top:

- the view follows the ride until `scroll_by` or `scroll_to` moves it, after which it is "away" at a held start (kept as a float so small trackpad steps add up, a NaN start counts as 0);
- a scroll that would leave a following view where it was does nothing and keeps following; a view already away stays away and each scroll restarts the wait;
- `tick(at)` returns the view to following once `RETURN_AFTER` (10 s) has passed since the last scroll, and `restart_wait` lets a held drag keep it away; `back_to_now` returns at once;
- times are passed in as ride-clock durations, which keep counting through a pause, so the return is not suspended by one;
- `Viewport::seconds_for_pixels` converts a pixel offset to seconds through the plot width, and answers 0 for a zero-width plot rather than dividing by zero.

## Tests

`crates/flywheel-core/tests/ride.rs` pins command order, ramp events, range midpoint rounding, labels, nudge, skip, free-ride grade and position. Its open-ended tests cover overrun, capped position, logical-step advance within a repeat, early advance through a stepped ramp, paused advance and final completion. `power_trace.rs` tests sampling, gaps, pause and skip breaks and the two-second join boundary; the overrun limitation follows from its same-position replacement rule and the ride's capped position. `ride_out_of_turn.rs` covers calls made in the wrong state, `reconnect.rs` the retry schedule up to `u32::MAX`, `readings.rs` the windows, and `viewport.rs` the geometry, scrolling and return rule. All run without GTK. See [Test Strategy](../testing/test-strategy.md).
