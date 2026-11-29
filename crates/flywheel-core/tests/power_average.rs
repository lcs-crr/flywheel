//! The average power of a window of a power log, which the 20-minute test scores its effort by. Each reading holds for 5 seconds, only readings inside the window count, and each whole second of the window counts once, at 0 W when no reading holds it.

use std::time::Duration;

use flywheel_core::PowerLog;

fn s(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

/// A log with one reading of `watts` at each of the given ride times in seconds, in order.
fn log_of(readings: &[(u64, u32)]) -> PowerLog {
    let mut log = PowerLog::new();
    for &(at, watts) in readings {
        log.record(s(at), watts);
    }
    log
}

/// Readings of `watts` every `gap` seconds from `from` up to, not including, `to`.
fn readings(from: u64, to: u64, gap: u64, watts: u32) -> Vec<(u64, u32)> {
    (from..to)
        .step_by(gap as usize)
        .map(|at| (at, watts))
        .collect()
}

#[test]
fn readings_every_five_seconds_average_to_their_power() {
    let log = log_of(&readings(900, 2100, 5, 200));
    assert_eq!(log.average_between(s(900), s(2100)), Some(200));
}

#[test]
fn readings_before_the_window_do_not_count() {
    let mut all = readings(0, 900, 5, 1000);
    all.extend(readings(900, 2100, 5, 200));
    assert_eq!(log_of(&all).average_between(s(900), s(2100)), Some(200));
}

#[test]
fn a_reading_before_the_window_does_not_hold_into_it() {
    let carried = log_of(&[(897, 1000), (905, 200)]);
    assert_eq!(carried.average_between(s(900), s(910)), Some(100));
}

#[test]
fn a_reading_holds_for_five_seconds_and_then_counts_as_no_power() {
    // The reading at 900 holds 900 to 904 at 200 W, and 905 to 909 hold nothing, so the mean is 100 W.
    let log = log_of(&[(900, 200)]);
    assert_eq!(log.average_between(s(900), s(910)), Some(100));
}

#[test]
fn a_gap_over_five_seconds_counts_as_no_power() {
    // 900 to 904 hold 200 W, 905 holds nothing, and 906 to 909 hold 200 W: nine of ten seconds at 200 W.
    let log = log_of(&[(900, 200), (906, 200)]);
    assert_eq!(log.average_between(s(900), s(910)), Some(180));
}

#[test]
fn a_gap_of_five_seconds_leaves_no_second_without_power() {
    let log = log_of(&[(900, 200), (905, 200)]);
    assert_eq!(log.average_between(s(900), s(910)), Some(200));
}

#[test]
fn the_mean_rounds_half_up() {
    // 200, 200, 201 and 201 over four seconds is 200.5, which rounds up to 201.
    let log = log_of(&[(900, 200), (902, 201)]);
    assert_eq!(log.average_between(s(900), s(904)), Some(201));
}

#[test]
fn a_window_without_readings_has_no_average() {
    let log = log_of(&readings(0, 900, 5, 200));
    assert_eq!(log.average_between(s(900), s(2100)), None);
}

#[test]
fn an_empty_log_has_no_average() {
    assert_eq!(PowerLog::new().average_between(s(0), s(60)), None);
}

#[test]
fn a_window_that_starts_and_ends_within_one_whole_second_has_no_average() {
    let log = log_of(&[(1, 200)]);
    assert_eq!(
        log.average_between(Duration::from_millis(1000), Duration::from_millis(1500)),
        None
    );
}
