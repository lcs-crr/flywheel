---
type: trainer
title: Trainer Abstraction, Fake and Replay Backends
description: The trainer backend snapshot and logical attachment contract, connected trainer capabilities and errors, and the fake and replay implementations used without Bluetooth hardware.
tags: [trainer, trainer-trait, trainer-backend, features, connection-state, fake-trainer, replay, recording, flywheel-trainer]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
sources:
  - id: openwiki-source-63b50a6123f4373d1a5f7a9b
    resource: repo://crates/flywheel-trainer/src/backend.rs
  - id: openwiki-source-532950c3dd45331a2dfc4c00
    resource: repo://crates/flywheel-trainer/src/bluez.rs
  - id: openwiki-source-4d1a27f20679d315a1a8d46c
    resource: repo://crates/flywheel-trainer/src/fake.rs
  - id: openwiki-source-3d8e7cfd504b42f29f448b49
    resource: repo://crates/flywheel-trainer/src/lib.rs
  - id: openwiki-source-0e6c92d2a266e8e9b3772976
    resource: repo://crates/flywheel-trainer/src/replay.rs
  - id: openwiki-source-4aaa1c8c46a0ce017d11f18a
    resource: repo://crates/flywheel-trainer/tests/fake_backend.rs
  - id: openwiki-source-fbac2784ddbda17d62548e02
    resource: repo://crates/flywheel-trainer/tests/replay.rs
  - id: openwiki-source-c092f5452b09d5bee543e387
    resource: repo://crates/flywheel-trainer/tests/trainer_defaults.rs
  - id: openwiki-source-d42c9620f4e0f98c98d25aa6
    resource: repo://crates/flywheel/examples/replay/main.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-db91a674a2eae93b0b85ac22
    resource: repo://crates/flywheel/src/ride.rs
  - id: openwiki-source-c5f763416a960afaa38ebf99
    resource: repo://crates/flywheel/src/trainer_dialog.rs
  - id: openwiki-source-5a62296dd847b5dad0723106
    resource: repo://crates/flywheel/src/trainer_status.rs
  - id: openwiki-source-c81c5a11486d0d583d05ba30
    resource: repo://crates/flywheel/tests/replay_sample.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---

# Trainer Abstraction, Fake and Replay Backends

Flywheel accesses trainers through two traits in `flywheel-trainer`: `TrainerBackend` lists system-connected trainers and attaches to one, while `Trainer` represents the logical session. The implementations are the real [FTMS BlueZ backend](ftms-bluez-backend.md), a scriptable **fake**, and a **replay** backend built on the fake. The app accepts a backend through `run_with`, so the same interface can run with fake or replay equipment ([Application Shell](../app/application-shell.md), [Workspace Architecture](../architecture/workspace-overview.md)).

## Listing and attaching: `TrainerBackend`

The system owns Bluetooth discovery and the physical connection. Connect the trainer in system Bluetooth settings first; Flywheel does not start discovery or establish or end that link.

- **`connected_trainers()`** returns a snapshot of system-connected trainers with resolved, exposed FTMS services. Each `SystemTrainer` has an opaque `TrainerId` and a rider-facing name. BlueZ skips devices that are disconnected, unresolved or lack FTMS; a failed snapshot is an error, not an empty list.
- **`connect(id)`** attaches logically to an already connected trainer, reads its features and requests control, returning an `Arc<dyn Trainer>` ready to ride. A link that disappeared before attachment can fail. Both real and fake backends finish with the shared `prepare` check below.

```mermaid
sequenceDiagram
    participant System as System Bluetooth
    participant Status as Trainer status
    participant Backend as Trainer backend
    participant Trainer as Logical trainer
    System->>Backend: Connected devices and FTMS services
    Status->>Backend: connected_trainers
    Backend-->>Status: Snapshot
    Status->>Backend: connect selected ID
    Backend->>Trainer: Open session and check required features
    Backend->>Trainer: Request control
    Backend-->>Status: Prepared trainer or error
    Status->>Trainer: Subscribe to readings and state
```

The status polls a system snapshot, then attaches and subscribes to the logical session.

`TrainerId` distinguishes a trainer across snapshots and launches. For BlueZ it is the device address, so its `Debug` output is `TrainerId(<redacted>)`; `SystemTrainer`'s `Debug` also leaves out the name. A test checks that neither ID nor name appears.

The trainer status polls `connected_trainers()` every 500 ms while a picker, ride, attachment or remembered-trainer decision needs a live list, and every two seconds otherwise. The picker can attach to a listed trainer; a remembered trainer is tried once per system connection, while a paused ride waits for the same trainer and retries a failed attachment after two seconds. A failed listing keeps the previous snapshot rather than declaring a loss; a successful listing without the current trainer or a reported link drop triggers loss handling. Generations and listing timestamps prevent stale session messages or snapshots from overriding newer state. See [Ride Screen](../app/ride-screen.md) for recovery. The app's `run()` builds `BluezBackend`; `run_with(RunOptions { .. })` accepts any backend.

### The check after connecting: `prepare`

`prepare` runs after a logical session is opened by either the BlueZ or fake backend. The required features are **power target setting** (ERG mode) and **power measurement**, checked in that order. If either is missing, the logical session is disconnected and attachment fails with `FeatureNotSupported(feature)` naming the first missing one. Otherwise `prepare` requests control: `ControlNotPermitted` becomes `ControlHeldByAnotherApp`, any other failure becomes `ConnectionFailed`, and the logical session is disconnected in both cases. Cleanup leaves the system Bluetooth link alone.

## A connected trainer: `Trainer`

| Method | Meaning |
| --- | --- |
| `features()` | What the trainer advertised when it connected |
| `connection_state()` | A `watch` receiver of the link state, published as it changes |
| `readings()` | A `broadcast` receiver of `Reading`s; a subscriber gets only readings sent after it subscribed |
| `request_control()` | Ask for control; control commands require it to be granted |
| `set_target_power(watts)` | Hold `watts` (ERG mode) |
| `set_simulation_params(params)` | Set the indoor-bike simulation |
| `set_simulation_grade(percent)` | Default method: simulation at that road grade with no wind and a typical road bike's resistance (rolling resistance 0.004, wind resistance 0.51 kg/m), so it needs simulation parameters |
| `start()`, `pause()`, `stop()` | Run commands; Resume is a `start` |
| `disconnect()` | End Flywheel's logical session and subscriptions without disconnecting system Bluetooth; a later attachment requests control again |

The trait is `Send + Sync`; its operations that perform I/O are async and return `TrainerError` on failure. The feature and receiver accessors are synchronous.

**Features.** `Features` has eight flags: average speed, cadence, total distance, resistance level, heart rate, power measurement, power target setting and simulation parameters, and `Feature` names each one. `supports(feature)` asks, `without(feature)` removes one, and `Display` gives the rider's words (for example "target power control" for power target setting), which are what "This trainer does not support …, which Flywheel needs." shows.

**Connection state.** `ConnectionState` is `Disconnected` (the default), `Connecting`, `Connected`, or `Dropped`. `Dropped` is the one the ride reacts to: the link was up and went down without the rider asking, as against `Disconnected`, which is what the rider's own disconnect leaves. The ride page pauses on a drop and reconnects ([Ride Screen](../app/ride-screen.md)).

**Readings and parameters.** A `Reading` has speed (km/h), cadence (rpm), power (watts, signed because the specification allows negative power) and heart rate (bpm), each an `Option` that is `None` when the trainer did not send it. `SimulationParams` holds wind speed, road grade, rolling resistance and wind resistance, and `SimulationParams::at_grade` fills in the typical-road-bike values.

**Errors.** `TrainerError` is the vocabulary shared by every backend, with a rider-readable message each:

| Error | Raised when |
| --- | --- |
| `Malformed { characteristic, len }` | a value from the trainer does not fit its FTMS byte layout |
| `FeatureNotSupported(feature)` | the request needs a capability the trainer did not advertise |
| `BluetoothUnavailable` | Bluetooth is off, or there is no adapter |
| `ControlHeldByAnotherApp` | another app holds control, so this one cannot take it |
| `ConnectionFailed` | the link could not be made or the trainer did not answer |
| `NotConnected` | a request needs a connected trainer and none is |
| `OpCodeNotSupported`, `InvalidParameter`, `OperationFailed`, `ControlNotPermitted` | the trainer's own rejection of a control request |

The trainer dialog gives three of these their own words (Bluetooth is off, a feature the trainer lacks, held by another app) and reports every other error as a failed connection. The ride sends its commands through one function that maps Start and Resume to `start`, a target to `set_target_power` (clamped to 16 bits), a grade to `set_simulation_grade`, and Pause and Stop to their calls. Immediately after `connect` returns, the app creates a link and subscribes to readings and connection state before status forwarding starts. Broadcast readings sent before subscription are not retained, and slow subscribers can lag. Neither the link nor the connected trainer shows in debug output.

## The fake: `FakeTrainer` and `FakeBackend`

The fake implements both traits with no Bluetooth. Tests use it for every ride and trainer-button test, and for the trainer seam test that drives it through the `Trainer` trait object with no window ([Test Strategy](../testing/test-strategy.md)).

**`FakeTrainer`** is built logically connected, with the features it was given and control **not** yet granted. For target, simulation and run requests it checks, in order: a connection (`NotConnected`), the required feature where applicable (`FeatureNotSupported`), and granted control (`ControlNotPermitted`). `request_control` also requires a connection and grants control unless the test called `refuse_control`. `disconnect` ends the logical session without requiring control. What a test can do to it:

- `inject_reading(reading)` sends a reading to every subscriber (buffer of 64); nobody listening is not an error;
- `drop_connection()` revokes control and publishes `Dropped`, and `disconnect()` revokes control and publishes `Disconnected`;
- `set_features`, `without_feature` and `refuse_control` change what it advertises or grants;
- `last_target_power`, `target_history`, `simulation_params`, `commands` and `sent` read back what it accepted. `commands` holds the run commands (`Command::{Start, Pause, Stop}`), and `sent` holds run commands, targets and grades in order as `Sent::Run`, `Sent::Target(watts)` or `Sent::Grade(percent)`. A grade set through `set_simulation_grade` is recorded in `sent`, while parameters set directly are kept as `simulation_params` only.

**`FakeBackend`** stores trainers added with an ID, name and features; each starts system-connected and appears in the next snapshot, sorted by ID. `set_system_connected(id, false)` removes it from snapshots and drops its active logical trainer; setting it true makes it available for a new attachment. Logical disconnect or failed preparation does not change the system connection. Tests can switch Bluetooth off (making snapshots and attachments fail with `BluetoothUnavailable`), make a trainer refuse control, or fail the next N attachment attempts with `ConnectionFailed`. `connect_attempts` counts attempts and `last_connected` exposes the latest constructed fake, even if preparation failed.

An attachment counts the attempt, checks Bluetooth, the failure counter, the ID and system-link state in that order, constructs a fake and runs `prepare`. An unknown or system-disconnected ID fails with `ConnectionFailed`. `tests/fake_backend.rs` covers snapshots, a ready trainer, both missing features, control refusal without ending the system link, system-link loss, Bluetooth off, unknown IDs and redaction. `tests/trainer_defaults.rs` covers the default grade request, feature helpers and short-packet decoder paths.

## The replay backend

`ReplayBackend` plays a recorded ride through a trainer so the whole interface can be previewed without sitting on the bike. It wraps a `FakeBackend` that offers a single trainer with a fixed ID and the name "Replay trainer", advertising every feature except total distance and resistance level. Once the app has connected, a task sends recorded readings independently of target powers and grades. It accepts those requests as the fake does, while run commands control whether playback is running. `connect` must run inside a Tokio runtime because it starts that task, and `ReplayBackend::new` panics on a speed that is not a positive finite number.

### The recording

A `Recording` is parsed from CSV text. Blank lines and `#` comment lines are skipped, then the first line must be exactly `seconds,power_w,cadence_rpm,speed_kmh,heart_rate_bpm`. Each row after it is one reading with five cells, and an **empty cell means the trainer sent no value** for that field. Power is rounded to a whole number within the signed 16-bit range, heart rate to a whole number within 0 to 255, and cadence and speed must not be negative. The time of a row must not go back, but may skip seconds, and a second with no row is a gap the interface will see as missing readings. Errors are specific: a missing header, an empty recording, or a row with its line number counted from 1 over the whole text. One play of a recording lasts until a second after its last reading.

### The playback and the task

`Playback` holds the position and whether it is running, and **holds no clock**: whoever drives it says how much time has passed, which is why it is testable without waiting. It follows the trainer's run commands. A start (which is also what a resume sends) runs it from where it is, a pause holds it there, and a stop holds it and rewinds it. `advance(by)` returns the readings that fell due, oldest first, each due once in the stretch that starts at its time, and the recording starts again when it ends, even for a stretch longer than a whole play. `until_next()` says how long until the next reading is due.

The `replay` task holds only a weak reference to the trainer and ends when the trainer is dropped or is no longer Connected. It wakes when the next reading is due, and at least every 20 ms to see new commands, and it advances by the time that really passed (multiplied by the speed factor) so that a late wake does not make the recording drift. While the trainer is not running it sends a reading of zero power, zero cadence and zero speed (and no heart rate) once a second, as a real trainer under a rider who has stopped pedalling does.

### The `replay` example

`cargo run --example replay -- [--replay RECORDING.csv] [--speed FACTOR]` in the app crate runs the **real app** on a `ReplayBackend`. Without `--replay` it plays an embedded synthetic ten-minute ride made around an FTP of 200 W, and `--speed` scales both the ride and the recording by a factor above 0 and at most 1000. The example needs the ride clock to run at the same factor, so it supplies a `ScaledClock` that multiplies the system clock, through the same `RideClock` seam that tests use with a manual clock ([Ride Engine](../domain/ride-engine.md)).

The preview is kept apart from the rider's own data. It uses its own settings and workouts folders named for the preview under the user's config and data folders, it seeds a settings file with an FTP of 200 W when there is none (so the first-launch prompt does not interrupt every preview) and otherwise leaves an existing file alone, and it uses the application ID with a `.Replay` suffix so that it starts its own window when the installed app is running and does not just activate that one. Unreadable arguments or recordings print a message and exit with a failure code. `crates/flywheel/tests/replay_sample.rs` keeps the sample recording valid, ten minutes long, with a gap of at least ten seconds, and hard enough (from below 140 W to above 220 W around the 200 W FTP) to show the whole chart ([Test Strategy](../testing/test-strategy.md)), and `crates/flywheel-trainer/tests/replay.rs` covers parsing and its errors, the playback rules above (a reading due once, a gap staying a gap, the restart at the end, pause and stop) and the backend replaying while the trainer runs and again after it reconnects.
