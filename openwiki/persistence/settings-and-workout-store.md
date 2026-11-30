---
type: persistence
title: Settings and Workout Store
description: How Flywheel stores settings and workouts in XDG user directories, handles JSON version compatibility and load failures, and safely writes changes.
tags: [persistence, settings, workout-store, xdg, json, schema-version, atomic-write, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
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
  - id: openwiki-source-c33c80c5664360d615d2339e
    resource: repo://crates/flywheel-core/tests/workout_edit_misses.rs
  - id: openwiki-source-fca57316257424253be75dc3
    resource: repo://crates/flywheel-core/tests/workout_store.rs
  - id: openwiki-source-d3f3a719942d74b60964d4c4
    resource: repo://crates/flywheel/src/composer.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-6a9f60eaa25cf8ce24d96ce2
    resource: repo://crates/flywheel/src/library.rs
  - id: openwiki-source-b07e4f0f9449a334f3d7e8e2
    resource: repo://crates/flywheel/src/preferences.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
  - id: openwiki-source-f3e9bfbb130f2162fd762be9
    resource: repo://crates/flywheel/tests/app_data.rs
  - id: openwiki-source-68eb3c8b40154a12c8e52747
    resource: repo://crates/flywheel/tests/ftp_ui.rs
  - id: openwiki-source-02c3991d8229eae19be94e7c
    resource: repo://crates/flywheel/tests/library_ui.rs
  - id: openwiki-source-fd34d37e7ec89fbb3a755362
    resource: repo://crates/flywheel/tests/window_size_ui.rs
  - id: openwiki-source-cbbb6d48b4e64b0c7095d3a6
    resource: repo://dev/test-run.sh
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# Settings and Workout Store

Flywheel keeps two kinds of user data as readable JSON: one **settings file** and a **workouts folder** with one file per workout. The stores live in `flywheel-core` and have no GTK dependency ([Workspace Architecture](../architecture/workspace-overview.md)). The app chooses the paths and handles the results ([Application Shell](../app/application-shell.md) and [Workout Library and Composer](../app/composer-and-library.md)). For workout structure and external formats, see [Workout and Block Model](../domain/workout-model.md) and [Workout File Import and Export](workout-file-formats.md).

## Where the files live

`run()` builds paths from GLib's per-user folders and passes them to the window:

- Settings: `flywheel/settings.json` under the user **config** folder.
- Workouts: `flywheel/workouts/<id>.json` under the user **data** folder.

`SettingsStore::new` and `WorkoutStore::new` only hold a path; they do not read or create anything. `run_with` accepts alternative paths. GLib resolves its folders from the XDG environment on first use, so `dev/test-run.sh` sets temporary XDG data, cache and config locations before each test binary starts ([Test Strategy](../testing/test-strategy.md)).

```mermaid
flowchart TD
    Launch["Application launch"] --> SettingsLoad["MainWindow loads settings"]
    SettingsLoad --> Valid["Valid settings in memory"]
    SettingsLoad --> Prompt["Invalid or missing settings: ask for FTP"]
    Prompt --> Memory["Keep entered settings in memory"]
    Valid --> Change["FTP, zones, trainer or window change"]
    Memory --> Change
    Change --> Gate{"File from newer version?"}
    Gate -->|Yes| NoWrite["Do not overwrite settings"]
    Gate -->|No| SettingsSave["Save whole settings file"]
    Launch --> Reload["Workspace loads workouts"]
    Reload --> Library["Library shows valid workouts and skip count"]
    Reload --> FolderError["Folder error: toast"]
    SettingsSave --> SafeWrite["Write temporary file, sync, rename"]
    WorkoutEdit["Composer or workspace saves workout"] --> Validate["Validate workout"]
    Validate -->|Valid| SafeWrite
    Validate -->|Invalid| SaveError["Report save failure"]
```

*Persistence flow: settings and workout loading are independent; both stores use the same temporary-file write mechanism.*

## The settings file

`Settings` is `{ version, ftp, power_zones?, trainer?, window? }`, written as pretty-printed JSON with a final newline.

- **`version`** is the schema version. This release writes and reads version 1 (`Settings::VERSION`).
- **`ftp`** is the rider's required global `Ftp` ([FTP Value and FTP Test Protocols](../domain/ftp-and-tests.md)). Its deserializer rejects values outside 50–600 W.
- **`power_zones`** is a list of `{ name, lower_percent, upper_percent }` ranges relative to FTP. Names are trimmed, nonempty and at most 100 characters; bounds are ordered whole percentages from 1 to 300 inclusive. Invalid saved zones make the settings malformed, unlike an invalid window. An empty list is omitted when written and a file without it loads with no zones.
- **`trainer`** is the one remembered trainer, `{ id, name }`, used to reconnect at launch. The id is the Bluetooth backend's device identifier and the name is shown to the rider. When absent the key is omitted.
- **`window`** is the main window's last size, `{ width, height, maximized? }`, in logical pixels. A window that was not maximized is written without the `maximized` key; older files without it load as not maximized. The whole window key is omitted when absent.

Unknown fields are ignored when read, and the optional fields have defaults, so files from before zones, trainers or window sizes existed still load. A rewrite includes only fields known to the running release, however, so unknown fields do not survive it.

Preferences saves valid zone edits as they are typed. An invalid edit shows an error and keeps that zone's last valid value; a newly added zone is omitted until valid. Configured zones become composer target choices, while a zone already saved in a workout remains available even if it no longer appears in settings.

### Reading is version-first

`Settings::from_json` first reads only `version` and refuses a file above 1 with `NewerVersion { found, supported }`, before parsing the other fields. A newer file is therefore reported as newer even if its other fields have changed shape. Otherwise the whole file is parsed; the settings reader does not reject a lower version solely for being lower.

### A bad window never costs the rider the rest

The `window` field is read leniently: a value that is not a window, such as a width too large for 32 bits, a missing height or a string, becomes none instead of failing the file. The numbers are signed, so zero or negative sizes still load. `RememberedWindow::size()` accepts sizes at least 400 by 300 (including exactly 400 by 300); otherwise the window opens at its default size. A maximized window with an unusable size still opens maximized at the default size.

### Remembering a size larger than the monitor

`RememberedWindow::at_close(live, saved, monitor)` normally returns the live window. When a saved size exceeds the monitor, the window system may clamp or maximize it, so the live size may not reflect the rider's choice. A maximized live window keeps the saved window; otherwise each oversized saved side is kept unless the rider made that side smaller than the monitor. The app writes the result only when it differs from the stored value, and not for a live size under the minimum, so closing an unresized window leaves the file untouched.

### Privacy of what is stored

The remembered trainer's id is a Bluetooth address on real hardware and its name identifies the rider's equipment. `RememberedTrainer` implements `Debug` as `RememberedTrainer(<redacted>)`; malformed settings error text gives only the line and column, because serde's own message can repeat the value it met. See [Ride Screen](../app/ride-screen.md) and [Repository Conventions](../operations/repository-conventions.md).

## Load outcomes for settings

`SettingsStore::load` returns either `Valid(settings)` or `NoValidSettings(cause)`:

| Cause | When |
| --- | --- |
| `Missing` | There is no file (`NotFound`) |
| `Unreadable` | The path cannot be read, for example a folder where the file belongs |
| `Malformed` | Empty or corrupt JSON, wrong field types, invalid zones, or an FTP outside its range |
| `NewerVersion` | The file's version is above this release's |

`MainWindow::init` logs a warning and asks for an FTP for every `NoValidSettings`. A newer file sets `may_write` to false: the entered FTP is kept in memory for this run but nothing is written, even on close. Missing, unreadable and corrupt files leave writes enabled; entering a valid FTP attempts to replace the file, but an I/O failure can prevent that. Tests check that a corrupt file is replaced and a newer file remains byte-for-byte unchanged.

FTP, power zones, a remembered or cleared trainer and window size update the same in-memory `Settings`; `MainWindow::save` writes it whole. The first FTP creates settings, and subsequent FTP changes preserve the other fields. Zones, trainer or window updates before settings exist are dropped with a warning. A zone change is also forwarded to the workspace and an open composer; FTP changes are likewise propagated. A failed settings write is logged and the settings remain in memory.

## Saving without a half-written file

Both stores create the parent folder if needed, then use `write_then_rename`: write JSON to a temporary file beside the target (`settings.json.tmp` or `<id>.json.tmp`), call `sync_all`, close it and rename it over the target. This avoids exposing a partially written target during the normal replace operation. If the write or rename fails, the store returns the error and **attempts** to remove the temporary file; cleanup errors are ignored. The failure tests put a directory at the target and verify the error and removal of the temporary file in that case. Directory creation errors also return immediately.

The fixed temporary names are not a locking or concurrent-writer protocol, and the code does not sync the parent directory after rename; do not treat this as a guarantee of cleanup or durable metadata after every crash. A failed settings save is logged. Workout save failures are surfaced according to the caller: the composer shows an inline message and retains its in-memory workout, workspace actions show a toast, and imports include the error in their per-file summary.

## The workouts folder

`WorkoutStore` owns a folder of `<id>.json` files named by UUID. On load, the id inside the parsed file must match its exact file name; otherwise the file is skipped, preventing a loaded workout from later being saved or deleted under a different file's name.

- **`load_all`** reads `*.json` paths that are regular files. A missing folder is an empty library. Directories named `*.json` and leftover `*.json.tmp` files are ignored. Other directory-read or entry errors are returned.
- **An unusable file is skipped, reported and not changed by loading.** A `SkippedWorkout { file_name, cause }` identifies unreadable or malformed files, unsupported or newer versions, workouts outside the limits, and id mismatches. Valid workouts still load, sorted case-insensitively by name and then by id; skipped entries are sorted by file name. Tests check corrupt, newer and renamed files remain byte-for-byte unchanged, as well as invalid block limits.
- **`save`** validates the name, every block and total duration before creating the folder or writing. An invalid workout returns `SaveError::Invalid`; an I/O failure returns `SaveError::Io`. Saving the same id replaces its file.
- **`delete`** removes the file for one id. A file already gone is not an error; other removal failures are returned.

### Workout JSON versions

Workout files and settings have independent version numbers. `Workout::to_json` writes workout format **2**, with `version`, `id`, `name`, `description` and `blocks`, as pretty-printed JSON with a final newline. `Workout::from_json` checks the version before parsing the full shape: it accepts versions **1 and 2**, rejects higher versions as `NewerVersion` and versions below 1 as `UnsupportedVersion`, then validates the workout. A missing description defaults to empty. Saving a loaded version 1 workout writes it in version 2; loading alone does not rewrite it. Newer or otherwise unusable files remain in the folder rather than being migrated or deleted during load.

### What the app does with the results

`Workspace::reload` runs at startup and after relevant operations, including successful create, delete, restore and duplication, imports, and navigation back from the composer. It keeps the loaded workouts and gives the library only the **count** of skipped files, displayed as “1 workout file could not be read.” or “N workout files could not be read.” Names and causes remain available in the core result. A folder that cannot be read shows a toast. The composer autosaves through the same store; returning to the library reloads it. Delete offers Undo, which saves the removed workout again. Built-in FTP tests are not stored in the folder; duplicating the ramp test saves an ordinary editable workout ([FTP Value and FTP Test Protocols](../domain/ftp-and-tests.md)).

## What the rider keeps across versions

Settings remain at version 1 while optional fields have been added. A settings version bump can signal a change an old release must not read, in which case the old app leaves the newer file alone. Workout format 2 is written now and format 1 remains readable, subject to validation. In this repository, a change to the settings or workout file format counts as a change to what a user keeps, requiring a **minor** version bump ([Repository Conventions](../operations/repository-conventions.md) and [CI, Versioning, Release and Flatpak Packaging](../operations/ci-and-release.md)).

## Application identity data

`crates/flywheel/tests/app_data.rs` checks that the desktop entry, metainfo and compiled icon resource carry the application ID from `flywheel::APP_ID`, that project URLs are HTTPS and not placeholders, and that the application is unique so a second launch reaches the running instance. It checks the compiled icons and their theme lookup, skipping the lookup when there is no display. Changing the ID in only one place fails these tests.

## Tests

- `crates/flywheel-core/tests/settings.rs` covers JSON round trips, zones and their validation, missing and malformed fields, version handling, atomic saves, window validity and monitor-clamping behavior.
- `crates/flywheel-core/tests/store_failures.rs` checks failed replacement cleanup, unreadable workout folders and failed delete.
- `crates/flywheel-core/tests/workout_store.rs` covers workout round trips, skipped files and identity checks, temporary files, sorting and delete.
- App-level `ftp_ui.rs` and `window_size_ui.rs` cover first launch, persistence and protection of newer settings. `library_ui.rs` checks the skipped-file count and unchanged files; composer tests cover editing and autosave. UI tests run under Broadway with the fake trainer ([Test Strategy](../testing/test-strategy.md)).
