---
type: quickstart
title: Flywheel Quickstart and Task Map
description: Set up and validate the Flywheel workspace, then route application, domain, trainer, persistence and release tasks to the relevant wiki pages.
tags: [quickstart, overview, task-map, navigation]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-15T04:19:22.990Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-164e2da859b5277df81c7d94
    resource: repo://.github/workflows/ci.yml
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-29a58202efe8ffeb3eec398b
    resource: repo://crates/flywheel-core/src/formats/mod.rs
  - id: openwiki-source-47c14eac5d13fa6e2ac5c498
    resource: repo://crates/flywheel-core/src/lib.rs
  - id: openwiki-source-d42c9620f4e0f98c98d25aa6
    resource: repo://crates/flywheel/examples/replay/main.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-358649a0eed544a7310c7414
    resource: repo://crates/flywheel/src/main.rs
  - id: openwiki-source-cbbb6d48b4e64b0c7095d3a6
    resource: repo://dev/test-run.sh
  - id: openwiki-source-af21b0ad95d49823eaa9fe49
    resource: repo://docs/adr/0005-use-system-bluetooth-connections.md
  - id: openwiki-source-f53dff4af8904e7fd9b45752
    resource: repo://docs/adr/0007-offer-standard-power-zones.md
  - id: openwiki-source-d2dbaede6a26ece897033297
    resource: repo://GLOSSARY.md
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
generated: { by: "openwiki/0.9.0", at: "2026-12-15T04:19:22.990Z" }
---

# Flywheel Quickstart and Task Map

Flywheel is a Rust GTK 4 and libadwaita app for GNOME. It composes bike workouts with FTP-relative power targets, keeps a workout library, rides workouts on a Bluetooth trainer, runs a ramp FTP test, and imports and exports MRC, ERG and ZWO files. Imports and exports are refused when settings cannot be preserved. The project's vocabulary is in [GLOSSARY.md](../GLOSSARY.md), and design decisions are in [docs/adr/](../docs/adr/). Source and tests are authoritative; this wiki is an index into them.

## Set up and validate

From the repository root, on Fedora:

```sh
sudo dnf install cargo rust clippy rustfmt gtk4-devel libadwaita-devel dbus-daemon
cargo run
```

The workspace version is `0.6.3` and it requires Rust 1.95 or newer; its GTK and libadwaita features require GTK 4.14 and libadwaita 1.8 or newer. `cargo run` starts the normal app with your usual settings and workout data; the test isolation described below does not apply to it. For real trainer control, Linux needs BlueZ and a trainer supporting Bluetooth FTMS. Connect it in GNOME Settings → Bluetooth, then select it using Flywheel's trainer button. See the [README](../README.md#requirements) for troubleshooting and installation alternatives.

To preview without hardware, run `cargo run --example replay` and choose **Replay trainer** in the trainer dialog. It uses a synthetic recording by default and keeps separate replay settings and workouts. See the [README](../README.md#previewing-a-ride-without-a-trainer) for custom recordings and speed options.

Start with the narrowest test that proves the change, retaining complete failure output. The standard checks are:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

On Unix, Cargo runs test binaries through `dev/test-run.sh`, which supplies temporary XDG folders and a nonexistent session bus; UI tests start a private bus and Broadway display, so they also need `dbus-daemon` and `gtk4-broadwayd`. Real system integrations still need manual verification. See [Test Strategy](testing/test-strategy.md) and [CI and Release](operations/ci-and-release.md) for focused tests, coverage and CI-specific checks.

## Three crates

| Crate | Responsibility | Start at |
| --- | --- | --- |
| `crates/flywheel-core` | Workout and ride logic, FTP analysis, formats and stores; no GTK or Bluetooth dependency | [Workout Model](domain/workout-model.md) |
| `crates/flywheel-trainer` | `Trainer` and `TrainerBackend` contracts, FTMS over BlueZ, and fake and replay backends | [Trainer Abstraction](trainer/trainer-abstraction.md) |
| `crates/flywheel` | GTK 4 and libadwaita app, including the window, composer, library and ride screen; its binary calls `flywheel::run()` | [Application Shell](app/application-shell.md) |

[Workspace Architecture](architecture/workspace-overview.md) explains the boundaries and how the crates work together.

## Where to go for a task

Paths below are relative to the repository root.

| Task | Read | Source starting point |
| --- | --- | --- |
| Change a block, limit or workout representation | [Workout Model](domain/workout-model.md) | `crates/flywheel-core/src/{block,workout,limits,duration,profile}.rs` |
| Change FTP, zones, the ramp test or built-in workouts | [FTP and Tests](domain/ftp-and-tests.md) | `crates/flywheel-core/src/{ftp,ftp_test,builtin,zones}.rs` |
| Fix ride state, planning, readings, power trace or viewport | [Ride Engine](domain/ride-engine.md) | `crates/flywheel-core/src/{ride,readings,power_trace,power_log,viewport}.rs` |
| Change the ride screen, trainer status or reconnection | [Ride Screen](app/ride-screen.md) | `crates/flywheel/src/{ride_screen,ride,trainer_status,trainer_dialog,screen_keeper}.rs` |
| Change the composer, library or profile chart | [Composer and Library](app/composer-and-library.md) | `crates/flywheel/src/{composer,library,chart,transfer}.rs` |
| Change startup, preferences, navigation or the first-launch prompt | [Application Shell](app/application-shell.md) | `crates/flywheel/src/{lib,workspace,preferences,prompt,diagnostics}.rs` |
| Add or fix MRC, ERG or ZWO import/export | [Workout Import and Export](persistence/workout-file-formats.md) | `crates/flywheel-core/src/formats/` |
| Change saved settings or workouts | [Settings and Workout Store](persistence/settings-and-workout-store.md) | `crates/flywheel-core/src/{settings,store,workout_store}.rs` |
| Change trainer contracts, add a backend, or use fake/replay trainers | [Trainer Abstraction](trainer/trainer-abstraction.md) | `crates/flywheel-trainer/src/{lib,backend,fake,replay}.rs`, `crates/flywheel/examples/replay/` |
| Change FTMS, BlueZ connections or Bluetooth log hygiene | [FTMS and BlueZ Integration](trainer/ftms-bluez-backend.md) | `crates/flywheel-trainer/src/{ftms,bluez}.rs` |
| Write or run tests, use Broadway or inspect coverage | [Test Strategy](testing/test-strategy.md) | `dev/{test-run,coverage}.sh`, `crates/flywheel/tests/` |
| Change CI, versioning, release or Flatpak packaging | [CI and Release](operations/ci-and-release.md) | `dev/{version,release_plan}.py`, `.github/workflows/ci.yml` |
| Check agent, contribution, privacy or design conventions | [Repository Conventions](operations/repository-conventions.md) | `AGENTS.md`, `docs/` |

## Before you change anything

- Everything committed here is public: use placeholders and synthetic or anonymised fixtures. Follow [AGENTS.md](../AGENTS.md) for agent-written commits and the human-written Flatpak manifest requirement.
- A normal pull request gets exactly one version bump: minor for a new feature or change to what a user keeps, patch for everything else. Renovate and OpenWiki update workflow pull requests are exceptions; see [CI and Release](operations/ci-and-release.md).
- OpenWiki is optional, just-in-time context. When retrieval tools are available, use them for relevant sections; otherwise follow this task map. Verify important details in source and tests, and follow the documented update process rather than hand-editing generated pages unless explicitly asked.
