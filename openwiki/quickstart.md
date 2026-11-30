---
type: quickstart
title: Flywheel Quickstart and Task Map
description: Entry point to the Flywheel wiki. What the app is, how its three crates fit, and a task-to-page routing table that sends a question (change a block kind, add a file format, touch the trainer, fix a ride bug, run the checks, cut a release) to the right page and source files.
tags: [quickstart, overview, task-map, navigation]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-47c14eac5d13fa6e2ac5c498
    resource: repo://crates/flywheel-core/src/lib.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-358649a0eed544a7310c7414
    resource: repo://crates/flywheel/src/main.rs
  - id: openwiki-source-c72dd1fbbcff209c49a4ad08
    resource: repo://docs/adr/0001-targets-are-percent-of-ftp-only.md
  - id: openwiki-source-43a1a1baf69160c35416a4f1
    resource: repo://docs/adr/0002-trainer-control-through-ftms-only.md
  - id: openwiki-source-7330a82482bc0b0728fca8ab
    resource: repo://docs/adr/0003-test-the-interface-by-driving-real-components.md
  - id: openwiki-source-d2dbaede6a26ece897033297
    resource: repo://GLOSSARY.md
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# Flywheel Quickstart and Task Map

Flywheel is a GTK 4 and libadwaita app for GNOME, written in Rust, that composes bike workouts whose power targets are all a percent of the rider's FTP and rides them on a Bluetooth trainer. The project's vocabulary is in `GLOSSARY.md` and its three design decisions are in `docs/adr/`. Source and tests are authoritative, and this wiki is an index into them.

## Three crates

| Crate | Holds | Start at |
| --- | --- | --- |
<!-- openwiki: broken internal link [/openwiki/domain/workout-model.md] link "/openwiki/domain/workout-model.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| `crates/flywheel-core` | The workout and ride model, FTP and its tests, the file formats and the two stores, with no GTK and no Bluetooth | [Workout and Block Model](/openwiki/domain/workout-model.md) |
<!-- openwiki: broken internal link [/openwiki/trainer/trainer-abstraction.md] link "/openwiki/trainer/trainer-abstraction.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| `crates/flywheel-trainer` | The `Trainer` and `TrainerBackend` traits, the FTMS client over BlueZ, the fake and the replay backends | [Trainer Abstraction](/openwiki/trainer/trainer-abstraction.md) |
<!-- openwiki: broken internal link [/openwiki/app/application-shell.md] link "/openwiki/app/application-shell.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| `crates/flywheel` | The GTK 4 app: window, composer, library, ride screen, trainer button. Its `main` only calls `flywheel::run()` | [Application Shell](/openwiki/app/application-shell.md) |

<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
[Workspace Architecture](/openwiki/architecture/workspace-overview.md) says how they depend on each other and records the three ADRs.

## Where to go for a task

| If you are... | Read | Source |
| --- | --- | --- |
<!-- openwiki: broken internal link [/openwiki/domain/workout-model.md] link "/openwiki/domain/workout-model.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Adding or changing a block kind, a limit or the workout JSON | [Workout and Block Model](/openwiki/domain/workout-model.md) | `flywheel-core/src/{block,workout,limits,duration,profile}.rs` |
<!-- openwiki: broken internal link [/openwiki/domain/ftp-and-tests.md] link "/openwiki/domain/ftp-and-tests.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Changing FTP, an FTP test protocol or a built-in workout | [FTP Value and FTP Test Protocols](/openwiki/domain/ftp-and-tests.md) | `flywheel-core/src/{ftp,ftp_test,builtin}.rs` |
<!-- openwiki: broken internal link [/openwiki/domain/ride-engine.md] link "/openwiki/domain/ride-engine.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Fixing a ride bug: state, countdown, readings, power trace, viewport, reconnect policy | [Ride Engine](/openwiki/domain/ride-engine.md) | `flywheel-core/src/{ride,readings,power_trace,power_log,viewport,reconnect}.rs` |
<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Changing the ride page, the trainer button or what happens when a trainer drops | [Ride Screen, Trainer Status and Screen Keeper](/openwiki/app/ride-screen.md) | `flywheel/src/{ride_screen,ride,trainer_status,trainer_dialog,screen_keeper}.rs` |
<!-- openwiki: broken internal link [/openwiki/app/composer-and-library.md] link "/openwiki/app/composer-and-library.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Changing the composer, the library or the profile chart | [Workout Library and Composer](/openwiki/app/composer-and-library.md) | `flywheel/src/{composer,library,chart,transfer}.rs` |
<!-- openwiki: broken internal link [/openwiki/app/application-shell.md] link "/openwiki/app/application-shell.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Changing startup, the main window, preferences or the first-launch prompt | [Application Shell](/openwiki/app/application-shell.md) | `flywheel/src/{lib,workspace,preferences,prompt,diagnostics}.rs` |
<!-- openwiki: broken internal link [/openwiki/persistence/workout-file-formats.md] link "/openwiki/persistence/workout-file-formats.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Adding or fixing an import or export format (MRC, ERG, ZWO) | [Workout File Import and Export](/openwiki/persistence/workout-file-formats.md) | `flywheel-core/src/formats/` |
<!-- openwiki: broken internal link [/openwiki/persistence/settings-and-workout-store.md] link "/openwiki/persistence/settings-and-workout-store.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Changing what is saved on disk, or a settings or workout file field | [Settings and Workout Persistence](/openwiki/persistence/settings-and-workout-store.md) | `flywheel-core/src/{settings,store,workout_store}.rs` |
<!-- openwiki: broken internal link [/openwiki/trainer/trainer-abstraction.md] link "/openwiki/trainer/trainer-abstraction.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Touching what the app asks of a trainer, or adding a backend | [Trainer Abstraction, Fake and Replay Backends](/openwiki/trainer/trainer-abstraction.md) | `flywheel-trainer/src/{lib,backend}.rs` |
<!-- openwiki: broken internal link [/openwiki/trainer/trainer-abstraction.md] link "/openwiki/trainer/trainer-abstraction.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Previewing a ride with no hardware, or scripting a trainer in a test | [Trainer Abstraction, Fake and Replay Backends](/openwiki/trainer/trainer-abstraction.md) | `flywheel-trainer/src/{fake,replay}.rs`, `flywheel/examples/replay/` |
<!-- openwiki: broken internal link [/openwiki/trainer/ftms-bluez-backend.md] link "/openwiki/trainer/ftms-bluez-backend.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Working on FTMS bytes, BlueZ scanning or connecting, or Bluetooth log hygiene | [FTMS Protocol and BlueZ Backend](/openwiki/trainer/ftms-bluez-backend.md) | `flywheel-trainer/src/{ftms,bluez}.rs` |
<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Writing or running tests, using Broadway, or reading coverage | [Test Strategy, Isolation and Coverage](/openwiki/testing/test-strategy.md) | `dev/{test-run,coverage}.sh`, `flywheel/tests/` |
<!-- openwiki: broken internal link [/openwiki/operations/ci-and-release.md] link "/openwiki/operations/ci-and-release.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Bumping the version, changing CI, cutting a release or the Flatpak build | [CI, Versioning, Release and Flatpak Packaging](/openwiki/operations/ci-and-release.md) | `dev/{version,release_plan}.py`, `.github/workflows/ci.yml` |
<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Committing, opening a pull request, or deciding what an agent may do | [Repository Conventions and Agent Rules](/openwiki/operations/repository-conventions.md) | `AGENTS.md`, `docs/` |

## Before you change anything

<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- Everything committed here is public, so use placeholders and synthetic fixtures ([Repository Conventions and Agent Rules](/openwiki/operations/repository-conventions.md)).
<!-- openwiki: broken internal link [/openwiki/operations/ci-and-release.md] link "/openwiki/operations/ci-and-release.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- Every pull request carries exactly one version bump, minor for a change to what a user keeps and patch for the rest ([CI, Versioning, Release and Flatpak Packaging](/openwiki/operations/ci-and-release.md)).
<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- The checks are `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked` ([Test Strategy, Isolation and Coverage](/openwiki/testing/test-strategy.md)).
