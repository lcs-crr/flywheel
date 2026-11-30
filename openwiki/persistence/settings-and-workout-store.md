---
type: persistence
title: Settings and Workout Persistence
description: How Flywheel keeps the rider's settings (FTP, remembered trainer, window size) in one JSON file under the user config folder and the rider's workouts as one JSON file each under the user data folder, including load outcomes for missing, corrupt and newer files, skip-and-report loading of unusable workouts, atomic saves, failure behaviour and what a rider keeps across versions.
tags: [persistence, settings, workout-store, xdg, json, schema-version, atomic-write, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-3965b429f178231fe2eb595e
    resource: repo://crates/flywheel-core/src/settings.rs
  - id: openwiki-source-fab7587fae9ffc787e992cdd
    resource: repo://crates/flywheel-core/src/store.rs
  - id: openwiki-source-457ad76c82ef56ba67ec31a5
    resource: repo://crates/flywheel-core/src/workout_store.rs
  - id: openwiki-source-9c97282a9f5c7316ad94d9e4
    resource: repo://crates/flywheel-core/tests/settings.rs
  - id: openwiki-source-1d62221fb6c73500f962c9cc
    resource: repo://crates/flywheel-core/tests/store_failures.rs
  - id: openwiki-source-fca57316257424253be75dc3
    resource: repo://crates/flywheel-core/tests/workout_store.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-6a9f60eaa25cf8ce24d96ce2
    resource: repo://crates/flywheel/src/library.rs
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
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# Settings and Workout Persistence

<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/app/application-shell.md] link "/openwiki/app/application-shell.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/app/composer-and-library.md] link "/openwiki/app/composer-and-library.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/domain/workout-model.md] link "/openwiki/domain/workout-model.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/persistence/workout-file-formats.md] link "/openwiki/persistence/workout-file-formats.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Flywheel keeps exactly two kinds of user data on disk, and both are plain JSON that a person can read: one **settings file** and a **workouts folder** with one file per workout. The two stores live in `flywheel-core` (`settings.rs`, `store.rs`, `workout_store.rs`) and use only the standard library, `serde` and `uuid`, with no GTK dependency ([Workspace Architecture](/openwiki/architecture/workspace-overview.md)). The app crate decides where the files are and what to do with each outcome ([Application Shell](/openwiki/app/application-shell.md) and [Workout Library and Composer](/openwiki/app/composer-and-library.md)). The shape of one workout file is described in [Workout and Block Model](/openwiki/domain/workout-model.md), and the foreign formats that are converted into workouts are in [Workout File Import and Export](/openwiki/persistence/workout-file-formats.md).

## Where the files live

`run()` in the app crate builds the two locations from GLib's per-user folders and hands them to the window as plain paths:

- the settings file is `settings.json` in a `flywheel` folder under the user **config** folder;
- the workouts are `<id>.json` files in a `workouts` folder inside a `flywheel` folder under the user **data** folder.

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Nothing is read or created when a store is constructed: a `SettingsStore` or `WorkoutStore` only holds a path until it is asked to load or save. Because GLib resolves these folders from the XDG environment variables the first time it is used, the test runner `dev/test-run.sh` sets them to a temporary folder for every test binary, and the tests never touch a developer's real settings or workouts ([Test Strategy](/openwiki/testing/test-strategy.md)).

## The settings file

`Settings` is `{ version, ftp, trainer?, window? }`, written as pretty-printed JSON with a final newline.

- **`version`** is the schema version. This release writes and reads version 1 (`Settings::VERSION`).
<!-- openwiki: broken internal link [/openwiki/domain/ftp-and-tests.md] link "/openwiki/domain/ftp-and-tests.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- **`ftp`** is the rider's `Ftp`, the one required global value ([FTP Value and FTP Test Protocols](/openwiki/domain/ftp-and-tests.md)). Because `Ftp` validates while it deserializes, a file holding an FTP outside 50 to 600 W does not load as settings at all.
- **`trainer`** is the one remembered trainer, `{ id, name }`, that the app reconnects to at launch. The id is whatever the Bluetooth backend uses to find the device again, and the name is what the rider sees. A file with no trainer does not get the key when it is written.
- **`window`** is the main window's last size, `{ width, height, maximized? }`, in logical pixels. A window that was not maximized is written without the `maximized` key, and an older file without the key loads as not maximized.

The settings file is designed to grow. A field that an older release does not know is ignored when that release reads the file, and each optional field has a default, so a file from before trainers or window sizes existed still loads. A saved file is written from the fields the running release knows, so a field added by a later release would not survive a rewrite by an older one.

### Reading is version-first

`Settings::from_json` first reads only the `version` number and refuses a file whose version is above 1 with `NewerVersion { found, supported }`, before it tries to read the rest. A newer file is therefore reported as newer even if its other fields have changed shape. Only then is the whole file parsed.

### A bad window never costs the rider the rest

The `window` field is read leniently: a value that is not a window (a width too large for 32 bits, a missing height, a string) reads as none instead of failing the file, so a size that cannot be read never costs the rider their FTP and trainer. The numbers are signed so that a zero or negative size still loads. `RememberedWindow::size()` is what decides whether a stored size is real: both sides must be at least 400 by 300 (exactly 400 by 300 is valid), and otherwise the window opens at its default size. A maximized window with an unusable size still loads as maximized with no size.

### Remembering a size larger than the monitor

`RememberedWindow::at_close(live, saved, monitor)` decides what to write when the window closes. Normally it is the live window. But a saved size larger than the monitor cannot be shown: the window system clamps it, often maximizing the window too, so the live window says nothing about what the rider chose, and writing it back would shrink the saved size on every close on a smaller monitor. So while the live window is only what the clamp made of the saved size, the saved size is kept: a maximized live window keeps the saved window as it is, and otherwise each side is kept unless the rider made that side smaller than the monitor. The app calls this from `remember_window_size`, which writes only when the result differs from what is stored and not at all for a size under the minimum, so closing an unresized window leaves the file untouched.

### Privacy of what is stored

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The remembered trainer's id is a Bluetooth address on real hardware and its name identifies the rider's equipment, so `RememberedTrainer` implements `Debug` as the fixed text `RememberedTrainer(<redacted>)`, and the error text for a malformed file gives only the line and column, because serde's own message repeats the value it met. A diagnostics line can therefore never leak either one (see [Ride Screen](/openwiki/app/ride-screen.md) for the diagnostics that surround the ride, and [Repository Conventions](/openwiki/operations/repository-conventions.md) for the public-repository rule behind it).

## Load outcomes for settings

`SettingsStore::load` has only two results: `Valid(settings)`, or `NoValidSettings(cause)`. The cause names why, for a diagnostic line, and is one of:

| Cause | When |
| --- | --- |
| `Missing` | There is no file (`NotFound`) |
| `Unreadable` | The path exists but cannot be read, for example a folder where the file belongs |
| `Malformed` | Empty or corrupt JSON, wrong field types, or an FTP outside its range |
| `NewerVersion` | The file's version is above this release's |

The app (`MainWindow::init`) treats every `NoValidSettings` the same way for the rider: it logs a warning and opens the first-launch prompt that asks for an FTP. What differs is whether the file may be overwritten. A newer file sets `may_write` to false, so the prompt still works for this run, the entered FTP is kept in memory, but nothing is written, not even when the window closes. A missing, unreadable or corrupt file leaves `may_write` true, and the first valid FTP the rider enters replaces the file. The tests pin both: a corrupt file is replaced when the rider continues, and a newer file's bytes are identical after the window closes.

All writes then go through one method, `MainWindow::save`, which writes the in-memory settings. FTP changes, a newly remembered or cleared trainer and the window size all update the one `Settings` value and write the whole file. The first FTP creates the settings, after which only the FTP changes, so the remembered trainer is kept. A trainer or window size that arrives before any settings exist (only while the first-launch prompt is open) is dropped with a warning, because there is nothing yet to write them into.

## Saving without a half-written file

Both stores write the same way (`write_then_rename`): create the parent folder if needed, write the JSON to a temporary file beside the target (`settings.json.tmp`, or `<id>.json.tmp` for a workout), call `sync_all` on it, then rename it over the real file. A crash leaves either the old file or the new one. If any step fails, the temporary file is removed and the error is returned, so a failed save leaves neither a half-written file nor a stray temporary file (`tests/store_failures.rs` makes a folder stand where the file belongs and checks both).

A failed settings save is only logged, and the settings stay in memory for the rest of the run. A failed workout save is shown to the rider as a toast ("The workout could not be saved: ...").

## The workouts folder

`WorkoutStore` owns a folder in which each workout is one `<id>.json`, named by its UUID. The id inside the file must match the file name, so saving or deleting one workout can never touch another file.

- **`load_all`** reads every `*.json` file that is a regular file. A missing folder is an empty library, not an error. Folders named `*.json` and leftover `*.json.tmp` files are ignored. Any other read error of the folder itself is returned.
- **A file that cannot be used is skipped, reported and never changed.** Each skip is a `SkippedWorkout { file_name, cause }` where the cause is the `WorkoutError`: unreadable, malformed JSON, a newer file version, an unsupported older one, a workout that breaks the limits, or an id that does not match the file name. The test writes a corrupt file, a newer-version file and a renamed file and checks that all three are reported, that the one valid workout still loads, and that the three files are byte-for-byte the same afterwards. A rider's workout is therefore never lost because a newer release or a hand edit produced a file this release cannot read.
- The loaded workouts come back sorted by name (case-insensitive, then id) and the skipped files by file name.
- **`save`** validates the workout first, so an invalid workout writes nothing and no file appears (`SaveError::Invalid`), then creates the folder if needed and writes atomically (`SaveError::Io` on failure). Saving the same id again replaces the file in place.
- **`delete`** removes the file of one id. A file that is already gone is not an error, while a file that cannot be removed is.

### What the app does with the results

<!-- openwiki: broken internal link [/openwiki/domain/ftp-and-tests.md] link "/openwiki/domain/ftp-and-tests.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`Workspace::reload` loads the folder after every change and gives the library the workouts plus a **count** of skipped files, which the library shows as "1 workout file could not be read." or "N workout files could not be read." The file names and causes are available to the code but the rider-facing line is only the count. A folder that cannot be read at all shows a toast, and a save from the composer, a duplicated built-in test or an import uses the same store and reports a failed save the same way. Built-in FTP tests are never in the folder: duplicating one saves an ordinary workout ([FTP Value and FTP Test Protocols](/openwiki/domain/ftp-and-tests.md)).

## What the rider keeps across versions

<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/operations/ci-and-release.md] link "/openwiki/operations/ci-and-release.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Both files carry version 1 today. The settings file has grown by adding optional fields (the remembered trainer, the window size and the maximized flag were each added that way), and a version bump is how a release signals a change an old release must not read; that older release then leaves the file alone instead of overwriting it, as above. In this repository a change to the settings file or the workout file format counts as a change to what a user keeps, which makes it a **minor** version bump ([Repository Conventions](/openwiki/operations/repository-conventions.md) and [CI, Versioning, Release and Flatpak Packaging](/openwiki/operations/ci-and-release.md)).

## Application identity data

`crates/flywheel/tests/app_data.rs` is the other test about files outside the stores. It checks that the desktop entry, the metainfo and the compiled icon resource all carry the application ID from `flywheel::APP_ID`, that the metainfo's project URLs are HTTPS and not placeholders, that both icons are in the compiled resource and found by the icon theme (it skips the theme lookup when there is no display), and that the application is unique so a second launch reaches the running instance. Changing the ID in one place and not the others fails these tests.

## Tests

- `crates/flywheel-core/tests/settings.rs` (about 550 lines) pins the JSON round trip, the written keys, a missing, empty, corrupt, out-of-range, newer and unreadable file, atomic save with no temporary file, files from before trainers and windows, window validity, the maximized flag, and every `at_close` case for a saved size larger than the monitor.
- `store_failures.rs` pins what a failed save, an unreadable workouts folder and a failed delete leave behind.
- `workout_store.rs` (about 480 lines) round-trips every block kind and purpose, skips and reports files that break the limits or the id rule while leaving them alone, ignores temporary files and folders, and checks sort order and delete.
<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- App level, `ftp_ui.rs` covers the first-launch prompt, a corrupt file being replaced, a newer file never overwritten and a Preferences change surviving a relaunch; `window_size_ui.rs` covers the window size and maximized state across launches, including a newer file left untouched on close; `library_ui.rs` covers unreadable workout files being reported and left alone. They run under Broadway with the fake trainer ([Test Strategy](/openwiki/testing/test-strategy.md)).
