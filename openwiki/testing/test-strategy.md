---
type: testing
title: Test Strategy, Isolation and Coverage
description: How Flywheel tests core logic, trainer seams and real UI components, isolates test execution, injects time and hardware, and measures local coverage.
tags: [testing, broadway, relm4, harness, fake-trainer, replay, isolation, coverage, tarpaulin, adr-0003]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-164e2da859b5277df81c7d94
    resource: repo://.github/workflows/ci.yml
  - id: openwiki-source-56d384abc655edff5628325d
    resource: repo://coverage-ratchet.txt
  - id: openwiki-source-2ced06e101da97b567c6283a
    resource: repo://crates/flywheel-core/Cargo.toml
  - id: openwiki-source-0cf05a1772553798d0bfa81f
    resource: repo://crates/flywheel-core/tests/isolation.rs
  - id: openwiki-source-63b50a6123f4373d1a5f7a9b
    resource: repo://crates/flywheel-trainer/src/backend.rs
  - id: openwiki-source-4d1a27f20679d315a1a8d46c
    resource: repo://crates/flywheel-trainer/src/fake.rs
  - id: openwiki-source-0e6c92d2a266e8e9b3772976
    resource: repo://crates/flywheel-trainer/src/replay.rs
  - id: openwiki-source-4aaa1c8c46a0ce017d11f18a
    resource: repo://crates/flywheel-trainer/tests/fake_backend.rs
  - id: openwiki-source-74fb5f65226fbbfe4969b88b
    resource: repo://crates/flywheel/Cargo.toml
  - id: openwiki-source-d42c9620f4e0f98c98d25aa6
    resource: repo://crates/flywheel/examples/replay/main.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-db91a674a2eae93b0b85ac22
    resource: repo://crates/flywheel/src/ride.rs
  - id: openwiki-source-f1686c56d298f4d04cebb9ab
    resource: repo://crates/flywheel/tests/common/app.rs
  - id: openwiki-source-434e9d2f7ef23265f190642a
    resource: repo://crates/flywheel/tests/common/ui.rs
  - id: openwiki-source-05b050ec480ffdca0ad7d4de
    resource: repo://crates/flywheel/tests/common/widgets.rs
  - id: openwiki-source-8499e9c11d2bbdd1cb8f64d2
    resource: repo://crates/flywheel/tests/diagnostics_stderr.rs
  - id: openwiki-source-9c22c0a1d9b86af9743b914f
    resource: repo://crates/flywheel/tests/ftp_test_ui.rs
  - id: openwiki-source-8bfa5eff3df0906efe1ed383
    resource: repo://crates/flywheel/tests/import_export_ui.rs
  - id: openwiki-source-c81c5a11486d0d583d05ba30
    resource: repo://crates/flywheel/tests/replay_sample.rs
  - id: openwiki-source-65075937ee2dfd3c7a64849f
    resource: repo://crates/flywheel/tests/ride_ui.rs
  - id: openwiki-source-a6f1a21f2e60c27186c69566
    resource: repo://crates/flywheel/tests/step_editor_ui.rs
  - id: openwiki-source-9ed0c4ec074831dd0fd0372b
    resource: repo://dev/coverage.sh
  - id: openwiki-source-cbbb6d48b4e64b0c7095d3a6
    resource: repo://dev/test-run.sh
  - id: openwiki-source-7330a82482bc0b0728fca8ab
    resource: repo://docs/adr/0003-test-the-interface-by-driving-real-components.md
  - id: openwiki-source-b3fe9d6af6cfaa7474da6010
    resource: repo://docs/adr/0006-only-the-ramp-test-ships.md
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
  - id: openwiki-source-a9508f162628e3bc4f135bee
    resource: repo://tarpaulin.toml
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---

# Test Strategy, Isolation and Coverage

Flywheel follows [ADR 0003](../../docs/adr/0003-test-the-interface-by-driving-real-components.md): build the real relm4 components under a Broadway display and drive their widgets, replacing the trainer behind the `Trainer` seam. Logic that needs no widgets lives in `flywheel-core` and is tested without GTK. Real Bluetooth behavior requires a manual check against a trainer; see [FTMS over BlueZ](../trainer/ftms-bluez-backend.md). For CI and the crate split, see [CI and Release](../operations/ci-and-release.md) and [Workspace Architecture](../architecture/workspace-overview.md).

## The layers

| Layer | Where | What it checks |
| --- | --- | --- |
| Core logic | `crates/flywheel-core/tests/` | Workout model, limits and editing, profile, ride engine, FTP analysis, power logs and traces, stores, and import and export formats. The crate has no GTK dependency and uses `tempfile` as its test-only dependency. See [Ride Engine](../domain/ride-engine.md) and [Workout File Formats](../persistence/workout-file-formats.md). |
| Trainer seam | `crates/flywheel-trainer/tests/` | Fake backend and trainer, replay parsing and playback, and `Trainer` API rules. See [Trainer Abstraction](../trainer/trainer-abstraction.md). |
| Interface | `crates/flywheel/tests/` | Real window, library, composer, ride page, graphs, FTP test, trainer controls, import and export, window state and diagnostics. UI tests need `dbus-daemon` and `gtk4-broadwayd` on `PATH`. |

The ADR favors component tests because defects can lie in wiring between widgets, components and commands, not just extracted logic. It rejects rendered-frame replay as a substitute: a frame does not show what a control does when pressed. App behavior changes should have a Broadway interface test; see [Repository Conventions](../operations/repository-conventions.md).

## Isolation: `dev/test-run.sh`

[`.cargo/config.toml`](../../.cargo/config.toml) sets `dev/test-run.sh` as the runner for every Unix target. The script recognizes test binaries by a path under `deps` or `build/<package>/<hash>/out`; other binaries, such as the app started with `cargo run`, are exec'd unchanged. For a test binary it:

1. Creates a temporary directory and sets `XDG_DATA_HOME`, `XDG_CACHE_HOME` and `XDG_CONFIG_HOME` inside it before the binary starts. GLib reads these paths once on first use.
2. Points `DBUS_SESSION_BUS_ADDRESS` to a nonexistent socket in that directory, preventing access to the developer's session bus or keyring.
3. Runs the binary, removes the directory and returns its exit status.

[`isolation.rs`](../../crates/flywheel-core/tests/isolation.rs) checks that all three XDG paths are under the temporary directory and the bus is a nonexistent Unix socket there. It fails with a `cargo test` hint when the environment is missing. This protects the developer's [settings and workout files](../persistence/settings-and-workout-store.md); the UI harness subsequently creates a separate private bus for tests that need one.

```mermaid
flowchart TD
    Cargo["Cargo on Unix"] --> Runner["dev/test-run.sh"]
    Runner --> Check{"Test binary path?"}
    Check -->|No| Direct["Exec unchanged"]
    Check -->|Yes| Scratch["Temporary XDG paths and dead bus"]
    Scratch --> Binary["Run test binary"]
    Binary --> Harness{"UI harness used?"}
    Harness -->|Yes| Private["Private bus and Broadway display"]
    Harness -->|No| Finish["Exit test binary"]
    Private --> Finish
    Finish --> Cleanup["Remove runner directory and return status"]
```

The runner isolates each recognized test binary; UI binaries additionally create their own display and bus.

## The interface-test harness

The shared harness is [`crates/flywheel/tests/common/`](../../crates/flywheel/tests/common/): `ui.rs`, `widgets.rs` and `app.rs`. Test binaries that use it declare `mod common;`. [`harness.rs`](../../crates/flywheel/tests/harness.rs) tests the harness with a small relm4 counter, widget finders, a click and a wait for the changed label.

### One GTK thread, a private bus and a private display

GTK belongs to its initializing thread, while libtest runs tests on separate threads. The first test in a binary starts one GTK thread; `run(|ui| ...)` queues each test body there and waits for its result. Jobs run serially. A panic is caught and re-raised in the calling test, and windows left open are destroyed after each job. The bus and display have 10 seconds to start, each job has 60 seconds once started, and a queued job has 600 seconds to be picked up.

On first use, the GTK thread:

1. Checks for `dbus-daemon` and `gtk4-broadwayd` and fails with an install hint if either is missing.
2. Creates an owner-only per-process folder and sets the XDG folders, `XDG_RUNTIME_DIR` and `GSETTINGS_BACKEND=memory`; it asserts that GLib resolves its folders into that directory.
3. Starts a watchdog shell with a cleared environment. It runs a private session bus with no service directories and a Broadway display on a free loopback port. When the test process exits and closes the watchdog's stdin, the watchdog stops both daemons and removes their folder.
4. Waits for the bus and display to answer, selects the Broadway backend and Cairo renderer, removes `DISPLAY` and `WAYLAND_DISPLAY`, then initializes GTK and libadwaita. Cairo avoids Broadway client drops seen with the default renderer on some hosts.
5. Registers a non-unique application under a test ID distinct from Flywheel's application ID, so it cannot meet a running Flywheel instance.

`Ui::launch::<C>(init)` builds and starts a component; retain its connector because dropping it stops the component. `Ui::wait_until(deadline, done)` pumps GLib until a condition holds or the deadline expires and reports success; `Ui::pump_for(duration)` pumps for a fixed time. Prefer waiting for observable state over sleeping in tests.

### Finders and app helpers

`widgets.rs` finds what the rider can see: a label counts only when shown, and `click` fails for a hidden or insensitive button. Key presses go through the target's real key controller. Finders cover labels, buttons, menus, rows and the ride page. `app.rs` provides temporary settings and workout paths, a real `MainWindow` launcher, workout builders and real `WorkoutStore` readers and writers, and helpers for opening Preferences through the primary menu. `write_valid_settings` writes FTP 200 to avoid the first-launch prompt. The default launcher uses a fake backend, monotonic clock and counting screen keeper; ride tests supply their own manual clock.

## Injecting the outside world

`MainWindowInit` carries the settings path, workouts folder, trainer backend, ride clock and screen keeper. Production supplies the BlueZ backend, system clock and desktop idle inhibit; tests substitute the dependencies they need. See [Application Shell](../app/application-shell.md).

- **Trainer:** `FakeTrainer` implements `Trainer` without Bluetooth. Tests inject readings, drop the connection, refuse control or remove features, then inspect accepted commands, targets and grades. It requires a connection, advertised feature where applicable, and granted control before accepting requests; a dropped connection releases control.
- **Backend:** `FakeBackend` adds trainers and exposes a snapshot of those with a system connection. Tests can change system-link or Bluetooth availability, refuse control, fail the next connections and count connection attempts. Connecting creates a logical fake and runs the shared preparation checks: missing required power features or refused control disconnect the logical trainer without ending the system link. [`fake_backend.rs`](../../crates/flywheel-trainer/tests/fake_backend.rs) checks those failures, successful control, Bluetooth unavailability and link loss. It does not count scans; the current API lists a snapshot rather than scanning for new devices.
- **Time:** A ride reads `RideClock`. Production uses `MonotonicClock`; [`ride_ui.rs`](../../crates/flywheel/tests/ride_ui.rs) advances `ManualClock` explicitly and pumps the main loop so the timer observes it. A multi-minute ride need not take minutes of wall time. `ride_clock.rs` checks the real clock starts near zero and does not run backwards.
- **Screen:** `CountingKeeper` counts live holds, allowing tests to check whether a ride holds the screen awake. Dropping a hold decrements the count.

## Replay: previewing without a trainer

The replay backend offers one trainer and plays a recorded CSV ride only while it is running. Pause holds the recording, stop rewinds it, and the recording loops at its end. The app's replay example runs the real interface with `cargo run --example replay -- [--replay RECORDING.csv] [--speed FACTOR]`. `crates/flywheel-trainer/tests/replay.rs` covers parsing and playback timing; `crates/flywheel/tests/replay_sample.rs` ensures the bundled recording parses, lasts ten minutes and includes a gap of at least ten seconds for previewing missing readings.

## Focused tests

- `main_window.rs`, `ftp_ui.rs`, `window_size_ui.rs` and `library_ui.rs` exercise the window, first-launch FTP and Preferences, remembered window state, and library listing, deletion and Undo.
- `composer_ui.rs`, `step_editor_ui.rs`, `chart_ui.rs` and `ride_graph_ui.rs` cover workout editing, the step editor and profile and ride graphs; see [Workout Library and Composer](../app/composer-and-library.md).
- `ride_ui.rs` drives countdown, blocks, pause and resume, stop, completion, leaving and trainer loss with the fake and manual clock. `trainer_ui.rs` exercises the trainer status and dialog against the fake and temporary settings. See [Ride Screen](../app/ride-screen.md).
- `ftp_test_ui.rs` covers the read-only ramp test and editable duplicate, its ride, score dialog, power shortfall and leaving without a score. It uses a manual clock and fake readings; see [FTP Value and FTP Test Protocols](../domain/ftp-and-tests.md).
- `import_export_ui.rs` exercises import and export through the real window, including the summary. The native file chooser itself is not driven: tests send `MainInput::ImportFiles` or `MainInput::ExportWorkout` in place of the chosen paths. Native dialogs need manual verification.
- `diagnostics.rs`, `trainer_diagnostics.rs` and `diagnostics_stderr.rs` cover diagnostics. The stderr test has its own binary because the global logger can be installed only once per process. `trainer_seam.rs` drives a fake through the `Trainer` trait without a window; `app_data.rs` checks application ID consistency across desktop resources.

## Coverage: `dev/coverage.sh` and the ratchet

Coverage is measured locally, not in CI: the test job is already close to the runner's disk limit, and tarpaulin rebuilds test binaries with full debug information. [`dev/coverage.sh`](../../dev/coverage.sh) requires `cargo-tarpaulin` and `jq`, locks `$HOME/.cache/flywheel-cargo.lock` to serialize runs, and uses [`tarpaulin.toml`](../../tarpaulin.toml). The configuration measures the workspace, uses two jobs and `--locked`, writes JSON under `target/coverage`, and excludes `crates/flywheel/src/main.rs`, which only calls `flywheel::run`.

Tarpaulin runs binaries itself, bypassing Cargo's runner. The script therefore supplies temporary XDG paths and a dead bus for the run; `isolation.rs` guards this too. After a successful run, the script reports per-file coverage and totals library `src` lines separately from test-file lines. The example is in neither total. It lists `crates/flywheel-trainer/src/bluez.rs` and `crates/flywheel/src/screen_keeper.rs` separately as hardware/system-bound files excluded from the library total. The exclusion is by whole file; system-bound code in otherwise testable files remains a coverage gap. BlueZ also contains a few pure unit tests, but actual adapter and trainer behavior and desktop idle inhibition require manual verification.

[`coverage-ratchet.txt`](../../coverage-ratchet.txt) records a local reference of **93.04%**, or 5,972 of 6,419 library lines. The older 97.42% was measured on a different, smaller library. CI does not enforce the reference: compare a local run with the file's last line and raise it by hand when a change raises the total.

## Running the tests

Run `cargo test` for the suite, or narrow the feedback loop, for example:

```sh
cargo test -p flywheel-core --test ride
cargo test -p flywheel-trainer --test fake_backend
cargo test -p flywheel --test ride_ui
```

On Unix, Cargo automatically uses the isolation runner. UI tests require `dbus-daemon` and `gtk4-broadwayd` but no developer display or session bus. CI installs both and runs `cargo test --locked --no-fail-fast --jobs 2`; limiting parallel jobs avoids exhausting memory while linking the many app test binaries. Run `dev/coverage.sh` separately for local coverage.
