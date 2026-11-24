//! The 8-minute test: its built-in workout, which warms up, rides two free efforts of 8 minutes with a recovery between them, and the score of the better effort.

use std::time::Duration;

use flywheel_core::{
    Block, BuiltIn, Effort, FtpTest, PowerLog, TestOutcome, Workout, built_in_workouts,
};

fn s(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn eight_minute_test() -> BuiltIn {
    built_in_workouts()
        .into_iter()
        .find(|built| built.id == "eight-minute-test")
        .expect("the 8-minute test is built in")
}

fn eight_minute_workout() -> Workout {
    eight_minute_test().workout
}

/// Records `watts` every 5 seconds from `start` up to `end`, which is how the rider's power reads through an effort.
fn record_span(log: &mut PowerLog, start: u64, end: u64, watts: u32) {
    for at in (start..end).step_by(5) {
        log.record(s(at), watts);
    }
}

/// A log with `first` watts through the first effort and `second` watts through the second, and nothing elsewhere.
fn efforts_log(first: u32, second: u32) -> PowerLog {
    let mut log = PowerLog::new();
    record_span(&mut log, 1380, 1860, first);
    record_span(&mut log, 2460, 2940, second);
    log
}

/// A log with `watts` through the first effort only, so the second effort has no readings.
fn first_effort_only(watts: u32) -> PowerLog {
    let mut log = PowerLog::new();
    record_span(&mut log, 1380, 1860, watts);
    log
}

/// The outcome of a ride that ran to the end of the 8-minute test.
fn finished() -> TestOutcome {
    TestOutcome::Ran { elapsed: s(2940) }
}

/// The FTP that the 8-minute test scores from `log` with `outcome`, in watts, or None when there is no result.
fn result_of(log: &PowerLog, outcome: TestOutcome) -> Option<u32> {
    FtpTest::EightMinute
        .result(&eight_minute_workout(), log, outcome)
        .map(|score| score.ftp.watts())
}

#[test]
fn the_8_minute_test_is_built_in_after_the_20_minute_test() {
    let ids: Vec<&str> = built_in_workouts().iter().map(|built| built.id).collect();
    assert_eq!(
        ids,
        ["ramp-test", "twenty-minute-test", "eight-minute-test"]
    );
}

#[test]
fn the_8_minute_test_is_named_and_ridden_as_an_8_minute_test() {
    let built = eight_minute_test();
    assert_eq!(built.name, "8-minute test");
    assert_eq!(built.workout.name, "8-minute test");
    assert_eq!(built.test, Some(FtpTest::EightMinute));
}

#[test]
fn the_8_minute_test_warms_up_rides_a_routine_then_two_efforts_with_a_recovery() {
    let blocks = eight_minute_workout().blocks;
    let expected = [
        Block::steady(55, 600).expect("a valid block"),
        Block::steady(75, 60).expect("a valid block"),
        Block::steady(50, 60).expect("a valid block"),
        Block::steady(75, 120).expect("a valid block"),
        Block::steady(50, 60).expect("a valid block"),
        Block::steady(110, 60).expect("a valid block"),
        Block::steady(50, 120).expect("a valid block"),
        Block::steady(110, 60).expect("a valid block"),
        Block::steady(50, 240).expect("a valid block"),
        Block::free_ride(480).expect("a valid block"),
        Block::steady(50, 600).expect("a valid block"),
        Block::free_ride(480).expect("a valid block"),
    ];
    assert_eq!(blocks, expected);
}

#[test]
fn the_8_minute_test_passes_workout_validation_and_lasts_49_minutes() {
    let workout = eight_minute_workout();
    assert!(workout.validate().is_ok());
    assert_eq!(workout.total_secs(), 2940);
}

#[test]
fn the_8_minute_test_has_two_efforts_of_8_minutes_after_its_warm_up_and_recovery() {
    let efforts = FtpTest::EightMinute.efforts(&eight_minute_workout());
    assert_eq!(
        efforts,
        [
            Effort {
                start: s(1380),
                end: s(1860),
            },
            Effort {
                start: s(2460),
                end: s(2940),
            },
        ]
    );
}

#[test]
fn an_8_minute_effort_includes_its_start_and_excludes_its_end() {
    let workout = eight_minute_workout();
    let in_effort = |at| FtpTest::EightMinute.in_effort(&workout, s(at));
    assert!(!in_effort(1379));
    assert!(in_effort(1380));
    assert!(in_effort(1859));
    assert!(!in_effort(1860));
    assert!(in_effort(2460) && !in_effort(2459));
    assert!(in_effort(2939));
    assert!(!in_effort(2940));
}

#[test]
fn the_warm_up_and_the_recovery_are_not_in_an_effort() {
    let workout = eight_minute_workout();
    for at in [0, 600, 1000, 1379, 1860, 1900, 2000, 2459, 2940, 3000] {
        assert!(
            !FtpTest::EightMinute.in_effort(&workout, s(at)),
            "{at} s is outside both efforts"
        );
    }
}

#[test]
fn the_ftp_is_90_percent_of_the_better_effort_average() {
    assert_eq!(result_of(&efforts_log(200, 200), finished()), Some(180));
}

#[test]
fn the_better_effort_wins_when_the_first_is_stronger() {
    assert_eq!(result_of(&efforts_log(210, 200), finished()), Some(189));
}

#[test]
fn the_better_effort_wins_when_the_second_is_stronger() {
    assert_eq!(result_of(&efforts_log(200, 210), finished()), Some(189));
}

#[test]
fn a_stronger_second_effort_is_not_pulled_down_by_a_weaker_first() {
    assert_eq!(result_of(&efforts_log(150, 201), finished()), Some(181));
}

#[test]
fn a_stronger_first_effort_is_not_pulled_down_by_a_weaker_second() {
    assert_eq!(result_of(&efforts_log(201, 150), finished()), Some(181));
}

#[test]
fn the_ftp_rounds_half_up() {
    assert_eq!(result_of(&efforts_log(201, 150), finished()), Some(181));
    assert_eq!(result_of(&efforts_log(255, 150), finished()), Some(230));
    assert_eq!(result_of(&efforts_log(254, 150), finished()), Some(229));
}

#[test]
fn the_ftp_must_be_inside_the_valid_range() {
    assert_eq!(result_of(&efforts_log(54, 54), finished()), None);
    assert_eq!(result_of(&efforts_log(55, 55), finished()), Some(50));
    assert_eq!(result_of(&efforts_log(667, 667), finished()), Some(600));
    assert_eq!(result_of(&efforts_log(668, 668), finished()), None);
}

#[test]
fn a_ride_stopped_between_the_efforts_has_no_result() {
    assert_eq!(
        result_of(&efforts_log(200, 200), TestOutcome::Stopped),
        None
    );
    let outcome = TestOutcome::Ran { elapsed: s(2000) };
    assert_eq!(result_of(&efforts_log(200, 200), outcome), None);
}

#[test]
fn a_ride_stopped_in_the_first_effort_has_no_result() {
    assert_eq!(
        result_of(&efforts_log(200, 200), TestOutcome::Stopped),
        None
    );
    let outcome = TestOutcome::Ran { elapsed: s(1800) };
    assert_eq!(result_of(&efforts_log(200, 200), outcome), None);
}

#[test]
fn a_ride_stopped_in_the_second_effort_has_no_result() {
    let outcome = TestOutcome::Ran { elapsed: s(2939) };
    assert_eq!(result_of(&efforts_log(200, 200), outcome), None);
}

#[test]
fn a_voided_test_has_no_result() {
    assert_eq!(result_of(&efforts_log(200, 200), TestOutcome::Voided), None);
}

#[test]
fn an_effort_without_readings_is_skipped_when_the_other_has_readings() {
    assert_eq!(result_of(&first_effort_only(200), finished()), Some(180));
    let mut second_only = PowerLog::new();
    record_span(&mut second_only, 2460, 2940, 200);
    assert_eq!(result_of(&second_only, finished()), Some(180));
}

#[test]
fn two_efforts_without_power_have_no_result() {
    assert_eq!(result_of(&PowerLog::new(), finished()), None);
}

#[test]
fn power_in_the_warm_up_and_the_recovery_does_not_raise_the_score() {
    let mut log = efforts_log(200, 200);
    for at in (0..1380).step_by(5) {
        log.record(s(at), 400);
    }
    for at in (1860..2460).step_by(5) {
        log.record(s(at), 400);
    }
    assert_eq!(result_of(&log, finished()), Some(180));
}

#[test]
fn the_result_carries_the_better_effort_average_as_measured_power() {
    let score = FtpTest::EightMinute
        .result(&eight_minute_workout(), &efforts_log(200, 210), finished())
        .expect("the efforts give a result");
    assert_eq!(score.measured, 210);
}

#[test]
fn the_8_minute_test_scores_90_percent() {
    assert_eq!(FtpTest::EightMinute.score_percent(), 90);
}
