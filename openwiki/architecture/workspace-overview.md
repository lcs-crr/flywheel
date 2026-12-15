---
type: architecture
title: Workspace Architecture
description: The three Cargo crate boundaries, application entrypoints, and the flow from an FTP-relative workout to trainer commands and readings.
tags: [architecture, workspace, crates, adr, dependencies]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-15T04:19:22.990Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-2ced06e101da97b567c6283a
    resource: repo://crates/flywheel-core/Cargo.toml
  - id: openwiki-source-47c14eac5d13fa6e2ac5c498
    resource: repo://crates/flywheel-core/src/lib.rs
  - id: openwiki-source-d650ee1a9f9bee02af98146b
    resource: repo://crates/flywheel-core/src/ride.rs
  - id: openwiki-source-fab7587fae9ffc787e992cdd
    resource: repo://crates/flywheel-core/src/store.rs
  - id: openwiki-source-457ad76c82ef56ba67ec31a5
    resource: repo://crates/flywheel-core/src/workout_store.rs
  - id: openwiki-source-0cf05a1772553798d0bfa81f
    resource: repo://crates/flywheel-core/tests/isolation.rs
  - id: openwiki-source-36bfd190a34291dd4334ba1e
    resource: repo://crates/flywheel-trainer/Cargo.toml
  - id: openwiki-source-63b50a6123f4373d1a5f7a9b
    resource: repo://crates/flywheel-trainer/src/backend.rs
  - id: openwiki-source-3d8e7cfd504b42f29f448b49
    resource: repo://crates/flywheel-trainer/src/lib.rs
  - id: openwiki-source-4aaa1c8c46a0ce017d11f18a
    resource: repo://crates/flywheel-trainer/tests/fake_backend.rs
  - id: openwiki-source-74fb5f65226fbbfe4969b88b
    resource: repo://crates/flywheel/Cargo.toml
  - id: openwiki-source-d42c9620f4e0f98c98d25aa6
    resource: repo://crates/flywheel/examples/replay/main.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-358649a0eed544a7310c7414
    resource: repo://crates/flywheel/src/main.rs
  - id: openwiki-source-753d65ea4ae0effea3b86422
    resource: repo://crates/flywheel/src/ride_screen.rs
  - id: openwiki-source-db91a674a2eae93b0b85ac22
    resource: repo://crates/flywheel/src/ride.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
  - id: openwiki-source-65075937ee2dfd3c7a64849f
    resource: repo://crates/flywheel/tests/ride_ui.rs
  - id: openwiki-source-33cd5de2c7c2ea5e10f0cd48
    resource: repo://crates/flywheel/tests/trainer_seam.rs
  - id: openwiki-source-c72dd1fbbcff209c49a4ad08
    resource: repo://docs/adr/0001-targets-are-percent-of-ftp-only.md
  - id: openwiki-source-43a1a1baf69160c35416a4f1
    resource: repo://docs/adr/0002-trainer-control-through-ftms-only.md
  - id: openwiki-source-7330a82482bc0b0728fca8ab
    resource: repo://docs/adr/0003-test-the-interface-by-driving-real-components.md
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
generated: { by: "openwiki/0.9.0", at: "2026-12-15T04:19:22.990Z" }
---

# Workspace Architecture

Flywheel is a Rust GTK 4 / libadwaita app for GNOME that composes workouts with power targets relative to the rider's FTP and rides them on a Bluetooth trainer. Its three-crate Cargo workspace separates workout logic, trainer control and the interface, so much of the app can be tested without a display or a Bluetooth adapter. The vocabulary is defined in [`GLOSSARY.md`](../../GLOSSARY.md).

## The three crates

| Crate | Responsibility | Boundary |
| --- | --- | --- |
| `flywheel-core` | Workout and block model, built-in workouts, ride planning and state, FTP analysis, readings and power traces, profiles and viewport, workout formats, settings and JSON-backed stores | No GTK, Bluetooth or async runtime dependency |
| `flywheel-trainer` | `TrainerBackend` discovery and attachment, `Trainer` control and readings, FTMS over BlueZ, fake and replay backends | Neither GTK nor `flywheel-core` |
| `flywheel` | relm4 window and components, chart, ride orchestration, clock and screen-keeper seams, diagnostics and application entrypoints | Depends on both sibling crates; neither sibling depends on it |

Core's crate documentation describes it as pure logic tested without widgets; its normal dependencies are `quick-xml`, `serde`, `serde_json`, `thiserror` and `uuid`. The trainer crate uses `bluer`, `async-trait`, `futures`, `tokio`, `log` and `thiserror`. Its vendored `libdbus-sys` build avoids needing a system `dbus-1.pc`. The app also depends on `adw`, `gtk` and `relm4`.

The workspace defines a shared version, edition (2024), minimum Rust version (1.95) and licence, which all three packages inherit. The dev profile retains line tables only: each app integration test links the full app library into its own binary, and dropping variable and type information saves space. Set `CARGO_PROFILE_DEV_DEBUG=2` when full debug information is needed.

## Workout-to-trainer flow

```mermaid
flowchart TD
    Workout["Core: Workout and FTP"] --> Plan["Core: plan and Ride"]
    Features["Trainer: connected features"] --> Gate["App: blocked_reason"]
    Workout --> Gate
    Gate -->|"allowed"| Session["App: RideScreen and Session"]
    Plan --> Session
    Session -->|"RideCommand"| Queue["App: CommandQueue"]
    Queue -->|"Trainer calls"| Trainer["Trainer: BlueZ FTMS or fake"]
    Trainer -->|"Reading"| Screen["App: ride screen"]
    Screen -->|"samples"| Analysis["Core: live readings and FTP test analysis"]
```

The diagram shows the app translating between core's ride model and the independent trainer interface.

The workspace checks `blocked_reason` before starting a ride: it requires a connected trainer, a valid plan, simulation support if the plan includes a free ride, and an FTP, in that order. An empty workout fails planning. The trainer backend separately attaches to a **system-connected** FTMS device, checks for power measurement and target-power control, and requests control; if a required feature or control is unavailable, it disconnects the logical session and returns an error. Attachment and logical disconnection do not establish or end the system Bluetooth link; the rider connects the trainer through system settings first. Simulation is optional at attachment but required for a workout that needs it.

On success, the workspace creates a core `Ride` from the plan and FTP and launches the ride screen. Its `Session` syncs the ride against an injected monotonic clock, including before pause and resume, so time spent paused does not advance the ride. Core emits abstract `RideCommand`s; the app's `CommandQueue` serializes them and maps start and resume, target watts, simulation grade, pause and stop to `Trainer` calls. A refused command is logged and the ride continues; a queue flush waits for earlier commands to be processed, not for them all to have succeeded.

Trainer readings travel back to the ride screen, which timestamps them and feeds power, cadence and heart rate into core's live readings; FTP test rides also log and analyse power. A lost trainer pauses an active ride. On reconnection the screen switches the command queue and readings subscription, but the rider must resume; leaving or closing a ride waits for queued stop processing. See [Ride Engine](../domain/ride-engine.md), [Trainer Abstraction](../trainer/trainer-abstraction.md) and [Ride Screen](../app/ride-screen.md).

## Process entry and injection

`crates/flywheel/src/main.rs` calls `flywheel::run()`. `run` installs diagnostics and starts the application with the BlueZ backend, a monotonic clock, settings under the user's config directory and workouts under the user's data directory. Startup constructs `MainWindow` with those dependencies and desktop idle inhibition. The application ID makes a second launch activate the existing instance rather than open another process.

`run_with(RunOptions)` starts the same application with a caller-supplied ID, paths, trainer backend and clock; it passes only the program name to GLib so an embedding program can parse its own flags. The replay example uses this entrypoint with a replay backend. `MainWindowInit` also accepts a `ScreenKeeper`, allowing component tests to inject a fake; `RunOptions` itself does not select a screen keeper. The public `RideClock` and `ScreenKeeper` traits provide the corresponding seams. See [Application Shell](../app/application-shell.md).

## Design decisions

Three records in `docs/adr/` explain choices that shape the boundaries:

- **0001: targets are a percent of FTP, not absolute watts.** Workout targets are whole percentages, so changing FTP rescales workouts. ERG import converts watts to percent at the current FTP and reports the conversion; ERG export converts back at the current FTP. First launch asks for FTP, and a ride cannot start without it. Free-ride blocks have no power target. See [Workout and Block Model](../domain/workout-model.md), [FTP and FTP Tests](../domain/ftp-and-tests.md) and [Workout File Import and Export](../persistence/workout-file-formats.md).
- **0002: trainer control through FTMS only.** The real backend requests control, sets power or simulation parameters and reads notifications through the standard Bluetooth Fitness Machine Service. Trainers without FTMS are unsupported; Wahoo's proprietary protocol, Cycling Power Service fallbacks and ANT+ were rejected. Feature checks and the `Trainer` trait make unsupported capabilities visible and let a fake stand in. See [FTMS over BlueZ](../trainer/ftms-bluez-backend.md).
- **0003: test real components under Broadway.** UI tests drive real relm4 widgets with a scripted fake trainer, while workout, ride and analysis logic is tested without GTK in core. Real Bluetooth behaviour is checked by hand against a trainer. The ADR favors testing the wiring between widgets, components and commands over testing only extracted logic. See [Test Strategy](../testing/test-strategy.md).

## Where to put and test a change

- Put workout rules, planning, scoring, formats or settings in `flywheel-core`; its focused tests include `tests/ride.rs` and `tests/formats.rs`.
- Put discovery, attachment or trainer protocol changes in `flywheel-trainer` behind its traits; exercise the fake and relevant protocol tests as well.
- Put rider-facing interactions and the translation between core and trainer in `flywheel`. UI tests drive the real components; `tests/trainer_seam.rs` also exercises a fake through a `Trainer` trait object without a window.

Run `cargo test --locked` for the suite. The configured runner isolates test XDG directories and the session bus; UI tests start their own bus and Broadway display and need `dbus-daemon` and `gtk4-broadwayd`. See [Repository Conventions](../operations/repository-conventions.md) and [CI and Release](../operations/ci-and-release.md) for build and release details.
