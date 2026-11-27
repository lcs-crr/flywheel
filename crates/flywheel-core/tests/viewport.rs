//! The viewport: the stretch of the profile that the ride screen shows at one time. It is ten minutes wide with the now marker a quarter of the way in, and it never reaches past the start or the end of the workout, so it is tested without GTK. The rider can scroll the viewport away from the ride, and it returns to following the ride by itself ten seconds after the last scroll, so these tests also cover scrolling, the return and the wait before it.

use std::time::Duration;

use flywheel_core::{RETURN_AFTER, ViewControl, Viewport};

/// The stretch that `Viewport::following` gives for `now` in a workout of `total` seconds, as (start, end) in seconds.
fn stretch(now: u64, total: u64) -> (u64, u64) {
    let view = Viewport::following(now, total);
    (view.start_secs(), view.end_secs())
}

/// The stretch that `Viewport::scrolled_to` gives for `start` in a workout of `total` seconds, as (start, end) in seconds.
fn scrolled(start: f64, total: u64) -> (u64, u64) {
    let view = Viewport::scrolled_to(start, total);
    (view.start_secs(), view.end_secs())
}

/// The clock time that is `secs` seconds into the ride.
fn at(secs: u64) -> Duration {
    Duration::from_secs(secs)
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

#[test]
fn a_scrolled_viewport_is_ten_minutes_wide_from_its_start() {
    assert_eq!(scrolled(300.0, 1_800), (300, 900));
}

#[test]
fn a_scrolled_start_is_rounded_to_the_nearest_whole_second() {
    assert_eq!(scrolled(300.4, 1_800), (300, 900));
    assert_eq!(scrolled(300.6, 1_800), (301, 901));
}

#[test]
fn a_scrolled_start_before_the_workout_is_held_at_its_start() {
    assert_eq!(scrolled(-5.0, 1_800), (0, 600));
    assert_eq!(scrolled(f64::NAN, 1_800), (0, 600));
}

#[test]
fn a_scrolled_start_past_the_last_ten_minutes_is_held_at_the_end() {
    assert_eq!(scrolled(5_000.0, 1_800), (1_200, 1_800));
}

#[test]
fn a_scrolled_viewport_of_a_workout_of_ten_minutes_or_less_shows_whole() {
    assert_eq!(scrolled(100.0, 600), (0, 600));
    assert_eq!(scrolled(100.0, 300), (0, 300));
}

#[test]
fn the_view_returns_to_following_after_ten_seconds_without_a_scroll() {
    assert_eq!(RETURN_AFTER, Duration::from_secs(10));
}

#[test]
fn the_view_control_follows_the_ride_by_default() {
    let control = ViewControl::default();
    assert!(!control.is_away());
    assert_eq!(
        control.viewport(900, 1_800),
        Viewport::following(900, 1_800)
    );
}

#[test]
fn scrolling_back_from_the_following_view_moves_its_start_earlier_by_the_amount() {
    let mut control = ViewControl::default();
    control.scroll_by(-30.0, 900, 1_800, at(0));
    assert!(control.is_away());
    assert_eq!(control.viewport(900, 1_800).start_secs(), 720);
    assert_eq!(control.viewport(900, 1_800).end_secs(), 1_320);
}

#[test]
fn scrolling_forward_from_the_following_view_moves_its_start_later_by_the_amount() {
    let mut control = ViewControl::default();
    control.scroll_by(30.0, 900, 1_800, at(0));
    assert_eq!(control.viewport(900, 1_800).start_secs(), 780);
}

#[test]
fn a_scroll_never_moves_the_view_before_the_start_or_past_the_end_of_the_workout() {
    let mut earlier = ViewControl::default();
    earlier.scroll_by(-1_000.0, 900, 1_800, at(0));
    assert_eq!(
        earlier.viewport(900, 1_800),
        Viewport::scrolled_to(0.0, 1_800)
    );

    let mut later = ViewControl::default();
    later.scroll_by(5_000.0, 900, 1_800, at(0));
    assert_eq!(later.viewport(900, 1_800).start_secs(), 1_200);
    assert_eq!(later.viewport(900, 1_800).end_secs(), 1_800);
}

#[test]
fn a_second_scroll_from_the_away_view_moves_the_start_by_the_scroll_amount_exactly() {
    let mut control = ViewControl::default();
    control.scroll_by(-30.0, 900, 1_800, at(0));
    control.scroll_by(-30.0, 900, 1_800, at(1));
    assert_eq!(control.viewport(900, 1_800).start_secs(), 690);
}

#[test]
fn fractional_scrolls_add_up_because_the_view_holds_the_fraction() {
    let mut control = ViewControl::default();
    control.scroll_by(0.4, 900, 1_800, at(0));
    assert_eq!(control.viewport(900, 1_800).start_secs(), 750);
    control.scroll_by(0.4, 900, 1_800, at(0));
    assert_eq!(control.viewport(900, 1_800).start_secs(), 751);
    control.scroll_by(0.4, 900, 1_800, at(0));
    assert_eq!(control.viewport(900, 1_800).start_secs(), 751);
    control.scroll_by(0.4, 900, 1_800, at(0));
    assert_eq!(control.viewport(900, 1_800).start_secs(), 752);
}

#[test]
fn away_stops_the_view_following_the_ride_as_it_goes_on() {
    let mut control = ViewControl::default();
    control.scroll_by(-30.0, 900, 1_800, at(0));
    assert_eq!(control.viewport(1_000, 1_800).start_secs(), 720);
    assert_eq!(control.viewport(1_200, 1_800).start_secs(), 720);
}

#[test]
fn a_scroll_at_the_start_of_the_workout_that_cannot_move_the_view_leaves_it_following() {
    let mut control = ViewControl::default();
    control.scroll_by(-30.0, 0, 1_800, at(0));
    assert!(!control.is_away());
    assert_eq!(control.viewport(0, 1_800), Viewport::following(0, 1_800));
}

#[test]
fn a_scroll_at_the_end_of_the_workout_that_cannot_move_the_view_leaves_it_following() {
    let mut control = ViewControl::default();
    control.scroll_by(30.0, 1_800, 1_800, at(0));
    assert!(!control.is_away());
    assert_eq!(
        control.viewport(1_800, 1_800),
        Viewport::following(1_800, 1_800)
    );
}

#[test]
fn a_zero_scroll_leaves_the_view_following() {
    let mut control = ViewControl::default();
    control.scroll_by(0.0, 900, 1_800, at(0));
    assert!(!control.is_away());
}

#[test]
fn a_workout_of_ten_minutes_or_less_never_goes_away() {
    let mut control = ViewControl::default();
    control.scroll_by(30.0, 300, 600, at(0));
    assert!(!control.is_away());
    assert_eq!(control.viewport(300, 600), Viewport::following(300, 600));

    control.scroll_by(-30.0, 300, 300, at(0));
    assert!(!control.is_away());
    assert_eq!(control.viewport(300, 300), Viewport::following(300, 300));
}

#[test]
fn a_tick_before_ten_seconds_after_the_last_scroll_keeps_the_view_away() {
    let mut control = ViewControl::default();
    control.scroll_by(-30.0, 900, 1_800, at(0));
    control.tick(at(9));
    assert!(control.is_away());
    assert_eq!(control.viewport(900, 1_800).start_secs(), 720);
}

#[test]
fn a_tick_at_exactly_ten_seconds_after_the_last_scroll_returns_the_view_to_following() {
    let mut control = ViewControl::default();
    control.scroll_by(-30.0, 900, 1_800, at(0));
    control.tick(at(10));
    assert!(!control.is_away());
    assert_eq!(
        control.viewport(960, 1_800),
        Viewport::following(960, 1_800)
    );
}

#[test]
fn a_scroll_while_away_restarts_the_wait_before_the_view_returns() {
    let mut control = ViewControl::default();
    control.scroll_by(-30.0, 900, 1_800, at(0));
    control.scroll_by(-30.0, 900, 1_800, at(9));
    control.tick(at(15));
    assert!(control.is_away());
    control.tick(at(19));
    assert!(!control.is_away());
}

#[test]
fn a_scroll_while_away_that_the_bounds_cancel_still_restarts_the_wait() {
    let mut control = ViewControl::default();
    control.scroll_by(-1_000.0, 900, 1_800, at(0));
    control.scroll_by(-30.0, 900, 1_800, at(9));
    assert!(control.is_away());
    assert_eq!(control.viewport(900, 1_800).start_secs(), 0);
    control.tick(at(15));
    assert!(control.is_away());
    control.tick(at(19));
    assert!(!control.is_away());
}

#[test]
fn a_tick_earlier_than_the_last_scroll_keeps_the_view_away() {
    let mut control = ViewControl::default();
    control.scroll_by(-30.0, 900, 1_800, at(20));
    control.tick(at(5));
    assert!(control.is_away());
}

#[test]
fn back_to_now_returns_the_view_to_following_at_once() {
    let mut control = ViewControl::default();
    control.scroll_by(-30.0, 900, 1_800, at(0));
    control.back_to_now();
    assert!(!control.is_away());
    assert_eq!(
        control.viewport(900, 1_800),
        Viewport::following(900, 1_800)
    );
}

#[test]
fn scroll_to_sets_an_absolute_start_for_the_view() {
    let mut control = ViewControl::default();
    control.scroll_to(400.0, 900, 1_800, at(0));
    assert!(control.is_away());
    assert_eq!(control.viewport(900, 1_800).start_secs(), 400);
    assert_eq!(control.viewport(900, 1_800).end_secs(), 1_000);

    control.scroll_to(1_000.0, 900, 1_800, at(1));
    assert_eq!(control.viewport(900, 1_800).start_secs(), 1_000);
}

#[test]
fn a_tick_while_following_does_nothing() {
    let mut control = ViewControl::default();
    control.tick(at(100));
    assert!(!control.is_away());
    assert_eq!(
        control.viewport(900, 1_800),
        Viewport::following(900, 1_800)
    );
}

#[test]
fn restarting_the_wait_while_away_returns_the_view_ten_seconds_after_the_restart() {
    let mut control = ViewControl::default();
    control.scroll_by(-30.0, 900, 1_800, at(0));
    control.restart_wait(at(15));
    control.tick(at(24));
    assert!(control.is_away());
    assert_eq!(control.viewport(900, 1_800).start_secs(), 720);
    control.tick(at(25));
    assert!(!control.is_away());
}

#[test]
fn a_pixel_offset_across_the_whole_plot_is_the_viewport_width_in_seconds() {
    assert_eq!(Viewport::seconds_for_pixels(496.0, 496.0), 600.0);
}

#[test]
fn a_pixel_offset_is_converted_through_the_width_of_the_plot() {
    assert_eq!(Viewport::seconds_for_pixels(248.0, 496.0), 300.0);
    assert_eq!(Viewport::seconds_for_pixels(-124.0, 496.0), -150.0);
}

#[test]
fn a_plot_with_no_width_stands_for_no_time_whatever_the_offset() {
    assert_eq!(Viewport::seconds_for_pixels(100.0, 0.0), 0.0);
    assert_eq!(Viewport::seconds_for_pixels(100.0, -4.0), 0.0);
}

#[test]
fn restarting_the_wait_while_following_leaves_the_view_following() {
    let mut control = ViewControl::default();
    control.restart_wait(at(15));
    assert!(!control.is_away());
    assert_eq!(
        control.viewport(900, 1_800),
        Viewport::following(900, 1_800)
    );
}
