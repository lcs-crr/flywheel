//! The 20-minute test: its built-in workout, which warms up at percentages of the FTP and then rides one free effort, and the score of that effort.

use std::time::Duration;

use flywheel_core::{
    Block, BuiltIn, Effort, FtpTest, PowerLog, TestOutcome, Workout, built_in_workouts,
};

fn s(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn twenty_minute_workout() -> Workout {
    twenty_minute_test().workout
}

fn ramp_test() -> BuiltIn {
    built_in_workouts()
        .into_iter()
        .find(|built| built.id == "ramp-test")
        .expect("the ramp test is built in")
}

fn twenty_minute_test() -> BuiltIn {
    built_in_workouts()
        .into_iter()
        .find(|built| built.id == "twenty-minute-test")
        .expect("the 20-minute test is built in")
}

#[test]
fn the_20_minute_test_is_built_in_after_the_ramp_test() {
    let ids: Vec<&str> = built_in_workouts().iter().map(|built| built.id).collect();
    assert_eq!(
        ids,
        ["ramp-test", "twenty-minute-test", "eight-minute-test"]
    );
}

#[test]
fn the_20_minute_test_is_named_and_ridden_as_a_20_minute_test() {
    let built = twenty_minute_test();
    assert_eq!(built.name, "20-minute test");
    assert_eq!(built.workout.name, "20-minute test");
    assert_eq!(built.test, Some(FtpTest::TwentyMinute));
}

#[test]
fn the_20_minute_test_warms_up_then_rides_one_free_effort() {
    let blocks = twenty_minute_test().workout.blocks;
    let expected = [
        Block::steady(55, 600).expect("a valid block"),
        Block::steady(75, 120).expect("a valid block"),
        Block::steady(100, 60).expect("a valid block"),
        Block::steady(50, 120).expect("a valid block"),
        Block::free_ride(1200).expect("a valid block"),
    ];
    assert_eq!(blocks, expected);
}

#[test]
fn the_20_minute_test_passes_workout_validation_and_lasts_35_minutes() {
    let workout = twenty_minute_test().workout;
    assert!(workout.validate().is_ok());
    assert_eq!(workout.total_secs(), 2100);
}

#[test]
fn the_20_minute_test_has_one_effort_after_its_warm_up() {
    let efforts = FtpTest::TwentyMinute.efforts(&twenty_minute_workout());
    assert_eq!(
        efforts,
        [Effort {
            start: s(900),
            end: s(2100)
        }]
    );
}

#[test]
fn the_ramp_test_has_no_effort() {
    assert!(FtpTest::Ramp.efforts(&ramp_test().workout).is_empty());
}

#[test]
fn an_effort_includes_its_start_and_excludes_its_end() {
    let workout = twenty_minute_workout();
    assert!(!FtpTest::TwentyMinute.in_effort(&workout, s(899)));
    assert!(FtpTest::TwentyMinute.in_effort(&workout, s(900)));
    assert!(FtpTest::TwentyMinute.in_effort(&workout, s(2099)));
    assert!(!FtpTest::TwentyMinute.in_effort(&workout, s(2100)));
}

#[test]
fn the_ramp_test_is_never_in_an_effort() {
    assert!(!FtpTest::Ramp.in_effort(&ramp_test().workout, s(900)));
}

/// A log of readings of `watts` every 5 seconds through the effort, from 900 up to 2100 seconds.
fn effort_log(watts: u32) -> PowerLog {
    let mut log = PowerLog::new();
    for at in (900..2100).step_by(5) {
        log.record(s(at), watts);
    }
    log
}

/// The outcome of a ride that ran to the end of the 20-minute test.
fn finished() -> TestOutcome {
    TestOutcome::Ran { elapsed: s(2100) }
}

/// The FTP that the 20-minute test scores from `log` with `outcome`, in watts, or None when there is no result.
fn result_of(log: &PowerLog, outcome: TestOutcome) -> Option<u32> {
    FtpTest::TwentyMinute
        .result(&twenty_minute_workout(), log, outcome)
        .map(|score| score.ftp.watts())
}

#[test]
fn the_ftp_is_95_percent_of_the_effort_average() {
    assert_eq!(result_of(&effort_log(200), finished()), Some(190));
}

#[test]
fn the_ftp_rounds_half_up() {
    assert_eq!(result_of(&effort_log(201), finished()), Some(191));
    assert_eq!(result_of(&effort_log(263), finished()), Some(250));
}

#[test]
fn an_ftp_outside_the_valid_range_has_no_result() {
    assert_eq!(result_of(&effort_log(40), finished()), None);
}

#[test]
fn a_ride_stopped_early_has_no_result() {
    assert_eq!(result_of(&effort_log(200), TestOutcome::Stopped), None);
}

#[test]
fn a_voided_test_has_no_result() {
    assert_eq!(result_of(&effort_log(200), TestOutcome::Voided), None);
}

#[test]
fn a_ride_that_stops_before_the_end_of_the_effort_has_no_result() {
    let outcome = TestOutcome::Ran { elapsed: s(2099) };
    assert_eq!(result_of(&effort_log(200), outcome), None);
}

#[test]
fn an_effort_without_power_has_no_result() {
    assert_eq!(result_of(&PowerLog::new(), finished()), None);
}

#[test]
fn the_result_carries_the_effort_average_as_measured_power() {
    let score = FtpTest::TwentyMinute
        .result(&twenty_minute_workout(), &effort_log(200), finished())
        .expect("the effort gives a result");
    assert_eq!(score.measured, 200);
}

#[test]
fn the_ramp_test_result_is_its_score_from_the_best_minute() {
    let mut log = PowerLog::new();
    for second in 0..60 {
        log.record(s(second), 200);
    }
    let score = FtpTest::Ramp
        .result(&ramp_test().workout, &log, finished())
        .expect("the minute gives a result");
    assert_eq!(score.measured, 200);
    assert_eq!(score.ftp.watts(), 150);
}
