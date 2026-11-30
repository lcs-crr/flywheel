---
type: component
title: Ride Screen, Trainer Status and Screen Keeper
description: How the ride page drives a ride from a clock and a command queue, pauses and reconnects when the trainer is lost, runs FTP tests to a score dialog, shows the profile with a Now marker and power trace, and keeps the screen awake; plus the header trainer button and its dialog.
tags: [ride, trainer-status, reconnect, ftp-test, screen-keeper, relm4]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-7e5106018a08d240e49008cd
    resource: repo://crates/flywheel-core/src/reconnect.rs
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
  - id: openwiki-source-65075937ee2dfd3c7a64849f
    resource: repo://crates/flywheel/tests/ride_ui.rs
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# Ride Screen, Trainer Status and Screen Keeper

<!-- openwiki: broken internal link [/openwiki/domain/ride-engine.md] link "/openwiki/domain/ride-engine.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/trainer/trainer-abstraction.md] link "/openwiki/trainer/trainer-abstraction.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/app/application-shell.md] link "/openwiki/app/application-shell.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Four pieces of the `flywheel` crate carry a ride from "Ride pressed" to "ride over": `ride.rs` (the clock, the command queue and the session), `RideScreen` in `ride_screen.rs` (the page), `TrainerStatus` with its `TrainerDialog` (the header button and the link to the trainer), and `screen_keeper.rs` (idle inhibit). The rules of the ride itself, such as blocks, countdown, intensity and what a target is, live in `flywheel-core`; see [Ride Engine](/openwiki/domain/ride-engine.md). The Bluetooth side is behind the `Trainer` trait; see [Trainer Abstraction](/openwiki/trainer/trainer-abstraction.md). The [Workspace](/openwiki/app/application-shell.md) creates the page, pushes it on the navigation stack and routes its outputs.

## From clock to trainer: `ride.rs`

- **`RideClock`** is the only source of time the app gives a ride. Production uses `MonotonicClock` (counts from when it was made); tests pass a clock they move by hand, so a ride of minutes takes a fraction of a second.
- **`CommandQueue`** sends `RideCommand`s to the trainer one after another, in the order they were queued, on relm4's runtime. Each command is logged as it is sent. A command the trainer refuses is logged as a warning and the ride goes on. `flushed()` queues a marker and returns a receiver that resolves once every earlier command has been sent, which is how the page waits for the trainer to take its stop before leaving. `send_command` maps `Start` and `Resume` to the trainer's start, `SetTargetWatts` to a 16-bit power target (saturating at `u16::MAX`), `SetSimulationGrade` to simulation mode, and `Pause` and `Stop` to their trainer calls.
- **`Session`** ties a core `Ride` to a clock and a queue. The clock moves the ride only when the session syncs it: on the page's timer (`tick`), and first thing in `pause`, `resume`, `skip_block`, `nudge_up/down` and `grade_up/down`. So the time before a rider's change keeps the old block and intensity, and time that passes while paused is dropped because the resume syncs while the ride is paused. `stop` tells the trainer to stop once. `switch_trainer` replaces the queue with that of a reconnected trainer without starting it.
<!-- openwiki: broken internal link [/openwiki/app/composer-and-library.md] link "/openwiki/app/composer-and-library.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- **`blocked_reason`** (same file) gates the Ride buttons of the library and composer; see [Workout Library and Composer](/openwiki/app/composer-and-library.md).

## The ride page: `RideScreen`

`RideScreen` is a relm4 component created with `RideScreenInit`: the workout (its name titles the page, and an FTP test is scored from it), a planned `Ride` at the rider's FTP (`Ride::test` for FTP tests), the trainer, the clock, the screen keeper and an optional `FtpTest` kind. It builds a `Session`, starts it at once (the countdown begins) and starts a 100 ms GLib timer. A stack switches between the countdown, riding and complete pages.

### Tick loop

Every `Tick` runs, in this order: `sync` (advance the ride, and for an FTP test check its ending), the viewport's return-to-now check (skipped while a drag is held), a power-trace sample (after sync, at the same clock time the Power readout uses), the screen-keeper hold if none is held yet, and `reconnect_if_due`. After every message `refresh` repaints labels, buttons and the chart. The page therefore shows time at most one tick late.

Readings arrive separately: `forward_readings` subscribes to the trainer's reading stream and sends each reading to the page stamped with the ride clock's time at arrival. Labels read power (averaged), cadence and heart rate through `LiveReadings` at the current clock time, show a dash for a missing or stale value, and show heart rate only once the trainer has reported one. A reading for an FTP test also forces a `sync` and, if the ride is riding a scored block, a power sample into the test's log.

### Leaving, stopping and closing

A ride in progress (countdown, riding or paused) is never left silently. Back or Escape (`RequestLeave`) and the window close (`Close(done)`, a `oneshot` from the workspace) open a "Stop the ride?" `AlertDialog` whose default and close response is "Keep riding". Only the Stop response ends the ride: it ends the session, and either leaves (`RideOutput::Leave`) or, for a window close, resolves `done` after the queue is flushed so the trainer has taken its stop before the window closes. A second request while the dialog is open does nothing. The Stop button on the riding page ends the ride without asking. `shutdown` removes the timer, stops the readings task, drops the screen hold and stops the session, so dropping the page stops the ride.

### Intensity, skip and grade

Intensity -5%/+5%, Skip block, and (on free-ride blocks) Grade -1%/+1% go straight to the session. They are disabled at their limits, skip only while a block is being ridden, and all of intensity and skip are disabled in an FTP test with the tooltip "Not available during an FTP test". The grade buttons appear only while the ride has a grade.

## Trainer lost, reconnect and resume

When the page receives `TrainerLost(device)` while a ride is in progress, it pauses the ride and stores a `Lost` record (device, failure count, next attempt time, in-flight flag). `reconnect_if_due` runs each tick: if a device is known, no reconnect is in flight and the clock has reached `next_attempt`, it marks the attempt in flight and emits `RideOutput::Reconnect(device)`. The workspace and main window turn that into `TrainerStatusInput::Reconnect`.

- Delays come from `flywheel_core::retry_delay`: 1 s, 2 s, 4 s and 8 s, then 10 s for every later attempt, counted from the drop and from each failure.
- `ReconnectFailed` bumps the failure count, clears in-flight and schedules the next attempt. Nothing is shown for a failed retry; the page keeps saying "The trainer disconnected. Reconnecting…".
- `TrainerLost(None)` means the rider ended the link, so no reconnect is ever asked for and the page says "The trainer disconnected."
- `TrainerConnected(trainer)` swaps the session's queue to the new trainer, stops the old readings task and subscribes to the new one. The ride stays **paused**: the page says "Trainer reconnected. Press Resume to continue." and the rider's Resume sends the block target to the new trainer.
- Leaving or ending the ride clears `lost`, so no retry starts after the rider has left.

## FTP tests on the ride page

<!-- openwiki: broken internal link [/openwiki/domain/ftp-and-tests.md] link "/openwiki/domain/ftp-and-tests.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
When `RideScreenInit.test` is set the page keeps a `TestRun`: the test kind and workout, a `PowerLog` of the scored power, a `Shortfall` tracker and a `voided` flag. The scoring rules live in [FTP and FTP Tests](/openwiki/domain/ftp-and-tests.md); the page decides when to record and when to end.

- **Recording**: power samples enter the log only while the ride is `Riding` and in a block the test scores (`scores_block`); warm-up and free parts are not kept. Pause and resume both call `break_test_window`, so no scored minute spans a pause and no shortfall carries over one.
- **Endings** (`sync`): the ride reaching `Complete` finishes the test as completed. Only the ramp test ends on a shortfall (power average below target for too long): the session is stopped and the complete page shows "Power stayed below the target, so the test ended." The 20-minute and 8-minute tests ride their routine whatever the power.
- **Void**: a pause while the effort is on (`in_effort`) voids the test. A dialog offers Abort (leave with no score) or Restart; it shows once per ride. Restart emits `RideOutput::Restart(workout, kind)` after the trainer has taken its stop, and the workspace begins again on a fresh ride from the warm-up.
- **Result**: `finish` shows the complete page with the elapsed time, then either a score dialog or a "No FTP result" dialog that says what was missing (a full minute above the warm-up for the ramp test; the whole effort for the 20-minute test; both efforts for the 8-minute test). The score dialog names what was measured (best minute, effort average or better of two efforts), the percentage applied and the current FTP, and defaults to Keep. Only the Set response emits `RideOutput::FtpChosen`, which the main window saves like any FTP change; keeping the FTP or closing the dialog changes nothing.
- **Stop** during a test ends the ride and still scores what was ridden; leaving through the stop dialog sets `test = None`, so a test the rider walks out of is never scored.

## Profile with Now marker and power trace

<!-- openwiki: broken internal link [/openwiki/app/composer-and-library.md] link "/openwiki/app/composer-and-library.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The page builds the workout's base profile once and renders it through the shared `Chart` (see [Workout Library and Composer](/openwiki/app/composer-and-library.md)). `refresh_graph` shows the profile *as the trainer was sent its targets* (`as_sent` over the ride's intensity history), so parts already ridden keep what was sent and only the parts ahead follow a later intensity change, with the Now marker at the ride's position, the viewport from `ViewControl`, and the power trace from `PowerTrace`. To avoid redrawing every 100 ms it keeps a key of view, position, history length and last entry, run count and last trace point, and returns early when nothing changed.

The rider's scroll over the profile uses `ViewControl` in `flywheel-core`: the view follows the ride until the rider scrolls or drags it away, and returns to following `RETURN_AFTER` (10 s) after the last scroll. The return counts on the ride clock, which keeps running through a pause. Mouse wheel and Left/Right keys move the view 30 s per step, trackpad scrolling converts pixels to seconds by plot width, and a drag sets the view relative to where it began. A drag held still keeps the view away however long it is held, and its wait restarts at release. A "Back to now" button, shown only while the view is away, returns to following. A skip ends the power-trace run so the line does not join across the jump.

## Trainer status and dialog

<!-- openwiki: broken internal link [/openwiki/app/application-shell.md] link "/openwiki/app/application-shell.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`TrainerStatus` is the header-bar button and the owner of the scan, the connection and the readings. It outputs `Remember`, `Connected`, `Disconnected` (rider ended the link), `Lost` (the trainer dropped it, named so a ride can reconnect) and `ReconnectFailed`; see [Application Shell](/openwiki/app/application-shell.md) for the routing.

- **Generations**: `generation` counts links and `scan_generation` counts scans. Connect results, link-state changes, samples and scan hits carry the number they were started with and are ignored when stale, so a replaced link or a stopped scan can never change state. Every started task is held in `Tasks`, so dropping the status aborts them (a scan is dropped with its task).
- **Connect**: at launch it connects to the remembered trainer without asking (`remember` false). The rider's pick is accepted only while disconnected and is remembered on success. A ride-requested reconnect is accepted only while disconnected with no trainer, never asks the rider and reports failure as `ReconnectFailed` instead of an inline error.
- **Link**: `Link::new` subscribes to the trainer's readings and state as soon as it connects, so no reading is lost before forwarding starts. `ConnectionState::Disconnected` or `Dropped` on the current link ends it (`lose_link`) and emits `Lost`; the rider's Disconnect or Forget ends it (`drop_link`) and emits `Disconnected`; Forget also emits `Remember(None)`.
- **Scan**: runs only while the dialog is open and no trainer is connected or connecting, and lists each trainer once by ID.
- **Privacy**: `Link` and `ConnectedTrainer` print nothing of their trainer in `Debug` output, because a trainer ID is a Bluetooth address on real hardware; unit tests assert it.
- **Dialog**: `TrainerDialog` holds only the last `View` it was sent and passes choices back. It rebuilds the device rows only when the list of devices changed, because a view is sent on every reading and a rebuild can swallow a click in progress. `error_text` maps `BluetoothUnavailable`, `FeatureNotSupported(feature)` and `ControlHeldByAnotherApp` to actionable sentences, and any other error to a generic "could not connect" sentence.

## Screen keeper

`ScreenKeeper::keep_awake` returns a boxed `ScreenHold`; dropping the hold releases it. `IdleInhibit` asks the running `gtk::Application` for an `IDLE` inhibit ("A ride is in progress") and uninhibits on drop; GTK answering 0 (not granted) leaves nothing to release. The ride page takes the hold on its first tick and drops it at shutdown. The keeper is injected through `MainWindowInit`, so tests substitute a fake that counts holds.

## Tests

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`tests/ride_ui.rs` drives the real window under Broadway with a fake backend and a hand-moved clock: gating, countdown, targets in order, pause/resume, stop, close during a ride, and the 1/2/4/8/10-second retry schedule with reconnect and Resume. `tests/ride_graph_ui.rs` checks the profile, Now marker, scrolling, drag and power trace through text properties of the chart. `tests/trainer_ui.rs` covers the header button, dialog, scan, remembered trainer, forget and the error wording (written out in the test on purpose). `tests/ride_clock.rs` pins `MonotonicClock` near zero and never backwards. See [Test Strategy](/openwiki/testing/test-strategy.md).
