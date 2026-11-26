//! The viewport: the stretch of the profile that the ride screen shows at one time. It is ten minutes wide with the now marker a quarter of the way in, and it never reaches past the start or the end of the workout, so it is tested without GTK.

use flywheel_core::Viewport;

/// The stretch that `Viewport::following` gives for `now` in a workout of `total` seconds, as (start, end) in seconds.
fn stretch(now: u64, total: u64) -> (u64, u64) {
    let view = Viewport::following(now, total);
    (view.start_secs(), view.end_secs())
}

#[test]
fn the_viewport_is_ten_minutes_wide_with_now_two_and_a_half_minutes_after_its_start() {
    assert_eq!(Viewport::WIDTH_SECS, 600);
    assert_eq!(Viewport::BEHIND_SECS, 150);
    assert_eq!(stretch(900, 1_800), (750, 1_350));
}

#[test]
fn at_the_start_of_the_workout_the_viewport_shows_the_first_ten_minutes() {
    assert_eq!(stretch(0, 1_800), (0, 600));
}

#[test]
fn while_now_is_within_its_first_two_and_a_half_minutes_the_viewport_stays_at_the_start() {
    assert_eq!(stretch(150, 1_800), (0, 600));
    assert_eq!(stretch(151, 1_800), (1, 601));
}

#[test]
fn while_now_is_within_its_last_seven_and_a_half_minutes_the_viewport_stays_at_the_end() {
    assert_eq!(stretch(1_350, 1_800), (1_200, 1_800));
    assert_eq!(stretch(1_700, 1_800), (1_200, 1_800));
}

#[test]
fn at_the_end_of_the_workout_the_viewport_shows_its_last_ten_minutes() {
    assert_eq!(stretch(1_800, 1_800), (1_200, 1_800));
}

#[test]
fn a_workout_of_exactly_ten_minutes_shows_whole_whatever_now_is() {
    assert_eq!(stretch(0, 600), (0, 600));
    assert_eq!(stretch(300, 600), (0, 600));
    assert_eq!(stretch(600, 600), (0, 600));
}

#[test]
fn a_workout_shorter_than_ten_minutes_shows_whole() {
    assert_eq!(stretch(100, 300), (0, 300));
}

#[test]
fn a_workout_of_eleven_minutes_is_not_shown_whole() {
    assert_eq!(stretch(0, 601), (0, 600));
    assert_eq!(stretch(601, 601), (1, 601));
}

#[test]
fn a_workout_of_no_time_shows_nothing() {
    assert_eq!(stretch(0, 0), (0, 0));
}
