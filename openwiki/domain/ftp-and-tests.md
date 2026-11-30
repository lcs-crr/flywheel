---
type: domain
title: FTP Value and FTP Test Protocols
description: The validated Ftp type, the three built-in FTP tests (ramp, 20-minute, 8-minute) and how each builds its workout, which blocks it scores, how the power log yields a best minute or an effort average, how a shortfall ends a ramp test, and how a proposed FTP results.
tags: [ftp, ftp-test, scoring, power-log, shortfall, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-b5bfd731858f7aecfbadfd04
    resource: repo://crates/flywheel-core/src/builtin.rs
  - id: openwiki-source-196e1c20ce9273c2c52f9692
    resource: repo://crates/flywheel-core/src/ftp_test.rs
  - id: openwiki-source-10032b6028d7d0d50e70b513
    resource: repo://crates/flywheel-core/src/ftp.rs
  - id: openwiki-source-a2434a942dcc9119545888f6
    resource: repo://crates/flywheel-core/src/power_log.rs
  - id: openwiki-source-6ee8f1f786362af00e526fad
    resource: repo://crates/flywheel-core/tests/builtin.rs
  - id: openwiki-source-fd564815dd9a9f1ffdad441d
    resource: repo://crates/flywheel-core/tests/eight_minute_test.rs
  - id: openwiki-source-635763e5e2cca40ecfc26f46
    resource: repo://crates/flywheel-core/tests/ftp_test.rs
  - id: openwiki-source-b07e4f0f9449a334f3d7e8e2
    resource: repo://crates/flywheel/src/preferences.rs
  - id: openwiki-source-7267c25f5c9e4897d994ad6b
    resource: repo://crates/flywheel/src/prompt.rs
  - id: openwiki-source-753d65ea4ae0effea3b86422
    resource: repo://crates/flywheel/src/ride_screen.rs
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# FTP Value and FTP Test Protocols

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
All of this lives in `flywheel-core` (`ftp.rs`, `ftp_test.rs`, `power_log.rs`, `builtin.rs`) and has no GTK or Bluetooth dependency. The ride page that runs a test, shows the score dialog and applies the result is described in [Ride Screen](/openwiki/app/ride-screen.md). Why FTP is the one required global value is in [Workspace Architecture](/openwiki/architecture/workspace-overview.md) (ADR 0001).

## The `Ftp` value

<!-- openwiki: broken internal link [/openwiki/app/application-shell.md] link "/openwiki/app/application-shell.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`Ftp` is a newtype over whole watts. Its bounds are part of the type: `Ftp::MIN` is 50 and `Ftp::MAX` is 600, so an `Ftp` that exists is always valid. `Ftp::new(i64)` is the only constructor. `FromStr` trims surrounding spaces and accepts only a whole number, reporting `NotAWholeNumber` for anything else and `OutOfRange { watts }` for a number outside the bounds. Serde goes through `i64` in and `u32` out (`try_from` / `into`), so a settings file holding an out-of-range FTP fails to load instead of producing an invalid value. The first-launch prompt and Preferences both parse the rider's text with `FromStr`; see [Application Shell](/openwiki/app/application-shell.md).

## The three tests

An `FtpTest` (`Ramp`, `TwentyMinute`, `EightMinute`) is attached to a built-in workout through `BuiltIn.test`. A built-in has a stable string id (`ramp-test`, `twenty-minute-test`, `eight-minute-test`) and a fixed id for its workout, because built-ins are never saved or edited; `built_in_workouts()` returns them in library order (ramp, 20-minute, 8-minute). `BuiltIn::copy` makes a plain, editable `Workout` with a new id, the same blocks and no test, so a duplicate is an ordinary workout. All targets are percent of FTP, so every test scales to the rider.

| Test | Workout | What is scored | Score |
| --- | --- | --- | --- |
| Ramp | 5 min at 50%, then 30 one-minute steps from 55% to 200% in 5-point rises (35 min) | the steps (block index 1 onward) | 75% of the best minute |
| 20-minute | 15-minute warm-up of steady blocks (55% for 10 min, 75% for 2, 100% for 1, 50% for 2), then one 20-minute free-ride effort (35 min) | the effort | 95% of the effort's average power |
| 8-minute | 10 min at 55%, a 13-minute routine of eight steady blocks, an 8-minute free-ride effort, 10 min at 50%, a second 8-minute effort (49 min) | both efforts | 90% of the better effort's average |

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The ramp's top of 200% leaves headroom for an FTP set far too low; for a correct FTP the best minute is about 133% of it (100 / 0.75). The 20-minute and 8-minute protocols follow the Carmichael Training Systems field test (the module's docs cite the pages); the CTS routine's cadence cues cannot be given by this app, so the 8-minute routine uses stand-in intervals in percent of FTP, and the better of two efforts is this app's reading where the CTS pages are silent. A free-ride block has no target, so the trainer is put in simulation mode for efforts and the rider rides them freely; a trainer without simulation support is refused by `blocked_reason` ([Ride Screen](/openwiki/app/ride-screen.md)).

### Which parts count

- `efforts(workout)` returns the ride-time spans of the workout's free-ride blocks: none for the ramp test, one for the 20-minute test, two for the 8-minute test. A span includes its start and excludes its end.
- `in_effort(workout, elapsed)` says whether the ride clock is inside an effort. The ride page uses it to decide that a pause **voids** a test. The ramp test has no efforts, so a ramp test can be paused without voiding.
- `scores_block(index)` is `index >= 1` for the ramp test (not the warm-up) and always true for effort tests, which keep all power and let `efforts` pick the scored stretch.

## From samples to a score

### The power log

`PowerLog` keeps raw `(ride time, watts)` samples in memory, in stretches. `break_window` ends the current stretch and the ride page calls it at every pause and resume, so no minute or average depends on a window spanning a pause.

- **Best minute** (ramp): a window of 60 seconds starts at a sample and takes every sample up to but not including 60 s later. It counts only if its first and last samples are at least 58 s apart, so a stalled sensor cannot turn a short burst into a minute. The minute's power is the mean of the samples in it, rounded half up to whole watts, and the best minute is the highest across all stretches. No full minute means no score.
- **Average between** (efforts): the mean over the whole seconds of `[start, end)`. Only readings inside the window count, each reading holds for 5 seconds, a second held by no reading counts as 0 W, and the seconds before the first reading in the window count as 0 W. The stretches are read as one list, so a pause does not stop a reading from holding. It is `None` when no reading falls inside the window.

### Scoring

`FtpTest::result(workout, log, outcome)` returns a `Score { measured, ftp }` or `None`:

- **Ramp**: 75% of `best_minute`, rounded half up (`(best * 75 + 50) / 100`), whatever the outcome. A rider who stops, or whose test ends on a shortfall, still gets the best minute they rode.
- **Effort tests**: need `TestOutcome::Ran { elapsed }` with `elapsed` at or past the end of the last effort, so a stopped ride has no result. The measured value is the best `average_between` over the efforts that have readings (an effort without readings is left out), and the FTP is its score percent of that (95 or 90), rounded half up. `Voided` is a core outcome too, but the ride page handles a void by dropping the test before scoring.
- In every case the percent result must pass `Ftp::new`. A score outside 50-600 W is "no result" rather than a clamped value.

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`score_percent()` gives the percent (75, 95, 90) that the app shows in the dialog text. The rider then picks Keep or Set; only Set changes the stored FTP (see [Ride Screen](/openwiki/app/ride-screen.md)).

## Shortfall: ending a ramp test early

`Shortfall` ends a test when the rider's power stays below 75% of the current step's target (strictly below: exactly 75% is not a shortfall) for 10 seconds (`SHORTFALL_RATIO_PERCENT`, `SHORTFALL_SECONDS`). Its rules:

- It is fed `(time, step, target watts, power watts)` once per tick, with power 0 when no reading exists. The step is `None` in the warm-up, which is never counted and clears any shortfall in progress.
- The first 5 seconds after each step change are not counted (`STEP_GRACE_SECONDS`), because the new target needs time to be reached; a new step also restarts the count.
- Any observation at or above the share clears the count. `reset` clears it at each pause and resume, so a shortfall never carries across a pause.
- Only the ramp test uses it. The ride page passes the ramp's step index and the averaged live power; effort tests ride their routine whatever the power.

## Where the app plugs in

The ride page builds a `TestRun` with a `PowerLog` and a `Shortfall`, records a sample for each reading while riding a scored block, ends the test on `Complete` or a shortfall, calls `result`, and offers the proposed FTP. It emits `FtpChosen`, which the main window saves like any FTP change. A ramp ride stopped at a shortfall also shows the note "Power stayed below the target, so the test ended."

## Tests

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`crates/flywheel-core/tests/` pins the rules without a display: `ftp.rs` (bounds and parsing), `power_log.rs` (window rules, rounding, no window across a pause), `ftp_test.rs` (75% score, half-up rounding, out-of-range scores, shortfall thresholds and grace), `builtin.rs`, `twenty_minute_test.rs` and `eight_minute_test.rs` (workout shape and length, efforts, scoring and outcomes). `crates/flywheel/tests/ftp_test_ui.rs`, `twenty_minute_test_ui.rs` and `eight_minute_test_ui.rs` drive the rides under Broadway with the fake trainer and a hand-moved clock: the library's FTP tests section, duplicates, the score dialog, voiding pauses, shortfall endings and rides that end without a score. See [Test Strategy](/openwiki/testing/test-strategy.md).
