---
type: "Reference"
title: "Application Shell: MainWindow, Workspace and Startup"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-4c83674eec9ec088947bcf6a
    resource: repo://crates/flywheel/build.rs
  - id: openwiki-source-6fb76da8a29dfd1cfa62bdde
    resource: repo://crates/flywheel/src/diagnostics.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-7267c25f5c9e4897d994ad6b
    resource: repo://crates/flywheel/src/prompt.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
  - id: openwiki-source-a7a69318633c6719f87112d9
    resource: repo://data/flywheel.gresource.xml
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---


# Application Shell: MainWindow, Workspace and Startup

<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The `flywheel` crate is the GTK 4 / libadwaita layer on top of `flywheel-core` (pure logic) and `flywheel-trainer` (Bluetooth). Its shell is small: a process entry point, one top-level component (`MainWindow`) that owns settings and the trainer link, and one child (`Workspace`) that owns the workout files and the page stack. Everything else (library, composer, ride screen) hangs off those two. See [Workspace Architecture](/openwiki/architecture/workspace-overview.md) for the crate split.

## Startup path

`main` calls `flywheel::run()` (`crates/flywheel/src/main.rs`). `run` installs the stderr logger, then builds the app from a `RunOptions` filled with real dependencies, and runs it:

- the application ID (`APP_ID`), unique on the session bus so a second launch becomes an `activate` on the running instance, which presents its existing windows;
- the settings file `settings.json` under a `flywheel` folder in the user config dir, and the workouts folder `flywheel/workouts` under the user data dir (both resolved through GLib);
- `BluezBackend` as the trainer backend and `MonotonicClock` as the ride clock.

`run_with(options)` does the same for callers that bring their own options (the replay example uses it to run beside an installed copy, via `application_with_id`). It hands GLib only the program name, so a program that parses its own flags is not rejected by GLib.

The window is not launched through relm4's `run`. `app_for` registers the compiled icon GResource, then in the application's `startup` handler launches `MainWindow` with `ComponentBuilder`, adds it to the application and detaches the runtime. The code comment explains why: relm4's `run` would block on an empty main loop after a remote launch, while GLib's `run` forwards the activation to the running instance and returns. The screen keeper handed to the window is the desktop idle-inhibit (`IdleInhibit`) on the live application.

Icons are compiled by `crates/flywheel/build.rs`, which shells out to `glib-compile-resources` over `data/flywheel.gresource.xml` and panics with an explanatory message when the tool is missing. `register_resources` registers the result and `add_icon_theme_path` adds its path to the display's icon theme once GTK has a display. The ID, desktop entry, metainfo, GResource prefix and icon names must all agree, and `tests/app_data.rs` fails if they do not.

## Injected seams

`MainWindowInit` (and `RunOptions`, which feeds it) carries every outside dependency as a trait object, so UI tests build the real window against fakes:

| Seam | Production | Tests |
| --- | --- | --- |
<!-- openwiki: broken internal link [/openwiki/trainer/trainer-abstraction.md] link "/openwiki/trainer/trainer-abstraction.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
| `trainer_backend: Arc<dyn TrainerBackend>` | `BluezBackend` | fake backend (see [Trainer Abstraction](/openwiki/trainer/trainer-abstraction.md)) |
| `ride_clock: Arc<dyn RideClock>` | `MonotonicClock` | a clock moved by hand |
| `screen_keeper: Rc<dyn ScreenKeeper>` | `IdleInhibit` | a fake that counts holds |
| `settings_path`, `workouts_dir` | XDG config/data | temporary folders |

`MainWindow` also accepts `MainInput::ImportFiles` and `MainInput::ExportWorkout` directly, because tests cannot open the native file dialogs; the real dialog callbacks send the same messages.

## MainWindow: settings, FTP and trainer memory

`MainWindow` is a `SimpleComponent` over an `adw::ApplicationWindow`. On init it loads settings through `SettingsStore`:

- A valid file gives `Settings` and normal operation.
- Any other outcome logs a warning and asks for the FTP on a first-launch prompt. If the cause is a newer file version, `may_write` becomes false and the file is never overwritten for the rest of the run; settings stay in memory only.

The first-launch `FtpPrompt` (`prompt.rs`) prefills 200 W, shows the valid range as its hint, and cannot be dismissed until the FTP is valid. `Preferences` (`preferences.rs`) is the same entry in a dialog opened by the `win.preferences` action (Ctrl+,) and reports every valid change as the rider types, not on close. While the first-launch prompt is open, Preferences refuses to open.

State ownership is explicit: `settings: Option<Settings>` is the in-memory truth and is written whole on every change (`save`), so changing the FTP keeps the remembered trainer and window size. `set_ftp` creates the settings on the first FTP, writes them, and emits `WorkspaceInput::SetFtp` so the library and open composer re-render targets in new watts. A write failure only logs; the in-memory value stays.

The window size is restored from `settings.window` (default 1000x700, maximized if it was). On close, `remember_window_size` compares the live default size and maximized flag with the stored value using `RememberedWindow::at_close` against the monitor size, ignores sizes too small to count, and skips the write when nothing changed.

### Close handshake

`connect_close_request` always vetoes the first close and sends `CloseRequested`. `MainWindow` forwards `WorkspaceInput::Close(oneshot::Sender)` and awaits it on the GLib main context: the workspace answers at once when no ride exists, or the ride screen answers after it has told the trainer to stop. If the rider keeps riding, the sender is dropped, the await fails and the window stays open. Only `Closing` (sent after the await succeeds) remembers the size, sets the `closed` flag and closes for real.

### Message routing

`MainWindow` is a router between its two children:

- `TrainerStatus` outputs `Remember`, `Connected`, `Disconnected`, `Lost`, `ReconnectFailed`; the window persists the remembered trainer and forwards connection events to the workspace.
- `Workspace` outputs `Reconnect(device)` (the window turns it into `TrainerStatusInput::Reconnect`) and `FtpChanged` (a finished FTP test's score, which the window saves like any FTP change).

## Workspace: pages, files and rides

`Workspace` (`workspace.rs`) is the window's content: an `adw::ToastOverlay` around an `adw::NavigationView` whose root page is the `Library`. It owns the `WorkoutStore`, the sorted in-memory `Vec<Workout>`, the current `Ftp`, the connected trainer, the optional `Controller<Composer>` and the optional `Controller<RideScreen>`.

- **Reload is the synchronization point.** `reload` reads all workouts, sorts them with `sort_workouts`, and pushes them to the library with the count of unreadable files. It runs after every save, delete, restore, import and after any page is popped (`Popped`), so the on-disk files stay the source of truth.
- **Pop drops the controller.** The composer or ride is dropped when its page is popped; the comment on `ride` notes that dropping the ride page stops the ride.
- **Starting a ride** (`start_ride`) refuses if a ride already exists or `blocked_reason` (trainer features, FTP, workout) says no, in which case the reason appears in a toast. Otherwise it plans the workout into steps and builds a `Ride::test` (FTP tests: intensity and skipping refused) or `Ride::new`, launches `RideScreen`, and pushes its page. Built-in FTP tests are ridden by id; duplicating a built-in saves a plain copy with a unique name and opens nothing. A voided test is restarted by dropping the old ride, popping to the library page and starting again.
- **Delete is undoable** by a toast whose Undo button sends `Restore` with the deleted workout.
<!-- openwiki: broken internal link [/openwiki/persistence/workout-file-formats.md] link "/openwiki/persistence/workout-file-formats.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- **Import and export** (`import_file`, `choose_export`, `export`): format comes from the file extension (unknown extension is reported, not guessed), the core importer converts with the current FTP, the workout name is made unique across existing names and names taken earlier in the same batch, and a summary dialog lists each file's outcome and notes. Export is refused before the file chooser opens if the format cannot hold the workout (free-ride block, or FTP needed), writes with `fs::write` and reports failure in a toast without creating folders. Details: [Workout File Import and Export](/openwiki/persistence/workout-file-formats.md).
- **Trainer events** update the cached trainer, the ride (if open) and the Ride-button enablement of the library and composer (`set_trainer_connected`). A rider-ended link (`TrainerDisconnected`) pauses a ride without reconnecting; a dropped link (`TrainerLost`) pauses and asks for a reconnect to the same device.

## Diagnostics

`diagnostics.rs` installs a global `log` logger that writes `flywheel: <message>` lines to stderr (the journal keeps them; the app keeps no log file). It accepts only records at Info or above whose target's first `::` segment is one of `flywheel`, `flywheel_core`, `flywheel_trainer`, so records from dependencies such as `bluer` and lookalike crate names are dropped. Each line is written in one call under the stderr lock, and write failures are ignored. `install_stderr` is idempotent (an already-set logger stays), and `install(sink)` swaps in a writer for tests, which can set the global logger only once per process; the stderr-logger test therefore lives in its own test binary, `tests/diagnostics_stderr.rs`, apart from `tests/diagnostics.rs`.

## Where to change things

<!-- openwiki: broken internal link [/openwiki/persistence/settings-and-workout-store.md] link "/openwiki/persistence/settings-and-workout-store.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- New top-level window behaviour or a new persisted preference: `MainWindow` (`lib.rs`) plus the `Settings` type in `flywheel-core` ([Settings and Workout Persistence](/openwiki/persistence/settings-and-workout-store.md)).
- New page, file action or ride-start rule: `Workspace`.
- Anything that talks to the system must go through an injected trait object so tests can substitute it.

<!-- openwiki: broken internal link [/openwiki/app/composer-and-library.md] link "/openwiki/app/composer-and-library.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Related pages: [Workout Library and Composer](/openwiki/app/composer-and-library.md), [Ride Screen](/openwiki/app/ride-screen.md), [Test Strategy](/openwiki/testing/test-strategy.md).
