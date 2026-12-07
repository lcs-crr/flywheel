---
type: component
title: Composer and Workout Library
description: How the workout library and composer validate and autosave edits, manage built-ins, and hand workouts to rides and file transfer.
tags: [library, composer, chart, validation, autosave, relm4]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
sources:
  - id: openwiki-source-b5bfd731858f7aecfbadfd04
    resource: repo://crates/flywheel-core/src/builtin.rs
  - id: openwiki-source-457ad76c82ef56ba67ec31a5
    resource: repo://crates/flywheel-core/src/workout_store.rs
  - id: openwiki-source-a73b5d326c57ca7a9d7360c0
    resource: repo://crates/flywheel-core/src/workout.rs
  - id: openwiki-source-950467406b4239e6a221984f
    resource: repo://crates/flywheel/src/chart.rs
  - id: openwiki-source-d3f3a719942d74b60964d4c4
    resource: repo://crates/flywheel/src/composer.rs
  - id: openwiki-source-6a9f60eaa25cf8ce24d96ce2
    resource: repo://crates/flywheel/src/library.rs
  - id: openwiki-source-db91a674a2eae93b0b85ac22
    resource: repo://crates/flywheel/src/ride.rs
  - id: openwiki-source-c4014d3c3aac3428b4dbbd51
    resource: repo://crates/flywheel/src/transfer.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
  - id: openwiki-source-02c3991d8229eae19be94e7c
    resource: repo://crates/flywheel/tests/library_ui.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---

# Composer and Workout Library

Two relm4 components make up the workout-authoring surface: `Library` lists workouts and reports rider intent, while `Composer` edits one workout. The [Workspace](application-shell.md) owns navigation, the loaded workout list and library operations; the composer owns its in-memory workout and autosave. The model is described in [Workout and Block Model](../domain/workout-model.md).

## Library

`Library` is a navigation page whose header holds the trainer-status button and library menu. It shows built-in FTP tests above the rider's saved workouts, and a stack switches between an empty state and the saved list.

- **Input comes from the workspace**: `Show { workouts, unreadable }`, `TrainerConnected(Option<Features>)` and `SetFtp(Option<Ftp>)`. Trainer and FTP changes rebuild both saved and built-in rows.
- **Output is intent, not action**: `New`, `Open(id)`, `Delete(id)`, `Ride(id)`, `Export(id, format)`, `RideBuiltIn(id)` and `DuplicateBuiltIn(id)`. Saved workouts use UUIDs; built-ins use stable string IDs. The workspace performs the operations and reloads the list when appropriate.
- **Rows**: a saved workout shows its name, total time, Ride, Delete and an export menu offering ZWO, MRC and ERG. A built-in row is read-only and not activatable, with Ride and Duplicate. Files that could not be read are counted in a warning rather than listed.
- **Ride gating**: saved and built-in rows use `blocked_reason(workout, trainer_features, ftp)` from `ride.rs`. It checks for a trainer, a valid plan, simulation support when free ride needs it, and FTP, in that order. A reason disables Ride and becomes its tooltip. The composer uses the same check and shows the reason beside its button.

The workspace loads and sorts the store on startup and after operations such as a page pop. A missing workouts folder is an empty library; unreadable individual JSON files are skipped and left untouched, while a folder-level read error produces a toast. New creates and saves `Untitled workout` before opening its composer. Delete removes the file and offers Undo, which saves the retained workout again. See [Settings and Workout Store](../persistence/settings-and-workout-store.md) for the file lifecycle.

### Built-ins and rides

`built_in_workouts()` currently supplies the ramp FTP test. Its original is not saved or editable. Riding it passes its test metadata to the workspace, which creates a test ride with intensity changes and skipping refused. Duplicate creates a plain workout with a new UUID and the same blocks but no test behavior; the workspace chooses a unique name, saves it, and reloads the library without opening it. A failed save is shown in a toast.

The workspace rechecks `blocked_reason` when starting any ride. Library Ride resolves a saved UUID, built-in Ride resolves the stable ID and its test metadata, and composer Ride passes a clone of the current in-memory workout. Thus a composer edit can be handed to a ride even if its latest autosave failed; starting still requires a connected trainer, FTP and a valid plan. See [Ride Screen](ride-screen.md).

## Composer

`Composer` edits a workout's name, description and ordered blocks, with a live profile chart, total time and Ride button. Accepted changes are saved as they are made; a refused edit shows its message and does not save that edit.

### The edit pipeline

Numeric entry rows send typed `ComposerInput` messages. Core parsers such as `parse_target_percent`, `parse_block_duration` and `parse_repetitions` feed validating `Workout` setters or `update_custom_step`; parse failures for start, end, work and rest targets are mapped to field-specific `LimitError` values. Custom name, notes and other controls use their own handlers rather than this numeric parsing path.

```mermaid
flowchart TD
    Edit["Field edit"] --> Parse["Parse and validate workout change"]
    Parse --> Accepted{"Accepted?"}
    Accepted -- No --> Error["Show field error without saving"]
    Accepted -- Yes --> Refresh["Clear error and refresh derived labels"]
    Refresh --> Save["Autosave through WorkoutStore"]
    Save --> Result{"Save succeeded?"}
    Result -- No --> Failure["Show save error and keep in-memory edit"]
    Result -- Yes --> Clear["Clear save error"]
    Structure["Accepted structural edit"] --> Rebuild["Rebuild block widgets"]
    Rebuild --> Save
```

The diagram shows the numeric field and structural edit paths; chart and Ride state are also refreshed after composer messages.

On a successful field edit, `apply_edit` clears its error, updates watts, block descriptions, lengths and total, and autosaves. On failure it displays the error under the field. `Workout::set_name` similarly refuses invalid names or retitles and saves an accepted one; description edits are accepted and saved. The composer refreshes the chart and Ride gating after each input.

Custom steps expose names, notes, optional cadence and open-ended behavior, with percent, range or configured-zone power targets as well as ramp and free-ride targets. Range bounds are read and validated together, so an invalid pair is not partially saved; stepped-ramp count and stage duration are likewise validated together. Zone choices use the configured zone's name and bounds as a snapshot. FTP and power-zone changes are propagated from the workspace: FTP updates watts and Ride availability, while new zone choices rebuild the block widgets.

Structural operations include moving, duplicating and deleting blocks, adding or removing repeat steps, and switching warm-up or ramp shape. On success `blocks_changed` clears the block-list error, rebuilds the widgets from the workout and autosaves; a rejected operation shows its limit message instead. Opening the composer converts eligible legacy blocks to custom steps and autosaves if conversion changed the workout; blocks that cannot be converted, such as those below the custom-step minimum duration, remain in their original form. Newly added blocks are converted to custom steps immediately, so their extended fields are editable before reopening.

The eight add choices have fixed valid defaults constructed with `expect`: warm-up and cool-down at 45% for 5:00, active at 75% for 5:00, recovery at 55% for 3:00, ramp up from 60% to 90% and ramp down from 90% to 60% over 4:00, and two- or three-step repeats of four repetitions with 3:00 per step at 90%/55% or 80%/95%/55%. The core still validates adding them to the workout as a whole.

### Autosave and failure

`autosave` writes through the supplied `WorkoutStore`; there is no Save button. The store validates the workout and writes a temporary JSON file before renaming it over the ID-named file. A failed save shows “The workout could not be saved: ...” and keeps the edit in memory; the next successful save clears the message. A refused field edit is different: it does not change the accepted model or trigger a save.

### FTP, trainer and Ride

The composer shows targets as percentages and, when FTP is known, as watts. FTP and trainer updates refresh the Ride button through `blocked_reason`; pressing Ride emits `ComposerOutput::Ride(workout)` and the workspace checks again before starting.

## Profile chart

`chart.rs` defines `Chart`, a `gtk::DrawingArea` subclass (GObject name `FlywheelWorkoutProfile`) that draws a workout's [Profile](../domain/workout-model.md) with cairo: filled levels in the theme accent, percent labels on the left and, when FTP is known, watts labels on the right, time labels below, and each free-ride block as a fixed-height hatched band with a dashed outline (it has no level). The same widget is reused by the [Ride Screen](ride-screen.md), which adds a Now marker (`show_view`), the rider's power trace as one line per run (`show_power`), and its own scroll/drag/key controllers on its own copy; the composer's chart takes no focus and no clicks.

Design points that matter when changing it:

- The drawing code is a free function over a `cairo::Context` and a plain `Drawing` struct, so tests render it into an image and read pixels back instead of needing a display.
- The vertical scale comes from the whole profile even when only a stretch of time is shown, so scrolling on the ride page does not rescale the axis.
- Accessibility and testability share one source: `flywheel_core::summary` writes the sentence screen readers get, which is also the read-only `summary` property; `segments` and `power-runs` are text properties that UI tests assert on instead of pixels.
- Level labels are thinned by `labelled_marks` so text never overlaps.

## Import and export

The workspace imports chosen files independently, detects format from the extension, uses the filename as a fallback name, and passes the current FTP to the importer. It assigns unique names against existing workouts and earlier successful imports, saves each result, reloads the library and shows a per-file summary. `transfer.rs` reads at most `MAX_FILE_BYTES + 1` bytes and maps non-UTF-8 input to the format-appropriate error; its summary rows display plain text.

Export starts from a saved workout's row. The workspace checks whether the selected format can represent it before asking for a path, then checks again and writes the file. Unsupported behavior is explained in a dialog, missing FTP and write failures in toasts; a successful export toast reports any omissions. See [Workout File Import and Export](../persistence/workout-file-formats.md).

## Tests

`tests/composer_ui.rs` drives real widgets and checks saved files, validation, ordering, defaults and reloads. `tests/step_editor_ui.rs` covers custom-step fields, ranges, zones and ride handoff; `tests/library_ui.rs` covers list and empty states, unreadable files and delete/Undo. `tests/chart_ui.rs` checks profile summaries, while chart unit tests render pixels. These UI tests run under Broadway; see [Test Strategy](../testing/test-strategy.md).
