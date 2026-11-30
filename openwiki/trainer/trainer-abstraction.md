---
type: trainer
title: Trainer Abstraction, Fake and Replay Backends
description: The flywheel-trainer public seam — the TrainerBackend scan and connect trait, the Trainer trait, advertised Features and the required-feature check, connection state, readings, simulation parameters and the error vocabulary — and the two backends that need no Bluetooth, the scriptable fake used by every UI test and the replay backend that plays a recorded ride so the interface can be previewed without a trainer.
tags: [trainer, trainer-trait, trainer-backend, features, connection-state, fake-trainer, replay, recording, flywheel-trainer]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-63b50a6123f4373d1a5f7a9b
    resource: repo://crates/flywheel-trainer/src/backend.rs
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
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# Trainer Abstraction, Fake and Replay Backends

<!-- openwiki: broken internal link [/openwiki/trainer/ftms-bluez-backend.md] link "/openwiki/trainer/ftms-bluez-backend.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/app/application-shell.md] link "/openwiki/app/application-shell.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Everything the rest of Flywheel knows about a bike trainer goes through two traits in the `flywheel-trainer` crate: `TrainerBackend`, which finds trainers and connects to one, and `Trainer`, which is a connected one. ADR 0002 puts the whole FTMS client behind this seam so that a fake can stand in for tests and for development without hardware. There are three implementations: the real one over Bluetooth ([FTMS Protocol and BlueZ Backend](/openwiki/trainer/ftms-bluez-backend.md)), a scriptable **fake**, and a **replay** backend built on the fake. The app crate depends only on the traits, and `run_with` takes any backend, so the real app can be started on the fake or replay one ([Application Shell](/openwiki/app/application-shell.md), [Workspace Architecture](/openwiki/architecture/workspace-overview.md)).

## Finding and connecting: `TrainerBackend`

A backend has two operations.

- **`scan()`** starts looking for trainers and returns a `Scan`. Each trainer is reported on the scan as it is seen, with `scan.next().await`, as a `DiscoveredTrainer` holding an opaque `TrainerId` and the name the rider reads in the list. A trainer seen twice is reported twice, so the caller decides what to do about duplicates. Dropping the `Scan` stops it, because the backend supplies a stop callback that runs once on drop.
- **`connect(id)`** connects to the trainer with that ID, reads what it advertises, asks for control, and returns an `Arc<dyn Trainer>` that is **ready to ride**. Both real and fake backends finish with the same `prepare` check, described below.

`TrainerId` is an opaque string that tells one trainer from another across scans and launches. For BlueZ it is the device address, so `TrainerId` prints as `TrainerId(<redacted>)` in `Debug` output and `DiscoveredTrainer`'s `Debug` leaves out the name, which can identify the rider's equipment. A test checks that neither ID nor name appears in debug output.

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The app uses the backend in one place, the trainer status button: it starts a scan with `backend.scan()`, forwards each sighting to the dialog, and connects when the rider picks one or when a remembered trainer is reconnected at launch ([Ride Screen](/openwiki/app/ride-screen.md) covers the reconnect flow). `lib.rs` of the app builds the real `BluezBackend` in `run()` and takes any backend in `run_with(RunOptions { .. })`.

### The check after connecting: `prepare`

`prepare` runs once the link is up and belongs to both the BlueZ and the fake backend, so the same rules apply in tests. The required features are **power target setting** (ERG mode) and **power measurement**, the two capabilities Flywheel cannot ride without. If either is missing, the trainer is disconnected and the connection fails with `FeatureNotSupported(feature)` naming the first missing one. Otherwise `prepare` requests control: a refusal with `ControlNotPermitted` becomes `ControlHeldByAnotherApp`, any other failure becomes `ConnectionFailed`, and the trainer is disconnected in both cases so nothing is left half-connected.

## A connected trainer: `Trainer`

| Method | Meaning |
| --- | --- |
| `features()` | What the trainer advertised when it connected |
| `connection_state()` | A `watch` receiver of the link state, published as it changes |
| `readings()` | A `broadcast` receiver of `Reading`s; a subscriber gets only readings sent after it subscribed |
| `request_control()` | Ask for control; other requests fail until it is granted |
| `set_target_power(watts)` | Hold `watts` (ERG mode) |
| `set_simulation_params(params)` | Set the indoor-bike simulation |
| `set_simulation_grade(percent)` | Default method: simulation at that road grade with no wind and a typical road bike's resistance (rolling resistance 0.004, wind resistance 0.51 kg/m), so it needs simulation parameters |
| `start()`, `pause()`, `stop()` | Run commands; Resume is a `start` |
| `disconnect()` | Drop the link; control goes with it, so a later connection must ask again |

Every method returns `TrainerError` on failure. The trait is `Send + Sync` and async, because the real implementation does Bluetooth I/O.

**Features.** `Features` has eight flags: average speed, cadence, total distance, resistance level, heart rate, power measurement, power target setting and simulation parameters, and `Feature` names each one. `supports(feature)` asks, `without(feature)` removes one, and `Display` gives the rider's words (for example "target power control" for power target setting), which are what "This trainer does not support …, which Flywheel needs." shows.

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
**Connection state.** `ConnectionState` is `Disconnected` (the default), `Connecting`, `Connected`, or `Dropped`. `Dropped` is the one the ride reacts to: the link was up and went down without the rider asking, as against `Disconnected`, which is what the rider's own disconnect leaves. The ride page pauses on a drop and reconnects ([Ride Screen](/openwiki/app/ride-screen.md)).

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

The trainer dialog gives three of these their own words (Bluetooth is off, a feature the trainer lacks, held by another app) and reports every other error as a failed connection. The ride sends its commands through one function that maps Start and Resume to `start`, a target to `set_target_power` (clamped to 16 bits), a grade to `set_simulation_grade`, and Pause and Stop to their calls. The link a connected trainer gives the app subscribes to readings and connection state at the moment of connecting, so no reading is lost before the status starts forwarding them, and neither the link nor the connected trainer shows in debug output.

## The fake: `FakeTrainer` and `FakeBackend`

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The fake implements both traits with no Bluetooth. Tests use it for every ride and trainer-button test, and for the trainer seam test that drives it through the `Trainer` trait object with no window ([Test Strategy](/openwiki/testing/test-strategy.md)).

**`FakeTrainer`** is built connected, with the features it was given and control **not** yet granted. It checks requests the way a real trainer does, in this order: a request needs a connection (`NotConnected`), a gated request needs its feature (`FeatureNotSupported`), and every request except requesting control needs control to have been granted (`ControlNotPermitted`). `request_control` is granted unless the test called `refuse_control`. What a test can do to it:

- `inject_reading(reading)` sends a reading to every subscriber (buffer of 64); nobody listening is not an error;
- `drop_connection()` revokes control and publishes `Dropped`, and `disconnect()` revokes control and publishes `Disconnected`;
- `set_features`, `without_feature` and `refuse_control` change what it advertises or grants;
- `last_target_power`, `target_history`, `simulation_params`, `commands` and `sent` read back what it accepted. `commands` holds the run commands (`Command::{Start, Pause, Stop}`), and `sent` holds everything in order as `Sent::Run`, `Sent::Target(watts)` or `Sent::Grade(percent)`, so a test can assert exactly what a ride asked and in what order. A grade set through `set_simulation_grade` is recorded in `sent`, while parameters set directly are kept as `simulation_params` only.

**`FakeBackend`** is a list of trainers a test adds with an ID, a name and features. Adding a trainer does **not** announce it: `show(id)` sends it to every scan that is running, as a real advertisement would, so tests control when the rider sees it. It can also switch Bluetooth off (`set_bluetooth_available(false)` makes scans and connects fail with `BluetoothUnavailable`), make one trainer refuse control, fail the next N connection attempts with `ConnectionFailed` (a trainer out of range), and report `active_scans`, `connect_attempts` and `last_connected` (the `FakeTrainer` behind the latest connection, ready or not, so a test can inject readings and check the link). A connection to an ID that was never added fails. A successful connection builds a `FakeTrainer` with the chosen features and passes it through `prepare`, so a trainer without target power or power measurement, or one that refuses control, fails exactly as a real one would.

`tests/fake_backend.rs` covers the discovery seam (scan results, duplicates, stopping on drop, a ready trainer, each missing-feature and held-by-another-app failure, Bluetooth off, an unknown ID, redacted debug output and plain-words feature names), and `tests/trainer_defaults.rs` covers the default grade request, the feature helpers and short-packet decoder paths.

## The replay backend

`ReplayBackend` plays a recorded ride through a trainer so the whole interface can be previewed without sitting on the bike. It wraps a `FakeBackend` that offers a single trainer with a fixed ID and the name "Replay trainer", advertising every feature except total distance and resistance level. Once the app has connected, a task sends the recording's readings at the times they were recorded, **whatever the ride asks of the trainer**: it accepts target powers, grades and run commands exactly as the fake does and ignores them. `connect` must run inside a Tokio runtime because it starts that task, and `ReplayBackend::new` panics on a speed that is not a positive finite number.

### The recording

A `Recording` is parsed from CSV text. Blank lines and `#` comment lines are skipped, then the first line must be exactly `seconds,power_w,cadence_rpm,speed_kmh,heart_rate_bpm`. Each row after it is one reading with five cells, and an **empty cell means the trainer sent no value** for that field. Power is rounded to a whole number within the signed 16-bit range, heart rate to a whole number within 0 to 255, and cadence and speed must not be negative. The time of a row must not go back, but may skip seconds, and a second with no row is a gap the interface will see as missing readings. Errors are specific: a missing header, an empty recording, or a row with its line number counted from 1 over the whole text. One play of a recording lasts until a second after its last reading.

### The playback and the task

`Playback` holds the position and whether it is running, and **holds no clock**: whoever drives it says how much time has passed, which is why it is testable without waiting. It follows the trainer's run commands. A start (which is also what a resume sends) runs it from where it is, a pause holds it there, and a stop holds it and rewinds it. `advance(by)` returns the readings that fell due, oldest first, each due once in the stretch that starts at its time, and the recording starts again when it ends, even for a stretch longer than a whole play. `until_next()` says how long until the next reading is due.

The `replay` task holds only a weak reference to the trainer and ends when the trainer is dropped or is no longer Connected. It wakes when the next reading is due, and at least every 20 ms to see new commands, and it advances by the time that really passed (multiplied by the speed factor) so that a late wake does not make the recording drift. While the trainer is not running it sends a reading of zero power, zero cadence and zero speed (and no heart rate) once a second, as a real trainer under a rider who has stopped pedalling does.

### The `replay` example

<!-- openwiki: broken internal link [/openwiki/domain/ride-engine.md] link "/openwiki/domain/ride-engine.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`cargo run --example replay -- [--replay RECORDING.csv] [--speed FACTOR]` in the app crate runs the **real app** on a `ReplayBackend`. Without `--replay` it plays an embedded synthetic ten-minute ride made around an FTP of 200 W, and `--speed` runs the ride and the recording faster than real time, above 0 and at most 1000. The example needs the ride clock to run at the same factor, so it supplies a `ScaledClock` that multiplies the system clock, through the same `RideClock` seam that tests use with a manual clock ([Ride Engine](/openwiki/domain/ride-engine.md)).

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The preview is kept apart from the rider's own data. It uses its own settings and workouts folders named for the preview under the user's config and data folders, it seeds a settings file with an FTP of 200 W when there is none (so the first-launch prompt does not interrupt every preview) and otherwise leaves an existing file alone, and it uses the application ID with a `.Replay` suffix so that it starts its own window when the installed app is running and does not just activate that one. Unreadable arguments or recordings print a message and exit with a failure code. `crates/flywheel/tests/replay_sample.rs` keeps the sample recording valid, ten minutes long, with a gap of at least ten seconds, and hard enough (from below 140 W to above 220 W around the 200 W FTP) to show the whole chart ([Test Strategy](/openwiki/testing/test-strategy.md)), and `crates/flywheel-trainer/tests/replay.rs` covers parsing and its errors, the playback rules above (a reading due once, a gap staying a gap, the restart at the end, pause and stop) and the backend replaying while the trainer runs and again after it reconnects.
