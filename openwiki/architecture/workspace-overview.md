---
type: architecture
title: Workspace Architecture and Design Decisions
description: The three-crate Cargo workspace (flywheel-core, flywheel-trainer, flywheel), what each crate owns and may depend on, how a ride crosses the crate boundaries, and how the three ADRs shape the structure.
tags: [architecture, workspace, crates, adr, dependencies]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-2ced06e101da97b567c6283a
    resource: repo://crates/flywheel-core/Cargo.toml
  - id: openwiki-source-47c14eac5d13fa6e2ac5c498
    resource: repo://crates/flywheel-core/src/lib.rs
  - id: openwiki-source-36bfd190a34291dd4334ba1e
    resource: repo://crates/flywheel-trainer/Cargo.toml
  - id: openwiki-source-3d8e7cfd504b42f29f448b49
    resource: repo://crates/flywheel-trainer/src/lib.rs
  - id: openwiki-source-74fb5f65226fbbfe4969b88b
    resource: repo://crates/flywheel/Cargo.toml
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-358649a0eed544a7310c7414
    resource: repo://crates/flywheel/src/main.rs
  - id: openwiki-source-db91a674a2eae93b0b85ac22
    resource: repo://crates/flywheel/src/ride.rs
  - id: openwiki-source-c72dd1fbbcff209c49a4ad08
    resource: repo://docs/adr/0001-targets-are-percent-of-ftp-only.md
  - id: openwiki-source-43a1a1baf69160c35416a4f1
    resource: repo://docs/adr/0002-trainer-control-through-ftms-only.md
  - id: openwiki-source-7330a82482bc0b0728fca8ab
    resource: repo://docs/adr/0003-test-the-interface-by-driving-real-components.md
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# Workspace Architecture and Design Decisions

Flywheel is a GTK 4 / libadwaita app for GNOME, written in Rust, that composes workouts whose power targets are relative to the rider's FTP and rides them on a Bluetooth trainer. The repository is one Cargo workspace of three crates with a deliberately one-way dependency graph, so most of the app can be tested without a display or a Bluetooth adapter. The vocabulary (Workout, Block, Ride, FTP, ...) is defined once in `GLOSSARY.md`; this page uses it and links to the domain pages instead of redefining it.

## The three crates

```
flywheel (relm4 / GTK 4 / libadwaita app)
 ├── flywheel-core     (workout model, ride logic, FTP analysis, file formats, settings, stores)
 └── flywheel-trainer  (Trainer traits, FTMS over BlueZ, fake and replay backends)
```

| Crate | Owns | Must not depend on |
| --- | --- | --- |
| `flywheel-core` | Pure logic: the `Workout` and `Block` model and its limits, built-in workouts, `plan` and the `Ride` state machine that turns elapsed time into `RideCommand`s, FTP tests and scoring, live-reading averages and power trace, the viewport, MRC/ERG/ZWO import and export, `Settings`, and the JSON-backed `SettingsStore` and `WorkoutStore` | GTK, Bluetooth, async runtimes |
| `flywheel-trainer` | The `Trainer` and `TrainerBackend` traits, `Features` and `Reading`, the BlueZ backend (`bluer`) and its FTMS encoding, the fake backend for tests, and the replay backend that plays a recorded ride | GTK, `flywheel-core` |
| `flywheel` | The relm4 components (window, workspace, library, composer, ride page, trainer status and dialog, preferences, prompt), the chart widget, the clock and screen-keeper seams, diagnostics, the binary entry point and the `replay` example | nothing below it depends on this crate |

Facts that hold the boundaries in place:

- `flywheel-core`'s manifest lists only `quick-xml`, `serde`, `serde_json`, `thiserror` and `uuid`. Its crate doc says it "has no GTK and no Bluetooth dependency, so it is tested without widgets".
- `flywheel-trainer` depends on `bluer` (with a vendored `libdbus-sys`, so no system `dbus-1.pc` is needed), `async-trait`, `futures`, `tokio` and `log`, and on neither GTK nor `flywheel-core`.
- `flywheel` is the only crate that sees both. Its manifest depends on both sibling crates by path plus `adw`, `gtk`, `relm4`, `log` and `uuid`.
- Version, edition (2024), minimum Rust (1.95) and licence are workspace-level, so the three crates always release together. The dev profile keeps line tables only, because every integration test in `crates/flywheel/tests/` links the whole app library into its own binary.

### The seam between logic and hardware

<!-- openwiki: broken internal link [/openwiki/domain/ride-engine.md] link "/openwiki/domain/ride-engine.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/trainer/trainer-abstraction.md] link "/openwiki/trainer/trainer-abstraction.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`flywheel-core` and `flywheel-trainer` never reference each other. The `Ride` in core emits abstract `RideCommand`s (start, resume, set target watts, set simulation grade, pause, stop). The app's `CommandQueue` (`crates/flywheel/src/ride.rs`) maps each command to a `Trainer` trait call, and the app passes the trainer's `Features` into `blocked_reason` to decide whether a workout can be ridden at all. Readings flow the other way: the app takes `Reading`s from the trainer and feeds their values into core's live-reading and test logic. Details: [Ride Engine](/openwiki/domain/ride-engine.md), [Trainer Abstraction](/openwiki/trainer/trainer-abstraction.md), [Ride Screen](/openwiki/app/ride-screen.md).

## Process entry

<!-- openwiki: broken internal link [/openwiki/app/application-shell.md] link "/openwiki/app/application-shell.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`crates/flywheel/src/main.rs` is one call, `flywheel::run()`. `run` and `run_with(RunOptions)` in `crates/flywheel/src/lib.rs` build the GTK application, wire real dependencies (BlueZ backend, monotonic clock, desktop idle-inhibit, XDG config and data folders) into `MainWindow`, and start it; everything after that is relm4 components exchanging typed messages. [Application Shell](/openwiki/app/application-shell.md) walks that path. The library exposes its seams (`RideClock`, `ScreenKeeper`, `RunOptions`) so tests and the replay example can build the same window with different dependencies.

## How the ADRs shape the structure

Three records in `docs/adr/` explain choices that look arbitrary from the code alone.

<!-- openwiki: broken internal link [/openwiki/domain/workout-model.md] link "/openwiki/domain/workout-model.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/domain/ftp-and-tests.md] link "/openwiki/domain/ftp-and-tests.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/persistence/workout-file-formats.md] link "/openwiki/persistence/workout-file-formats.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
**0001: targets are a percent of FTP, never absolute watts.** Every target in a workout is stored as a whole percent of FTP, and watts are worked out only when a ride needs them. Consequences visible in the code: FTP is a required, global value (the first launch asks for it, and a workout cannot be ridden while it is unknown), a changed FTP rescales every workout and test with no edits, the importer converts ERG watts to whole percent at the current FTP and says so in the import summary, the exporter converts back at the current FTP, and free-ride blocks are the one block kind without a target power. See [Workout and Block Model](/openwiki/domain/workout-model.md), [FTP and FTP Tests](/openwiki/domain/ftp-and-tests.md) and [Workout File Import and Export](/openwiki/persistence/workout-file-formats.md).

<!-- openwiki: broken internal link [/openwiki/trainer/ftms-bluez-backend.md] link "/openwiki/trainer/ftms-bluez-backend.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
**0002: trainer control through FTMS only.** The app speaks only the standard Bluetooth Fitness Machine Service: request control, set target power, set simulation parameters for free-ride blocks, read power and cadence from notifications. Wahoo's proprietary protocol, Cycling Power Service fallbacks and ANT+ were rejected (undocumented and brand-specific, or unable to set a target power). A trainer without FTMS is unsupported. At connect the app reads the Fitness Machine Feature characteristic and tells the rider what is missing instead of failing mid-ride, and the FTMS client sits behind the `Trainer` trait so a fake can stand in for tests and for development without hardware. See [FTMS over BlueZ](/openwiki/trainer/ftms-bluez-backend.md).

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
**0003: test the interface by driving real components under Broadway.** Interface tests build the real relm4 components under a Broadway display and drive them through their widgets, with a scripted fake trainer behind the `Trainer` trait. Logic that needs no widgets (workout model, ride clock, importers and exporters, FTP test analysis) lives in `flywheel-core` and is tested there without GTK; real Bluetooth behaviour is checked by hand against a real trainer. The ADR cites the sibling project Skillet's finding that defects live in the wiring between widgets, components and commands. This is why `flywheel` injects every outside dependency as a trait object and why the logic crate is as large as it is. See [Test Strategy](/openwiki/testing/test-strategy.md).

## Where to put a change

- A rule about workouts, rides, scoring, limits, files or settings: `flywheel-core`, with a test in `crates/flywheel-core/tests/`.
- Anything about how a trainer is found, connected or commanded: `flywheel-trainer`, behind the `Trainer` trait, with the fake backend updated to match.
- Anything about what the rider sees or presses: `flywheel`, driven through an injected seam and covered by a Broadway test.
- If a piece of logic in `flywheel` needs no widget to be correct, it probably belongs in `flywheel-core`.

<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/operations/ci-and-release.md] link "/openwiki/operations/ci-and-release.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Related: [Repository Conventions](/openwiki/operations/repository-conventions.md) and [CI and Release](/openwiki/operations/ci-and-release.md) for how the workspace is built, versioned and shipped.
