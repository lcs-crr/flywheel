//! The FTP test rules: the score of a ramp test from its best minute, the blocks that it scores, and the tracker that ends a test on a sustained shortfall.

use std::time::Duration;

use flywheel_core::{Ftp, FtpTest, PowerLog, Shortfall};

fn s(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

/// A log of one full minute at `watts`.
fn minute_at(watts: u32) -> PowerLog {
    let mut log = PowerLog::new();
    for second in 0..60 {
        log.record(s(second), watts);
    }
    log
}

/// The FTP that the ramp test scores from a log, in watts.
fn scored(log: &PowerLog) -> Option<u32> {
    FtpTest::Ramp.score(log).map(Ftp::watts)
}

#[test]
fn the_score_is_75_percent_of_the_best_minute() {
    assert_eq!(scored(&minute_at(200)), Some(150));
    assert_eq!(scored(&minute_at(133)), Some(100));
}

#[test]
fn the_score_rounds_half_up() {
    assert_eq!(
        scored(&minute_at(201)),
        Some(151),
        "150.75 rounds up to 151"
    );
    assert_eq!(scored(&minute_at(66)), Some(50), "49.5 rounds up to 50");
}

#[test]
fn a_score_below_the_lowest_ftp_has_no_result() {
    assert_eq!(
        scored(&minute_at(65)),
        None,
        "48.75 rounds to 49, below 50 W"
    );
}

#[test]
fn a_score_at_the_highest_ftp_is_kept() {
    assert_eq!(scored(&minute_at(800)), Some(600));
    assert_eq!(scored(&minute_at(808)), None, "606 W is above 600 W");
}

#[test]
fn a_log_without_a_full_minute_has_no_score() {
    let mut log = PowerLog::new();
    for second in 0..30 {
        log.record(s(second), 300);
    }
    assert_eq!(scored(&log), None);
}

#[test]
fn the_ramp_test_scores_its_steps_and_not_its_warm_up() {
    assert!(!FtpTest::Ramp.scores_block(0), "the warm-up is not scored");
    assert!(FtpTest::Ramp.scores_block(1), "the first step is scored");
    assert!(FtpTest::Ramp.scores_block(30), "the last step is scored");
}

/// Feeds the tracker one observation a second from `from` to `to` seconds, with the power that `power` gives, and returns the second it first ends the test at, if it does.
fn first_end(
    tracker: &mut Shortfall,
    from: u64,
    to: u64,
    step: Option<usize>,
    target: u32,
    power: impl Fn(u64) -> u32,
) -> Option<u64> {
    (from..to).find(|&second| tracker.observe(s(second), step, target, power(second)))
}

#[test]
fn power_holding_the_target_never_ends_the_test() {
    let mut tracker = Shortfall::new();
    assert_eq!(first_end(&mut tracker, 0, 120, Some(1), 200, |_| 200), None);
}

#[test]
fn power_at_exactly_75_percent_of_the_target_is_not_a_shortfall() {
    let mut tracker = Shortfall::new();
    assert_eq!(first_end(&mut tracker, 0, 120, Some(1), 200, |_| 150), None);
}

#[test]
fn power_just_below_75_percent_is_a_shortfall() {
    let mut tracker = Shortfall::new();
    assert_eq!(
        first_end(&mut tracker, 0, 30, Some(1), 200, |_| 149),
        Some(15)
    );
}

#[test]
fn power_below_target_for_nine_seconds_does_not_end_the_test() {
    let mut tracker = Shortfall::new();
    let power = |second: u64| if (10..19).contains(&second) { 100 } else { 200 };
    assert_eq!(first_end(&mut tracker, 0, 60, Some(1), 200, power), None);
}

#[test]
fn power_below_target_for_ten_seconds_ends_the_test() {
    let mut tracker = Shortfall::new();
    let power = |second: u64| if second >= 10 { 100 } else { 200 };
    assert_eq!(
        first_end(&mut tracker, 0, 60, Some(1), 200, power),
        Some(20)
    );
}

#[test]
fn a_missing_reading_counts_as_zero_watts() {
    let mut tracker = Shortfall::new();
    let power = |second: u64| if second >= 10 { 0 } else { 200 };
    assert_eq!(
        first_end(&mut tracker, 0, 60, Some(1), 200, power),
        Some(20)
    );
}

#[test]
fn the_count_restarts_when_power_recovers() {
    let mut tracker = Shortfall::new();
    let power = |second: u64| match second {
        10..=17 | 25..=40 => 100,
        _ => 200,
    };
    assert_eq!(
        first_end(&mut tracker, 0, 60, Some(1), 200, power),
        Some(35)
    );
}

#[test]
fn the_first_five_seconds_after_a_step_change_are_not_counted() {
    let mut tracker = Shortfall::new();
    // Holds the first step, then the target jumps and the rider is short from the start of the second step.
    assert_eq!(first_end(&mut tracker, 0, 30, Some(1), 200, |_| 200), None);
    let power = |second: u64| if second >= 30 { 100 } else { 200 };
    let end = (30..60).find(|&second| tracker.observe(s(second), Some(2), 300, power(second)));
    assert_eq!(end, Some(45), "grace until 35 s, then ten counted seconds");
}

#[test]
fn a_pause_resets_the_count() {
    let mut tracker = Shortfall::new();
    assert_eq!(first_end(&mut tracker, 0, 12, Some(1), 200, |_| 100), None);
    tracker.reset();
    assert_eq!(
        first_end(&mut tracker, 20, 40, Some(1), 200, |_| 100),
        Some(30)
    );
}

#[test]
fn the_warm_up_never_counts() {
    let mut tracker = Shortfall::new();
    assert_eq!(first_end(&mut tracker, 0, 600, None, 100, |_| 0), None);
}

#[test]
fn an_effort_test_has_no_score_from_a_power_log_alone() {
    let log = minute_at(200);
    assert!(FtpTest::TwentyMinute.score(&log).is_none());
    assert!(FtpTest::EightMinute.score(&log).is_none());
}
