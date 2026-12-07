---
type: component
title: Ride Screen and Trainer Status
description: How the ride page advances a workout, queues trainer commands and displays readings, and how trainer status handles system links, reattachment and stopping.
tags: [ride, trainer-status, reconnect, ftp-test, screen-keeper, relm4]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
sources:
  - id: openwiki-source-196e1c20ce9273c2c52f9692
    resource: repo://crates/flywheel-core/src/ftp_test.rs
  - id: openwiki-source-383d86f1cad33a19bd06d4d9
    resource: repo://crates/flywheel-core/src/viewport.rs
  - id: openwiki-source-63b50a6123f4373d1a5f7a9b
    resource: repo://crates/flywheel-trainer/src/backend.rs
  - id: openwiki-source-532950c3dd45331a2dfc4c00
    resource: repo://crates/flywheel-trainer/src/bluez.rs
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
  - id: openwiki-source-65075937ee2dfd3c7a64849f
    resource: repo://crates/flywheel/tests/ride_ui.rs
  - id: openwiki-source-5c7243d9f99dd2e44df2c203
    resource: repo://crates/flywheel/tests/trainer_diagnostics.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---

# Ride Screen and Trainer Status

The [Workspace](application-shell.md) launches `RideScreen` from a library workout, the composer, or a built-in FTP test. The page owns a `Session`, the ride clock, live readings and the graph. `TrainerStatus` owns Flywheel's logical control session with the selected trainer and supplies it to the workspace. The ride rules are in [Ride Engine](../domain/ride-engine.md); the hardware boundary is the [Trainer Abstraction](../trainer/trainer-abstraction.md).

## Selection and start

`blocked_reason` checks for a trainer, a valid workout plan, simulation support for a free ride, and an FTP, in that order. The library and composer use the reason to gate Ride; the workspace checks again before launching. It plans at the current FTP, constructs `Ride::new` or `Ride::test`, pushes the page and reports the ride active. The page starts its session and countdown immediately. See [Workout Library and Composer](composer-and-library.md).

```mermaid
sequenceDiagram
    participant Rider
    participant Workspace
    participant Page as RideScreen
    participant Session
    participant Queue as CommandQueue
    participant Trainer
    Rider->>Workspace: Select workout and press Ride
    Workspace->>Workspace: Check trainer, plan, features and FTP
    Workspace->>Page: Launch planned ride
    Page->>Session: Start countdown
    Page->>Session: Tick or rider action
    Session->>Session: Sync elapsed clock time
    Session->>Queue: Enqueue ride commands
    Queue->>Trainer: Send commands in order
    Trainer-->>Page: Reading stream
    Rider->>Page: Stop or confirm leave
    Page->>Session: Stop and flush queue
    Page-->>Workspace: Ride ended or leave
```

The page drives the core ride and queues commands; readings arrive independently of the timer.

## Clock, commands and readings

`RideClock` is injected: production uses `MonotonicClock`, while tests move a clock by hand. `Session::start` records the current time. A tick advances the core `Ride` by the elapsed duration; pause, resume, skip, open-ended step advance, intensity and grade changes first sync time. Thus time before a change keeps the old block and intensity, and time spent paused is discarded by the resume sync.

`CommandQueue` sends `RideCommand`s sequentially on the relm4 runtime. It logs each attempt, warns on a refusal and continues. Start and Resume call trainer start, target watts saturate to `u16`, grade uses simulation mode, and Pause and Stop call their trainer methods. A `flushed()` marker resolves after earlier calls have returned; it is an ordering barrier, not a guarantee that a refused command succeeded. Replacing the queue after a lost link does not itself start the new trainer.

The page's 100 ms GLib `Tick` syncs the ride, checks the viewport's return to now unless a drag is held, samples the power trace, and takes a screen hold if needed. Every message ends in a refresh. A separate readings task stamps arrivals with the ride clock. `LiveReadings` supplies averaged power, cadence and heart rate; missing or stale values show a dash, and heart rate appears only after it has been reported. During an FTP test a reading also triggers a sync and may add a scored power sample.

Intensity ±5%, skip, open-ended step advance and free-ride grade ±1% go through the session. Controls respect the ride's limits; intensity and skip are locked during an FTP test. Skipping or advancing ends the current power-trace run, as do pause and resume.

## Lost trainer and reattachment

Flywheel does **not** establish the Bluetooth connection: the rider connects the trainer in system Bluetooth settings. The backend lists already system-connected trainers with resolved FTMS services and attaches to one to request control. Likewise, “Stop using trainer” ends Flywheel's logical session rather than the system Bluetooth link. See [FTMS and BlueZ Backend](../trainer/ftms-bluez-backend.md).

```mermaid
flowchart TD
    A["System Bluetooth link and FTMS services available"] --> B["TrainerStatus attaches and requests control"]
    B --> C["Workspace starts ride"]
    C --> D["Link lost or current trainer disappears from listing"]
    D --> E["Status records lost trainer ID and reports loss"]
    E --> F["Ride pauses and disables Resume"]
    F --> G["Rider restores same system Bluetooth link"]
    G --> H["Status reattaches when trainer is available"]
    H --> I["Page switches command queue and readings"]
    I --> J["Rider presses Resume"]
    F --> K["Stop or leave ride"]
    K --> L["End ride recovery wait"]
```

During an active ride, recovery waits for the **same** system-connected trainer, then reacquires logical control; it does not resume the ride on its own.

A `Disconnected` or `Dropped` state, or a successful system list that no longer contains the current trainer, makes `TrainerStatus` end its logical link and output `Lost`. The workspace clears its trainer and forwards `TrainerLost` to the ride. An in-progress ride syncs and pauses, shows “The trainer disconnected. Reconnect in Bluetooth Settings.” and disables Resume. A different trainer becoming available does not replace the lost one.

`TrainerStatus`, not the page's ride-clock tick, watches for the lost ID. It polls the system list every 500 ms when the list is relevant and every 2 seconds while idle; this is a list operation, not Bluetooth discovery. Once the same trainer returns, it attempts to attach. A failed ride reattachment is logged and retried no sooner than 2 seconds later while that trainer remains available; it is also exposed as a dialog error. The status does not attempt an attachment while the system link is absent. When the ride ends, its recovery wait is cleared and an in-flight recovery attachment is cancelled; normal remembered-trainer selection then applies.

On `TrainerConnected`, the page switches to a new command queue, stops its old readings task and subscribes to the new trainer. It stays paused and says “Trainer reconnected. Press Resume to continue.” Resume then sends the appropriate start and target commands. The status prevents selection and “Stop using” or “Forget” while a ride is active; outside a ride, an explicit stop suppresses automatic remembered selection for the rest of the launch until the rider picks a trainer again.

## Leaving, stopping and closing

Back, Escape and window close during countdown, riding or pause open “Stop the ride?” with Keep riding as the default and close response. Only the Stop response ends the ride; duplicate requests while the dialog is open do not open another. The riding page's Stop button ends a ride without asking. Leaving and window close wait for the queue's stop barrier; `Ended` is also reported after that barrier so the workspace can release the ride-active restriction. Shutdown removes the timer, stops the readings task, drops the screen hold and stops the session. A failed trainer command is logged, not retried by this barrier.

## FTP tests on the ride page

The shipped `FtpTest` protocol is the ramp test; scoring rules are described in [FTP and FTP Tests](../domain/ftp-and-tests.md). The page keeps its `PowerLog` and `Shortfall`, records power only while riding a scored block after warm-up, and finishes on completion or sustained shortfall. Missing power counts as zero for the shortfall check. Pause and resume break the power-log window and reset shortfall, so neither spans a pause; the current page does not void or restart the test on pause.

Stopping a test with the page's Stop button scores what was ridden. Finishing shows elapsed time and either a score dialog or “No FTP result”. The score dialog defaults to keeping the current FTP; only Set emits `FtpChosen` for the main window to save. Leaving via the confirmation dialog discards the test without scoring.

## Profile and screen hold

The page builds a base profile once and renders it with the shared `Chart`. `as_sent` applies the ride's intensity history so ridden sections retain their sent targets and later sections reflect changes. A Now marker and sampled power trace overlay the profile. A key of viewport, position, history and trace state avoids unnecessary redraws.

`ViewControl` follows the ride until the rider scrolls or drags away, then returns after 10 seconds on the ride clock, including during a pause. A held drag prevents return and release or cancellation restarts the wait. Wheel notches and Left/Right keys move 30 seconds; trackpad movement is converted from pixels. Home or the visible “Back to now” button returns to following.

`ScreenKeeper::keep_awake` provides a hold on the first tick; shutdown drops it. The injected production `IdleInhibit` requests GTK idle inhibition and releases it on drop, doing nothing if the desktop did not grant it. Tests inject a counting fake.

## Trainer status and dialog

`TrainerStatus` polls `TrainerBackend::connected_trainers` even with the dialog closed so a remembered trainer or paused ride can wait for its system link. A remembered trainer is tried once per system connection when no manual choice is required. A rider pick must be currently available, disconnected and outside an active ride; a successful pick becomes remembered, and successful attachments update history. The dialog shows unavailable history as disabled rows and tells the rider to connect in Bluetooth Settings.

Connect results, link state and readings carry a link generation and stale messages are ignored. List requests instead carry start times: a result started before attachment or loss cannot overwrite newer link state. A failed listing retains the last snapshot rather than declaring a trainer lost. Owned tasks are aborted when status is dropped. `Link` subscribes to readings and state immediately on attachment; `Link` and `ConnectedTrainer` redact trainer details from debug output because real trainer IDs are Bluetooth addresses.

The dialog holds the last view sent by status and forwards choices. It rebuilds device rows only when available or unavailable choices change, avoiding a reading update swallowing a click. Bluetooth unavailable, unsupported features and control held by another app have actionable errors; other errors use a generic connection message. Forget also removes the selected trainer from history and clears the remembered trainer.

## Focused tests

- `tests/ride_ui.rs` drives the real window under Broadway with a fake backend and hand-moved ride clock: gating, countdown, ordered targets, pause, stop and close. It checks that a missing system link and a different trainer do not trigger ride reattachment, and that stopping clears the wait.
- `tests/trainer_diagnostics.rs` exercises a lost link, a failed and successful reattachment, and rider Resume; the retry interval uses real time rather than the hand-moved ride clock.
- `tests/trainer_ui.rs` covers system availability, remembered trainers, logical stop and forget, and error wording. `tests/ftp_test_ui.rs` covers ramp scoring, shortfall, pause and leaving without a score. `tests/ride_graph_ui.rs` covers the profile, viewport and trace. See [Test Strategy](../testing/test-strategy.md).
