---
type: concept
title: Ride Planning and State Machine
description: How workouts become ride plans and how the pure ride state machine accounts for time, resolves targets, and generates trainer commands.
tags: [ride, workout, state-machine, trainer, power]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
sources:
  - id: openwiki-source-faf3c25a5bff4928437670b3
    resource: repo://crates/flywheel-core/src/power_trace.rs
  - id: openwiki-source-337d6024ab15d256d40addf8
    resource: repo://crates/flywheel-core/src/readings.rs
  - id: openwiki-source-d650ee1a9f9bee02af98146b
    resource: repo://crates/flywheel-core/src/ride.rs
  - id: openwiki-source-383d86f1cad33a19bd06d4d9
    resource: repo://crates/flywheel-core/src/viewport.rs
  - id: openwiki-source-76347e81e885ad752ccc23fb
    resource: repo://crates/flywheel-core/tests/ride_out_of_turn.rs
  - id: openwiki-source-73ec30728355e87e80d01946
    resource: repo://crates/flywheel-core/tests/ride.rs
  - id: openwiki-source-753d65ea4ae0effea3b86422
    resource: repo://crates/flywheel/src/ride_screen.rs
  - id: openwiki-source-db91a674a2eae93b0b85ac22
    resource: repo://crates/flywheel/src/ride.rs
  - id: openwiki-source-5a62296dd847b5dad0723106
    resource: repo://crates/flywheel/src/trainer_status.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---

# Ride Planning and State Machine

The ride logic in `flywheel-core` uses plain values and supplied durations; it neither reads a clock nor talks to a trainer. State-changing calls return the `RideCommand`s caused by the change. The app's `Session` owns the clock and command queue. See [Ride Screen](../app/ride-screen.md) and [Trainer Abstraction](../trainer/trainer-abstraction.md) for that boundary, [Workout and Block Model](workout-model.md) for the source blocks, and [FTP and FTP Tests](ftp-and-tests.md) for test scoring.

## From workout to plan

`plan(&Workout)` turns the blocks into a `Plan`: a list of `PlannedBlock`s, each retaining its source `Block` and its `PlannedPart`s in ride order. An empty workout is the only reported planning failure (`PlanError::Empty`, “Nothing to ride: this workout has no blocks.”). The workout model's constructors and validation enforce block and step constraints; planning is not a substitute for that validation.

A part has a duration, an optional repetition label, an open-ended flag and a `PartTarget`:

- `Hold(percent)` for a steady block, each step of a stepped ramp, and each work, rest or pattern part.
- `Range { lower, upper }` for a custom power range or zone with distinct bounds; equal bounds become a hold.
- `Ramp { start, end }` for a continuous ramp, interpolated over its duration.
- `Free` for a free ride, which has no power target and uses simulation mode.

Intervals plan work then rest for each repetition, including the last; a 0 s rest is omitted. Patterns plan every part per repetition. Custom `Step` blocks plan their step's target, while `Repeat` expands each child step for each repetition. A custom stepped ramp becomes multiple hold parts, with only the last part open-ended when its logical step is open-ended. Labels identify work, rest or the child part and repetition, for example “Work 2 of 4” and “Part 1 of 3, repetition 2 of 4”. `Plan::total()` sums planned durations, and `needs_simulation()` detects any free part. The [library and composer](../app/composer-and-library.md) use the app's readiness check to gate rides.

## The `Ride` state machine

`Ride::new(plan, ftp)` creates a normal ride; `Ride::test` locks intensity changes and skipping so an FTP test is ridden as written. Public `RideState` distinguishes `Ready`, `Countdown`, `Riding`, `Paused`, `Complete` and `Stopped`. Internally, running and paused phases retain either the countdown or the current block, part and time into that part.

```mermaid
stateDiagram-v2
    [*] --> Ready
    Ready --> Countdown: start
    Ready --> Stopped: stop
    Countdown --> Riding: advance through countdown
    Countdown --> Paused: pause
    Riding --> Paused: pause
    Paused --> Countdown: resume countdown
    Paused --> Riding: resume part
    Riding --> Complete: finish or skip final block
    Paused --> Complete: skip final block
    Countdown --> Stopped: stop
    Riding --> Stopped: stop
    Paused --> Stopped: stop
```

The diagram shows public states; resume returns to whichever stage was paused. Advancing the final open-ended step also completes the ride.

| Call | Effect | Commands returned |
| --- | --- | --- |
| `start` | From `Ready`, begin the 5 s countdown. | `Start` |
| `advance(by)` | While running, move through the countdown and timed parts, stopping at an open-ended part until explicitly advanced. | First and subsequent part targets, ramp updates, and `Stop` on completion. |
| `pause` / `resume` | Freeze / restore the current stage. | `Pause` / `Resume`; resuming a part also resends its target because the trainer may have lost it. |
| `stop` | End the ride. | `Stop` from running or paused; none from `Ready`, which still becomes `Stopped`, or after the end. |
| `skip_block` | Jump past the rest of the current block, when running or paused and not locked. | The next target while running; none while paused; `Stop` and `Complete` when skipping the last block. |
| `advance_step` | Leave an open-ended custom step for the next logical step, including within a repeat; skip remaining stages of the same stepped ramp. | The next target while running, deferred until resume while paused, or `Stop` on the last step. |

Out-of-turn calls are inert: for example, pausing before start, resuming a running ride, starting twice, or stopping an ended ride returns no commands and keeps the ride's place. Both forms of skipping are refused in locked tests. The screen chooses `advance_step` for an open-ended current step and `skip_block` otherwise.

### Time accounting

Only `advance` moves ride time, and only while running. Countdown and paused time do not count in `elapsed()`. `position()` is the plan-axis time of preceding blocks and parts plus the current part's time: zero during the countdown and after a stop, and the plan total after completion. A skip moves position without adding elapsed time. One large advance crosses timed part boundaries and emits commands in order, with one `Stop` when the plan completes.

An open-ended part continues beyond its estimated duration until `advance_step`, while elapsed time keeps growing. Position is capped at the part's planned end and remaining planned time saturates at zero; an open-ended ramp holds its endpoint. Advancing early is also allowed and jumps to the next logical step. These rules keep the workout graph on its planned axis rather than drawing the overrun as additional plan time.

### Targets and trainer commands

`command` maps a `Free` part to `SetSimulationGrade(grade)` and other parts to `SetTargetWatts(watts)`. `resolve` supplies the target shown and sent, applying ride-wide intensity in one place:

- Watts use FTP, target percent and intensity in integer arithmetic, rounded half up. A ramp is interpolated linearly at the current duration, capped at its endpoint.
- A range uses its exact fractional midpoint before rounding watts; the displayed percent is rounded half up and is not scaled by intensity.
- A ramp sends a target at each whole second into the part and at its endpoint, before entering the next part. Hold, range and free parts send on entry; resume or rider adjustments can resend them. Once an open-ended ramp reaches its endpoint it holds without further periodic commands.

### Intensity and grade

Intensity (“nudge”) starts at 100% and moves in steps of 5 within 50 to 150. It scales ride targets and resends the active target only while running in a part; a change in the countdown or while paused sends nothing. Intensity is refused in a free part, after the ride is over, and throughout an FTP test. `intensity_history` records changes at plan positions, starting with 100% at zero; a change at the same position replaces the last entry, so positions are strictly increasing. The ride page uses this history for the profile as sent.

Grade applies only inside a free part, from -10% to +20% in steps of 1. Each free ride starts at grade 0. A change sends `SetSimulationGrade` only while running; a paused change waits for resume.

### Describing the ride

The state machine supplies `countdown_secs_left` rounded up, `block_index`, time left in the block and workout, `purpose`, `part_label`, `target_percent`, `target_watts`, and `next_text`. The latter describes the next block, or says “Next: Finish” on the last block; a steady next block's watts reflect current intensity. Power targets are absent in a free ride.

## App and trainer boundary

`Session::start` anchors the supplied `RideClock`; `tick` passes the saturating difference from the last clock reading to `advance` and queues its commands. Pause, resume, skip, step advance, nudge and grade changes first sync the ride, so time before the action belongs to the old state and paused time is discarded. The monotonic app clock and hand-moved test clock implement the same trait.

`CommandQueue` sends commands sequentially on the app runtime. Start and Resume both call trainer `start`, target watts are clamped to `u16`, and grade, pause and stop map to their trainer methods. A refused command is logged and the ride continues; a flush marker signals that earlier commands have been processed, not that all succeeded. Before a ride, `blocked_reason` checks for a trainer, a nonempty plan, simulation support if needed, and FTP, in that order.

On link loss the ride screen pauses the session. Trainer status tracks the lost trainer and, when it is again available during the ride, attempts to attach it; after a failed attach it waits 2 seconds before trying again. On connection the screen switches queues and reading subscriptions but does not automatically start the replacement trainer: the rider must resume. These are app-boundary responsibilities, not a core reconnect module. See [Ride Screen](../app/ride-screen.md).

## Live readings

`LiveReadings` uses supplied ride-clock times. Power is the mean of samples no more than 3 s old, rounded half up to whole watts; older samples are discarded on recording, and no sample in the window gives `None`. Cadence and heart rate are the latest readings and go stale after 5 s. `heart_rate_reported` stays true once a heart rate has arrived, so the page can show a dash after it goes stale and omit the field for a trainer that never reported one.

## Power trace

`PowerTrace` stores runs of `TracePoint { position, watts }` on the workout axis, so a gap is not drawn as a line. It samples only while the ride is `Riding` and a power average exists; any other sample ends the open run, and a negative average is recorded as 0 W. A point joins an open run only within `MAX_JOIN_GAP` (2 s) of its last position; within one whole second it replaces the last point. The screen ends the run at pause, resume and skip or step advance. During an open-ended overrun, samples remain at the capped plan position and the latest replaces the previous point there.

## Viewport and the Now marker

`Viewport` is 600 s wide, with the Now marker 150 s after its start when following, held inside the workout; a workout of 600 s or less shows whole. `ViewControl` layers scrolling over it:

- The view follows until `scroll_by` or `scroll_to` moves it away; its held start is a float so small steps add up, and NaN is treated as zero.
- A scroll that leaves a following view where it was keeps following. An away view stays away and every scroll restarts the wait.
- `tick(at)` returns to following after 10 s since the last scroll; `restart_wait` keeps a held drag away and `back_to_now` returns immediately. The supplied clock continues through a pause.
- `Viewport::seconds_for_pixels` returns zero for a zero-width plot rather than dividing by zero.

## Focused tests

[`crates/flywheel-core/tests/ride.rs`](../../crates/flywheel-core/tests/ride.rs) covers plan expansion, command order, ramps, rounding, ranges, open-ended steps, nudges, skips and positions. [`ride_out_of_turn.rs`](../../crates/flywheel-core/tests/ride_out_of_turn.rs) checks invalid transition calls. Core tests for readings, power trace and viewport exercise their windows and runs without GTK. App ride tests cover the session and trainer-facing behavior; see [Test Strategy](../testing/test-strategy.md).
