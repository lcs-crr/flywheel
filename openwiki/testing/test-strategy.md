---
type: testing
title: Test Strategy, Isolation and Coverage
description: How Flywheel is tested — GTK-free logic tests in flywheel-core, trainer seam tests with a fake and a replay backend, and interface tests that build the real relm4 components under a private Broadway display and session bus — plus how dev/test-run.sh keeps tests off the developer's folders, how the shared harness works, how time and hardware are injected, and how the local tarpaulin coverage script and its ratchet work.
tags: [testing, broadway, relm4, harness, fake-trainer, replay, isolation, coverage, tarpaulin, adr-0003]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-56d384abc655edff5628325d
    resource: repo://coverage-ratchet.txt
  - id: openwiki-source-2ced06e101da97b567c6283a
    resource: repo://crates/flywheel-core/Cargo.toml
  - id: openwiki-source-0cf05a1772553798d0bfa81f
    resource: repo://crates/flywheel-core/tests/isolation.rs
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
  - id: openwiki-source-c81c5a11486d0d583d05ba30
    resource: repo://crates/flywheel/tests/replay_sample.rs
  - id: openwiki-source-65075937ee2dfd3c7a64849f
    resource: repo://crates/flywheel/tests/ride_ui.rs
  - id: openwiki-source-9ed0c4ec074831dd0fd0372b
    resource: repo://dev/coverage.sh
  - id: openwiki-source-cbbb6d48b4e64b0c7095d3a6
    resource: repo://dev/test-run.sh
  - id: openwiki-source-7330a82482bc0b0728fca8ab
    resource: repo://docs/adr/0003-test-the-interface-by-driving-real-components.md
  - id: openwiki-source-a9508f162628e3bc4f135bee
    resource: repo://tarpaulin.toml
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# Test Strategy, Isolation and Coverage

<!-- openwiki: broken internal link [/openwiki/trainer/ftms-bluez-backend.md] link "/openwiki/trainer/ftms-bluez-backend.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/operations/ci-and-release.md] link "/openwiki/operations/ci-and-release.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Flywheel's tests follow ADR 0003: test the interface by building the real relm4 components under a Broadway display and driving them through their widgets, with the trainer replaced by a scriptable fake behind the `Trainer` trait. Logic that needs no widgets lives in `flywheel-core` and is tested there without GTK. The one thing no test reaches is real Bluetooth, which is checked by hand against a real trainer ([FTMS over BlueZ](/openwiki/trainer/ftms-bluez-backend.md)). This page covers the layers, the isolation that keeps tests off the developer's own folders, the shared harness, and the local coverage tooling. How CI runs the suite is in [CI, Versioning, Release and Flatpak Packaging](/openwiki/operations/ci-and-release.md), and the crate split that makes this possible is in [Workspace Architecture](/openwiki/architecture/workspace-overview.md).

## The layers

| Layer | Where | What it needs | What it checks |
| --- | --- | --- | --- |
<!-- openwiki: broken internal link [/openwiki/domain/workout-model.md] link "/openwiki/domain/workout-model.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/domain/ride-engine.md] link "/openwiki/domain/ride-engine.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/persistence/workout-file-formats.md] link "/openwiki/persistence/workout-file-formats.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Core logic | `crates/flywheel-core/tests/` (25 test files) | nothing but `tempfile` | workout model, limits and editing, profile, ride clock and engine, FTP and the built-in tests, power logs and traces, stores, import and export formats ([Workout and Block Model](/openwiki/domain/workout-model.md), [Ride Engine](/openwiki/domain/ride-engine.md), [Workout File Import and Export](/openwiki/persistence/workout-file-formats.md)) |
<!-- openwiki: broken internal link [/openwiki/trainer/trainer-abstraction.md] link "/openwiki/trainer/trainer-abstraction.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| Trainer seam | `crates/flywheel-trainer/tests/` (3 files) | `tokio` with `macros` and `rt` | the fake backend and trainer, the replay recording and playback, and the small rules of the `Trainer` API ([Trainer Abstraction](/openwiki/trainer/trainer-abstraction.md)) |
| Interface | `crates/flywheel/tests/` (21 files including `harness.rs` and the shared `common/` helpers) | `dbus-daemon` and `gtk4-broadwayd` on `PATH` | the real window, library, composer, ride page, chart, FTP tests, trainer button, import and export, window size and diagnostics |

<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The core crate has no GTK dependency, so its tests are plain Rust tests that run anywhere. The interface tests are what the ADR is about: it records that the defects are in the wiring between widgets, components and commands rather than in extracted logic, and that recording and replaying rendered frames was rejected because a frame says nothing about what a control does when pressed. Writing a behaviour change in the app crate therefore comes with a Broadway interface test ([Repository Conventions](/openwiki/operations/repository-conventions.md)).

## Isolation: `dev/test-run.sh`

`.cargo/config.toml` sets `dev/test-run.sh` as the `runner` for every Unix target, so cargo launches each binary it built through that script. The script only changes anything for a test binary, recognised by a path under a `deps` folder or, in newer cargo's layout, under `build/<package>/<hash>/out`; anything else, such as the app started with `cargo run`, is exec'd unchanged. For a test binary it:

- makes a temporary folder with `mktemp -d` and points `XDG_DATA_HOME`, `XDG_CACHE_HOME` and `XDG_CONFIG_HOME` into it, because GLib reads those folders once on first use and so they must be set before the binary starts;
- points `DBUS_SESSION_BUS_ADDRESS` at a socket path inside that folder that does not exist, so a test can never reach the developer's session bus (or keyring);
- runs the test binary, removes the folder afterwards and exits with the binary's own status.

<!-- openwiki: broken internal link [/openwiki/persistence/settings-and-workout-store.md] link "/openwiki/persistence/settings-and-workout-store.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The result is that settings and workout files a test writes never touch the developer's real ones ([Settings and Workout Persistence](/openwiki/persistence/settings-and-workout-store.md)). `crates/flywheel-core/tests/isolation.rs` guards the mechanism itself: it fails if the three XDG folders are not under the temporary folder, or if the session bus address is not a Unix socket path under it that does not exist, and its panic message says to run the tests with `cargo test` so the runner is used.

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

## Injecting the outside world

<!-- openwiki: broken internal link [/openwiki/app/application-shell.md] link "/openwiki/app/application-shell.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`MainWindowInit` is the app's seam: it carries the settings path, the workouts folder, the trainer backend, the ride clock and the screen keeper, and the app passes the real ones where tests pass substitutes ([Application Shell](/openwiki/app/application-shell.md)).

<!-- openwiki: broken internal link [/openwiki/trainer/trainer-abstraction.md] link "/openwiki/trainer/trainer-abstraction.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- **Trainer.** Tests pass `FakeBackend` from `flywheel-trainer`. A `FakeTrainer` implements `Trainer` with no Bluetooth, and tests inject readings, drop the connection, refuse control, remove features and then inspect what the ride asked of it (the commands and targets it was sent). The fake backend lets a test add trainers, show them, fail the next connects, set Bluetooth availability and read the number of scans and connection attempts ([Trainer Abstraction](/openwiki/trainer/trainer-abstraction.md)).
<!-- openwiki: broken internal link [/openwiki/domain/ride-engine.md] link "/openwiki/domain/ride-engine.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- **Time.** A ride reads its time from the `RideClock` trait. The app uses `MonotonicClock`; ride tests use a `ManualClock` that moves only when the test advances it and then pump the main loop briefly so the ride's timer sees the new time, so a ride takes no real time ([Ride Engine](/openwiki/domain/ride-engine.md)). `ride_clock.rs` checks that the real clock starts near zero and never runs backwards.
- **Screen.** `app.rs` supplies a `CountingKeeper` that counts the live holds, so a test can see whether the screen is being held awake during a ride.

## Replay: previewing the interface without a trainer

`flywheel-trainer` also has a replay backend that plays a recorded ride from a CSV file through a single offered trainer, only while the trainer is running (a pause holds the recording and a stop rewinds it). The `replay` example in the app crate runs the real app on it (`cargo run --example replay -- [--replay RECORDING.csv] [--speed FACTOR]`). `crates/flywheel/tests/replay_sample.rs` keeps the bundled sample recording readable: it must parse, last ten minutes, and contain a gap of at least ten seconds so the missing-reading handling can be previewed, so a change to the recording format cannot leave the example failing at start-up. `flywheel-trainer/tests/replay.rs` covers parsing and playback timing.

## What each interface test file covers

- `main_window.rs`, `ftp_ui.rs`, `window_size_ui.rs`, `library_ui.rs`: the title and opening size, the first-launch FTP prompt and Preferences, remembered window size and maximized state, and the library's empty state, list with total times, unreadable-file line, deletion with Undo and a second window on the same folder.
<!-- openwiki: broken internal link [/openwiki/app/composer-and-library.md] link "/openwiki/app/composer-and-library.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- `composer_ui.rs`, `chart_ui.rs`, `ride_graph_ui.rs`: the composer (new workout, renaming, blocks and their order, limit messages, target watts following the FTP, total time), the profile chart in the composer, and the ride page's profile graph with its now marker, axis and scrolling ([Workout Library and Composer](/openwiki/app/composer-and-library.md)).
<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- `ride_ui.rs`, `trainer_ui.rs`: the ride page (Ride buttons, countdown, blocks, pause and resume, stop, completion, leaving and a lost trainer) against the fake trainer with a manual clock, and the trainer status button and its dialog against the fake backend and settings files in temporary folders, with the error texts written out in the test so a wording change fails it ([Ride Screen](/openwiki/app/ride-screen.md)).
<!-- openwiki: broken internal link [/openwiki/domain/ftp-and-tests.md] link "/openwiki/domain/ftp-and-tests.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- `ftp_test_ui.rs`, `eight_minute_test_ui.rs`, `twenty_minute_test_ui.rs`: the built-in FTP tests ridden from their library row to the score dialog that offers a new FTP, including the pauses and shortfalls that void a test, with a manual clock so a 35 or 49 minute ride takes seconds ([FTP Value and FTP Test Protocols](/openwiki/domain/ftp-and-tests.md)).
- `import_export_ui.rs`: import and export through the real window, including the summary dialog.
- `diagnostics.rs`, `trainer_diagnostics.rs`, `diagnostics_stderr.rs`: the diagnostics lines. The last file installs the global logger, which can be set only once per process, so it holds the only test that does and is a binary of its own.
- `trainer_seam.rs`: the fake trainer driven through the `Trainer` trait object with no window.
- `app_data.rs`: the desktop entry, metainfo and icon resources agree on the application ID.

## Coverage: `dev/coverage.sh` and the ratchet

Coverage is measured **locally only**: CI does not run it, because the test job already runs close to the runner's disk limit and tarpaulin rebuilds every test binary with full debug information. `dev/coverage.sh` is the entry point. It needs `cargo-tarpaulin` and `jq` (and says so if either is missing), takes a lock on a file in the cache folder so only one coverage run happens on the machine at a time, and runs `cargo tarpaulin` configured by `tarpaulin.toml`: workspace-wide (the workspace has no root package, so without that tarpaulin would measure nothing), two jobs as CI uses, `--locked`, JSON output into `target/coverage`, and `crates/flywheel/src/main.rs` excluded because it only calls `flywheel::run`.

Tarpaulin runs the test binaries itself, so the cargo runner does not apply. The script therefore sets the same temporary XDG folders and dead session bus that `dev/test-run.sh` gives, and `isolation.rs` fails if they are wrong. Afterwards a `jq` filter prints each library file's covered and total lines. Tarpaulin also counts the test files' own lines, about three quarters of its total, so the library (the `src` folders of the three crates) is totalled apart from the tests. Two files are left out of the library total and listed separately, because they only talk to the real system and no test can reach them: the BlueZ client (`crates/flywheel-trainer/src/bluez.rs`) and the screen keeper's idle inhibit (`crates/flywheel/src/screen_keeper.rs`), which ADR 0003 has checked by hand. The exclusion is by whole file, and the BlueZ client still holds a few unit tests for its pure parts (the assigned Bluetooth identifiers and the fixed error labels), so what stays unchecked by the suite is the code that talks to the real adapter and trainer.

`coverage-ratchet.txt` holds the reference library total (97.42 percent at the time of writing, 5014 of 5147 lines). Nothing enforces it because CI does not run coverage: it is raised by hand when a change raises the total, so a local run below the number on the file's last line is a regression to notice.

## Running the tests

`cargo test` is the whole suite and goes through `dev/test-run.sh` automatically on Unix. The interface tests need `dbus-daemon` and `gtk4-broadwayd` installed (CI installs both from apt), and no display or session bus of the developer is used or needed. The CI `checks` job runs `cargo test --locked --no-fail-fast --jobs 2`, where the low job count stops the many test binaries, each of which links the whole app library, from exhausting memory while linking.
