---
type: persistence
title: Settings and Workout Store
description: Flywheel's XDG settings and workout JSON stores, including schema compatibility, trainer history, safe writes, and recovery from invalid data.
tags: [persistence, settings, workout-store, xdg, json, schema-version, atomic-write, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-ecec217f0bcddfec5e508d03
    resource: repo://crates/flywheel-core/src/limits.rs
  - id: openwiki-source-3965b429f178231fe2eb595e
    resource: repo://crates/flywheel-core/src/settings.rs
  - id: openwiki-source-fab7587fae9ffc787e992cdd
    resource: repo://crates/flywheel-core/src/store.rs
  - id: openwiki-source-457ad76c82ef56ba67ec31a5
    resource: repo://crates/flywheel-core/src/workout_store.rs
  - id: openwiki-source-a73b5d326c57ca7a9d7360c0
    resource: repo://crates/flywheel-core/src/workout.rs
  - id: openwiki-source-9c97282a9f5c7316ad94d9e4
    resource: repo://crates/flywheel-core/tests/settings.rs
  - id: openwiki-source-1d62221fb6c73500f962c9cc
    resource: repo://crates/flywheel-core/tests/store_failures.rs
  - id: openwiki-source-fca57316257424253be75dc3
    resource: repo://crates/flywheel-core/tests/workout_store.rs
  - id: openwiki-source-c2688ad299a10d5ef511a644
    resource: repo://crates/flywheel-core/tests/workout.rs
  - id: openwiki-source-d3f3a719942d74b60964d4c4
    resource: repo://crates/flywheel/src/composer.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-6a9f60eaa25cf8ce24d96ce2
    resource: repo://crates/flywheel/src/library.rs
  - id: openwiki-source-5a62296dd847b5dad0723106
    resource: repo://crates/flywheel/src/trainer_status.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
  - id: openwiki-source-f3e9bfbb130f2162fd762be9
    resource: repo://crates/flywheel/tests/app_data.rs
  - id: openwiki-source-68eb3c8b40154a12c8e52747
    resource: repo://crates/flywheel/tests/ftp_ui.rs
  - id: openwiki-source-02c3991d8229eae19be94e7c
    resource: repo://crates/flywheel/tests/library_ui.rs
  - id: openwiki-source-3d72886ca05d1742e01dedac
    resource: repo://crates/flywheel/tests/trainer_ui.rs
  - id: openwiki-source-fd34d37e7ec89fbb3a755362
    resource: repo://crates/flywheel/tests/window_size_ui.rs
  - id: openwiki-source-cbbb6d48b4e64b0c7095d3a6
    resource: repo://dev/test-run.sh
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---

# Settings and Workout Store

Flywheel keeps user settings in one JSON file and saved workouts in a folder of individual JSON files. The stores live in `flywheel-core`, without a GTK dependency; the app selects their paths and handles their outcomes. See [Workspace Architecture](../architecture/workspace-overview.md), [Application Shell](../app/application-shell.md), and [Workout Library and Composer](../app/composer-and-library.md). The [Workout and Block Model](../domain/workout-model.md) describes workout contents; [Workout File Import and Export](workout-file-formats.md) covers external formats.

## Where the files live

`run()` obtains per-user locations from GLib and passes plain paths to the main window:

- `$XDG_CONFIG_HOME/flywheel/settings.json` for settings;
- `$XDG_DATA_HOME/flywheel/workouts/<id>.json` for workouts.

GLib supplies its usual user-directory defaults when the XDG variables are not set. `run_with` accepts explicit paths, as do `SettingsStore::new` and `WorkoutStore::new`. Constructing a store only holds a path; it does not read or create anything. GLib caches directory resolution, so `dev/test-run.sh` sets isolated XDG directories and a session bus before each test binary starts ([Test Strategy](../testing/test-strategy.md)).

## Settings schema

`Settings::to_json` writes pretty-printed JSON with a final newline. Version 1 contains:

- `version`: the schema version, currently `Settings::VERSION = 1`.
- `ftp`: the required [FTP](../domain/ftp-and-tests.md) in whole watts. Deserialization validates the inclusive 50–600 W range; an invalid FTP makes the file malformed.
- `power_zones`: an optional list of `{ name, lower_percent, upper_percent }`. Names are trimmed, nonempty and at most 100 characters; whole-percent bounds must be ordered and within 1–300. An invalid saved zone makes the settings malformed, unlike an invalid window. Preferences changes update the workspace and open composer as well as the file.
- `trainer`: an optional `{ id, name }` for the selected trainer that the app attempts to attach to when the system reports it connected.
- `trainer_history`: an optional list of the same trainer objects, ordered most recently used.
- `window`: an optional `{ width, height, maximized? }` in logical pixels. `maximized` defaults to false and is omitted when false.

Absent optional fields default to none or an empty list, and none or empty lists are omitted on write. Older version-1 files therefore load without zones, history, trainers or window state. Unknown fields are ignored on read, but are not retained if this release rewrites the file. `Settings::from_json` first parses the version and rejects versions above 1 as `NewerVersion { found, supported }` before parsing the other fields, even if their shape has changed.

### Trainer history

`MainWindow` passes the saved selection and history to `TrainerStatus`. On initialization, if the selected trainer is missing from history, it is inserted at the front in memory for compatibility with files written before history existed. A successful attachment moves that device to the front, removing entries with the same ID; only a successful explicit pick changes the remembered selection. The status sends selection and history together to the window for saving. A failed connection does not add a history entry.

The picker displays previously used trainers that are no longer system-connected as disabled, disconnected rows. **Stop using trainer** disconnects and suppresses automatic selection for the current launch but retains the selection and history. **Forget trainer**, available for the connected device outside a ride, removes that device from history and clears the remembered selection. See [Trainer Abstraction](../trainer/trainer-abstraction.md) for the connection boundary.

The ID can be a Bluetooth address and the name identifies equipment: `RememberedTrainer` prints `RememberedTrainer(<redacted>)` in debug output, and a malformed settings error displays only a line and column rather than serde's value-bearing message. The file itself still contains the ID and name; protect it accordingly. See [Ride Screen](../app/ride-screen.md) and [Repository Conventions](../operations/repository-conventions.md).

### Window recovery and close

A `window` value that cannot deserialize as a window—for example a missing height, a string, or a width outside 32-bit range—is treated as absent without losing the FTP or trainer. Signed zero or negative sizes do deserialize, but `RememberedWindow::size()` accepts only widths of at least 400 and heights of at least 300. Otherwise the app opens at its default size; a separately saved maximized flag still applies.

At close, `RememberedWindow::at_close(live, saved, monitor)` normally uses the live size. If the saved size exceeds the monitor, the window system may clamp or maximize it. A maximized live window retains the saved window; otherwise each clamped side retains its saved value unless the rider made that side smaller than the monitor. This avoids gradually shrinking a preferred size on a smaller display. `remember_window_size` skips invalid sizes and does not write if the result is unchanged.

## Loading and saving settings

`SettingsStore::load` returns `Valid(settings)` or `NoValidSettings(cause)`:

| Cause | Meaning |
| --- | --- |
| `Missing` | The file does not exist (`NotFound`). |
| `Unreadable` | The path cannot be read, for example a directory where the file belongs. |
| `Malformed` | JSON, field types, FTP or a validated power zone are invalid. |
| `NewerVersion` | The schema version is newer than this release supports. |

The app logs any invalid outcome and opens the first-launch FTP prompt. Only `NewerVersion` sets `may_write` false for the lifetime of that window: the entered FTP and later changes work in memory, but even close-time window persistence cannot overwrite the newer file. For missing, unreadable or malformed settings the app allows a save after FTP entry; an unreadable path may still prevent the write. A corrupt file can therefore be replaced, while a newer one is left untouched.

```mermaid
flowchart TD
    Load["Load settings"] --> Valid{"Valid settings?"}
    Valid -->|Yes| Memory["Keep settings in memory"]
    Valid -->|No| Prompt["Ask for FTP"]
    Prompt --> Newer{"Newer version?"}
    Newer -->|Yes| Block["Keep changes in memory and block writes"]
    Newer -->|No| Allow["Allow whole-file saves"]
    Memory --> Allow
```

The settings load outcome determines whether the window permits subsequent writes.

The first FTP creates a `Settings` value; subsequent FTP changes preserve its other fields. FTP, zone, trainer-choice and window changes update this shared value and use `MainWindow::save` to write the whole file. Zone or trainer changes arriving before settings exist are dropped with a warning; an otherwise-valid close-time window size is likewise dropped. If a settings write fails, it is logged and the changed value remains in memory for the run. The write-protection decision is owned by `MainWindow`, not `SettingsStore::save`: callers using the store directly must enforce their own newer-version policy.

## Saving without a half-written file

Both stores create their parent folder as needed and call `write_then_rename`: write JSON to a temporary file beside the target (`settings.json.tmp` or `<id>.json.tmp`), call `sync_all`, close it, and rename it over the target. This avoids exposing a partially written target under normal same-filesystem rename semantics. On a write or rename error, the store attempts to remove the temporary file and returns the error; cleanup itself is best effort. The code does not sync the parent directory or coordinate concurrent writers using the same temporary name, so this is not a guarantee of durable commits after every crash or safe concurrent saves.

A failed settings save is logged. Workout save failures are reported in the UI: workspace saves show a toast, composer autosave shows an inline message while keeping the workout in memory, and imports report per-file failures in their summary.

## The workouts folder

`WorkoutStore` stores one workout per UUID-named `<id>.json`. The file contains version, ID, name, description and blocks. The ID inside must match the filename: a mismatched file is skipped, so operations on a loaded workout use its own file. Current writes use workout format version **2**; the reader accepts versions 1 and 2, checks the version before the remaining shape, then validates the name, blocks and total duration. A supported version-1 workout is written as version 2 when next saved. See the [workout model](../domain/workout-model.md) for block semantics.

- `load_all` reads regular `*.json` files. A missing folder is an empty library; directories named `*.json`, other extensions and leftover `*.json.tmp` files are ignored. A folder or directory-entry read error is returned.
- An unusable file is skipped and left unchanged. Each `SkippedWorkout` contains its filename and `WorkoutError`: unreadable, malformed, newer or unsupported older version, limit violation, or ID mismatch. Valid workouts still load sorted by case-insensitive name and then ID; skips are sorted by filename.
- `save` validates first, returning `SaveError::Invalid` without writing an invalid workout; I/O failures return `SaveError::Io`. Saving an existing ID replaces its file.
- `delete` removes the file for the given ID. An already missing file is success; other removal errors are returned.

Skipping protects a file during loading, not against every possible direct store operation: `save` and `delete` operate on the supplied ID and do not recheck the existing file's version. The normal library only offers loaded workouts for editing or deletion; an external caller that reuses a skipped file's ID must avoid overwriting it.

### Application handling

`Workspace::reload` loads at startup and after operations such as creation, deletion, restoration, import, duplication and returning from a page. Composer edits autosave through a cloned store; the library is refreshed when the page is popped, not after every individual edit. The library shows only the number of skipped files, for example “1 workout file could not be read.”; filenames and causes remain available in the load result. A folder read failure shows a toast. Built-in FTP tests are not stored in the folder; duplicating one creates an ordinary editable workout ([FTP Value and FTP Test Protocols](../domain/ftp-and-tests.md)).

## Compatibility and tests

Settings version 1 has grown through defaulted fields; an incompatible future version signals older apps to refuse it and the main window to leave it alone. Workout version 2 reads version 1 but skips newer files. Changes to retained settings or workout formats are treated as minor version changes under the repository's [versioning conventions](../operations/repository-conventions.md) and [release process](../operations/ci-and-release.md).

Focused tests cover the boundaries:

- `crates/flywheel-core/tests/settings.rs` checks round trips, optional history and zones, invalid values, newer versions, redaction, window recovery and monitor-clamp cases.
- `crates/flywheel-core/tests/workout_store.rs` checks sorting, validation, deletion, ignored temporary files and byte-for-byte preservation of corrupt, newer and mismatched files. `tests/workout.rs` checks version-1 compatibility; `tests/store_failures.rs` exercises failed writes and deletes.
- App tests `ftp_ui.rs`, `window_size_ui.rs`, `trainer_ui.rs` and `library_ui.rs` cover first launch, newer-file write protection, trainer history and stop/forget, and skipped-file reporting. They use isolated test data and a fake trainer ([Test Strategy](../testing/test-strategy.md)).
- `crates/flywheel/tests/app_data.rs` separately checks application identity consistency across desktop metadata and resources, HTTPS project URLs and the unique application flag.
