---
type: domain
title: FTP, Power Zones and Ramp Test
description: Validated FTP and editable FTP-relative power zones, including standard zone replacement and the built-in ramp test from shortfall detection to a proposed FTP.
tags: [ftp, power-zones, ftp-test, scoring, power-log, shortfall, flywheel-core]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
sources:
  - id: openwiki-source-67748ca4004ed7957fb9ec6e
    resource: repo://crates/flywheel-core/src/block.rs
  - id: openwiki-source-b5bfd731858f7aecfbadfd04
    resource: repo://crates/flywheel-core/src/builtin.rs
  - id: openwiki-source-196e1c20ce9273c2c52f9692
    resource: repo://crates/flywheel-core/src/ftp_test.rs
  - id: openwiki-source-10032b6028d7d0d50e70b513
    resource: repo://crates/flywheel-core/src/ftp.rs
  - id: openwiki-source-ecec217f0bcddfec5e508d03
    resource: repo://crates/flywheel-core/src/limits.rs
  - id: openwiki-source-a2434a942dcc9119545888f6
    resource: repo://crates/flywheel-core/src/power_log.rs
  - id: openwiki-source-3965b429f178231fe2eb595e
    resource: repo://crates/flywheel-core/src/settings.rs
  - id: openwiki-source-de7d6bc3cbf4a6faad053c5e
    resource: repo://crates/flywheel-core/src/zones.rs
  - id: openwiki-source-6ee8f1f786362af00e526fad
    resource: repo://crates/flywheel-core/tests/builtin.rs
  - id: openwiki-source-635763e5e2cca40ecfc26f46
    resource: repo://crates/flywheel-core/tests/ftp_test.rs
  - id: openwiki-source-acdfdc04ec5fe68c9218eb87
    resource: repo://crates/flywheel-core/tests/power_log.rs
  - id: openwiki-source-2e55cf6a885df000ea3e0bd8
    resource: repo://crates/flywheel-core/tests/zones.rs
  - id: openwiki-source-233ea4fc10c4f95b1920f2df
    resource: repo://crates/flywheel/src/lib.rs
  - id: openwiki-source-b07e4f0f9449a334f3d7e8e2
    resource: repo://crates/flywheel/src/preferences.rs
  - id: openwiki-source-7267c25f5c9e4897d994ad6b
    resource: repo://crates/flywheel/src/prompt.rs
  - id: openwiki-source-753d65ea4ae0effea3b86422
    resource: repo://crates/flywheel/src/ride_screen.rs
  - id: openwiki-source-9c22c0a1d9b86af9743b914f
    resource: repo://crates/flywheel/tests/ftp_test_ui.rs
  - id: openwiki-source-68eb3c8b40154a12c8e52747
    resource: repo://crates/flywheel/tests/ftp_ui.rs
  - id: openwiki-source-cdee302e94fbcc4d9c473553
    resource: repo://crates/flywheel/tests/main_window.rs
  - id: openwiki-source-a6f1a21f2e60c27186c69566
    resource: repo://crates/flywheel/tests/step_editor_ui.rs
  - id: openwiki-source-f53dff4af8904e7fd9b45752
    resource: repo://docs/adr/0007-offer-standard-power-zones.md
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---

# FTP, Power Zones and Ramp Test

`flywheel-core` owns the validated FTP, zone definitions and ramp-test rules without GTK or Bluetooth dependencies. Preferences edits FTP and zones; the [Ride Screen](../app/ride-screen.md) runs the test and offers its score. See also the [Workout Model](workout-model.md), [Ride Engine](ride-engine.md), and [Settings and Workout Store](../persistence/settings-and-workout-store.md).

## The `Ftp` value

`Ftp` is a newtype over whole watts, valid from 50 to 600 inclusive. `Ftp::new(i64)` checks the bounds. `FromStr` trims surrounding spaces and distinguishes `NotAWholeNumber` from `OutOfRange { watts }`. Serde reads through `i64` and validates, so an out-of-range value in settings fails to load rather than creating an invalid FTP.

The first-launch prompt and Preferences both parse the typed text as `Ftp`. The prompt starts at 200 W and requires a valid value to continue; Preferences sends valid changes immediately and leaves the last saved FTP in place while the entry is invalid.

## Editable and standard power zones

A `PowerZone` has a trimmed, nonempty name of at most 100 characters and inclusive whole-percent FTP bounds from 1 to 300, with lower no greater than upper. Deserialization uses the same validation. The rider can add, rename, edit and remove zones in Preferences; custom zones need not form a contiguous or nonoverlapping set.

Preferences keeps a draft and a last valid saved value per zone. Invalid edits show an error and retain the last valid value; a new invalid draft is omitted. Removing a zone takes effect even if another draft is invalid. Valid changes are sent to the main window, which saves them in settings and updates an open composer. Older settings without zones load an empty list.

`StandardZoneCount` offers six, seven or eight zones. Applying a choice **replaces**, rather than appends to, the current list. An empty list is replaced immediately; a nonempty list requires confirmation, and cancel leaves it unchanged. The result is ordinary editable zones, not a live binding to the preset. Their percentages rescale in watts when FTP changes.

| Zone | 6 zones | 7 zones | 8 zones |
| --- | --- | --- | --- |
| Active recovery | 1–55% | 1–55% | 1–55% |
| Endurance | 56–75% | 56–75% | 56–75% |
| Tempo | 76–90% | 76–90% | 76–87% |
| Sweet spot | — | — | 88–94% |
| Lactate threshold | 91–105% | 91–105% | 95–105% |
| VO2 max | 106–120% | 106–120% | 106–120% |
| Anaerobic capacity | 121–150% | 121–150% | 121–150% |
| Neuromuscular power | — | 151–300% | 151–300% |

Each standard set is ordered and contiguous. Seven adds Neuromuscular power to six; eight instead narrows Tempo and inserts Sweet spot. The composer offers configured zones as targets and saves the selected name and bounds in the workout. A zone target rides at the midpoint of its bounds in ERG mode. In particular, the 151–300% zone has a midpoint of 225.5% of FTP, a very high sustained target; use a narrower range or edit the zone when appropriate.

## Built-in ramp test

`built_in_workouts()` lists one FTP test, `ramp-test`, with a stable workout ID and `BuiltIn.test = Some(FtpTest::Ramp)`. It is read-only and not saved as a workout. `BuiltIn::copy` creates a plain editable workout with a new ID, the same blocks and no test; riding that copy is not an FTP test.

The 35-minute plan is a five-minute steady warm-up at 50% FTP, followed by 30 one-minute steady steps from 55% to 200%, rising five percentage points each time. Targets scale with the FTP used for the ride. The 200% ceiling gives headroom when the existing FTP is too low; a best minute around 133% corresponds to the current FTP at the 75% score rate. Only step blocks, index 1 onward, count for scoring; the warm-up does not.

```mermaid
flowchart TD
    A["Library starts ramp test"] --> B["Warm-up at 50% FTP"]
    B --> C["Rising one-minute steps"]
    C --> D["Record scored power samples"]
    C --> E["Track sustained shortfall"]
    E --> F["Shortfall stops ride"]
    C --> G["Complete plan or press Stop"]
    F --> H["Score best eligible minute"]
    G --> H
    H --> I{"Valid FTP result?"}
    I -- No --> J["Show no result"]
    I -- Yes --> K["Offer proposed FTP"]
    K --> L["Set saves FTP"]
    K --> M["Keep or close leaves FTP unchanged"]
```

The flow shows scoring on completion, Stop or shortfall; leaving the ride through the confirmed leave action discards the test without scoring.

The ride screen creates a `TestRun` with a `PowerLog` and `Shortfall`. Skipping blocks and changing intensity are disabled during a test. Pause and resume remain available: both split the log and reset the shortfall count, rather than voiding the test. A trainer loss also pauses the ride. See [Ride Screen](../app/ride-screen.md) for the trainer and session lifecycle.

## Shortfall and scoring

On each ride tick, `Shortfall::observe` receives ride time, the scored block index, target watts and averaged live power; missing power is 0 W. Warm-up supplies no step and clears the count. A new step clears the count and starts a five-second grace period. After grace, power strictly below 75% of target for 10 seconds ends the ride; exactly 75% or higher resets the count. Pause and resume reset the count too. A shortfall stop shows the note “Power stayed below the target, so the test ended.”

While riding a scored block, the page records each available raw power reading with ride time. `PowerLog` keeps samples in memory in stretches; `break_window` on pause and resume prevents a best-minute window from crossing a pause. Each candidate starts at a sample and includes samples before 60 seconds later. Its first and last samples must be at least 58 seconds apart. The arithmetic mean of samples is rounded half up, and the highest eligible mean across stretches is the best minute. A short burst or stalled sensor without such a window gives no result.

`FtpTest::score(&log)` returns `Score { measured, ftp }` when there is a best minute and 75% of it, rounded half up to whole watts, passes `Ftp::new`. It returns `None` for no eligible minute or a proposed FTP outside 50–600 W; it does not clamp. Completion, the Stop button and shortfall all invoke the same scoring rule, so an early stop can still produce a result. The dialog reports the best minute, proposed and current FTP. Only **Set** emits `FtpChosen` for the main window to save; **Keep** or closing the dialog changes nothing. The no-result dialog is also used for out-of-range scores, although its text describes needing a full minute.

`FtpTest` currently has only `Ramp`; a future protocol would need its own variant and scoring and corresponding ride integration, not a duplicated workout alone.

## Focused tests

Core tests in `crates/flywheel-core/tests/ftp.rs`, `builtin.rs`, `power_log.rs` and `ftp_test.rs` cover validation, the 35-minute plan and copy, window and rounding rules, score limits, grace and shortfall resets. `zones.rs` pins all preset bands, ordering and contiguity. UI tests in `crates/flywheel/tests/ftp_test_ui.rs` use a fake trainer and manual clock for the library, locked controls, pauses, completion, shortfall, Stop, no result and FTP selection. `ftp_ui.rs`, `main_window.rs` and `step_editor_ui.rs` cover preset confirmation and cancellation, zone draft persistence, and zone targets in the composer and ride.
