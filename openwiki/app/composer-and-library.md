---
type: component
title: Workout Library and Composer
description: How the library manages workout actions and how the composer edits, validates, previews, autosaves and rides steps and repeats.
tags: [library, composer, chart, validation, autosave, relm4]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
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
  - id: openwiki-source-c174cf26f79cf1ddd7abcae5
    resource: repo://crates/flywheel/tests/eight_minute_test_ui.rs
  - id: openwiki-source-a6f1a21f2e60c27186c69566
    resource: repo://crates/flywheel/tests/step_editor_ui.rs
  - id: openwiki-source-5c63a69635c7981f44b4b1a6
    resource: repo://crates/flywheel/tests/twenty_minute_test_ui.rs
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# Workout Library and Composer

Two relm4 components make up the workout-authoring surface: `Library` lists workouts and reports rider actions, while `Composer` edits one workout and autosaves it. The [Workspace](application-shell.md) owns the workout list and navigation and performs library actions. The model they edit is described in [Workout and Block Model](../domain/workout-model.md).

## Library

The library header holds the trainer-status button and the library menu (Preferences and Import). Built-in FTP tests appear above the rider's workouts, even when the saved-workout list is empty.

- The workspace supplies `Show { workouts, unreadable }`, `TrainerConnected(Option<Features>)` and `SetFtp(Option<Ftp>)`. Trainer or FTP changes rebuild both sets of rows.
- The library emits intent: `New`, `Open(id)`, `Delete(id)`, `Ride(id)`, `Export(id, format)`, `RideBuiltIn(id)` and `DuplicateBuiltIn(id)`. Saved workouts use UUIDs and built-ins use stable string IDs.
- Saved rows show the name and total time, Ride, delete and export actions; export offers ZWO, MRC and ERG. Built-in rows are read-only and rideable, but only the ramp test offers Duplicate. The 8- and 20-minute self-paced tests cannot be duplicated. Unreadable files are counted in a warning rather than listed.

The workspace loads and sorts workouts, creates and saves an untitled workout before opening it, and reloads the library after a page is popped. Delete removes the file and offers Undo; duplication of the ramp test saves a uniquely named editable copy without opening it. Load, save and delete failures are surfaced in toasts. See [Settings and Workout Store](../persistence/settings-and-workout-store.md).

## Composer

The composer shows the workout name, description, ordered blocks, profile, total time and Ride button. It is initialized with a store, workout, FTP and configured power zones. On opening, it converts legacy blocks to editable custom steps or repeats where valid and autosaves if anything changed. Blocks that cannot be converted stay in legacy form: for example, a step shorter than five seconds, or intervals with zero rest. New choices are also added as custom steps or repeats immediately, so their step fields are editable without reopening.

### Adding and organizing blocks

There are eight add choices. Their fixed defaults are:

| Choice | Initial target and duration |
| --- | --- |
| Warm-up | 45% for 5:00 |
| Active block | 75% for 5:00 |
| Recovery | 55% for 3:00 |
| Cool-down | 45% for 5:00 |
| Two-step repeat | Four repetitions of 90% and 55%, each for 3:00 |
| Three-step repeat | Four repetitions of 80%, 95% and 55%, each for 3:00 |
| Ramp up | 60% to 90% over 4:00 |
| Ramp down | 90% to 60% over 4:00 |

The constructors use `expect` because these defaults are assumed to satisfy core limits. There is no Add free-ride button; a saved free-ride step or legacy block can still be edited. Blocks can be moved, duplicated or deleted. A repeat exposes its repetition count and individual steps; Add step copies the last step, while removal and addition respect the core minimum and maximum part counts. Workout-level limits, including the six-hour total, can refuse an addition or duplication without changing the workout.

### Editing steps and validation

A custom step exposes its name, notes, optional cadence target, planned duration and open-ended setting. Power steps offer a single percent, a range, or a configured zone. Zone targets store a snapshot of the zone name and bounds: the bounds are read-only as a zone, and switching to a range starts with those bounds. A saved zone no longer in the configured list is still offered. A settings change rebuilds the rows with the new choices, without silently replacing a saved snapshot.

Shape controls follow the target, not the step name. Power and ramp steps can switch between Steady and Rising; ramps can also switch between Continuous and Stepped. Converting a continuous ramp to stepped uses four stages and rounds the stage duration down to whole seconds, with a two-second minimum per stage. The stage count and duration are parsed and validated together; similarly, both displayed range bounds are validated as a pair so a later edit cannot save a value inconsistent with an earlier refused draft. Free-ride steps have no power or shape fields.

Numeric entry messages use core parsers and validating `Workout` setters or `update_custom_step`; cadence has a local optional-integer parser and is then validated by the model. The model checks the edited block and workout total before replacing it. An invalid value shows a field message and is not saved. An accepted value clears the message, refreshes watts, descriptions, block lengths and total, then autosaves. The chart and Ride gating are refreshed after each input. Name uses `set_name`, with a refused name shown separately and an accepted name retitling the page; description edits are accepted directly.

Structural changes, including shape or target-mode changes and adding or removing repeat steps, rebuild the block widgets before autosaving. A refused structural change shows its limit under the block list; some selection failures also rebuild the rows to restore the displayed selection.

```mermaid
flowchart TD
    Edit["Edit a field or change blocks"] --> Validate["Parse and validate in Workout"]
    Validate -->|Refused| Error["Show validation message"]
    Validate -->|Accepted| Memory["Update in-memory workout"]
    Memory --> Refresh["Refresh fields and profile"]
    Memory --> Save["Autosave through WorkoutStore"]
    Save -->|Write fails| SaveError["Show save error and retain edit"]
    Save -->|Write succeeds| Saved["Clear save error"]
    Memory --> Ride["Ride sends current workout to Workspace"]
    Ride --> Gate["Workspace checks ride eligibility again"]
    Gate -->|Allowed| Screen["Start ride screen"]
    Gate -->|Blocked| Reason["Show reason"]
```

*Edit, autosave and ride flow; riding uses the in-memory workout even if a save failed.*

### Autosave, FTP and Ride

There is no explicit Save button. `autosave` writes through the supplied `WorkoutStore`; a failed write shows "The workout could not be saved: ..." and retains the edit in memory. A later successful write clears the message.

Targets show percentages and, when FTP is known, corresponding watts. FTP and trainer changes refresh the composer and its Ride button. Library rows and the composer share `blocked_reason`: it checks trainer connection, plan validity, simulation support for free rides, then FTP. A blocked library button has a tooltip; the composer shows the reason beside Ride. Pressing Ride emits the current in-memory workout, and the workspace checks eligibility again before starting the [Ride Screen](ride-screen.md).

## Profile chart

`chart.rs` defines `Chart`, a `gtk::DrawingArea` subclass (GObject name `FlywheelWorkoutProfile`) that draws a workout's [Profile](../domain/workout-model.md) with cairo: filled levels in the theme accent, percent labels on the left and, when FTP is known, watts labels on the right, time labels below, and each free-ride block as a fixed-height hatched band with a dashed outline (it has no level). The same widget is reused by the ride screen, which adds a Now marker (`show_view`), the rider's power trace as one line per run (`show_power`), and scroll, drag and key controllers on its own copy; the composer's chart takes no focus and no clicks.

Design points that matter when changing it:

- The drawing code is a free function over a `cairo::Context` and a plain `Drawing` struct, so tests render it into an image and read pixels back instead of needing a display.
- The vertical scale comes from the whole profile even when only a stretch of time is shown, so scrolling on the ride page does not rescale the axis.
- Accessibility and testability share one source: `flywheel_core::summary` writes the sentence screen readers get, which is also the read-only `summary` property; `segments` and `power-runs` are text properties that UI tests assert on instead of pixels.
- Level labels are thinned by `labelled_marks` so text never overlaps.

## Import summary support

`transfer.rs` holds the parts of file import that need no workout store: `read_workout_file` reads at most `MAX_FILE_BYTES + 1` bytes (so an oversize file is refused without reading it all) and maps non-UTF-8 content to the format-appropriate error (not XML for ZWO, not plain text for MRC/ERG), and `summary_dialog` builds the per-file result dialog whose rows show text without markup. The workspace performs the actual import; see [Workout File Import and Export](../persistence/workout-file-formats.md).

## Tests

`tests/composer_ui.rs` exercises editing, limits, reordering, repeat lengths and reopening. `tests/step_editor_ui.rs` checks all eight choices, immediate step editing, ranges and zones, cadence, open-ended steps and paired-field validation. `tests/library_ui.rs` covers listing, unreadable files and delete/Undo; `tests/chart_ui.rs` checks profile summaries and updates. These UI tests drive real components under Broadway, while `chart.rs` also contains pixel-level unit tests. See [Test Strategy](../testing/test-strategy.md).
