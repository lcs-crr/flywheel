//! The live readings a ride shows: power as the average of the samples in the last 3 s, and cadence and heart rate as their latest values, each of which goes stale after 5 s. Every time is a ride-clock time, and the tests pass the time they want to look at.

use std::time::Duration;

use flywheel_core::LiveReadings;

fn s(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

#[test]
fn no_samples_give_no_power_so_the_screen_shows_a_dash_not_zero() {
    let readings = LiveReadings::default();

    assert_eq!(readings.power_average(s(10)), None);
}

#[test]
fn one_sample_is_its_own_average() {
    let mut readings = LiveReadings::default();
    readings.record_power(s(10), 250);

    assert_eq!(readings.power_average(s(10)), Some(250));
}

#[test]
fn several_samples_in_the_window_average_to_their_mean() {
    let mut readings = LiveReadings::default();
    readings.record_power(s(10), 200);
    readings.record_power(s(11), 250);
    readings.record_power(s(12), 300);

    assert_eq!(readings.power_average(s(12)), Some(250));
}

#[test]
fn the_mean_rounds_half_up_to_whole_watts() {
    let mut readings = LiveReadings::default();
    readings.record_power(s(10), 200);
    readings.record_power(s(11), 201);
    // (200 + 201) / 2 is 200.5, which rounds up to 201.
    assert_eq!(readings.power_average(s(11)), Some(201));

    readings.record_power(s(12), 200);
    // (200 + 201 + 200) / 3 is 200.33, which rounds down to 200.
    assert_eq!(readings.power_average(s(12)), Some(200));
}

#[test]
fn a_negative_mean_also_rounds_half_up() {
    let mut readings = LiveReadings::default();
    readings.record_power(s(10), -3);
    readings.record_power(s(11), -2);

    // -2.5 rounds up to -2.
    assert_eq!(readings.power_average(s(11)), Some(-2));
}

#[test]
fn samples_leave_the_three_second_window_after_three_seconds() {
    let mut readings = LiveReadings::default();
    readings.record_power(s(10), 100);
    readings.record_power(s(11), 300);

    // At 13 s the 10 s sample is exactly 3 s old, which is still in the window.
    assert_eq!(readings.power_average(s(13)), Some(200));
    // At 13.5 s it has left, and the 11 s sample is 2.5 s old.
    assert_eq!(readings.power_average(ms(13_500)), Some(300));
    // At 14.1 s the 11 s sample is 3.1 s old, so nothing is left.
    assert_eq!(readings.power_average(ms(14_100)), None);
}

#[test]
fn a_gap_with_no_sample_in_the_window_gives_no_power_until_the_next_sample() {
    let mut readings = LiveReadings::default();
    readings.record_power(s(10), 200);

    assert_eq!(readings.power_average(s(20)), None, "a gap of 10 s");

    readings.record_power(s(20), 180);
    assert_eq!(readings.power_average(s(20)), Some(180));
}

#[test]
fn memory_stays_bounded_over_a_long_ride() {
    let mut readings = LiveReadings::default();
    // A million samples, one a millisecond: far longer than the window, so only the last few
    // seconds of them can be kept.
    for index in 0..1_000_000_u64 {
        readings.record_power(ms(index), 200);
    }

    let kept = readings.retained_power_samples();
    assert!(kept <= 3_001, "{kept} samples are kept");
    assert_eq!(readings.power_average(ms(999_999)), Some(200));
}

#[test]
fn cadence_is_its_latest_value_until_it_is_older_than_five_seconds() {
    let mut readings = LiveReadings::default();
    assert_eq!(readings.cadence(s(0)), None);

    readings.record_cadence(s(10), 90);
    readings.record_cadence(s(11), 95);
    assert_eq!(readings.cadence(s(12)), Some(95));
    assert_eq!(readings.cadence(s(16)), Some(95), "5 s old is still fresh");
    assert_eq!(
        readings.cadence(ms(16_100)),
        None,
        "older than 5 s is stale"
    );
}

#[test]
fn heart_rate_is_hidden_until_the_trainer_reports_one() {
    let mut readings = LiveReadings::default();
    assert!(!readings.heart_rate_reported());
    assert_eq!(readings.heart_rate(s(0)), None);

    readings.record_heart_rate(s(10), 140);
    assert!(readings.heart_rate_reported());
    assert_eq!(readings.heart_rate(s(11)), Some(140));
}

#[test]
fn a_heart_rate_that_has_gone_stale_is_still_reported_but_shows_no_value() {
    let mut readings = LiveReadings::default();
    readings.record_heart_rate(s(10), 140);

    assert_eq!(readings.heart_rate(ms(15_100)), None, "stale after 5 s");
    assert!(
        readings.heart_rate_reported(),
        "the trainer has reported one"
    );
}

#[test]
fn power_does_not_change_the_cadence_or_the_heart_rate() {
    let mut readings = LiveReadings::default();
    readings.record_power(s(10), 200);

    assert_eq!(readings.cadence(s(10)), None);
    assert!(!readings.heart_rate_reported());
}
