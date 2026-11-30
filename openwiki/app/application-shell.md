---
type: application architecture
title: Application Shell and Workspace
description: How Flywheel initializes its GTK application, owns settings and window state, and routes navigation and messages between trainer, library, composer, and ride.
tags: [application-shell, workspace, settings, navigation, gtk]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-fab7587fae9ffc787e992cdd
    resource: repo://crates/flywheel-core/src/store.rs
  - id: openwiki-source-457ad76c82ef56ba67ec31a5
    resource: repo://crates/flywheel-core/src/workout_store.rs
  - id: openwiki-source-4c83674eec9ec088947bcf6a
    resource: repo://crates/flywheel/build.rs
  - id: openwiki-source-d3f3a719942d74b60964d4c4
    resource: repo://crates/flywheel/src/composer.rs
  - id: openwiki-source-6fb76da8a29dfd1cfa62bdde
    resource: repo://crates/flywheel/src/diagnostics.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-b07e4f0f9449a334f3d7e8e2
    resource: repo://crates/flywheel/src/preferences.rs
  - id: openwiki-source-7267c25f5c9e4897d994ad6b
    resource: repo://crates/flywheel/src/prompt.rs
  - id: openwiki-source-753d65ea4ae0effea3b86422
    resource: repo://crates/flywheel/src/ride_screen.rs
  - id: openwiki-source-db91a674a2eae93b0b85ac22
    resource: repo://crates/flywheel/src/ride.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
  - id: openwiki-source-f3e9bfbb130f2162fd762be9
    resource: repo://crates/flywheel/tests/app_data.rs
  - id: openwiki-source-68eb3c8b40154a12c8e52747
    resource: repo://crates/flywheel/tests/ftp_ui.rs
  - id: openwiki-source-cdee302e94fbcc4d9c473553
    resource: repo://crates/flywheel/tests/main_window.rs
  - id: openwiki-source-65075937ee2dfd3c7a64849f
    resource: repo://crates/flywheel/tests/ride_ui.rs
  - id: openwiki-source-fd34d37e7ec89fbb3a755362
    resource: repo://crates/flywheel/tests/window_size_ui.rs
  - id: openwiki-source-a7a69318633c6719f87112d9
    resource: repo://data/flywheel.gresource.xml
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# Application Shell and Workspace

The `flywheel` crate is the GTK 4 / libadwaita layer on top of `flywheel-core` (pure logic) and `flywheel-trainer` (Bluetooth). Its shell has a process entry point, one top-level component (`MainWindow`) that owns settings and the trainer link, and a child (`Workspace`) that owns the workout store and page stack. Library, composer, and ride screens hang off those two. See [Workspace Architecture](../architecture/workspace-overview.md) for the crate split.

## Startup path

`main` calls `flywheel::run()` (`crates/flywheel/src/main.rs`). `run` installs the stderr logger, builds the app from `RunOptions` filled with real dependencies, and runs it:

- The application ID (`APP_ID`) is unique on the session bus, so a second launch becomes an `activate` on the running instance, which presents its existing windows.
- The settings file is `settings.json` under `flywheel` in the user config dir; workouts are under `flywheel/workouts` in the user data dir. Both paths are resolved through GLib.
- `BluezBackend` supplies the trainer backend and `MonotonicClock` the ride clock.

`run_with(options)` accepts caller-supplied options; the replay example uses a distinct application ID to run beside an installed copy. It hands GLib only the program name, so flags parsed by its caller are not rejected by GLib.

`app_for` registers the compiled icon GResource, then launches `MainWindow` in the application's `startup` handler with `ComponentBuilder`, adds it to the application, and detaches the runtime. The code avoids relm4's `run`, which would block on an empty main loop after a remote launch; GLib's `run` forwards activation to the running instance and returns. The window receives the live application's desktop idle-inhibit (`IdleInhibit`) as its screen keeper.

Icons are compiled by `crates/flywheel/build.rs`, which shells out to `glib-compile-resources` over `data/flywheel.gresource.xml` and panics with an explanatory message when the tool is missing. `register_resources` registers the result and `add_icon_theme_path` adds its path to the display's icon theme once GTK has a display. The ID, desktop entry, metainfo, GResource prefix, and icon names must agree; `tests/app_data.rs` checks them.

## Injected seams

`MainWindowInit` carries the external dependencies, allowing UI tests to build the real window against fakes. `RunOptions` supplies the paths, backend, and clock to the production startup path; `app_for` constructs the screen keeper.

| Seam | Production | Tests |
| --- | --- | --- |
| `trainer_backend: Arc<dyn TrainerBackend>` | `BluezBackend` | fake backend (see [Trainer Abstraction](../trainer/trainer-abstraction.md)) |
| `ride_clock: Arc<dyn RideClock>` | `MonotonicClock` | a clock moved by hand |
| `screen_keeper: Rc<dyn ScreenKeeper>` | `IdleInhibit` | a fake that counts holds |
| `settings_path`, `workouts_dir` | GLib user config/data dirs | temporary folders |

`MainWindow` also accepts `MainInput::ImportFiles` and `MainInput::ExportWorkout` directly, because tests cannot open native file dialogs; the real dialog callbacks send the corresponding messages.

## MainWindow: settings, FTP and trainer memory

`MainWindow` is a `SimpleComponent` over an `adw::ApplicationWindow`. It loads settings through `SettingsStore` at initialization:

- A valid file supplies the FTP, power zones, remembered trainer, and window state.
- A missing, unreadable, or invalid file logs a warning and triggers the first-launch FTP prompt. If the cause is a newer file version, `may_write` is false: the file is not overwritten during this run, and subsequent changes remain in memory only.

The first-launch `FtpPrompt` (`prompt.rs`) prefills 200 W, shows the valid range as its hint, and cannot be dismissed until the FTP is valid. `Preferences` (`preferences.rs`), opened by `win.preferences` or Ctrl+,, reports valid FTP changes as the rider types, not on close. Preferences cannot open while the first-launch prompt is open, and only one Preferences dialog is kept at a time.

Preferences also edits named FTP-relative power zones. An invalid edit retains that zone's last valid saved value; a newly added invalid zone is omitted, while removing a zone takes effect immediately even if another draft is invalid. Valid changes are sent to `MainWindow`, persisted, and forwarded to an open composer.

`settings: Option<Settings>` is the in-memory truth. Changes write the whole settings value, preserving fields such as the remembered trainer and window size when FTP changes. The first FTP creates settings; `set_ftp` saves and emits `WorkspaceInput::SetFtp` so the library and open composer update. Trainer and zone changes cannot be saved before settings exist. A write failure only logs and leaves the in-memory value in place. `SettingsStore` creates the parent directory and writes a temporary file beside the destination before renaming it over the old file. See [Settings and Workout Persistence](../persistence/settings-and-workout-store.md).

The window restores `settings.window` or defaults to 1000x700, and maximizes if remembered as maximized. On close, `remember_window_size` compares the live default size and maximized flag with the stored value using `RememberedWindow::at_close` and the monitor size. It ignores sizes too small to count, preserves an unchanged oversized saved size that the window system has clamped, and skips the write when nothing changed.

### Close handshake

`connect_close_request` vetoes the initial close and sends `CloseRequested`. `MainWindow` forwards `WorkspaceInput::Close` with a oneshot sender and awaits it on the GLib main context. The workspace answers immediately if no ride exists; otherwise the ride asks the rider when in progress and flushes the queued stop before answering. If the rider keeps riding, the sender is dropped, the await fails, and the window stays open. A successful response sends `Closing`, which remembers the size, sets the `closed` flag, and closes for real. The command queue logs trainer command failures and continues, so flushing means the stop was sent and processed, not that the trainer necessarily accepted it.

### Message routing

`MainWindow` routes between its children:

- `TrainerStatus` outputs `Remember`, `Connected`, `Disconnected`, `Lost`, and `ReconnectFailed`; the window persists trainer memory and forwards connection events to the workspace.
- `Workspace` outputs `Reconnect(device)`, translated to `TrainerStatusInput::Reconnect`, and `FtpChanged` when the rider chooses a finished FTP test's score. The window saves the chosen FTP like any other FTP change.

```mermaid
sequenceDiagram
    participant TS as TrainerStatus
    participant MW as MainWindow
    participant WS as Workspace
    participant RS as RideScreen
    TS->>MW: Lost device
    MW->>WS: TrainerLost device
    WS->>RS: TrainerLost device
    RS->>WS: Reconnect device when due
    WS->>MW: Reconnect device
    MW->>TS: Reconnect device
    TS->>MW: Connected or ReconnectFailed
    MW->>WS: Forward result
    WS->>RS: Forward result to open ride
```
*Trainer loss and reconnect messages cross the window router; the ride controls retry timing.*

## Workspace: pages, files and rides

`Workspace` (`workspace.rs`) is the window's content: an `adw::ToastOverlay` around an `adw::NavigationView` with the `Library` as its root. It owns the `WorkoutStore`, the sorted in-memory `Vec<Workout>`, current FTP and power zones, connected trainer, and optional `Controller<Composer>` and `Controller<RideScreen>`.

- **Reload is the synchronization point.** `reload` reads workouts, sorts them, and sends the library the list and count of unreadable files. It runs at startup, after successful workspace-owned new, duplicate, delete and restore operations, after a nonempty import batch, and after any page pop. The composer autosaves directly to a cloned store; its edits reach the workspace's list when the page is popped, rather than on every autosave. If loading the directory fails, a toast reports the error and the existing list remains. Files on disk are the source for each successful reload.
- **Pop drops the controller.** The composer or ride controller is dropped when its page is popped; dropping the ride page stops the ride.
- **Starting a ride** (`start_ride`) refuses if a ride already exists or `blocked_reason` (trainer features, FTP, workout) gives a reason, which appears in a toast. Otherwise it plans the workout into steps and builds a `Ride::test` (FTP tests: intensity and skipping refused) or `Ride::new`, launches `RideScreen`, and pushes its page. Built-in FTP tests are ridden by id; duplicating a built-in saves a plain copy with a unique name and opens nothing. A voided test can be restarted by dropping the old ride, popping to the library page, and starting again after its stop has flushed.
- **Delete is undoable** by a toast whose Undo button sends `Restore` with the deleted workout.
- **Import and export** (`import_file`, `choose_export`, `export`): format comes from the file extension (unknown extension is reported, not guessed), the core importer converts with the current FTP, the workout name is made unique across existing names and names successfully taken earlier in the same batch, and a summary dialog lists each file's outcome and notes. Export is refused before the file chooser opens if the format cannot represent the workout or FTP is needed; it is checked again before writing. It writes with `fs::write` and reports failure in a toast without creating folders. Details: [Workout File Import and Export](../persistence/workout-file-formats.md).
- **Trainer events** update the cached trainer, the ride if open, and Ride-button enablement of the library and composer (`set_trainer_connected`). A rider-ended link (`TrainerDisconnected`) pauses a ride without reconnecting; a dropped link (`TrainerLost`) pauses and asks for a reconnect to the same device.

## Diagnostics

`diagnostics.rs` installs a global `log` logger that writes `flywheel: <message>` lines to stderr (the journal keeps them; the app keeps no log file). It accepts only records at Info or above whose target's first `::` segment is one of `flywheel`, `flywheel_core`, `flywheel_trainer`, so records from dependencies such as `bluer` and lookalike crate names are dropped. Each line is written in one call under the stderr lock, and write failures are ignored. `install_stderr` is idempotent (an already-set logger stays), and `install(sink)` supplies a writer for tests, which can set the global logger only once per process; the stderr-logger test therefore lives in its own test binary, `tests/diagnostics_stderr.rs`, apart from `tests/diagnostics.rs`.

## Focused tests and extension points

- `tests/main_window.rs` launches the real window with temporary storage and a fake trainer; it checks the title and default size, zone persistence, invalid zone edits, and removing a saved zone while another is blank.
- `tests/ftp_ui.rs` covers first-launch validation, corrupt and newer settings, and live Preferences changes. `tests/window_size_ui.rs` covers restoration, unchanged and newer files, maximization, and monitor clamping. `tests/ride_ui.rs` covers the close confirmation, stop, and trainer loss and reconnect paths.
- For a new top-level window behavior or persisted preference, change `MainWindow` (`lib.rs`) and the `Settings` type in `flywheel-core`. For a new page, file action, or ride-start rule, start in `Workspace`. Inject system-facing dependencies through the existing seams so tests can substitute them.

Related pages: [Workout Library and Composer](composer-and-library.md), [Ride Screen](ride-screen.md), [Test Strategy](../testing/test-strategy.md).
