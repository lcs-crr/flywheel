//! The power log of an FTP test: the best minute of raw power samples, with the window rule, and no window that spans a pause.

use std::time::Duration;

use flywheel_core::PowerLog;

fn s(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

/// Records one sample a second over `from..to` seconds, at the watts that `watts` gives each second.
fn record_each_second(log: &mut PowerLog, from: u64, to: u64, watts: impl Fn(u64) -> u32) {
    for second in from..to {
        log.record(s(second), watts(second));
    }
}

#[test]
fn a_log_with_no_samples_has_no_best_minute() {
    assert_eq!(PowerLog::new().best_minute(), None);
}

#[test]
fn flat_power_is_its_own_best_minute() {
    let mut log = PowerLog::new();
    record_each_second(&mut log, 0, 120, |_| 200);
    assert_eq!(log.best_minute(), Some(200));
}

#[test]
fn the_best_minute_of_a_rising_series_is_its_last_full_minute() {
    let mut log = PowerLog::new();
    record_each_second(
        &mut log,
        0,
        120,
        |second| if second < 60 { 100 } else { 300 },
    );
    assert_eq!(log.best_minute(), Some(300));
}

#[test]
fn a_burst_shorter_than_a_minute_on_its_own_is_not_a_minute() {
    let mut log = PowerLog::new();
    record_each_second(&mut log, 0, 30, |_| 1000);
    assert_eq!(log.best_minute(), None);
}

#[test]
fn a_short_burst_is_averaged_over_the_full_minute_it_falls_in() {
    let mut log = PowerLog::new();
    record_each_second(&mut log, 0, 120, |second| {
        if (40..70).contains(&second) {
            1000
        } else {
            100
        }
    });
    assert_eq!(log.best_minute(), Some(550));
}

#[test]
fn samples_sparser_than_58_seconds_apart_make_no_minute() {
    let mut log = PowerLog::new();
    for second in [0, 30, 60, 90] {
        log.record(s(second), 300);
    }
    assert_eq!(log.best_minute(), None);
}

#[test]
fn samples_58_seconds_apart_inside_one_minute_make_a_minute() {
    let mut log = PowerLog::new();
    log.record(s(0), 300);
    log.record(s(58), 300);
    assert_eq!(log.best_minute(), Some(300));
}

#[test]
fn a_window_never_spans_a_pause() {
    let mut log = PowerLog::new();
    record_each_second(&mut log, 0, 30, |_| 400);
    log.break_window();
    record_each_second(&mut log, 30, 60, |_| 400);
    assert_eq!(log.best_minute(), None);
}

#[test]
fn a_minute_before_a_pause_still_counts_after_it() {
    let mut log = PowerLog::new();
    record_each_second(&mut log, 0, 60, |_| 250);
    log.break_window();
    record_each_second(&mut log, 60, 90, |_| 900);
    assert_eq!(log.best_minute(), Some(250));
}

#[test]
fn a_mean_of_exactly_half_a_watt_rounds_up() {
    let mut log = PowerLog::new();
    record_each_second(
        &mut log,
        0,
        60,
        |second| if second % 2 == 0 { 200 } else { 201 },
    );
    assert_eq!(log.best_minute(), Some(201));
}

#[test]
fn a_mean_below_half_a_watt_rounds_down() {
    let mut log = PowerLog::new();
    record_each_second(
        &mut log,
        0,
        60,
        |second| if second < 24 { 201 } else { 200 },
    );
    assert_eq!(log.best_minute(), Some(200));
}
