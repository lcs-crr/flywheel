//! The drawable profile of a workout: its segments in time order, the axis and ticks the chart labels, and the text summary that screen readers read. Everything here is whole seconds and whole percents, so it is tested without GTK.

use std::time::Duration;

use flywheel_core::{
    Block, Ftp, IntensityChange, PatternPart, Purpose, Segment, Shape, Workout, axis_max_percent,
    format_axis_time, level_ticks, profile, summary, time_ticks, time_ticks_between,
};
use uuid::Uuid;

const ID: &str = "00000000-0000-4000-8000-000000000008";

fn workout(blocks: &[Block]) -> Workout {
    let mut workout = Workout::with_id(Uuid::parse_str(ID).expect("a valid id"), "Test workout")
        .expect("a valid name");
    for block in blocks {
        workout.add_block(block.clone()).expect("the block fits");
    }
    workout
}

fn ftp(watts: i64) -> Ftp {
    Ftp::new(watts).expect("a valid FTP")
}

fn steady(percent: u32, secs: u32) -> Block {
    Block::steady(percent, secs).expect("a valid steady block")
}

fn ramp(start: u32, end: u32, secs: u32) -> Block {
    Block::ramp(start, end, secs).expect("a valid ramp block")
}

fn cool_down(percent: u32, secs: u32) -> Block {
    Block::labelled_steady(Purpose::CoolDown, percent, secs).expect("a valid cool-down block")
}

/// The two purposes that Add active block and Add recovery block make, with the target and duration each one starts at and the label the rider reads.
const ACTIVE_AND_RECOVERY: [(Purpose, u32, u32, &str); 2] = [
    (Purpose::Active, 75, 300, "active"),
    (Purpose::Recovery, 55, 180, "recovery"),
];

fn labelled(purpose: Purpose, percent: u32, secs: u32) -> Block {
    Block::labelled_steady(purpose, percent, secs).expect("a valid labelled steady block")
}

fn warm_up(percent: u32, secs: u32) -> Block {
    Block::labelled_steady(Purpose::WarmUp, percent, secs).expect("a valid warm-up block")
}

fn warm_up_ramp(start: u32, end: u32, secs: u32) -> Block {
    Block::labelled_ramp(Purpose::WarmUp, start, end, secs).expect("a valid warm-up ramp")
}

fn stepped(start: u32, end: u32, steps: u32, step_secs: u32) -> Block {
    Block::stepped_ramp(start, end, steps, step_secs).expect("a valid stepped ramp block")
}

fn intervals(
    repetitions: u32,
    work_percent: u32,
    work_secs: u32,
    rest_percent: u32,
    rest_secs: u32,
) -> Block {
    Block::intervals(
        repetitions,
        work_percent,
        work_secs,
        rest_percent,
        rest_secs,
    )
    .expect("a valid intervals block")
}

fn part(percent: u32, secs: u32) -> PatternPart {
    PatternPart {
        target_percent: percent,
        duration_secs: secs,
    }
}

fn pattern(repetitions: u32, parts: &[PatternPart]) -> Block {
    Block::pattern(repetitions, parts).expect("a valid pattern block")
}

fn free_ride(secs: u32) -> Block {
    Block::free_ride(secs).expect("a valid free-ride block")
}

fn level(start_secs: u64, end_secs: u64, start_percent: u32, end_percent: u32) -> Segment {
    Segment {
        start_secs,
        end_secs,
        shape: Shape::Level {
            start_percent,
            end_percent,
        },
    }
}

fn free(start_secs: u64, end_secs: u64) -> Segment {
    Segment {
        start_secs,
        end_secs,
        shape: Shape::Free,
    }
}

#[test]
fn a_steady_block_is_a_flat_level_for_its_duration() {
    let profile = profile(&workout(&[steady(90, 300)]));
    assert_eq!(profile.segments(), &[level(0, 300, 90, 90)]);
    assert_eq!(profile.total_secs(), 300);
}

#[test]
fn a_steady_warm_up_is_a_flat_level_and_a_rising_one_a_slope_over_the_same_time() {
    let steady_warm_up = profile(&workout(&[warm_up(45, 300)]));
    assert_eq!(steady_warm_up.segments(), &[level(0, 300, 45, 45)]);

    let rising_warm_up = profile(&workout(&[warm_up_ramp(45, 75, 300)]));
    assert_eq!(rising_warm_up.segments(), &[level(0, 300, 45, 75)]);

    assert_eq!(steady_warm_up.total_secs(), 300);
    assert_eq!(rising_warm_up.total_secs(), steady_warm_up.total_secs());
}

#[test]
fn a_cool_down_has_the_profile_of_a_plain_steady_block_at_its_target() {
    let cool = profile(&workout(&[cool_down(45, 300)]));
    assert_eq!(cool.segments(), &[level(0, 300, 45, 45)]);
    assert_eq!(
        cool.segments(),
        profile(&workout(&[steady(45, 300)])).segments()
    );
}

#[test]
fn an_active_and_a_recovery_block_have_the_profile_of_a_plain_steady_block_at_its_target() {
    for (purpose, percent, secs, name) in ACTIVE_AND_RECOVERY {
        let labelled_profile = profile(&workout(&[labelled(purpose, percent, secs)]));
        assert_eq!(
            labelled_profile.segments(),
            &[level(0, u64::from(secs), percent, percent)],
            "{name}: the profile is not a level at its target for its duration"
        );
        assert_eq!(
            labelled_profile.segments(),
            profile(&workout(&[steady(percent, secs)])).segments(),
            "{name}: the profile differs from a plain steady block"
        );
    }
}

#[test]
fn a_ramp_block_is_a_slope_from_its_start_to_its_end_in_either_direction() {
    let rising = profile(&workout(&[ramp(50, 100, 600)]));
    assert_eq!(rising.segments(), &[level(0, 600, 50, 100)]);

    let falling = profile(&workout(&[ramp(150, 40, 60)]));
    assert_eq!(falling.segments(), &[level(0, 60, 150, 40)]);
}

#[test]
fn a_stepped_ramp_up_is_four_flat_levels_of_a_minute_in_order() {
    let profile = profile(&workout(&[stepped(60, 90, 4, 60)]));
    assert_eq!(
        profile.segments(),
        &[
            level(0, 60, 60, 60),
            level(60, 120, 70, 70),
            level(120, 180, 80, 80),
            level(180, 240, 90, 90),
        ]
    );
    assert_eq!(profile.total_secs(), 240);
    assert_eq!(profile.peak_percent(), 90);
}

#[test]
fn a_stepped_ramp_down_is_four_flat_levels_of_a_minute_in_reverse() {
    let profile = profile(&workout(&[stepped(90, 60, 4, 60)]));
    assert_eq!(
        profile.segments(),
        &[
            level(0, 60, 90, 90),
            level(60, 120, 80, 80),
            level(120, 180, 70, 70),
            level(180, 240, 60, 60),
        ]
    );
    assert_eq!(profile.total_secs(), 240);
}

#[test]
fn a_free_ride_block_is_a_band_with_no_level() {
    let profile = profile(&workout(&[free_ride(600)]));
    assert_eq!(profile.segments(), &[free(0, 600)]);
    assert_eq!(profile.total_secs(), 600);
}

#[test]
fn intervals_alternate_work_and_rest_and_the_last_repetition_keeps_its_rest() {
    let profile = profile(&workout(&[intervals(3, 150, 60, 50, 120)]));
    assert_eq!(
        profile.segments(),
        &[
            level(0, 60, 150, 150),
            level(60, 180, 50, 50),
            level(180, 240, 150, 150),
            level(240, 360, 50, 50),
            level(360, 420, 150, 150),
            level(420, 540, 50, 50),
        ]
    );
    assert_eq!(profile.total_secs(), 540);
}

#[test]
fn intervals_with_zero_seconds_of_rest_have_no_rest_segments() {
    let profile = profile(&workout(&[intervals(3, 100, 180, 40, 0)]));
    assert_eq!(
        profile.segments(),
        &[
            level(0, 180, 100, 100),
            level(180, 360, 100, 100),
            level(360, 540, 100, 100),
        ]
    );
    assert_eq!(profile.total_secs(), 540);
}

fn axis_for(blocks: &[Block]) -> u32 {
    axis_max_percent(&profile(&workout(blocks)))
}

#[test]
fn the_peak_is_the_highest_level_of_any_segment_and_a_free_ride_has_none() {
    let mixed = profile(&workout(&[
        steady(90, 60),
        ramp(50, 130, 60),
        free_ride(60),
    ]));
    assert_eq!(mixed.peak_percent(), 130);
    assert_eq!(mixed.total_secs(), 180);
    assert_eq!(profile(&workout(&[free_ride(60)])).peak_percent(), 0);
}

#[test]
fn the_axis_top_rounds_the_peak_up_to_a_multiple_of_25_and_is_at_least_100() {
    assert_eq!(axis_for(&[steady(90, 60)]), 100);
    assert_eq!(axis_for(&[steady(101, 60)]), 125);
    assert_eq!(axis_for(&[steady(125, 60)]), 125);
    assert_eq!(axis_for(&[steady(130, 60)]), 150);
    assert_eq!(axis_for(&[steady(300, 60)]), 300);
    assert_eq!(axis_for(&[free_ride(60)]), 100);
    assert_eq!(axis_for(&[]), 100);
}

#[test]
fn time_ticks_are_round_marks_from_zero_within_the_total() {
    assert!(time_ticks(0).is_empty());
    assert_eq!(time_ticks(60), [0, 10, 20, 30, 40, 50, 60]);
    assert_eq!(
        time_ticks(21_600),
        [0, 3_600, 7_200, 10_800, 14_400, 18_000, 21_600]
    );
    for total in [1, 60, 600, 2_700, 21_600] {
        let ticks = time_ticks(total);
        assert!((2..=9).contains(&ticks.len()), "{total} s gives {ticks:?}");
        assert_eq!(ticks[0], 0);
        assert!(ticks.windows(2).all(|pair| pair[0] < pair[1]));
        let last = ticks.last().expect("there is a last mark");
        assert!(u64::from(*last) <= total, "{total} s gives {ticks:?}");
    }
}

#[test]
fn a_stretch_that_does_not_start_at_zero_includes_marks_exactly_on_either_edge() {
    assert_eq!(
        time_ticks_between(600, 1_200),
        [600, 720, 840, 960, 1_080, 1_200]
    );
}

#[test]
fn a_stretch_gets_multiples_of_its_step_from_the_first_one_inside_it() {
    assert_eq!(
        time_ticks_between(595, 1_000),
        [600, 660, 720, 780, 840, 900, 960]
    );
}

#[test]
fn time_ticks_of_a_workout_are_the_time_ticks_of_the_stretch_from_zero() {
    for total in [0, 1, 60, 600, 2_700, 21_600] {
        assert_eq!(time_ticks(total), time_ticks_between(0, total), "{total} s");
    }
}

#[test]
fn a_stretch_with_no_width_has_no_time_ticks() {
    assert!(time_ticks_between(600, 600).is_empty());
    assert!(time_ticks_between(1_200, 600).is_empty());
}

#[test]
fn a_stretch_never_has_more_than_eight_time_ticks_and_they_stay_inside_it() {
    for (start, end) in [
        (1, 61),
        (595, 1_000),
        (3_590, 7_300),
        (4_000, 25_000),
        (7, 8),
    ] {
        let ticks = time_ticks_between(start, end);
        assert!(
            (1..=8).contains(&ticks.len()),
            "{start} to {end} gives {ticks:?}"
        );
        assert!(
            ticks
                .iter()
                .all(|&tick| u64::from(tick) >= start && u64::from(tick) <= end),
            "{start} to {end} gives {ticks:?}"
        );
        assert!(ticks.windows(2).all(|pair| pair[0] < pair[1]));
    }
}

#[test]
fn level_ticks_mark_every_25_up_to_200_and_every_50_above_it() {
    assert_eq!(level_ticks(100), [0, 25, 50, 75, 100]);
    assert_eq!(level_ticks(200), [0, 25, 50, 75, 100, 125, 150, 175, 200]);
    assert_eq!(level_ticks(225), [0, 25, 50, 75, 100, 125, 150, 175, 200]);
    assert_eq!(
        level_ticks(300),
        [0, 25, 50, 75, 100, 125, 150, 175, 200, 250, 300]
    );
}

#[test]
fn axis_times_read_as_minutes_and_hours_with_zero_as_a_bare_0() {
    assert_eq!(format_axis_time(0), "0");
    assert_eq!(format_axis_time(60), "1:00");
    assert_eq!(format_axis_time(600), "10:00");
    assert_eq!(format_axis_time(5_400), "1:30:00");
}

const EXAMPLE_WITH_FTP: &str = "Workout of 44:00 in 3 blocks. Block 1: steady, 10:00 at 55% (110 W). Block 2: intervals, 4 times 3:00 at 100% (200 W) then 3:00 at 50% (100 W). Block 3: ramp, 10:00 from 50% (100 W) to 100% (200 W).";

#[test]
fn the_summary_describes_each_block_with_watts_when_the_ftp_is_known() {
    let session = workout(&[
        steady(55, 600),
        intervals(4, 100, 180, 50, 180),
        ramp(50, 100, 600),
    ]);
    assert_eq!(summary(&session, Some(ftp(200))), EXAMPLE_WITH_FTP);
}

#[test]
fn a_cool_down_is_named_by_its_purpose_in_the_summary() {
    let session = workout(&[steady(100, 300), cool_down(45, 300)]);
    assert_eq!(
        summary(&session, Some(ftp(200))),
        "Workout of 10:00 in 2 blocks. Block 1: steady, 5:00 at 100% (200 W). Block 2: cool-down, 5:00 at 45% (90 W)."
    );
}

#[test]
fn an_active_and_a_recovery_block_are_named_by_their_purpose_in_the_summary() {
    let session = workout(&[
        labelled(Purpose::Active, 75, 300),
        labelled(Purpose::Recovery, 55, 180),
    ]);
    assert_eq!(
        summary(&session, Some(ftp(200))),
        "Workout of 8:00 in 2 blocks. Block 1: active, 5:00 at 75% (150 W). Block 2: recovery, 3:00 at 55% (110 W)."
    );
}

#[test]
fn the_summary_omits_watts_without_an_ftp() {
    let session = workout(&[
        steady(55, 600),
        intervals(4, 100, 180, 50, 180),
        ramp(50, 100, 600),
    ]);
    assert_eq!(
        summary(&session, None),
        "Workout of 44:00 in 3 blocks. Block 1: steady, 10:00 at 55%. Block 2: intervals, 4 times 3:00 at 100% then 3:00 at 50%. Block 3: ramp, 10:00 from 50% to 100%."
    );
}

#[test]
fn a_stepped_ramp_is_summarised_by_its_steps_with_watts_when_the_ftp_is_known() {
    let up = workout(&[stepped(60, 90, 4, 60)]);
    assert_eq!(
        summary(&up, Some(ftp(200))),
        "Workout of 4:00 in 1 block. Block 1: stepped ramp, 4:00 from 60% (120 W) to 90% (180 W) in 4 steps."
    );
    assert_eq!(
        summary(&up, None),
        "Workout of 4:00 in 1 block. Block 1: stepped ramp, 4:00 from 60% to 90% in 4 steps."
    );
    let down = workout(&[stepped(90, 60, 4, 60)]);
    assert_eq!(
        summary(&down, Some(ftp(200))),
        "Workout of 4:00 in 1 block. Block 1: stepped ramp, 4:00 from 90% (180 W) to 60% (120 W) in 4 steps."
    );
}

#[test]
fn a_free_ride_block_reads_as_no_target_with_or_without_an_ftp() {
    let session = workout(&[free_ride(600)]);
    let expected = "Workout of 10:00 in 1 block. Block 1: free ride, 10:00, no target.";
    assert_eq!(summary(&session, Some(ftp(200))), expected);
    assert_eq!(summary(&session, None), expected);
}

#[test]
fn one_repetition_and_zero_rest_drop_the_plural_and_the_rest_clause() {
    let session = workout(&[intervals(1, 100, 60, 50, 0)]);
    assert_eq!(
        summary(&session, Some(ftp(200))),
        "Workout of 1:00 in 1 block. Block 1: intervals, 1 time 1:00 at 100% (200 W)."
    );
}

#[test]
fn an_empty_workout_asks_for_a_block() {
    let expected = "Empty workout. Add a block to see its profile.";
    assert_eq!(summary(&workout(&[]), Some(ftp(200))), expected);
    assert_eq!(summary(&workout(&[]), None), expected);
}

/// An intensity history from (position in milliseconds, percent) pairs, in the order the ride recorded them.
fn history(changes: &[(u64, u32)]) -> Vec<IntensityChange> {
    changes
        .iter()
        .map(|&(millis, percent)| IntensityChange {
            position: Duration::from_millis(millis),
            percent,
        })
        .collect()
}

#[test]
fn as_sent_at_100_percent_keeps_every_level_free_band_and_the_peak() {
    let original = profile(&workout(&[
        steady(90, 300),
        ramp(50, 100, 600),
        free_ride(60),
    ]));
    assert_eq!(original.as_sent(&history(&[(0, 100)])), original);
}

#[test]
fn an_empty_history_leaves_the_profile_as_it_is() {
    let original = profile(&workout(&[steady(90, 300), ramp(50, 100, 600)]));
    assert_eq!(original.as_sent(&[]), original);
}

#[test]
fn a_single_entry_scales_a_steady_level_and_moves_the_peak() {
    let scaled = profile(&workout(&[steady(90, 300)])).as_sent(&history(&[(0, 50)]));
    assert_eq!(scaled.segments(), &[level(0, 300, 45, 45)]);
    assert_eq!(scaled.total_secs(), 300);
    assert_eq!(scaled.peak_percent(), 45);
}

#[test]
fn a_single_entry_scales_both_ends_of_a_ramp() {
    let scaled = profile(&workout(&[ramp(50, 100, 600)])).as_sent(&history(&[(0, 80)]));
    assert_eq!(scaled.segments(), &[level(0, 600, 40, 80)]);
    assert_eq!(scaled.peak_percent(), 80);
}

#[test]
fn a_single_entry_rounds_each_level_half_up_to_a_whole_percent() {
    let up = profile(&workout(&[steady(50, 60), ramp(10, 30, 60)])).as_sent(&history(&[(0, 105)]));
    assert_eq!(
        up.segments(),
        &[level(0, 60, 53, 53), level(60, 120, 11, 32)]
    );

    let down = profile(&workout(&[steady(50, 60)])).as_sent(&history(&[(0, 95)]));
    assert_eq!(down.segments(), &[level(0, 60, 48, 48)]);
}

#[test]
fn a_single_entry_keeps_free_bands_free_and_takes_the_peak_from_the_scaled_levels() {
    let scaled = profile(&workout(&[
        steady(90, 60),
        ramp(50, 130, 60),
        free_ride(60),
    ]))
    .as_sent(&history(&[(0, 50)]));
    assert_eq!(
        scaled.segments(),
        &[level(0, 60, 45, 45), level(60, 120, 25, 65), free(120, 180)]
    );
    assert_eq!(scaled.total_secs(), 180);
    assert_eq!(scaled.peak_percent(), 65);
}

#[test]
fn a_single_entry_of_a_workout_of_only_free_rides_keeps_its_peak_at_zero() {
    let scaled = profile(&workout(&[free_ride(60)])).as_sent(&history(&[(0, 150)]));
    assert_eq!(scaled.segments(), &[free(0, 60)]);
    assert_eq!(scaled.peak_percent(), 0);
}

#[test]
fn a_single_entry_scales_each_work_and_rest_part_of_intervals_and_keeps_the_total() {
    let scaled = profile(&workout(&[intervals(2, 120, 30, 50, 20)])).as_sent(&history(&[(0, 50)]));
    assert_eq!(
        scaled.segments(),
        &[
            level(0, 30, 60, 60),
            level(30, 50, 25, 25),
            level(50, 80, 60, 60),
            level(80, 100, 25, 25),
        ]
    );
    assert_eq!(scaled.total_secs(), 100);
    assert_eq!(scaled.peak_percent(), 60);
}

#[test]
fn a_change_splits_a_steady_level_at_its_second_and_each_piece_keeps_its_own_percent() {
    let scaled =
        profile(&workout(&[steady(100, 2400)])).as_sent(&history(&[(0, 100), (1_200_000, 110)]));
    assert_eq!(
        scaled.segments(),
        &[level(0, 1200, 100, 100), level(1200, 2400, 110, 110)]
    );
    assert_eq!(scaled.total_secs(), 2400);
    assert_eq!(scaled.peak_percent(), 110);
}

#[test]
fn a_later_change_leaves_every_earlier_piece_as_it_was() {
    let scaled = profile(&workout(&[steady(100, 2400)])).as_sent(&history(&[
        (0, 100),
        (1_200_000, 110),
        (1_800_000, 95),
    ]));
    assert_eq!(
        scaled.segments(),
        &[
            level(0, 1200, 100, 100),
            level(1200, 1800, 110, 110),
            level(1800, 2400, 95, 95),
        ]
    );
}

#[test]
fn several_changes_in_one_level_each_split_it_in_turn() {
    let scaled = profile(&workout(&[steady(100, 1200)])).as_sent(&history(&[
        (0, 100),
        (600_000, 110),
        (900_000, 90),
    ]));
    assert_eq!(
        scaled.segments(),
        &[
            level(0, 600, 100, 100),
            level(600, 900, 110, 110),
            level(900, 1200, 90, 90),
        ]
    );
}

#[test]
fn a_change_inside_a_ramp_keeps_its_slope_and_scales_each_piece_from_its_exact_level() {
    let scaled =
        profile(&workout(&[ramp(50, 100, 600)])).as_sent(&history(&[(0, 100), (300_000, 120)]));
    assert_eq!(
        scaled.segments(),
        &[level(0, 300, 50, 75), level(300, 600, 90, 120)]
    );
    assert_eq!(scaled.peak_percent(), 120);
}

#[test]
fn two_changes_in_the_same_whole_second_leave_one_cut_holding_the_later_percent() {
    let scaled = profile(&workout(&[steady(100, 1200)])).as_sent(&history(&[
        (0, 100),
        (600_100, 110),
        (600_400, 90),
    ]));
    assert_eq!(
        scaled.segments(),
        &[level(0, 600, 100, 100), level(600, 1200, 90, 90)]
    );
}

#[test]
fn a_change_inside_a_free_ride_splits_the_band_and_leaves_both_pieces_free() {
    let scaled =
        profile(&workout(&[free_ride(300)])).as_sent(&history(&[(0, 100), (120_000, 110)]));
    assert_eq!(scaled.segments(), &[free(0, 120), free(120, 300)]);
    assert_eq!(scaled.peak_percent(), 0);
}

#[test]
fn a_change_exactly_on_a_segment_boundary_splits_nothing() {
    let scaled = profile(&workout(&[steady(100, 600), steady(90, 600)]))
        .as_sent(&history(&[(0, 100), (600_000, 110)]));
    assert_eq!(
        scaled.segments(),
        &[level(0, 600, 100, 100), level(600, 1200, 99, 99)]
    );
}

#[test]
fn changes_at_or_past_the_end_split_nothing() {
    let original = profile(&workout(&[steady(100, 2400)]));

    let at_end = original.as_sent(&history(&[(0, 100), (2_400_000, 110)]));
    assert_eq!(at_end.segments(), &[level(0, 2400, 100, 100)]);

    let past_end = original.as_sent(&history(&[(0, 100), (2_500_000, 110), (3_000_000, 90)]));
    assert_eq!(past_end.segments(), &[level(0, 2400, 100, 100)]);
}

#[test]
fn the_peak_and_the_axis_follow_the_highest_piece_as_drawn() {
    let up = profile(&workout(&[steady(100, 1200)])).as_sent(&history(&[(0, 100), (600_000, 125)]));
    assert_eq!(
        up.segments(),
        &[level(0, 600, 100, 100), level(600, 1200, 125, 125)]
    );
    assert_eq!(up.peak_percent(), 125);
    assert_eq!(axis_max_percent(&up), 125);

    let down =
        profile(&workout(&[steady(100, 1200)])).as_sent(&history(&[(0, 100), (600_000, 50)]));
    assert_eq!(down.peak_percent(), 100);
    assert_eq!(axis_max_percent(&down), 100);
}

#[test]
fn a_two_part_pattern_is_its_parts_one_after_another_in_every_repetition() {
    let profile = profile(&workout(&[pattern(4, &[part(90, 180), part(55, 180)])]));
    assert_eq!(
        profile.segments(),
        &[
            level(0, 180, 90, 90),
            level(180, 360, 55, 55),
            level(360, 540, 90, 90),
            level(540, 720, 55, 55),
            level(720, 900, 90, 90),
            level(900, 1080, 55, 55),
            level(1080, 1260, 90, 90),
            level(1260, 1440, 55, 55),
        ]
    );
    assert_eq!(profile.total_secs(), 1440);
}

#[test]
fn a_two_part_pattern_is_summarised_by_its_parts_with_watts_when_the_ftp_is_known() {
    let session = workout(&[pattern(4, &[part(90, 180), part(55, 180)])]);
    assert_eq!(
        summary(&session, Some(ftp(200))),
        "Workout of 24:00 in 1 block. Block 1: pattern, 4 times 3:00 at 90% (180 W) then 3:00 at 55% (110 W)."
    );
}

#[test]
fn a_three_part_pattern_is_summarised_part_by_part_without_an_ftp() {
    let session = workout(&[pattern(4, &[part(80, 180), part(95, 180), part(55, 180)])]);
    assert_eq!(
        summary(&session, None),
        "Workout of 36:00 in 1 block. Block 1: pattern, 4 times 3:00 at 80% then 3:00 at 95% then 3:00 at 55%."
    );
}

#[test]
fn one_repetition_of_a_pattern_says_one_time() {
    let session = workout(&[pattern(1, &[part(90, 180), part(55, 60)])]);
    assert_eq!(
        summary(&session, None),
        "Workout of 4:00 in 1 block. Block 1: pattern, 1 time 3:00 at 90% then 1:00 at 55%."
    );
}

#[test]
fn a_three_part_pattern_is_its_three_levels_in_order_for_every_repetition() {
    let profile = profile(&workout(&[pattern(
        2,
        &[part(80, 180), part(95, 180), part(55, 180)],
    )]));
    assert_eq!(
        profile.segments(),
        &[
            level(0, 180, 80, 80),
            level(180, 360, 95, 95),
            level(360, 540, 55, 55),
            level(540, 720, 80, 80),
            level(720, 900, 95, 95),
            level(900, 1080, 55, 55),
        ]
    );
    assert_eq!(profile.total_secs(), 1080);
}
