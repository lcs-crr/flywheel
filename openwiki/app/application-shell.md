---
type: concept
title: "Application Shell and Workspace"
description: "How Flywheel starts and injects dependencies, manages settings and preferences, and routes trainer, navigation, ride, and close events."
tags: [application-shell, workspace, settings, navigation, startup]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
sources:
  - id: openwiki-source-3965b429f178231fe2eb595e
    resource: repo://crates/flywheel-core/src/settings.rs
  - id: openwiki-source-de7d6bc3cbf4a6faad053c5e
    resource: repo://crates/flywheel-core/src/zones.rs
  - id: openwiki-source-4c83674eec9ec088947bcf6a
    resource: repo://crates/flywheel/build.rs
  - id: openwiki-source-d42c9620f4e0f98c98d25aa6
    resource: repo://crates/flywheel/examples/replay/main.rs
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
  - id: openwiki-source-5a62296dd847b5dad0723106
    resource: repo://crates/flywheel/src/trainer_status.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
  - id: openwiki-source-68eb3c8b40154a12c8e52747
    resource: repo://crates/flywheel/tests/ftp_ui.rs
  - id: openwiki-source-cdee302e94fbcc4d9c473553
    resource: repo://crates/flywheel/tests/main_window.rs
  - id: openwiki-source-a7a69318633c6719f87112d9
    resource: repo://data/flywheel.gresource.xml
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---


# Application Shell: MainWindow, Workspace and Startup

The `flywheel` crate is the GTK 4 / libadwaita layer on top of `flywheel-core` (pure logic) and `flywheel-trainer` (Bluetooth). Its shell is small: a process entry point, one top-level component (`MainWindow`) that owns settings and a `TrainerStatus` controller, and one child (`Workspace`) that owns the workout files and the page stack. Everything else (library, composer, ride screen) hangs off those two. See [Workspace Architecture](../architecture/workspace-overview.md) for the crate split.

## Startup path

`main` calls `flywheel::run()` (`crates/flywheel/src/main.rs`). `run` installs the stderr logger, then builds the app from a `RunOptions` filled with real dependencies, and runs it:

- the application ID (`APP_ID`), unique on the session bus so a second launch becomes an `activate` on the running instance, which presents its existing windows;
- the settings file `settings.json` under a `flywheel` folder in the user config dir, and the workouts folder `flywheel/workouts` under the user data dir (both resolved through GLib);
- `BluezBackend` as the trainer backend and `MonotonicClock` as the ride clock.

`run_with(options)` does the same for callers that bring their own options (the replay example uses it to run beside an installed copy, via `application_with_id`). It hands GLib only the program name, so a program that parses its own flags is not rejected by GLib.

The window is not launched through relm4's `run`. `app_for` registers the compiled icon GResource, then in the application's `startup` handler launches `MainWindow` with `ComponentBuilder`, adds it to the application and detaches the runtime. The code comment explains why: relm4's `run` would block on an empty main loop after a remote launch, while GLib's `run` forwards the activation to the running instance and returns. The screen keeper handed to the window is the desktop idle-inhibit (`IdleInhibit`) on the live application.

Icons are compiled by `crates/flywheel/build.rs`, which shells out to `glib-compile-resources` over `data/flywheel.gresource.xml` and panics with an explanatory message when the tool is missing. `register_resources` registers the result and `add_icon_theme_path` adds its path to the display's icon theme once GTK has a display. The ID, desktop entry, metainfo, GResource prefix and icon names must all agree, and `tests/app_data.rs` fails if they do not.

## Injected seams

`MainWindowInit` carries the backend, clock and screen keeper as trait objects and the settings and workout locations as paths, so UI tests build the real window against fakes. `RunOptions` supplies the paths, backend and clock; `app_for` constructs the screen keeper from the live application:

| Seam | Production | Tests |
| --- | --- | --- |
| `trainer_backend: Arc<dyn TrainerBackend>` | `BluezBackend` | fake backend (see [Trainer Abstraction](../trainer/trainer-abstraction.md)) |
| `ride_clock: Arc<dyn RideClock>` | `MonotonicClock` | a clock moved by hand |
| `screen_keeper: Rc<dyn ScreenKeeper>` | `IdleInhibit` | a fake that counts holds |
| `settings_path`, `workouts_dir` | XDG config/data | temporary folders |

`MainWindow` also accepts `MainInput::ImportFiles` and `MainInput::ExportWorkout` directly, because tests cannot open the native file dialogs. The import callback sends the former; the export callback sends the corresponding `WorkspaceInput::ExportTo` directly to the workspace.

## MainWindow: settings, FTP and trainer memory

`MainWindow` is a `SimpleComponent` over an `adw::ApplicationWindow`. On init it loads settings through `SettingsStore`:

- A valid file gives `Settings` and normal operation.
- Any other outcome logs a warning and asks for the FTP on a first-launch prompt. If the cause is a newer file version, `may_write` becomes false and the file is never overwritten for the rest of the run; settings stay in memory only.

The first-launch `FtpPrompt` (`prompt.rs`) prefills 200 W, shows the valid range as its hint, and cannot be dismissed until the FTP is valid. `Preferences` (`preferences.rs`), opened by the `win.preferences` action (Ctrl+,), reports valid FTP changes as the rider types, not on close. Only one Preferences dialog can be open, and it cannot open while the first-launch prompt is active.

Preferences also edits named FTP-relative power zones. A valid zone has a nonempty name of at most 100 characters and whole-number lower and upper percentages from 1 to 300, with lower no greater than upper. Each valid edit is emitted immediately; an invalid draft retains its last valid saved value, while a new invalid zone is omitted. Removing a zone takes effect even if another draft is invalid. The window saves the emitted list and forwards it to the workspace and any open composer.

The standard-zone selector offers six, seven or eight zones and initially selects six each time the dialog opens. Apply immediately replaces an empty list; a nonempty list requires confirmation, with Cancel leaving it unchanged. Applied zones are ordinary editable zones, not a persistent preset selection. The seven-zone set adds Neuromuscular power to the six-zone set; the eight-zone set includes Sweet spot and different Tempo and threshold bounds.

State ownership is explicit: `settings: Option<Settings>` is the in-memory truth and is written whole on every change (`save`), so changing the FTP keeps the remembered trainer and window size. `set_ftp` creates the settings on the first FTP, writes them, and emits `WorkspaceInput::SetFtp` so the library and open composer re-render targets in new watts. A write failure only logs; the in-memory value stays.

The window size is restored from `settings.window` (default 1000x700, maximized if it was). On close, `remember_window_size` compares the live default size and maximized flag with the stored value using `RememberedWindow::at_close` against the monitor size, ignores sizes too small to count, and skips the write when nothing changed.

### Close handshake

`connect_close_request` always vetoes the first close and sends `CloseRequested`. `MainWindow` forwards `WorkspaceInput::Close(oneshot::Sender)` and awaits it on the GLib main context: the workspace answers at once when no ride exists, or the ride screen answers after it has told the trainer to stop. If the rider keeps riding, the sender is dropped, the await fails and the window stays open. The ride waits for its command queue to flush, but command failures are logged rather than preventing closure, so this is not a guarantee that the trainer accepted Stop. Only `Closing` (sent after the await succeeds) remembers the size, sets the `closed` flag and closes for real.

### Message routing

`MainWindow` routes messages between components rather than letting the workspace manage the trainer link:

```mermaid
flowchart TD
    Run["run or run_with"] --> App["GApplication startup"]
    App --> Main["MainWindow"]
    Main --> Pref["Preferences and FTP prompt"]
    Pref -->|"FTP and power zones"| Main
    Main --> Status["TrainerStatus"]
    Status -->|"choices and connection events"| Main
    Main --> Work["Workspace"]
    Work -->|"ride active and chosen FTP"| Main
    Work --> Library["Library"]
    Work --> Composer["Composer"]
    Work --> Ride["RideScreen"]
    Work --> Store["WorkoutStore"]
    Main --> Settings["SettingsStore"]
```

The shell routes settings and trainer events while the workspace manages pages and workout files.

- `TrainerStatus` emits `SaveChoices` with the remembered trainer and history, plus `Connected`, `Disconnected` and `Lost`; the window saves choices and forwards connection events to the workspace.
- `Workspace` emits `RideActive` through the window to `TrainerStatus`, and `FtpChanged` when the rider chooses a finished FTP test's score. The window saves that score like any FTP change. Reconnection is managed by `TrainerStatus`, not requested by the workspace.

## Workspace: pages, files and rides

`Workspace` (`workspace.rs`) is the window's content: an `adw::ToastOverlay` around an `adw::NavigationView` whose root page is the `Library`. It owns the `WorkoutStore`, the sorted in-memory `Vec<Workout>`, the current `Ftp`, the connected trainer, the optional `Controller<Composer>` and the optional `Controller<RideScreen>`.

- **Reload is the synchronization point.** `reload` reads all workouts, sorts them with `sort_workouts`, and pushes them to the library with the count of unreadable files. The workspace reloads after its successful new-workout and built-in-copy saves, deletes and restores, after an import batch, and after any page is popped (`Popped`); composer edits are reflected in the library when its page is popped. A load error produces a toast and leaves the previous list in memory.
- **Pop drops the controller.** The composer or ride is dropped when its page is popped; the comment on `ride` notes that dropping the ride page stops the ride.
- **Starting a ride** (`start_ride`) refuses if a ride already exists or `blocked_reason` (trainer features, FTP, workout) says no, in which case the reason appears in a toast. Otherwise it plans the workout into steps and builds a `Ride::test` (FTP tests: intensity and skipping refused) or `Ride::new`, launches `RideScreen`, pushes its page and reports the ride active. Built-in FTP tests are ridden by id; duplicating a built-in saves a plain copy with a unique name and opens nothing. A ride ending or its page being left or popped reports inactive.
- **Delete is undoable** by a toast whose Undo button sends `Restore` with the deleted workout.
- **Import and export** (`import_file`, `choose_export`, `export`): format comes from the file extension (unknown extension is reported, not guessed), the core importer converts with the current FTP, the workout name is made unique across existing names and names taken earlier in the same batch, and a summary dialog lists each file's outcome and notes. Export is refused before the file chooser opens if the format cannot hold the workout; missing FTP produces a toast and unsupported workout behavior a dialog. Export writes with `fs::write` and reports failure in a toast without creating folders. Details: [Workout File Import and Export](../persistence/workout-file-formats.md).
- **Trainer events** update the cached trainer, the ride (if open) and the Ride-button enablement of the library and composer (`set_trainer_connected`). Both disconnect and loss clear the trainer and send `TrainerLost` to an open ride, which pauses if in progress. In normal UI operation the rider cannot manually disconnect while a ride is active. On loss, `TrainerStatus` independently waits for the same system-connected trainer and retries attachment during the active ride. Once attached, the ride switches its command queue and readings to the new link; the rider must resume it. Failed trainer listing retains the last snapshot rather than treating the error as a link loss.

## Diagnostics

`diagnostics.rs` installs a global `log` logger that writes `flywheel: <message>` lines to stderr (the journal keeps them; the app keeps no log file). It accepts only records at Info or above whose target's first `::` segment is one of `flywheel`, `flywheel_core`, `flywheel_trainer`, so records from dependencies such as `bluer` and lookalike crate names are dropped. Each line is written in one call under the stderr lock, and write failures are ignored. `install_stderr` is idempotent (an already-set logger stays), and `install(sink)` swaps in a writer for tests, which can set the global logger only once per process; the stderr-logger test therefore lives in its own test binary, `tests/diagnostics_stderr.rs`, apart from `tests/diagnostics.rs`.

## Where to change things

- New top-level window behaviour or a new persisted preference: `MainWindow` (`lib.rs`) plus the `Settings` type in `flywheel-core` ([Settings and Workout Persistence](../persistence/settings-and-workout-store.md)).
- New page, file action or ride-start rule: `Workspace`.
- Anything that talks to the system must go through an injected trait object so tests can substitute it.

## Focused tests

`tests/main_window.rs` launches the real window with temporary settings and a fake backend, checks its title and default size, and verifies zone persistence, invalid drafts and removal. `tests/ftp_ui.rs` exercises all standard sets, confirmation and cancellation. `tests/window_size_ui.rs`, `tests/trainer_ui.rs` and `tests/ride_ui.rs` cover window persistence, trainer behavior and ride/close flows respectively. See [Test Strategy](../testing/test-strategy.md) for the UI harness.

Related pages: [Workout Library and Composer](composer-and-library.md), [Ride Screen](ride-screen.md).
