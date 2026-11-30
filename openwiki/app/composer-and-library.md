---
type: component
title: Workout Library and Composer
description: How the library page lists built-in FTP tests and saved workouts with Ride gating, and how the composer edits a workout's blocks with per-field validation, autosave and a cairo profile chart.
tags: [library, composer, chart, validation, autosave, relm4]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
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
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# Workout Library and Composer

<!-- openwiki: broken internal link [/openwiki/app/application-shell.md] link "/openwiki/app/application-shell.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/domain/workout-model.md] link "/openwiki/domain/workout-model.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Two relm4 components make up the workout-authoring surface: `Library` (list, delete, ride, export, duplicate a built-in) and `Composer` (edit one workout). Neither touches the filesystem decisions of the other: the [Workspace](/openwiki/app/application-shell.md) owns the workout list and navigation, the library only reports what the rider pressed, and the composer owns just its own workout's autosave. The model they edit is described in [Workout and Block Model](/openwiki/domain/workout-model.md).

## Library

`Library` (`library.rs`) is a navigation page whose header holds the trainer-status button and the library menu (Preferences plus Import). It shows the built-in FTP tests in their own section above the rider's workouts, and a stack switches between an empty state and the list.

- **Input comes only from the workspace**: `Show { workouts, unreadable }`, `TrainerConnected(Option<Features>)` and `SetFtp(Option<Ftp>)`. Each of the last two rebuilds every row, because a row's Ride button depends on them.
- **Output is intent, not action**: `New`, `Open(id)`, `Delete(id)`, `Ride(id)`, `Export(id, format)`, `RideBuiltIn(id)`, `DuplicateBuiltIn(id)`. Built-ins are addressed by their stable string id, not a UUID. The workspace does the work and then pushes a fresh `Show`.
- **Ride gating is shared with the composer**: each row calls `blocked_reason(workout, trainer_features, ftp)` from `ride.rs`. The reason (no trainer, plan error, trainer lacks simulation mode that a free-ride block needs, FTP unknown) disables the Ride button and becomes its tooltip, so rider-facing "why can't I ride" text has one source. Order of checks: trainer, plan, simulation, FTP.
- **Rows**: a saved workout row shows name and total time, a Ride button, a delete button and an export menu offering ZWO, MRC and ERG. A built-in row is read-only (not activatable) with Ride and Duplicate. Files that could not be read are summarised by a warning label (`unreadable_text`) instead of being listed.

## Composer

`Composer` (`composer.rs`) edits one workout: name, description and an ordered list of blocks, with a live profile chart, a total-time label and a Ride button. Its documented contract: each valid change is saved to the workout's file as it is made, and each refused change shows its message and leaves the file as it was.

### The edit pipeline

Every field is an entry row that sends a typed `ComposerInput` (`TargetEdited`, `StartEdited`, `EndEdited`, `DurationEdited`, `RepetitionsEdited`, `WorkTargetEdited`, `RestDurationEdited`, pattern-part edits, and so on). The pipeline is the same for all of them:

1. Parse the text with a parser from `flywheel-core` (`parse_target_percent`, `parse_block_duration`, `parse_repetitions`, `parse_work_duration`, `parse_rest_duration`). A parse failure on a start/end/work/rest target is mapped to the matching `LimitError::Invalid*Target` so the message names the right field.
2. Apply it to the in-memory `Workout` with a validating setter (`set_steady_target`, `set_start`, `set_duration`, `set_repetitions`, `set_work_target`, ...). The setters return `Result<(), LimitError>`; the limits live in core, not in the widget.
3. `apply_edit` either shows the error text in the message label under that field (and does **not** save), or hides it, refreshes the watts labels, block descriptions, block lengths and total, and calls `autosave`.

Because validation is in `flywheel-core`, the composer holds no range constants of its own except the defaults for newly added blocks (for example a new steady block is 100% for 5:00, a cool-down 45%, a warm-up 45%, a recovery 55% for 3:00, an intervals block 4 x (3:00 at 100% / 3:00 at 50%), a free-ride block 10:00, a ramp 50% to 100% over 10:00). These constructors `expect` the new block to be within limits.

Name edits go through `Workout::set_name`; a refused name shows `name_message`, an accepted one retitles the page. Description edits are always accepted. Structural edits (`add_block`, move up/down, duplicate, delete, add or remove a pattern part, switch a warm-up between Steady and Rising, switch a ramp between Continuous and Stepped) call `blocks_changed`, which clears the blocks message, rebuilds all block widgets from the workout and autosaves. Adding a block that would break a workout-level limit shows that limit's message under the block list and changes nothing.

### Autosave and failure

`autosave` writes the workout with the `WorkoutStore` it was given. A failed write shows "The workout could not be saved: ..." in `save_error` and keeps the edited workout in memory; the next successful save clears the message. There is no explicit Save button.

### FTP, trainer and the Ride button

The composer shows each target both as percent of FTP and, when an FTP is known, as watts (`update_watts`). `ComposerInput::SetFtp` and `TrainerConnected(features)` refresh those labels and the Ride button through `refresh_ride`, which disables Ride and shows the `blocked_reason` text beside it. Pressing Ride emits `ComposerOutput::Ride(workout)` with the current in-memory workout; the workspace decides whether the ride actually starts (it checks `blocked_reason` again).

## Profile chart

<!-- openwiki: broken internal link [/openwiki/domain/workout-model.md] link "/openwiki/domain/workout-model.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`chart.rs` defines `Chart`, a `gtk::DrawingArea` subclass (GObject name `FlywheelWorkoutProfile`) that draws a workout's [Profile](/openwiki/domain/workout-model.md) with cairo: filled levels in the theme accent, percent labels on the left and, when FTP is known, watts labels on the right, time labels below, and each free-ride block as a fixed-height hatched band with a dashed outline (it has no level). The same widget is reused by the [Ride Screen](/openwiki/app/ride-screen.md), which adds a Now marker (`show_view`), the rider's power trace as one line per run (`show_power`), and its own scroll/drag/key controllers on its own copy; the composer's chart takes no focus and no clicks.

Design points that matter when changing it:

- The drawing code is a free function over a `cairo::Context` and a plain `Drawing` struct, so tests render it into an image and read pixels back (accent vs. power-trace colour is distinguished by channel balance) instead of needing a display.
- The vertical scale comes from the whole profile even when only a stretch of time is shown, so scrolling on the ride page does not rescale the axis.
- Accessibility and testability share one source: `flywheel_core::summary` writes the sentence screen readers get, which is also the read-only `summary` property; `segments` and `power-runs` are text properties that UI tests assert on instead of pixels.
- Level labels are thinned by `labelled_marks` so text never overlaps.

## Import summary support

<!-- openwiki: broken internal link [/openwiki/persistence/workout-file-formats.md] link "/openwiki/persistence/workout-file-formats.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`transfer.rs` holds the parts of file import that need no workout store: `read_workout_file` reads at most `MAX_FILE_BYTES + 1` bytes (so an oversize file is refused without reading it all) and maps non-UTF-8 content to the format-appropriate error (not XML for ZWO, not plain text for MRC/ERG), and `summary_dialog` builds the per-file result dialog whose rows show text without markup. The workspace performs the actual import; see [Workout File Import and Export](/openwiki/persistence/workout-file-formats.md).

## Tests

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`tests/composer_ui.rs` (the largest UI test), `tests/library_ui.rs` and `tests/chart_ui.rs` build the real components under Broadway and drive widgets; the chart also has pixel-level unit tests in `chart.rs`. See [Test Strategy](/openwiki/testing/test-strategy.md).
