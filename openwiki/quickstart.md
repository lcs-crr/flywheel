---
type: quickstart
title: Flywheel Quickstart and Task Map
description: Orient coding agents to Flywheel's workspace, local checks, workout and format fidelity, and task-routed wiki pages.
tags: [quickstart, overview, task-map, navigation]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-67748ca4004ed7957fb9ec6e
    resource: repo://crates/flywheel-core/src/block.rs
  - id: openwiki-source-b5bfd731858f7aecfbadfd04
    resource: repo://crates/flywheel-core/src/builtin.rs
  - id: openwiki-source-29a58202efe8ffeb3eec398b
    resource: repo://crates/flywheel-core/src/formats/mod.rs
  - id: openwiki-source-47c14eac5d13fa6e2ac5c498
    resource: repo://crates/flywheel-core/src/lib.rs
  - id: openwiki-source-a73b5d326c57ca7a9d7360c0
    resource: repo://crates/flywheel-core/src/workout.rs
  - id: openwiki-source-da5c773b8b2df6f0749bb4d6
    resource: repo://crates/flywheel-core/tests/import_fidelity.rs
  - id: openwiki-source-b6c85e8c18c457665d170ce0
    resource: repo://crates/flywheel-core/tests/legacy_conversion.rs
  - id: openwiki-source-d42c9620f4e0f98c98d25aa6
    resource: repo://crates/flywheel/examples/replay/main.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-358649a0eed544a7310c7414
    resource: repo://crates/flywheel/src/main.rs
  - id: openwiki-source-cbbb6d48b4e64b0c7095d3a6
    resource: repo://dev/test-run.sh
  - id: openwiki-source-c72dd1fbbcff209c49a4ad08
    resource: repo://docs/adr/0001-targets-are-percent-of-ftp-only.md
  - id: openwiki-source-43a1a1baf69160c35416a4f1
    resource: repo://docs/adr/0002-trainer-control-through-ftms-only.md
  - id: openwiki-source-7330a82482bc0b0728fca8ab
    resource: repo://docs/adr/0003-test-the-interface-by-driving-real-components.md
  - id: openwiki-source-0c529840ea5fcce732b32279
    resource: repo://docs/adr/0004-export-leaves-out-step-names-and-notes-and-says-so.md
  - id: openwiki-source-d2dbaede6a26ece897033297
    resource: repo://GLOSSARY.md
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# Flywheel Quickstart and Task Map

Flywheel is a Rust GTK 4/libadwaita app for GNOME that composes FTP-relative cycling workouts and rides them on a Bluetooth trainer. It maintains a library, runs ramp, 20-minute and 8-minute FTP tests, and imports and exports MRC, ERG and ZWO files. Source and tests are authoritative; this wiki is a task-oriented index. The project's vocabulary is in `GLOSSARY.md` and its four design decisions are in `docs/adr/`.

## Three crates

| Crate | Holds | Start at |
| --- | --- | --- |
| `crates/flywheel-core` | Workout and ride model, FTP tests, formats and stores; no GTK or Bluetooth dependency | [Workout and Block Model](domain/workout-model.md) |
| `crates/flywheel-trainer` | Trainer interfaces, FTMS client over BlueZ, fake and replay backends | [Trainer Abstraction](trainer/trainer-abstraction.md) |
| `crates/flywheel` | GTK app: window, composer, library, ride screen and trainer UI; `main` calls `flywheel::run()` | [Application Shell](app/application-shell.md) |

[Workspace Architecture](architecture/workspace-overview.md) explains the dependencies and boundaries. Production trainer control requires Linux BlueZ and a trainer supporting Bluetooth FTMS; see [FTMS Protocol and BlueZ Backend](trainer/ftms-bluez-backend.md).

## Workout and format orientation

The composer offers eight block choices. A workout is an ordered list of blocks, including editable custom steps and repeats. Steps can carry names, notes, cadence targets and an open-ended duration; power targets can be an FTP percentage, range or zone, while free ride has no power target. Legacy blocks are converted to editable steps when possible on entering the composer; blocks that cannot be converted stay in their original form. Changes to this model may also affect planning, persistence, the editor and file conversion.

Format support is not a promise that every workout can round-trip through every format. Imports reject files when workout settings would be changed or lost. Exports refuse unsupported ride settings, but may omit step names or notes and report the omissions. For example, MRC and ERG cannot represent free ride; ERG needs the rider's FTP for watts conversion. MRC and ERG layouts have not been checked against their format documentation, so other software may differ. Start with [Workout File Import and Export](persistence/workout-file-formats.md), including its fidelity tests, before changing conversion behavior.

## Where to go for a task

Paths below are relative to the repository root.

| If you are... | Read | Source starting points |
| --- | --- | --- |
| Changing a block, custom step, repeat, target, limit or profile | [Workout and Block Model](domain/workout-model.md) | `crates/flywheel-core/src/{block,workout,limits,duration,profile}.rs` |
| Changing the composer, library, step editor or chart | [Workout Library and Composer](app/composer-and-library.md) | `crates/flywheel/src/{composer,library,chart,transfer}.rs`; `crates/flywheel/tests/step_editor_ui.rs` |
| Changing FTP, an FTP test protocol or a built-in workout | [FTP and FTP Tests](domain/ftp-and-tests.md) | `crates/flywheel-core/src/{ftp,ftp_test,builtin}.rs` |
| Fixing ride state, planning, readings, power trace, viewport or reconnect policy | [Ride Engine](domain/ride-engine.md) | `crates/flywheel-core/src/{ride,readings,power_trace,power_log,viewport,reconnect}.rs` |
| Changing ride UI, trainer status or shutdown | [Ride Screen, Trainer Status and Screen Keeper](app/ride-screen.md) | `crates/flywheel/src/{ride_screen,ride,trainer_status,trainer_dialog,screen_keeper}.rs` |
| Changing startup, window, preferences or first-launch prompt | [Application Shell](app/application-shell.md) | `crates/flywheel/src/{lib,workspace,preferences,prompt,diagnostics}.rs` |
| Adding or fixing an import/export format or fidelity rule | [Workout File Import and Export](persistence/workout-file-formats.md) | `crates/flywheel-core/src/formats/`; `crates/flywheel-core/tests/{import_fidelity,export_fidelity}.rs`; `crates/flywheel/tests/import_export_ui.rs` |
| Changing settings, workout JSON or on-disk storage | [Settings and Workout Persistence](persistence/settings-and-workout-store.md) | `crates/flywheel-core/src/{settings,store,workout,workout_store}.rs` |
| Changing trainer contracts, adding a backend, or previewing without hardware | [Trainer Abstraction, Fake and Replay Backends](trainer/trainer-abstraction.md) | `crates/flywheel-trainer/src/{lib,backend,fake,replay}.rs`; `crates/flywheel/examples/replay/` |
| Working on FTMS bytes, BlueZ scanning, connection or log hygiene | [FTMS Protocol and BlueZ Backend](trainer/ftms-bluez-backend.md) | `crates/flywheel-trainer/src/{ftms,bluez}.rs` |
| Writing tests, using Broadway or reading coverage | [Test Strategy, Isolation and Coverage](testing/test-strategy.md) | `dev/{test-run,coverage}.sh`; `crates/flywheel/tests/` |
| Bumping a version, changing CI, release or Flatpak packaging | [CI, Versioning, Release and Flatpak Packaging](operations/ci-and-release.md) | `dev/{version,release_plan}.py`; `.github/workflows/ci.yml` |
| Committing, opening a PR or checking agent constraints | [Repository Conventions and Agent Rules](operations/repository-conventions.md) | `AGENTS.md`; `docs/` |

## Build, preview and checks

From the repository root, the README's Fedora setup installs Rust tooling, GTK 4, libadwaita and D-Bus, then starts the app:

```sh
sudo dnf install cargo rust clippy rustfmt gtk4-devel libadwaita-devel dbus-daemon
cargo run
```

To preview the real app without a trainer, run `cargo run --example replay` and choose **Replay trainer** in the trainer dialog. Optional `--replay RECORDING.csv` and `--speed FACTOR` arguments follow `--`; the default recording is synthetic. The preview uses a separate application ID and `flywheel-replay` settings and workout folders, not the rider's normal data. See the [trainer page](trainer/trainer-abstraction.md) and README for the CSV contract.

For the full checks:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

On Unix, Cargo runs test binaries through `dev/test-run.sh` with temporary XDG data, cache and config directories and a nonexistent session bus. UI tests start their own bus and Broadway display, requiring `gtk4-broadwayd` and `dbus-daemon` but not a desktop display. Prefer a focused test when it proves the change; for example, `cargo test --locked -p flywheel-core --test import_fidelity` exercises import fidelity. See [Test Strategy](testing/test-strategy.md) for isolation, fakes, coverage and system-bound limitations.

## Before you change anything

- Everything committed here is public: use placeholders and synthetic or anonymised fixtures. Agent-written commits require a `Co-Authored-By` trailer. See [Repository Conventions](operations/repository-conventions.md).
- Normally each PR or direct push to main gets exactly one version bump before committing: minor for a new feature or a change to what a user keeps, patch for other changes. Renovate and the OpenWiki update workflow are exceptions. See [CI and Release](operations/ci-and-release.md) for the version tool, release and packaging rules.
- OpenWiki is optional just-in-time context; use the relevant page when needed and verify decisions against source and tests. `AGENTS.md` describes retrieval and generated-page maintenance.
