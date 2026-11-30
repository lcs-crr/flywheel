---
type: component
title: Ride Screen, Trainer Status and Screen Keeper
description: How the ride page drives a ride from a clock and a command queue, pauses and reconnects when the trainer is lost, runs FTP tests to a score dialog, shows the profile with a Now marker and power trace, and keeps the screen awake; plus the header trainer button and its dialog.
tags: [ride, trainer-status, reconnect, ftp-test, screen-keeper, relm4]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-337d6024ab15d256d40addf8
    resource: repo://crates/flywheel-core/src/readings.rs
  - id: openwiki-source-7e5106018a08d240e49008cd
    resource: repo://crates/flywheel-core/src/reconnect.rs
  - id: openwiki-source-d650ee1a9f9bee02af98146b
    resource: repo://crates/flywheel-core/src/ride.rs
  - id: openwiki-source-383d86f1cad33a19bd06d4d9
    resource: repo://crates/flywheel-core/src/viewport.rs
  - id: openwiki-source-753d65ea4ae0effea3b86422
    resource: repo://crates/flywheel/src/ride_screen.rs
  - id: openwiki-source-db91a674a2eae93b0b85ac22
    resource: repo://crates/flywheel/src/ride.rs
  - id: openwiki-source-8e4eac9dcc8f32e09c5cf162
    resource: repo://crates/flywheel/src/screen_keeper.rs
  - id: openwiki-source-c5f763416a960afaa38ebf99
    resource: repo://crates/flywheel/src/trainer_dialog.rs
  - id: openwiki-source-5a62296dd847b5dad0723106
    resource: repo://crates/flywheel/src/trainer_status.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
  - id: openwiki-source-cc5f03ce02e38fe5ae288a91
    resource: repo://crates/flywheel/tests/ride_graph_ui.rs
  - id: openwiki-source-65075937ee2dfd3c7a64849f
    resource: repo://crates/flywheel/tests/ride_ui.rs
  - id: openwiki-source-a6f1a21f2e60c27186c69566
    resource: repo://crates/flywheel/tests/step_editor_ui.rs
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# Ride Screen, Trainer Status and Screen Keeper

Four pieces of the `flywheel` crate carry a ride from "Ride pressed" to "ride over": `ride.rs` (the clock, the command queue and the session), `RideScreen` in `ride_screen.rs` (the page), `TrainerStatus` with its `TrainerDialog` (the header button and the link to the trainer), and `screen_keeper.rs` (idle inhibit). The rules of the ride itself, such as blocks, countdown, intensity and what a target is, live in `flywheel-core`; see [Ride Engine](../domain/ride-engine.md). The Bluetooth side is behind the `Trainer` trait; see [Trainer Abstraction](../trainer/trainer-abstraction.md). The [Workspace](application-shell.md) creates the page, pushes it on the navigation stack and routes its outputs.

## From clock to trainer: `ride.rs`

- **`RideClock`** is the only source of time the app gives a ride. Production uses `MonotonicClock` (counts from when it was made); tests pass a clock they move by hand, so a ride of minutes takes a fraction of a second.
- **`CommandQueue`** sends `RideCommand`s to the trainer one after another, in the order they were queued, on relm4's runtime. Each command is logged as it is sent. A command the trainer refuses is logged as a warning and the ride goes on. `flushed()` queues a marker and returns a receiver that resolves once every earlier command has been sent, which lets the page wait for the stop call to finish before closing or restarting. This is ordering, not a guarantee that the trainer accepted the command. `send_command` maps `Start` and `Resume` to the trainer's start, `SetTargetWatts` to a 16-bit power target (saturating at `u16::MAX`), `SetSimulationGrade` to simulation mode, and `Pause` and `Stop` to their trainer calls.
- **`Session`** ties a core `Ride` to a clock and a queue. The clock moves the ride only when the session syncs it: on the page's timer (`tick`), and first thing in `pause`, `resume`, `skip_block`, `advance_step`, `nudge_up/down` and `grade_up/down`. So the time before a rider's change keeps the old block and intensity, and time that passes while paused is dropped because the resume syncs while the ride is paused. `stop` tells the trainer to stop once. `switch_trainer` replaces the queue with that of a reconnected trainer without starting it.
- **`blocked_reason`** (same file) gates the Ride buttons of the library and composer; see [Workout Library and Composer](composer-and-library.md).

## The ride page: `RideScreen`

`RideScreen` is a relm4 component created with `RideScreenInit`: the workout (its name titles the page, and an FTP test is scored from it), a planned `Ride` at the rider's FTP (`Ride::test` for FTP tests), the trainer, the clock, the screen keeper and an optional `FtpTest` kind. It builds a `Session`, starts it at once (the countdown begins) and starts a 100 ms GLib timer. A stack switches between the countdown, riding and complete pages.

```mermaid
sequenceDiagram
    participant Page as RideScreen
    participant Session
    participant Queue as CommandQueue
    participant Trainer
    participant Shell as Workspace and TrainerStatus
    Page->>Session: start and tick on timer
    Session->>Queue: enqueue ride commands
    Queue->>Trainer: send commands in order
    Trainer-->>Shell: connection lost
    Shell-->>Page: TrainerLost with device
    Page->>Session: pause
    Page->>Shell: reconnect when due
    alt reconnect failed
        Shell-->>Page: ReconnectFailed
        Note over Page: schedule next retry
    else reconnect succeeded
        Shell-->>Page: TrainerConnected
        Note over Page,Session: switch queue and stay paused
        Page->>Session: rider presses Resume
        Session->>Queue: start and restore target
    end
```
*Ride runtime and reconnect: the shell routes loss and retry events; a successful connection still requires rider Resume.*

### Tick loop

Every `Tick` runs, in this order: `sync` (advance the ride, and for an FTP test check its ending), the viewport's return-to-now check (skipped while a drag is held), a power-trace sample (after sync, at the same clock time the Power readout uses), the screen-keeper hold if none is held yet, and `reconnect_if_due`. After every message `refresh` repaints labels, buttons and the chart. The page therefore shows time at most one tick late.

Readings arrive separately: `forward_readings` subscribes to the trainer's reading stream and sends each reading to the page stamped with the ride clock's time at arrival. Labels read power (averaged), cadence and heart rate through `LiveReadings` at the current clock time, show a dash for a missing or stale value, and show heart rate only once the trainer has reported one. A reading for an FTP test also forces a `sync` and, if the ride is riding a scored block, a power sample into the test's log.

### Leaving, stopping and closing

A ride in progress (countdown, riding or paused) is never left silently. Back or Escape (`RequestLeave`) and the window close (`Close(done)`, a `oneshot` from the workspace) open a "Stop the ride?" `AlertDialog` whose default and close response is "Keep riding". Only the Stop response ends the ride: it ends the session, and either leaves (`RideOutput::Leave`) or, for a window close, resolves `done` after the queue is flushed, so the stop call has finished before the window closes even if it failed. A second request while the dialog is open does nothing. The Stop button on the riding page ends the ride without asking. `shutdown` removes the timer, stops the readings task, drops the screen hold and stops the session, so dropping the page stops the ride.

### Intensity, skip, advance and grade

Intensity -5%/+5%, Skip block, and (on free-ride blocks) Grade -1%/+1% go straight to the session. They are disabled at their limits, skip only while a block is being ridden or paused in a block, and all of intensity and skip are disabled in an FTP test with the tooltip "Not available during an FTP test". The grade buttons appear only while the ride has a grade.

For an open-ended custom step the same control is labeled **Advance step**, not Skip block. Its duration is an estimate: the step continues beyond it until the rider advances. Advance moves to the next planned step, including within a repeat, rather than skipping the whole block. While riding it sends the next target immediately; while paused it waits for Resume. Advancing the final step completes the ride and queues Stop. The control is available during the step, not only after the estimate; the elapsed time up to the press is synchronized first.

## Trainer lost, reconnect and resume

When the page receives `TrainerLost(device)` while a ride is in progress, it pauses the ride and stores a `Lost` record (device, failure count, next attempt time, in-flight flag). Resume is disabled while the trainer is lost. `reconnect_if_due` runs each tick: if a device is known, no reconnect is in flight and the clock has reached `next_attempt`, it marks the attempt in flight and emits `RideOutput::Reconnect(device)`. The workspace and main window turn that into `TrainerStatusInput::Reconnect`.

- Delays come from `flywheel_core::retry_delay`: 1 s, 2 s, 4 s and 8 s, then 10 s for every later attempt, counted from the drop and from each failure.
- `ReconnectFailed` bumps the failure count, clears in-flight and schedules the next attempt. Nothing is shown for a failed retry; the page keeps saying "The trainer disconnected. Reconnecting…".
- `TrainerLost(None)` means the rider ended the link, so no reconnect is ever asked for and the page says "The trainer disconnected."
- `TrainerConnected(trainer)` swaps the session's queue to the new trainer, stops the old readings task and subscribes to the new one. The ride stays **paused**: the page says "Trainer reconnected. Press Resume to continue." and the rider's Resume sends the block target to the new trainer.
- Leaving or ending the ride clears `lost`, so no retry starts after the rider has left.

## FTP tests on the ride page

When `RideScreenInit.test` is set the page keeps a `TestRun`: the test kind and workout, a `PowerLog` of the scored power, a `Shortfall` tracker and a `voided` flag. The scoring rules live in [FTP and FTP Tests](../domain/ftp-and-tests.md); the page decides when to record and when to end.

- **Recording**: power samples enter the log only while the ride is `Riding` and in a block the test scores (`scores_block`); warm-up and free parts are not kept. Pause and resume both call `break_test_window`, so no scored minute spans a pause and no shortfall carries over one.
- **Endings** (`sync`): the ride reaching `Complete` finishes the test as completed. Only the ramp test ends on a shortfall (power average below target for too long): the session is stopped and the complete page shows "Power stayed below the target, so the test ended." The 20-minute and 8-minute tests ride their routine whatever the power.
- **Void**: a pause while the effort is on (`in_effort`) voids the test. A dialog offers Abort (leave with no score) or Restart; it shows once per ride. Restart emits `RideOutput::Restart(workout, kind)` after the queued stop call finishes, and the workspace begins again on a fresh ride from the warm-up.
- **Result**: `finish` shows the complete page with the elapsed time, then either a score dialog or a "No FTP result" dialog that says what was missing (a full minute above the warm-up for the ramp test; the whole effort for the 20-minute test; both efforts for the 8-minute test). The score dialog names what was measured (best minute, effort average or better of two efforts), the percentage applied and the current FTP, and defaults to Keep. Only the Set response emits `RideOutput::FtpChosen`, which the main window saves like any FTP change; keeping the FTP or closing the dialog changes nothing.
- **Stop** during a test ends the ride and still scores what was ridden; leaving through the stop dialog sets `test = None`, so a test the rider walks out of is never scored.

## Profile with Now marker and power trace

The page builds the workout's base profile once and renders it through the shared `Chart` (see [Workout Library and Composer](composer-and-library.md)). `refresh_graph` shows the profile *as the trainer was sent its targets* (`as_sent` over the ride's intensity history), so parts already ridden keep what was sent and only the parts ahead follow a later intensity change, with the Now marker at the ride's position, the viewport from `ViewControl`, and the power trace from `PowerTrace`. To avoid redrawing every 100 ms it keeps a key of view, position, history length and last entry, run count and last trace point, and returns early when nothing changed.

The rider's scroll over the profile uses `ViewControl` in `flywheel-core`: the view follows the ride until the rider scrolls or drags it away, and returns to following `RETURN_AFTER` (10 s) after the last scroll. The return counts on the ride clock, which keeps running through a pause. Mouse wheel and Left/Right keys move the view 30 s per step, trackpad scrolling converts pixels to seconds by plot width, and a drag sets the view relative to where it began. A drag held still keeps the view away however long it is held, and its wait restarts at release. A "Back to now" button, shown only while the view is away, returns to following. A skip ends the power-trace run so the line does not join across the jump.

## Trainer status and dialog

`TrainerStatus` is the header-bar button and the owner of the scan, the connection and the readings. It outputs `Remember`, `Connected`, `Disconnected` (rider ended the link), `Lost` (the trainer dropped it, named so a ride can reconnect) and `ReconnectFailed`; see [Application Shell](application-shell.md) for the routing.

- **Generations**: `generation` counts links and `scan_generation` counts scans. Connect results, link-state changes, samples and scan hits carry the number they were started with and are ignored when stale, so a replaced link or a stopped scan can never change state. Every started task is held in `Tasks`, so dropping the status aborts them (a scan is dropped with its task).
- **Connect**: at launch it connects to the remembered trainer without asking (`remember` false). The rider's pick is accepted only while disconnected and is remembered on success. A ride-requested reconnect is accepted only while disconnected with no trainer, never asks the rider and reports failure as `ReconnectFailed` instead of an inline error.
- **Link**: `Link::new` subscribes to the trainer's readings and state as soon as it connects, so no reading is lost before forwarding starts. `ConnectionState::Disconnected` or `Dropped` on the current link ends it (`lose_link`) and emits `Lost`; the rider's Disconnect or Forget ends it (`drop_link`) and emits `Disconnected`; Forget also emits `Remember(None)`.
- **Scan**: runs only while the dialog is open and no trainer is connected or connecting, and lists each trainer once by ID.
- **Privacy**: `Link` and `ConnectedTrainer` print nothing of their trainer in `Debug` output, because a trainer ID is a Bluetooth address on real hardware; unit tests assert it.
- **Dialog**: `TrainerDialog` holds only the last `View` it was sent and passes choices back. It rebuilds the device rows only when the list of devices changed, because a view is sent on every reading and a rebuild can swallow a click in progress. `error_text` maps `BluetoothUnavailable`, `FeatureNotSupported(feature)` and `ControlHeldByAnotherApp` to actionable sentences, and any other error to a generic "could not connect" sentence.

## Screen keeper

`ScreenKeeper::keep_awake` returns a boxed `ScreenHold`; dropping the hold releases it. `IdleInhibit` asks the running `gtk::Application` for an `IDLE` inhibit ("A ride is in progress") and uninhibits on drop; GTK answering 0 (not granted) leaves nothing to release. The ride page takes the hold on its first tick and drops it at shutdown. The keeper is injected through `MainWindowInit`, so tests substitute a fake that counts holds.

## Tests

`tests/ride_ui.rs` drives the real window under Broadway with a fake backend and a hand-moved clock: gating, countdown, targets in order, pause/resume, stop, close during a ride, open-ended advance and the 1/2/4/8/10-second retry schedule. Its reconnect tests check that no command reaches the replacement before Resume, the nudged target and new readings follow it, and leaving stops retries. `tests/step_editor_ui.rs` exercises advance within a repeat after saving and reopening a workout. `tests/ride_graph_ui.rs` checks the profile, Now marker, scrolling, drag and power trace through text properties of the chart. `tests/trainer_ui.rs` covers the header button, dialog, scan, remembered trainer, forget and the error wording (written out in the test on purpose). `tests/ride_clock.rs` pins `MonotonicClock` near zero and never backwards. See [Test Strategy](../testing/test-strategy.md).
