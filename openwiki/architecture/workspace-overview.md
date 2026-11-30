---
type: architecture
title: Workspace Architecture
description: The three Cargo crates, their dependency boundaries and entrypoints, and how the GTK app connects workout logic to trainer backends.
tags: [architecture, workspace, crates, adr, dependencies]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-2ced06e101da97b567c6283a
    resource: repo://crates/flywheel-core/Cargo.toml
  - id: openwiki-source-47c14eac5d13fa6e2ac5c498
    resource: repo://crates/flywheel-core/src/lib.rs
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
  - id: openwiki-source-cbbb6d48b4e64b0c7095d3a6
    resource: repo://dev/test-run.sh
  - id: openwiki-source-c72dd1fbbcff209c49a4ad08
    resource: repo://docs/adr/0001-targets-are-percent-of-ftp-only.md
  - id: openwiki-source-43a1a1baf69160c35416a4f1
    resource: repo://docs/adr/0002-trainer-control-through-ftms-only.md
  - id: openwiki-source-7330a82482bc0b0728fca8ab
    resource: repo://docs/adr/0003-test-the-interface-by-driving-real-components.md
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# Workspace Architecture

Flywheel is a GTK 4 / libadwaita app for GNOME, written in Rust, that composes workouts whose power targets are relative to the rider's FTP and rides them on a Bluetooth trainer. Its three-crate Cargo workspace has a one-way dependency graph, allowing domain and trainer behavior to be tested without a display or Bluetooth adapter. `GLOSSARY.md` defines the project's vocabulary.

## The three crates

```mermaid
flowchart TD
    App["flywheel: GTK and relm4 app"] --> Core["flywheel-core: domain and stores"]
    App --> Trainer["flywheel-trainer: trainer interfaces"]
    Trainer --> BlueZ["BlueZ FTMS backend"]
    Trainer --> Fake["Fake backend"]
    Trainer --> Replay["Replay backend"]
    Replay --> Fake
```

*The app depends on both sibling crates; the trainer crate provides interchangeable backends, with replay built on the fake.*

| Crate | Owns | Must not depend on |
| --- | --- | --- |
| `flywheel-core` | The `Workout` and `Block` model and limits, built-in workouts, `plan` and the `Ride` state machine, FTP tests and scoring, live readings, power logs and traces, profiles and viewport, MRC/ERG/ZWO import and export, `Settings`, and JSON-backed settings and workout stores. Its public API re-exports these domain types and functions. | GTK, Bluetooth, async runtimes |
| `flywheel-trainer` | The `Trainer` and `TrainerBackend` traits, `Features` and `Reading`, the BlueZ backend (`bluer`) and its FTMS encoding, the fake backend for tests, and the replay backend that plays a recorded ride. | GTK, `flywheel-core` |
| `flywheel` | The relm4 components (window, workspace, library, composer, ride page, trainer status and dialog, preferences, prompt), chart widget, clock and screen-keeper seams, diagnostics, binary entry point and `replay` example. | Nothing below it depends on this crate. |

Facts that hold the boundaries in place:

- `flywheel-core`'s production manifest lists only `quick-xml`, `serde`, `serde_json`, `thiserror` and `uuid`. Its crate doc says it "has no GTK and no Bluetooth dependency, so it is tested without widgets".
- `flywheel-trainer` depends on `bluer` (with a vendored `libdbus-sys`, so no system `dbus-1.pc` is needed), `async-trait`, `futures`, `tokio`, `log` and `thiserror`, and on neither GTK nor `flywheel-core`.
- `flywheel` is the only crate that sees both. Its manifest depends on both sibling crates by path plus `adw`, `gtk`, `relm4`, `log` and `uuid`.
- The three package manifests inherit version, edition (2024), minimum Rust (1.95) and licence from the workspace. The dev profile keeps line tables only, because every integration test in `crates/flywheel/tests/` links the whole app library into its own binary. Set `CARGO_PROFILE_DEV_DEBUG=2` when debugging requires variable information.

### The seam between logic and hardware

`flywheel-core` and `flywheel-trainer` never reference each other. Core's `Ride` emits abstract `RideCommand`s (start, resume, set target watts, set simulation grade, pause, stop). The app's `Session` advances the ride using an injected clock, while its `CommandQueue` maps commands to `Trainer` calls in order. A refused command is logged and the ride continues; a flush marker waits for earlier commands to be processed, including before a confirmed window close. Paused time is excluded from the ride clock.

`TrainerBackend` scans and connects; the returned `Trainer` provides features, connection state and readings as well as control operations. Connection preparation requires power measurement and target-power support and requests control; a missing feature or refusal disconnects the partially connected trainer. Separately, the app's `blocked_reason` checks for a trainer, a valid plan, simulation support when a free ride needs it, and FTP, in that order. Trainer readings flow back through the ride screen to core's live-reading and test logic. On a lost link the app pauses the ride and schedules reconnects; after reconnection it replaces the command queue and reading subscription, but does not resume the ride automatically.

Details: [Ride Engine](../domain/ride-engine.md), [Trainer Abstraction](../trainer/trainer-abstraction.md), [Ride Screen](../app/ride-screen.md).

## Process entry

`crates/flywheel/src/main.rs` makes one call, `flywheel::run()`. `run` installs diagnostics and starts the GTK application with a BlueZ backend, monotonic clock and settings and workout paths under the user's XDG config and data folders. Application startup constructs `MainWindow` with those dependencies and the desktop idle-inhibit screen keeper; relm4 components then exchange typed messages. A second launch activates the running application rather than opening another instance. [Application Shell](../app/application-shell.md) walks that path.

The library exposes `RunOptions`, `RideClock` and `ScreenKeeper` as seams. `run_with` accepts an application ID, paths, backend and clock, and passes only the program name to GLib, allowing callers to parse their own flags. `MainWindowInit` also accepts a screen keeper for tests; `run_with` itself still supplies the real idle inhibit. The replay example uses a replay backend and scaled clock with a separate application ID and separate `flywheel-replay` data, so it can preview the real interface without touching the rider's settings or workouts:

```sh
cargo run --example replay -- [--replay RECORDING.csv] [--speed FACTOR]
```

The window loads settings at startup and prompts for FTP when it has no valid settings. It does not overwrite a settings file from a newer version; a failed save is logged while the changed settings remain in memory for the current run.

## How the ADRs shape the structure

Three records in `docs/adr/` explain choices that look arbitrary from the code alone.

**0001: targets are a percent of FTP, never absolute watts.** Every target in a workout is stored as a whole percent of FTP, and watts are worked out when needed. FTP is required to ride; first launch asks for it. A changed FTP rescales workouts and tests without editing them. The importer converts ERG watts to whole percent at the current FTP and says so in the import summary; the exporter converts back at the current FTP. Free-ride blocks are the one block kind without a target power. See [Workout and Block Model](../domain/workout-model.md), [FTP and FTP Tests](../domain/ftp-and-tests.md) and [Workout File Import and Export](../persistence/workout-file-formats.md).

**0002: trainer control through FTMS only.** The app uses the standard Bluetooth Fitness Machine Service to request control, set target power and simulation parameters, and read notifications. Wahoo's proprietary protocol, Cycling Power Service fallbacks and ANT+ were rejected as brand-specific or unable to set a target power. A trainer without FTMS is unsupported. At connect the app reads the Fitness Machine Feature characteristic and reports missing required features; the FTMS client sits behind the `Trainer` trait so a fake can stand in. See [FTMS over BlueZ](../trainer/ftms-bluez-backend.md).

**0003: test the interface by driving real components under Broadway.** Interface tests build real relm4 components under a Broadway display and drive them through their widgets, with a scripted fake trainer behind the `Trainer` trait. Domain logic is tested in `flywheel-core` without GTK; real Bluetooth behavior is checked by hand against a real trainer. The ADR cites the sibling project Skillet's finding that defects live in the wiring between widgets, components and commands. See [Test Strategy](../testing/test-strategy.md).

Run `cargo test --locked` for the workspace. On Unix the Cargo runner gives test binaries temporary XDG folders and a nonexistent session bus; UI tests start their own bus and Broadway display. `crates/flywheel-core/tests/isolation.rs` checks this isolation, while `crates/flywheel-trainer/tests/fake_backend.rs` exercises discovery, capability failures and control refusal, and `crates/flywheel/tests/ride_ui.rs` exercises the assembled ride interface.

## Where to put a change

- A rule about workouts, rides, scoring, limits, files or settings: `flywheel-core`, with a test in `crates/flywheel-core/tests/`.
- Anything about how a trainer is found, connected or commanded: `flywheel-trainer`, behind the trainer interfaces, with the fake backend updated to match.
- Anything about what the rider sees or presses: `flywheel`, driven through an injected seam and covered by a Broadway test.
- If a piece of logic in `flywheel` needs no widget to be correct, it probably belongs in `flywheel-core`.

Related: [Repository Conventions](../operations/repository-conventions.md) and [CI and Release](../operations/ci-and-release.md) for how the workspace is built, versioned and shipped.
