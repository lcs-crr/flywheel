---
type: testing
title: Test Strategy, Isolation and Coverage
description: How Flywheel tests GTK-free domain logic, trainer seams and real GTK components, isolates tests from the developer's environment, injects time and hardware, and measures local coverage.
tags: [testing, broadway, relm4, harness, fake-trainer, replay, isolation, coverage, tarpaulin, adr-0003]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-56d384abc655edff5628325d
    resource: repo://coverage-ratchet.txt
  - id: openwiki-source-2ced06e101da97b567c6283a
    resource: repo://crates/flywheel-core/Cargo.toml
  - id: openwiki-source-9deef22a95c94660f95966a6
    resource: repo://crates/flywheel-core/tests/export_fidelity.rs
  - id: openwiki-source-da5c773b8b2df6f0749bb4d6
    resource: repo://crates/flywheel-core/tests/import_fidelity.rs
  - id: openwiki-source-0cf05a1772553798d0bfa81f
    resource: repo://crates/flywheel-core/tests/isolation.rs
  - id: openwiki-source-73ec30728355e87e80d01946
    resource: repo://crates/flywheel-core/tests/ride.rs
  - id: openwiki-source-4d1a27f20679d315a1a8d46c
    resource: repo://crates/flywheel-trainer/src/fake.rs
  - id: openwiki-source-0e6c92d2a266e8e9b3772976
    resource: repo://crates/flywheel-trainer/src/replay.rs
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
  - id: openwiki-source-8bfa5eff3df0906efe1ed383
    resource: repo://crates/flywheel/tests/import_export_ui.rs
  - id: openwiki-source-c81c5a11486d0d583d05ba30
    resource: repo://crates/flywheel/tests/replay_sample.rs
  - id: openwiki-source-cc5f03ce02e38fe5ae288a91
    resource: repo://crates/flywheel/tests/ride_graph_ui.rs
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
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
  - id: openwiki-source-a9508f162628e3bc4f135bee
    resource: repo://tarpaulin.toml
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# Test Strategy, Isolation and Coverage

Flywheel's tests follow ADR 0003: test the interface by building the real relm4 components under a Broadway display and driving them through their widgets, with the trainer replaced by a scriptable fake behind the `Trainer` trait. Logic that needs no widgets lives in `flywheel-core` and is tested there without GTK. Real Bluetooth is checked by hand against a real trainer ([FTMS over BlueZ](../trainer/ftms-bluez-backend.md)). This page covers the layers, isolation, shared harness and local coverage tooling. How CI runs the suite is in [CI, Versioning, Release and Flatpak Packaging](../operations/ci-and-release.md), and the crate split is in [Workspace Architecture](../architecture/workspace-overview.md).

## The layers

| Layer | Where | What it needs | What it checks |
| --- | --- | --- | --- |
| Core logic | `crates/flywheel-core/tests/` | `tempfile` as a test dependency | workout model, limits and editing, profile, ride clock and engine, FTP and the built-in tests, power logs and traces, stores, import and export formats ([Workout and Block Model](../domain/workout-model.md), [Ride Engine](../domain/ride-engine.md), [Workout File Import and Export](../persistence/workout-file-formats.md)) |
| Trainer seam | `crates/flywheel-trainer/tests/` | `tokio` with `macros` and `rt` | the fake backend and trainer, the replay recording and playback, and the small rules of the `Trainer` API ([Trainer Abstraction](../trainer/trainer-abstraction.md)) |
| Interface | `crates/flywheel/tests/` and shared `common/` helpers | `dbus-daemon` and `gtk4-broadwayd` on `PATH` | the real window, library, composer and step editor, ride page, chart, FTP tests, trainer button, import and export, window size and diagnostics |

The core crate has no GTK dependency, so its tests are plain Rust tests that run anywhere. The interface tests are what the ADR is about: defects can lie in the wiring between widgets, components and commands rather than in extracted logic. Recording and replaying rendered frames was rejected because a frame says nothing about what a control does when pressed. A behaviour change in the app crate therefore comes with a Broadway interface test ([Repository Conventions](../operations/repository-conventions.md)).

### Focused step, ride and fidelity tests

`crates/flywheel-core/tests/ride.rs` constructs workouts and advances the ride with explicit durations, asserting state and the ordered trainer commands without GTK or hardware. Its open-ended cases check that the planned duration remains an estimate: the ride stays on the step past it and keeps its timeline position at the estimate until `advance_step`. Tests cover advancing within repeats, skipping remaining stepped-ramp stages, holding ramp endpoints and simulation mode, deferring the next target while paused, and stopping on the last step. A range with a fractional midpoint is checked at the actual FTP-derived wattage.

`export_fidelity.rs` round-trips representative ZWO, MRC and ERG exports through import, converting legacy blocks to steps as the composer does before comparing. It verifies that representable behavior survives, while missing step names and notes are explicitly reported. Separate cases reject changes to behavior or settings, such as power ranges, zones, open-ended steps, unsupported repeats or inexact point-file durations; metadata-loss notes must not mask the actual error. `import_fidelity.rs` likewise checks refusal of inputs that would silently change the workout, alongside representable imports.

## Isolation: `dev/test-run.sh`

`.cargo/config.toml` sets `dev/test-run.sh` as the `runner` for every Unix target, so cargo launches each binary it built through that script. The script only changes anything for a test binary, recognised by a path under a `deps` folder or, in newer cargo's layout, under `build/<package>/<hash>/out`; anything else, such as the app started with `cargo run`, is exec'd unchanged. For a test binary it:

- makes a temporary folder with `mktemp -d` and points `XDG_DATA_HOME`, `XDG_CACHE_HOME` and `XDG_CONFIG_HOME` into it, because GLib reads those folders once on first use and so they must be set before the binary starts;
- points `DBUS_SESSION_BUS_ADDRESS` at a socket path inside that folder that does not exist, so a test can never reach the developer's session bus (or keyring);
- runs the test binary, removes the folder afterwards and exits with the binary's own status.

The result is that settings and workout files a test writes never touch the developer's real ones ([Settings and Workout Persistence](../persistence/settings-and-workout-store.md)). `crates/flywheel-core/tests/isolation.rs` guards the mechanism itself: it fails if the three XDG folders are not under the temporary folder, or if the session bus address is not a Unix socket path under it that does not exist, and its panic message says to run the tests with `cargo test` so the runner is used.

## The interface-test harness

The harness is `crates/flywheel/tests/common/` (`ui.rs`, `widgets.rs`, `app.rs`) and each test binary that needs it declares `mod common;`. `harness.rs` is the test of the harness itself: a tiny relm4 counter component, a finder for its button and label, a click, and a wait for the changed label.

### One GTK thread, a private bus and a private display

GTK belongs to the thread that starts it, but libtest runs each test on its own thread. So the first test in a binary starts a single GTK thread, and `run(|ui| ...)` sends each test's body to it as a job and waits for the answer. Jobs run one at a time on that thread, a panic inside a test is caught there and re-raised in the calling test so the right test fails, and every window the test left open is destroyed afterwards so the next test starts clean. Three deadlines apply: 10 seconds for the bus and display to start, 60 seconds from the moment a job starts (past which GTK is considered stuck), and 600 seconds for a job to be picked up from the queue, since tests share the one thread and the wait grows with the number of tests.

On first use the thread starts the environment, in this order:

1. It checks that `dbus-daemon` and `gtk4-broadwayd` are on `PATH` and fails with an install hint if not.
2. It creates a folder named with the process ID, owner-only, so test binaries running at the same time never share one, and sets the XDG folders, `XDG_RUNTIME_DIR` and `GSETTINGS_BACKEND=memory` (which keeps GSettings away from dconf) inside it, then asserts that GLib's own cache, config, data and runtime folders resolve into it.
3. It starts a small watchdog shell, with a cleared environment so the developer's own sockets and displays are out of reach, that runs a private `dbus-daemon` (a session bus with no service directories, so nothing can be activated on it) and `gtk4-broadwayd` on a free loopback port. The watchdog stops both and removes the folder when its standard input closes, which is when the test process exits. The Cairo renderer is selected because the default one makes `gtk4-broadwayd` drop the client mid-test on some hosts.
4. It waits until the bus accepts a connection and the display answers an HTTP request, then sets `DBUS_SESSION_BUS_ADDRESS`, `GDK_BACKEND=broadway` and `BROADWAY_DISPLAY`, removes `DISPLAY` and `WAYLAND_DISPLAY`, and initialises GTK and libadwaita.
5. It registers a non-unique application under a **test application ID that is not the app's own**, so a running Flywheel can never meet it, and hands it to relm4 the way the app's own startup does.

`Ui::launch::<C>(init)` builds a component and starts it (the caller keeps the connector, since dropping it stops the component), `Ui::wait_until(deadline, done)` pumps GLib's main loop until a condition becomes true or the deadline passes and returns whether it did, and `Ui::pump_for(duration)` pumps for a fixed time so that whatever is due happens. Tests assert with `wait_until` rather than by sleeping.

### Finders that read what the rider sees

`widgets.rs` finds widgets only as the rider would: a label counts when it is shown, and a button can be pressed only when it is shown and sensitive. `click` fails the test if the button is hidden or insensitive instead of pressing it anyway, and key presses go through the real key controller of the target. Finders exist for labels, buttons (also by label or by tooltip), menu buttons, entry rows, combo rows, action rows and the ride page, with helpers to press Escape on a ride page. `app.rs` adds the app-level helpers: the settings and workouts paths of a test, `write_valid_settings` (an FTP of 200, so the first-launch prompt does not cover the window), `launch` of the real `MainWindow`, workout builders and savers that go through the real `WorkoutStore`, readers of what was saved, the FTP entry in Preferences, and `choose_preferences`, which opens Preferences through the primary menu's first item the way the rider does.

For saved workouts, `saved_block_list` preserves the full blocks for assertions. The convenience `saved_blocks` accepts legacy steady blocks and custom steps with a single percentage target, returning their percentage and planned duration; it deliberately panics for ranges, repeats, ramps and other shapes. Use the full block list when testing those settings rather than flattening away what matters.

## Injecting the outside world

`MainWindowInit` is the app's seam: it carries the settings path, the workouts folder, the trainer backend, the ride clock and the screen keeper, and the app passes the real ones where tests pass substitutes ([Application Shell](../app/application-shell.md)).

- **Trainer.** Tests pass `FakeBackend` from `flywheel-trainer`. A `FakeTrainer` implements `Trainer` with no Bluetooth, and tests inject readings, drop the connection, refuse control, remove features and then inspect what the ride asked of it (the commands and targets it was sent). The fake backend lets a test add trainers, show them, fail the next connects, set Bluetooth availability and read the number of scans and connection attempts ([Trainer Abstraction](../trainer/trainer-abstraction.md)).
- **Time.** A ride reads its time from the `RideClock` trait. The app uses `MonotonicClock`; ride tests use a `ManualClock` that moves only when the test advances it and then pump the main loop briefly so the ride's timer sees the new time, so a ride takes no real time ([Ride Engine](../domain/ride-engine.md)). `ride_clock.rs` checks that the real clock starts near zero and never runs backwards.
- **Screen.** `app.rs` supplies a `CountingKeeper` that counts the live holds, so a test can see whether the screen is being held awake during a ride.

## Replay: previewing the interface without a trainer

`flywheel-trainer` also has a replay backend that plays a recorded ride from a CSV file through a single offered trainer, only while the trainer is running (a pause holds the recording and a stop rewinds it). The `replay` example in the app crate runs the real app on it (`cargo run --example replay -- [--replay RECORDING.csv] [--speed FACTOR]`). `crates/flywheel/tests/replay_sample.rs` keeps the bundled sample recording readable: it must parse, last ten minutes, and contain a gap of at least ten seconds so the missing-reading handling can be previewed, so a change to the recording format cannot leave the example failing at start-up. `flywheel-trainer/tests/replay.rs` covers parsing and playback timing.

## What each interface test file covers

- `main_window.rs`, `ftp_ui.rs`, `window_size_ui.rs`, `library_ui.rs`: the title and opening size, the first-launch FTP prompt and Preferences, remembered window size and maximized state, and the library's empty state, list with total times, unreadable-file line, deletion with Undo and a second window on the same folder.
- `composer_ui.rs`, `step_editor_ui.rs`, `chart_ui.rs`, `ride_graph_ui.rs`: the composer, step settings and their persistence, profile chart and ride graph ([Workout Library and Composer](../app/composer-and-library.md)). Step editor tests save and reopen ranges, zones, names, notes, cadence and open-ended settings, reject invalid edits without corrupting the saved file, and ride representative steps against a fake trainer. The graph test checks that an open-ended step uses its planned duration as the estimate and that its position holds at that boundary.
- `ride_ui.rs`, `trainer_ui.rs`: the ride page (Ride buttons, countdown, blocks, pause and resume, stop, completion, leaving and a lost trainer) against the fake trainer with a manual clock, and the trainer status button and its dialog against the fake backend and settings files in temporary folders, with the error texts written out in the test so a wording change fails it ([Ride Screen](../app/ride-screen.md)). Open-ended ride tests check the displayed step, notes, cadence and range target, then advance to the next step or complete the ride and stop the trainer.
- `ftp_test_ui.rs`, `eight_minute_test_ui.rs`, `twenty_minute_test_ui.rs`: the built-in FTP tests ridden from their library row to the score dialog that offers a new FTP, including the pauses and shortfalls that void a test, with a manual clock so a 35 or 49 minute ride takes seconds ([FTP Value and FTP Test Protocols](../domain/ftp-and-tests.md)).
- `import_export_ui.rs`: import and export through the real window, including the summary dialog, actual file contents, export success and failure messages. The tests deliver selected paths through `MainInput` rather than driving the system file chooser. They check that successful exports report omitted names, but unsupported settings or write failures produce the real error and no successful-export message or file.
- `diagnostics.rs`, `trainer_diagnostics.rs`, `diagnostics_stderr.rs`: the diagnostics lines. The last file installs the global logger, which can be set only once per process, so it holds the only test that does and is a binary of its own.
- `trainer_seam.rs`: the fake trainer driven through the `Trainer` trait object with no window.
- `app_data.rs`: the desktop entry, metainfo and icon resources agree on the application ID.

## Coverage: `dev/coverage.sh` and the ratchet

Coverage is measured **locally only**: CI does not run it, because the test job already runs close to the runner's disk limit and tarpaulin rebuilds every test binary with full debug information. `dev/coverage.sh` is the entry point. It needs `cargo-tarpaulin` and `jq` (and says so if either is missing), takes a lock on a file in the cache folder so only one coverage run happens on the machine at a time, and runs `cargo tarpaulin` configured by `tarpaulin.toml`: workspace-wide (the workspace has no root package, so without that tarpaulin would measure nothing), two jobs as CI uses, `--locked`, JSON output into `target/coverage`, and `crates/flywheel/src/main.rs` excluded because it only calls `flywheel::run`.

Tarpaulin runs the test binaries itself, so the cargo runner does not apply. The script therefore sets the same temporary XDG folders and dead session bus that `dev/test-run.sh` gives, and `isolation.rs` fails if they are wrong. Afterwards a `jq` filter prints each library file's covered and total lines. Tarpaulin also counts the test files' own lines, about three quarters of its total, so the library (the `src` folders of the three crates) is totalled apart from the tests. Two files are left out of the library total and listed separately, because they only talk to the real system and no test can reach them: the BlueZ client (`crates/flywheel-trainer/src/bluez.rs`) and the screen keeper's idle inhibit (`crates/flywheel/src/screen_keeper.rs`), which ADR 0003 has checked by hand. The exclusion is by whole file, and the BlueZ client still holds a few unit tests for its pure parts (the assigned Bluetooth identifiers and the fixed error labels), so what stays unchecked by the suite is the code that talks to the real adapter and trainer.

`coverage-ratchet.txt` holds the reference library total (97.42 percent at the time of writing, 5014 of 5147 lines). Nothing enforces it because CI does not run coverage: it is raised by hand when a change raises the total, so a local run below the number on the file's last line is a regression to notice.

## Running the tests

`cargo test` is the whole suite and goes through `dev/test-run.sh` automatically on Unix. The interface tests need `dbus-daemon` and `gtk4-broadwayd` installed (CI installs both from apt), and no display or session bus of the developer is used or needed. The CI `checks` job runs `cargo test --locked --no-fail-fast --jobs 2`, where the low job count stops the many test binaries, each of which links the whole app library, from exhausting memory while linking.
