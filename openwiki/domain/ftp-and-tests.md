---
type: domain
title: FTP and FTP Tests
description: Validated FTP values, built-in test protocols, power scoring, shortfall handling, and application of a proposed FTP.
tags: [ftp, ftp-test, scoring, power-log, shortfall, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-b5bfd731858f7aecfbadfd04
    resource: repo://crates/flywheel-core/src/builtin.rs
  - id: openwiki-source-196e1c20ce9273c2c52f9692
    resource: repo://crates/flywheel-core/src/ftp_test.rs
  - id: openwiki-source-10032b6028d7d0d50e70b513
    resource: repo://crates/flywheel-core/src/ftp.rs
  - id: openwiki-source-a2434a942dcc9119545888f6
    resource: repo://crates/flywheel-core/src/power_log.rs
  - id: openwiki-source-d650ee1a9f9bee02af98146b
    resource: repo://crates/flywheel-core/src/ride.rs
  - id: openwiki-source-6ee8f1f786362af00e526fad
    resource: repo://crates/flywheel-core/tests/builtin.rs
  - id: openwiki-source-fd564815dd9a9f1ffdad441d
    resource: repo://crates/flywheel-core/tests/eight_minute_test.rs
  - id: openwiki-source-635763e5e2cca40ecfc26f46
    resource: repo://crates/flywheel-core/tests/ftp_test.rs
  - id: openwiki-source-1c69c2462aa246ddc4bfa185
    resource: repo://crates/flywheel-core/tests/twenty_minute_test.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-6a9f60eaa25cf8ce24d96ce2
    resource: repo://crates/flywheel/src/library.rs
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
  - id: openwiki-source-c174cf26f79cf1ddd7abcae5
    resource: repo://crates/flywheel/tests/eight_minute_test_ui.rs
  - id: openwiki-source-9c22c0a1d9b86af9743b914f
    resource: repo://crates/flywheel/tests/ftp_test_ui.rs
  - id: openwiki-source-5c63a69635c7981f44b4b1a6
    resource: repo://crates/flywheel/tests/twenty_minute_test_ui.rs
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# FTP and FTP Tests

The FTP and test rules live in `flywheel-core` (`ftp.rs`, `ftp_test.rs`, `power_log.rs`, `builtin.rs`) without a GTK or Bluetooth dependency. The [Ride Screen](../app/ride-screen.md) runs a test, shows the score dialog and applies the result. The role of FTP as a required global value is described in [Workspace Architecture](../architecture/workspace-overview.md).

## The `Ftp` value

`Ftp` is a newtype over whole watts. Its bounds are part of the type: `Ftp::MIN` is 50 and `Ftp::MAX` is 600, so an `Ftp` that exists is always valid. `Ftp::new(i64)` checks construction, including conversion through `TryFrom`. `FromStr` trims surrounding spaces and accepts only a whole number, reporting `NotAWholeNumber` for anything else and `OutOfRange { watts }` for a number outside the bounds. Serde goes through `i64` in and `u32` out, so a settings file holding an out-of-range FTP fails to load instead of producing an invalid value.

The first-launch prompt and Preferences both parse the rider's text with `FromStr`; see [Application Shell](../app/application-shell.md). The prompt starts at 200 W and requires a valid value to continue. Preferences emits a change for each valid FTP edit; invalid text shows a hint and does not replace the saved value.

## The three tests

An `FtpTest` (`Ramp`, `TwentyMinute`, `EightMinute`) is attached to a built-in workout through `BuiltIn.test`. Each has a stable string id (`ramp-test`, `twenty-minute-test`, `eight-minute-test`) and a fixed workout id; `built_in_workouts()` returns them in library order. Built-ins are read-only and are not saved to disk. Among these three, only the ramp test can be duplicated: `BuiltIn::copy` creates a plain editable `Workout` with a new id and the same blocks, without test scoring. It rejects the two self-paced tests with `LimitError::BuiltInTestCannotBeCopied`, and the library offers them Ride but not Duplicate. Steady targets are percentages of FTP; free-ride efforts have no target.

| Test | Workout | What is scored | Score |
| --- | --- | --- | --- |
| Ramp | 5 min at 50%, then 30 one-minute steps from 55% to 200% in 5-point rises (35 min) | the steps (block index 1 onward) | 75% of the best minute |
| 20-minute | 15-minute warm-up of steady blocks (55% for 10 min, 75% for 2, 100% for 1, 50% for 2), then one 20-minute free-ride effort (35 min) | the effort | 95% of the effort's average power |
| 8-minute | 10 min at 55%, a 13-minute routine of eight steady blocks, an 8-minute free-ride effort, 10 min at 50%, a second 8-minute effort (49 min) | both efforts | 90% of the better effort's average |

The ramp's top of 200% leaves headroom for an FTP set far too low; for a correct FTP the best minute is about 133% of it (100 / 0.75). The 20-minute and 8-minute protocols follow the Carmichael Training Systems field test (the module's docs cite the pages); the CTS routine's cadence cues cannot be given by this app, so the 8-minute routine uses stand-in intervals in percent of FTP, and the better of two efforts is this app's reading where the CTS pages are silent. A free-ride block has no target, so the trainer is put in simulation mode for efforts and the rider rides them freely; a trainer without simulation support is refused by `blocked_reason` ([Ride Screen](../app/ride-screen.md)).

### Which parts count

- `efforts(workout)` returns the ride-time spans of the workout's free-ride blocks: none for the ramp test, one for the 20-minute test, two for the 8-minute test. A span includes its start and excludes its end.
- `in_effort(workout, elapsed)` says whether the ride clock is inside an effort. The ride page uses it to decide that a pause **voids** a test. The ramp test has no efforts, so a ramp test can be paused without voiding.
- `scores_block(index)` is `index >= 1` for the ramp test (not the warm-up) and always true for effort tests, which keep all power and let `efforts` pick the scored stretch.

## From samples to a score

### The power log

`PowerLog` keeps raw `(ride time, watts)` samples in memory, in stretches. `break_window` ends the current stretch and the ride page calls it at every pause and resume, so no best-minute window spans a pause.

- **Best minute** (ramp): a window of 60 seconds starts at a sample and takes every sample up to but not including 60 s later. It counts only if its first and last samples are at least 58 s apart, so a stalled sensor cannot turn a short burst into a minute. The minute's power is the mean of the samples in it, rounded half up to whole watts, and the best minute is the highest across all stretches. No full minute means no score.
- **Average between** (efforts): the mean over the whole seconds of `[start, end)`. Only readings inside the window count, each reading holds for 5 seconds, a second held by no reading counts as 0 W, and the seconds before the first reading in the window count as 0 W. The stretches are read as one list, so a pause does not stop a reading from holding. It is `None` when no reading falls inside the window.

### Scoring

`FtpTest::result(workout, log, outcome)` returns a `Score { measured, ftp }` or `None`:

- **Ramp**: 75% of `best_minute`, rounded half up (`(best * 75 + 50) / 100`), whatever the outcome. A rider who stops, or whose test ends on a shortfall, still gets the best minute they rode.
- **Effort tests**: need `TestOutcome::Ran { elapsed }` with `elapsed` at or past the end of the last effort, so a stopped ride has no result. The measured value is the best `average_between` over the efforts that have readings (an effort without readings is left out), and the FTP is its score percent of that (95 or 90), rounded half up. `Voided` is a core outcome too, but the ride page handles a void by dropping the test before scoring.
- In every case the percent result must pass `Ftp::new`. A score outside 50–600 W is "no result" rather than a clamped value.

```mermaid
flowchart TD
    A["Ride records power for scored blocks"] --> B{"Test kind"}
    B -->|Ramp| C["Best full minute in one stretch"]
    B -->|Effort test| D{"Ran through last effort"}
    D -->|No| N["No result"]
    D -->|Yes| E["Best effort average with readings"]
    C --> F["Apply test percentage and round"]
    E --> F
    F --> G{"Valid FTP and measurement"}
    G -->|No| N
    G -->|Yes| H["Offer measured power and proposed FTP"]
    H -->|Set| I["Update FTP settings"]
    H -->|Keep or close| J["Keep current FTP"]
```

The scoring path from ride samples to an optional FTP proposal; an effort paused mid-effort is voided before scoring.

`score_percent()` gives the percent (75, 95, 90) that the app shows in the dialog text. The rider then picks Keep or Set; only Set changes the stored FTP (see [Ride Screen](../app/ride-screen.md)).

## Shortfall: ending a ramp test early

`Shortfall` ends a test when the rider's power stays below 75% of the current step's target (strictly below: exactly 75% is not a shortfall) for 10 seconds (`SHORTFALL_RATIO_PERCENT`, `SHORTFALL_SECONDS`). Its rules:

- It is fed `(time, step, target watts, power watts)` on ride sync while riding, with power 0 when no reading exists. The step is `None` in the warm-up, which is never counted and clears any shortfall in progress.
- The first 5 seconds after each step change are not counted (`STEP_GRACE_SECONDS`), because the new target needs time to be reached; a new step also restarts the count.
- Any observation at or above the share clears the count. `reset` clears it at each pause and resume, so a shortfall never carries across a pause.
- Only the ramp test uses it. The ride page passes the ramp's step index and the averaged live power; effort tests ride their routine whatever the power.

## Where the app plugs in

The library checks trainer availability, workout planning, simulation support and FTP before allowing a ride. The workspace passes the built-in's workout and test kind to the ride page and constructs a `Ride::test`, which refuses intensity changes and skipping to preserve the protocol. The page builds a `TestRun` with a `PowerLog` and a `Shortfall`. While riding a scored block it records power readings; completion, stopping, or a ramp shortfall finishes the test and calls `result`. A shortfall also shows the note "Power stayed below the target, so the test ended."

A pause during a free-ride effort, including a trainer loss that pauses the ride, offers Abort or Restart instead of scoring; restarting starts a new test after the trainer stops. Leaving a test through the leave confirmation also discards it without a score. Otherwise the score dialog offers the proposed FTP. Set emits `FtpChosen` through the workspace to the main window, which updates settings and informs the workspace; Keep or closing the dialog changes nothing. A failed settings write is logged and the changed value remains in memory for the run; a settings file from a newer version is not overwritten. See [Settings and Workout Store](../persistence/settings-and-workout-store.md).

## Tests

`crates/flywheel-core/tests/` pins the rules without a display: `ftp.rs` (bounds and parsing), `power_log.rs` (window rules, rounding, no window across a pause), `ftp_test.rs` (75% score, half-up rounding, out-of-range scores, shortfall thresholds and grace), `builtin.rs`, `twenty_minute_test.rs` and `eight_minute_test.rs` (workout shape and length, copying restrictions, efforts, scoring and outcomes). `crates/flywheel/tests/ftp_test_ui.rs`, `twenty_minute_test_ui.rs` and `eight_minute_test_ui.rs` drive the rides under Broadway with the fake trainer and a hand-moved clock: the library's FTP tests section, ramp duplication and non-duplicable effort tests, the score dialog, voiding pauses, shortfall endings and rides that end without a score. See [Test Strategy](../testing/test-strategy.md).
