//! The workout model: its limits, the steady block, the watts a target resolves to, the editing rules, and the JSON file format.

use flywheel_core::{
    Block, Ftp, LimitError, PatternPart, PowerTarget, Purpose, StepTarget, Workout, WorkoutError,
    WorkoutStep, parse_block_duration, parse_repetitions, parse_rest_duration, parse_steps,
    parse_target_percent, parse_work_duration, sort_workouts, stepped_level, target_watts,
};
use uuid::Uuid;

const ID: &str = "00000000-0000-4000-8000-000000000001";

fn id() -> Uuid {
    Uuid::parse_str(ID).expect("a valid id")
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

fn free_ride(secs: u32) -> Block {
    Block::free_ride(secs).expect("a valid free-ride block")
}

fn cool_down(percent: u32, secs: u32) -> Block {
    Block::labelled_steady(Purpose::CoolDown, percent, secs).expect("a valid cool-down block")
}

/// The two purposes that Add active block and Add recovery block make, with the target and duration each one starts at and the label the rider reads.
const ACTIVE_AND_RECOVERY: [(Purpose, u32, u32, &str); 2] = [
    (Purpose::Active, 75, 300, "Active"),
    (Purpose::Recovery, 55, 180, "Recovery"),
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

fn workout(name: &str) -> Workout {
    Workout::with_id(id(), name).expect("a valid name")
}

#[test]
fn a_target_is_one_to_three_hundred_percent() {
    assert_eq!(parse_target_percent("0"), Err(LimitError::InvalidTarget));
    assert_eq!(parse_target_percent("1"), Ok(1));
    assert_eq!(parse_target_percent("300"), Ok(300));
    assert_eq!(parse_target_percent("301"), Err(LimitError::InvalidTarget));
}

#[test]
fn a_target_must_be_a_whole_number_of_percent() {
    for text in ["", "50.5", "abc", "+50", "-5", "50%", "5 0"] {
        assert_eq!(
            parse_target_percent(text),
            Err(LimitError::InvalidTarget),
            "{text:?} was accepted as a target"
        );
    }
}

#[test]
fn a_steady_block_checks_its_target_limits() {
    assert_eq!(Block::steady(0, 300), Err(LimitError::InvalidTarget));
    assert!(Block::steady(1, 300).is_ok());
    assert!(Block::steady(300, 300).is_ok());
    assert_eq!(Block::steady(301, 300), Err(LimitError::InvalidTarget));
}

#[test]
fn a_block_lasts_one_second_to_six_hours() {
    assert_eq!(
        parse_block_duration("0:00"),
        Err(LimitError::InvalidDuration)
    );
    assert_eq!(parse_block_duration("0:01"), Ok(1));
    assert_eq!(parse_block_duration("360:00"), Ok(21600));
    assert_eq!(
        parse_block_duration("360:01"),
        Err(LimitError::InvalidDuration)
    );
}

#[test]
fn a_steady_block_checks_its_duration_limits() {
    assert_eq!(Block::steady(100, 0), Err(LimitError::InvalidDuration));
    assert!(Block::steady(100, 1).is_ok());
    assert!(Block::steady(100, 21600).is_ok());
    assert_eq!(Block::steady(100, 21601), Err(LimitError::InvalidDuration));
}

#[test]
fn a_workout_lasts_at_most_six_hours_in_total() {
    let mut workout = workout("Long");
    workout
        .add_block(steady(100, 10800))
        .expect("three hours fit");
    workout
        .add_block(steady(100, 10800))
        .expect("six hours fit exactly");
    assert_eq!(workout.total_secs(), 21600);
    assert_eq!(
        workout.add_block(steady(100, 1)),
        Err(LimitError::WorkoutTooLong)
    );
    assert_eq!(workout.total_secs(), 21600, "the refused block was kept");
    assert_eq!(workout.blocks.len(), 2);
}

#[test]
fn the_total_is_the_sum_of_the_block_durations() {
    let mut workout = workout("Sum");
    workout.add_block(steady(100, 300)).expect("fits");
    workout.add_block(steady(50, 600)).expect("fits");
    assert_eq!(workout.total_secs(), 900);
}

#[test]
fn a_name_is_one_to_one_hundred_characters_after_trimming() {
    assert_eq!(
        Workout::with_id(id(), "").map(|w| w.name),
        Err(LimitError::NameEmpty)
    );
    assert_eq!(
        Workout::with_id(id(), "   ").map(|w| w.name),
        Err(LimitError::NameEmpty)
    );
    assert_eq!(
        Workout::with_id(id(), &"n".repeat(100)).map(|w| w.name.len()),
        Ok(100)
    );
    assert_eq!(
        Workout::with_id(id(), &"n".repeat(101)).map(|w| w.name),
        Err(LimitError::NameTooLong)
    );
    assert_eq!(
        Workout::with_id(id(), "  Threshold  ").map(|w| w.name),
        Ok("Threshold".to_owned())
    );
}

#[test]
fn the_name_limit_counts_characters_not_bytes() {
    let accented = "é".repeat(100);
    assert_eq!(
        Workout::with_id(id(), &accented).map(|w| w.name),
        Ok(accented)
    );
}

#[test]
fn set_name_refuses_an_empty_name_and_keeps_the_old_one() {
    let mut workout = workout("Hills");
    assert_eq!(workout.set_name("  "), Err(LimitError::NameEmpty));
    assert_eq!(workout.name, "Hills");
    workout.set_name(" Valleys ").expect("a name");
    assert_eq!(workout.name, "Valleys");
}

#[test]
fn watts_round_half_up_from_the_ftp() {
    assert_eq!(target_watts(ftp(249), 1), 2, "2.49 rounds down");
    assert_eq!(target_watts(ftp(250), 1), 3, "2.5 rounds up");
    assert_eq!(target_watts(ftp(149), 1), 1, "1.49 rounds down");
    assert_eq!(target_watts(ftp(150), 1), 2, "1.5 rounds up");
    assert_eq!(target_watts(ftp(333), 50), 167, "166.5 rounds up");
    assert_eq!(target_watts(ftp(200), 100), 200);
    assert_eq!(target_watts(ftp(200), 300), 600);
    assert_eq!(target_watts(ftp(600), 300), 1800);
}

#[test]
fn a_workout_survives_a_json_round_trip() {
    let mut workout = workout("Sweet spot");
    workout.set_description("Two blocks");
    workout.add_block(steady(88, 600)).expect("fits");
    workout.add_block(steady(55, 300)).expect("fits");
    let loaded = Workout::from_json(&workout.to_json()).expect("the written JSON is valid");
    assert_eq!(loaded, workout);
}

#[test]
fn a_workout_file_is_versioned_and_tags_each_block_with_its_kind() {
    let mut workout = workout("Sweet spot");
    workout.set_description("Two blocks");
    workout.add_block(steady(88, 600)).expect("fits");
    let value: serde_json::Value =
        serde_json::from_str(&workout.to_json()).expect("the JSON parses");
    assert_eq!(value["version"], 2);
    assert_eq!(value["id"], ID);
    assert_eq!(value["name"], "Sweet spot");
    assert_eq!(value["description"], "Two blocks");
    assert_eq!(
        value["blocks"][0],
        serde_json::json!({"kind": "steady", "target_percent": 88, "duration_secs": 600})
    );
}

#[test]
fn a_file_without_a_description_loads_with_an_empty_one() {
    let text = format!(r#"{{"version": 1, "id": "{ID}", "name": "Easy", "blocks": []}}"#);
    let workout = Workout::from_json(&text).expect("the file loads");
    assert_eq!(workout.name, "Easy");
    assert_eq!(workout.description, "");
    assert!(workout.blocks.is_empty());
}

#[test]
fn an_unknown_block_kind_makes_the_file_unreadable() {
    // A kind this release does not know, as a later release may add one, makes the file unreadable.
    let text = format!(
        r#"{{"version": 1, "id": "{ID}", "name": "Surge", "description": "",
            "blocks": [{{"kind": "surge", "work_percent": 120, "work_secs": 60, "rest_secs": 60, "repeats": 5}}]}}"#
    );
    assert!(matches!(
        Workout::from_json(&text),
        Err(WorkoutError::Malformed(_))
    ));
}

#[test]
fn a_newer_version_is_reported_as_newer_even_when_its_blocks_have_unknown_kinds() {
    let text = format!(
        r#"{{"version": 3, "id": "{ID}", "name": "Future", "description": "",
            "blocks": [{{"kind": "ramp", "start_percent": 50}}]}}"#
    );
    assert!(matches!(
        Workout::from_json(&text),
        Err(WorkoutError::NewerVersion {
            found: 3,
            supported: 2
        })
    ));
}

#[test]
fn bad_json_is_unreadable_not_a_panic() {
    assert!(matches!(
        Workout::from_json("{ not json"),
        Err(WorkoutError::Malformed(_))
    ));
    assert!(matches!(
        Workout::from_json(""),
        Err(WorkoutError::Malformed(_))
    ));
}

#[test]
fn an_id_that_is_not_a_uuid_makes_the_file_unreadable() {
    let text = r#"{"version": 1, "id": "../x", "name": "Bad", "description": "", "blocks": []}"#;
    assert!(matches!(
        Workout::from_json(text),
        Err(WorkoutError::Malformed(_))
    ));
}

#[test]
fn out_of_limit_values_in_a_file_make_it_unreadable() {
    let block = |percent: u32, secs: u32| {
        format!(r#"{{"kind": "steady", "target_percent": {percent}, "duration_secs": {secs}}}"#)
    };
    let ramp_block = |start: u32, end: u32, secs: u32| {
        format!(
            r#"{{"kind": "ramp", "start_percent": {start}, "end_percent": {end}, "duration_secs": {secs}}}"#
        )
    };
    let file = |name: &str, blocks: &str| {
        format!(
            r#"{{"version": 1, "id": "{ID}", "name": "{name}", "description": "", "blocks": [{blocks}]}}"#
        )
    };
    let cases = [
        (
            file("Zero target", &block(0, 300)),
            LimitError::InvalidTarget,
        ),
        (
            file("Zero ramp start", &ramp_block(0, 100, 300)),
            LimitError::InvalidStartTarget,
        ),
        (
            file("Big ramp end", &ramp_block(100, 301, 300)),
            LimitError::InvalidEndTarget,
        ),
        (
            file("Long ramp", &ramp_block(100, 50, 21601)),
            LimitError::InvalidDuration,
        ),
        (
            file("Big target", &block(301, 300)),
            LimitError::InvalidTarget,
        ),
        (
            file("Zero block", &block(100, 0)),
            LimitError::InvalidDuration,
        ),
        (
            file("Long block", &block(100, 21601)),
            LimitError::InvalidDuration,
        ),
        (
            file(
                "Long workout",
                &format!("{},{}", block(100, 21600), block(100, 1)),
            ),
            LimitError::WorkoutTooLong,
        ),
        (file("   ", ""), LimitError::NameEmpty),
    ];
    for (text, expected) in cases {
        assert!(
            matches!(
                Workout::from_json(&text),
                Err(WorkoutError::Invalid(ref error)) if *error == expected
            ),
            "{text} was not refused with {expected:?}"
        );
    }
}

#[test]
fn a_duplicate_is_inserted_right_after_the_original() {
    let mut workout = workout("Copies");
    workout.add_block(steady(50, 300)).expect("fits");
    workout.add_block(steady(90, 60)).expect("fits");
    workout.duplicate_block(0).expect("fits");
    assert_eq!(
        workout.blocks,
        vec![steady(50, 300), steady(50, 300), steady(90, 60)]
    );
}

#[test]
fn a_duplicate_past_six_hours_changes_nothing() {
    let mut workout = workout("Full");
    workout.add_block(steady(100, 21600)).expect("fits");
    assert_eq!(workout.duplicate_block(0), Err(LimitError::WorkoutTooLong));
    assert_eq!(workout.blocks, vec![steady(100, 21600)]);
}

#[test]
fn moving_a_block_swaps_it_with_its_neighbour_and_stops_at_the_ends() {
    let mut workout = workout("Order");
    workout.add_block(steady(50, 60)).expect("fits");
    workout.add_block(steady(70, 60)).expect("fits");
    workout.add_block(steady(90, 60)).expect("fits");
    workout.move_block_down(0);
    assert_eq!(
        workout.blocks,
        vec![steady(70, 60), steady(50, 60), steady(90, 60)]
    );
    workout.move_block_up(2);
    assert_eq!(
        workout.blocks,
        vec![steady(70, 60), steady(90, 60), steady(50, 60)]
    );
    workout.move_block_up(0);
    workout.move_block_down(2);
    assert_eq!(
        workout.blocks,
        vec![steady(70, 60), steady(90, 60), steady(50, 60)]
    );
}

#[test]
fn deleting_a_block_removes_only_that_block() {
    let mut workout = workout("Delete");
    workout.add_block(steady(50, 60)).expect("fits");
    workout.add_block(steady(70, 60)).expect("fits");
    workout.delete_block(0);
    assert_eq!(workout.blocks, vec![steady(70, 60)]);
}

#[test]
fn a_target_change_keeps_the_duration_and_the_other_blocks() {
    let mut workout = workout("Edit");
    workout.add_block(steady(50, 60)).expect("fits");
    workout.add_block(steady(70, 90)).expect("fits");
    workout.set_steady_target(0, 120).expect("a valid target");
    assert_eq!(workout.blocks, vec![steady(120, 60), steady(70, 90)]);
    assert_eq!(
        workout.set_steady_target(0, 301),
        Err(LimitError::InvalidTarget)
    );
    assert_eq!(workout.blocks, vec![steady(120, 60), steady(70, 90)]);
}

#[test]
fn a_duration_change_past_six_hours_changes_nothing() {
    let mut workout = workout("Edit");
    workout.add_block(steady(50, 10800)).expect("fits");
    workout.add_block(steady(70, 10800)).expect("fits");
    assert_eq!(
        workout.set_duration(0, 10801),
        Err(LimitError::WorkoutTooLong)
    );
    assert_eq!(workout.blocks, vec![steady(50, 10800), steady(70, 10800)]);
    workout.set_duration(0, 10800).expect("the same total fits");
    workout.set_duration(0, 1).expect("a shorter block fits");
    assert_eq!(workout.total_secs(), 10801);
}

#[test]
fn an_add_past_six_hours_is_refused_and_the_workout_is_unchanged() {
    let mut workout = workout("Full");
    workout.add_block(steady(100, 21600)).expect("fits");
    assert_eq!(
        workout.add_block(steady(100, 300)),
        Err(LimitError::WorkoutTooLong)
    );
    assert_eq!(workout.blocks.len(), 1);
}

#[test]
fn workouts_sort_by_name_ignoring_case_and_then_by_id() {
    let named = |id: u128, name: &str| Workout::with_id(Uuid::from_u128(id), name).expect("a name");
    let mut workouts = vec![
        named(3, "beta"),
        named(2, "Alpha"),
        named(1, "alpha"),
        named(4, "Gamma"),
    ];
    sort_workouts(&mut workouts);
    let order: Vec<(String, u128)> = workouts
        .iter()
        .map(|w| (w.name.clone(), w.id.as_u128()))
        .collect();
    assert_eq!(
        order,
        vec![
            ("alpha".to_owned(), 1),
            ("Alpha".to_owned(), 2),
            ("beta".to_owned(), 3),
            ("Gamma".to_owned(), 4),
        ]
    );
}

#[test]
fn a_ramp_target_is_one_to_three_hundred_percent_at_each_end() {
    assert_eq!(
        Block::ramp(0, 100, 300),
        Err(LimitError::InvalidStartTarget)
    );
    assert!(Block::ramp(1, 100, 300).is_ok());
    assert!(Block::ramp(300, 100, 300).is_ok());
    assert_eq!(
        Block::ramp(301, 100, 300),
        Err(LimitError::InvalidStartTarget)
    );
    assert_eq!(Block::ramp(100, 0, 300), Err(LimitError::InvalidEndTarget));
    assert!(Block::ramp(100, 1, 300).is_ok());
    assert!(Block::ramp(100, 300, 300).is_ok());
    assert_eq!(
        Block::ramp(100, 301, 300),
        Err(LimitError::InvalidEndTarget)
    );
}

#[test]
fn a_ramp_that_rises_falls_or_stays_flat_is_valid() {
    assert_eq!(ramp(50, 100, 600).ramp_targets(), Some((50, 100)));
    assert_eq!(ramp(100, 50, 600).ramp_targets(), Some((100, 50)));
    assert_eq!(ramp(80, 80, 600).ramp_targets(), Some((80, 80)));
}

#[test]
fn a_ramp_duration_has_the_block_limits() {
    assert_eq!(Block::ramp(50, 100, 0), Err(LimitError::InvalidDuration));
    assert!(Block::ramp(50, 100, 1).is_ok());
    assert!(Block::ramp(50, 100, 21600).is_ok());
    assert_eq!(
        Block::ramp(50, 100, 21601),
        Err(LimitError::InvalidDuration)
    );
}

#[test]
fn the_kind_accessors_answer_only_for_their_own_kind() {
    assert_eq!(steady(70, 300).steady_target(), Some(70));
    assert_eq!(steady(70, 300).ramp_targets(), None);
    assert_eq!(ramp(50, 100, 600).steady_target(), None);
    assert_eq!(ramp(50, 100, 600).ramp_targets(), Some((50, 100)));
    assert_eq!(ramp(50, 100, 600).duration_secs(), 600);
}

#[test]
fn a_ramp_counts_toward_the_six_hour_limit() {
    let mut workout = workout("Long");
    workout
        .add_block(steady(100, 10800))
        .expect("three hours fit");
    workout
        .add_block(ramp(50, 100, 10800))
        .expect("six hours fit exactly");
    assert_eq!(
        workout.add_block(ramp(50, 100, 1)),
        Err(LimitError::WorkoutTooLong)
    );
    assert_eq!(workout.total_secs(), 21600);
    assert_eq!(workout.blocks.len(), 2);
}

#[test]
fn the_total_time_counts_ramp_blocks() {
    let mut workout = workout("Warm up");
    workout.add_block(ramp(50, 100, 600)).expect("fits");
    workout.add_block(steady(100, 300)).expect("fits");
    workout.add_block(ramp(100, 50, 300)).expect("fits");
    assert_eq!(workout.total_secs(), 1200);
}

#[test]
fn the_json_tags_a_ramp_with_its_kind_and_its_three_fields() {
    let mut workout = workout("Warm up");
    workout.add_block(ramp(50, 100, 600)).expect("fits");
    let value: serde_json::Value =
        serde_json::from_str(&workout.to_json()).expect("the JSON parses");
    assert_eq!(
        value["blocks"][0],
        serde_json::json!({"kind": "ramp", "start_percent": 50, "end_percent": 100, "duration_secs": 600})
    );
}

#[test]
fn a_workout_with_steady_and_ramp_blocks_survives_a_json_round_trip() {
    let mut workout = workout("Mixed");
    workout.add_block(ramp(50, 100, 600)).expect("fits");
    workout.add_block(steady(88, 600)).expect("fits");
    workout.add_block(ramp(100, 50, 300)).expect("fits");
    let loaded = Workout::from_json(&workout.to_json()).expect("the written JSON is valid");
    assert_eq!(loaded, workout);
}

#[test]
fn a_file_from_before_ramps_existed_still_loads() {
    let text = format!(
        r#"{{"version": 1, "id": "{ID}", "name": "Before", "description": "", "blocks": [{{"kind": "steady", "target_percent": 88, "duration_secs": 600}}]}}"#
    );
    let workout = Workout::from_json(&text).expect("the file loads");
    assert_eq!(workout.blocks, vec![steady(88, 600)]);
}

#[test]
fn set_start_and_set_end_change_only_their_end_and_refuse_out_of_limit_targets() {
    let mut workout = workout("Edit");
    workout.add_block(ramp(50, 100, 600)).expect("fits");
    workout.set_start(0, 80).expect("a valid start");
    assert_eq!(workout.blocks, vec![ramp(80, 100, 600)]);
    workout.set_end(0, 120).expect("a valid end");
    assert_eq!(workout.blocks, vec![ramp(80, 120, 600)]);
    assert_eq!(workout.set_start(0, 0), Err(LimitError::InvalidStartTarget));
    assert_eq!(workout.set_end(0, 301), Err(LimitError::InvalidEndTarget));
    assert_eq!(
        workout.blocks,
        vec![ramp(80, 120, 600)],
        "the refused edits changed nothing"
    );
}

#[test]
fn set_start_and_set_end_leave_a_steady_block_alone() {
    let mut workout = workout("Edit");
    workout.add_block(steady(70, 300)).expect("fits");
    workout.set_start(0, 90).expect("nothing to refuse");
    workout.set_end(0, 90).expect("nothing to refuse");
    assert_eq!(workout.blocks, vec![steady(70, 300)]);
}

#[test]
fn a_ramp_duration_change_past_six_hours_changes_nothing() {
    let mut workout = workout("Edit");
    workout.add_block(ramp(50, 100, 10800)).expect("fits");
    workout.add_block(steady(70, 10800)).expect("fits");
    assert_eq!(
        workout.set_duration(0, 10801),
        Err(LimitError::WorkoutTooLong)
    );
    assert_eq!(
        workout.blocks,
        vec![ramp(50, 100, 10800), steady(70, 10800)]
    );
    workout.set_duration(0, 600).expect("a shorter ramp fits");
    assert_eq!(workout.blocks, vec![ramp(50, 100, 600), steady(70, 10800)]);
    assert_eq!(workout.total_secs(), 11400);
}

#[test]
fn duplicate_move_and_delete_work_for_a_mix_of_steady_and_ramp_blocks() {
    let mut workout = workout("Mixed");
    workout.add_block(steady(90, 60)).expect("fits");
    workout.add_block(ramp(50, 100, 120)).expect("fits");
    workout.add_block(steady(70, 60)).expect("fits");
    workout.duplicate_block(1).expect("fits");
    assert_eq!(
        workout.blocks,
        vec![
            steady(90, 60),
            ramp(50, 100, 120),
            ramp(50, 100, 120),
            steady(70, 60)
        ]
    );
    workout.move_block_down(0);
    assert_eq!(
        workout.blocks,
        vec![
            ramp(50, 100, 120),
            steady(90, 60),
            ramp(50, 100, 120),
            steady(70, 60)
        ]
    );
    workout.move_block_up(2);
    assert_eq!(
        workout.blocks,
        vec![
            ramp(50, 100, 120),
            ramp(50, 100, 120),
            steady(90, 60),
            steady(70, 60)
        ]
    );
    workout.delete_block(1);
    assert_eq!(
        workout.blocks,
        vec![ramp(50, 100, 120), steady(90, 60), steady(70, 60)]
    );
    assert_eq!(workout.total_secs(), 240);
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

#[test]
fn a_repetition_count_is_one_to_ninety_nine() {
    assert_eq!(parse_repetitions("0"), Err(LimitError::InvalidRepetitions));
    assert_eq!(parse_repetitions("1"), Ok(1));
    assert_eq!(parse_repetitions(" 99 "), Ok(99));
    assert_eq!(
        parse_repetitions("100"),
        Err(LimitError::InvalidRepetitions)
    );
    assert_eq!(
        parse_repetitions("1.5"),
        Err(LimitError::InvalidRepetitions)
    );
    assert_eq!(parse_repetitions(""), Err(LimitError::InvalidRepetitions));
    assert_eq!(
        parse_repetitions("99999999999999999999999999"),
        Err(LimitError::InvalidRepetitions)
    );
}

#[test]
fn a_work_duration_is_one_second_to_six_hours() {
    assert_eq!(
        parse_work_duration("0:00"),
        Err(LimitError::InvalidWorkDuration)
    );
    assert_eq!(parse_work_duration("0:01"), Ok(1));
    assert_eq!(parse_work_duration("360:00"), Ok(21600));
    assert_eq!(
        parse_work_duration("360:01"),
        Err(LimitError::InvalidWorkDuration)
    );
    assert_eq!(
        parse_work_duration("3:x0"),
        Err(LimitError::InvalidWorkDuration)
    );
}

#[test]
fn a_rest_duration_is_zero_seconds_to_six_hours() {
    assert_eq!(parse_rest_duration("0:00"), Ok(0));
    assert_eq!(parse_rest_duration("0:01"), Ok(1));
    assert_eq!(parse_rest_duration("360:00"), Ok(21600));
    assert_eq!(
        parse_rest_duration("360:01"),
        Err(LimitError::InvalidRestDuration)
    );
    assert_eq!(
        parse_rest_duration(""),
        Err(LimitError::InvalidRestDuration)
    );
}

#[test]
fn an_intervals_work_and_rest_target_are_one_to_three_hundred_percent() {
    assert_eq!(
        Block::intervals(4, 0, 180, 50, 180),
        Err(LimitError::InvalidWorkTarget)
    );
    assert_eq!(
        Block::intervals(4, 301, 180, 50, 180),
        Err(LimitError::InvalidWorkTarget)
    );
    assert_eq!(
        Block::intervals(4, 100, 180, 0, 180),
        Err(LimitError::InvalidRestTarget)
    );
    assert_eq!(
        Block::intervals(4, 100, 180, 301, 180),
        Err(LimitError::InvalidRestTarget)
    );
    assert_eq!(
        Block::intervals(4, 100, 180, 0, 0),
        Err(LimitError::InvalidRestTarget),
        "a rest of 0 s still needs a valid rest target"
    );
    assert!(Block::intervals(4, 1, 180, 300, 180).is_ok());
    assert!(Block::intervals(4, 300, 180, 1, 0).is_ok());
}

#[test]
fn an_intervals_block_has_one_to_ninety_nine_repetitions() {
    assert_eq!(
        Block::intervals(0, 100, 180, 50, 180),
        Err(LimitError::InvalidRepetitions)
    );
    assert!(Block::intervals(1, 100, 180, 50, 180).is_ok());
    assert!(Block::intervals(99, 100, 60, 50, 60).is_ok());
    assert_eq!(
        Block::intervals(100, 100, 60, 50, 60),
        Err(LimitError::InvalidRepetitions)
    );
}

#[test]
fn an_intervals_work_part_lasts_one_second_to_six_hours() {
    assert_eq!(
        Block::intervals(1, 100, 0, 50, 0),
        Err(LimitError::InvalidWorkDuration)
    );
    assert!(Block::intervals(1, 100, 1, 50, 0).is_ok());
    assert!(Block::intervals(1, 100, 21600, 50, 0).is_ok());
    assert_eq!(
        Block::intervals(1, 100, 21601, 50, 0),
        Err(LimitError::InvalidWorkDuration)
    );
}

#[test]
fn an_intervals_rest_part_lasts_zero_seconds_to_six_hours() {
    assert!(Block::intervals(4, 100, 180, 50, 0).is_ok());
    assert!(Block::intervals(1, 100, 1, 50, 21599).is_ok());
    assert_eq!(
        Block::intervals(1, 100, 1, 50, 21600),
        Err(LimitError::BlockTooLong),
        "one second of work and six hours of rest is past the block limit"
    );
    assert_eq!(
        Block::intervals(1, 100, 1, 50, 21601),
        Err(LimitError::InvalidRestDuration)
    );
}

#[test]
fn the_block_lasts_repetitions_times_work_plus_rest_including_the_last_rest() {
    assert_eq!(intervals(4, 100, 180, 50, 180).duration_secs(), 1440);
    assert_eq!(intervals(3, 100, 60, 50, 30).duration_secs(), 270);
    assert_eq!(intervals(99, 100, 60, 50, 60).duration_secs(), 11880);
}

#[test]
fn zero_second_rests_make_the_block_the_repetitions_times_the_work() {
    assert_eq!(intervals(6, 100, 30, 50, 0).duration_secs(), 180);
}

#[test]
fn the_block_length_is_at_most_six_hours() {
    assert_eq!(intervals(1, 100, 21600, 50, 0).duration_secs(), 21600);
    assert!(Block::intervals(2, 100, 10800, 50, 0).is_ok());
    assert_eq!(
        Block::intervals(1, 100, 21599, 50, 2),
        Err(LimitError::BlockTooLong)
    );
    assert_eq!(
        Block::intervals(3, 100, 7200, 50, 1),
        Err(LimitError::BlockTooLong)
    );
    assert_eq!(
        Block::intervals(99, 300, 21600, 300, 21600),
        Err(LimitError::BlockTooLong)
    );
}

#[test]
fn the_largest_intervals_inputs_neither_overflow_nor_panic() {
    assert_eq!(
        Block::intervals(u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX),
        Err(LimitError::InvalidRepetitions)
    );
    assert_eq!(
        Block::intervals(99, u32::MAX, u32::MAX, u32::MAX, u32::MAX),
        Err(LimitError::InvalidWorkTarget)
    );
    let hand_built = Block::Intervals {
        repetitions: u32::MAX,
        work_percent: u32::MAX,
        work_secs: u32::MAX,
        rest_percent: u32::MAX,
        rest_secs: u32::MAX,
    };
    assert_eq!(hand_built.duration_secs(), u32::MAX);
    let workout = Workout {
        blocks: vec![hand_built],
        ..workout("Hand built")
    };
    assert_eq!(workout.total_secs(), u64::from(u32::MAX));
    assert_eq!(workout.validate(), Err(LimitError::InvalidRepetitions));
}

#[test]
fn the_json_tags_an_intervals_block_with_its_kind_and_its_five_fields() {
    let mut workout = workout("Intervals");
    workout
        .add_block(intervals(4, 100, 180, 50, 180))
        .expect("fits");
    let value: serde_json::Value =
        serde_json::from_str(&workout.to_json()).expect("the JSON parses");
    assert_eq!(
        value["blocks"][0],
        serde_json::json!({
            "kind": "intervals",
            "repetitions": 4,
            "work_percent": 100,
            "work_secs": 180,
            "rest_percent": 50,
            "rest_secs": 180
        })
    );
}

#[test]
fn a_workout_with_intervals_survives_a_json_round_trip_beside_other_kinds() {
    let mut workout = workout("Mixed");
    workout.add_block(steady(88, 600)).expect("fits");
    workout
        .add_block(intervals(4, 100, 180, 50, 0))
        .expect("fits");
    workout.add_block(ramp(100, 50, 300)).expect("fits");
    let loaded = Workout::from_json(&workout.to_json()).expect("the written JSON is valid");
    assert_eq!(loaded, workout);
}

#[test]
fn intervals_out_of_limits_in_a_file_make_it_unreadable() {
    let file = |block: &str| {
        format!(
            r#"{{"version": 1, "id": "{ID}", "name": "Bad", "description": "", "blocks": [{block}]}}"#
        )
    };
    let cases = [
        (
            file(
                r#"{"kind": "intervals", "repetitions": 0, "work_percent": 100, "work_secs": 180, "rest_percent": 50, "rest_secs": 180}"#,
            ),
            LimitError::InvalidRepetitions,
        ),
        (
            file(
                r#"{"kind": "intervals", "repetitions": 4, "work_percent": 0, "work_secs": 180, "rest_percent": 50, "rest_secs": 180}"#,
            ),
            LimitError::InvalidWorkTarget,
        ),
        (
            file(
                r#"{"kind": "intervals", "repetitions": 4, "work_percent": 100, "work_secs": 180, "rest_percent": 301, "rest_secs": 180}"#,
            ),
            LimitError::InvalidRestTarget,
        ),
        (
            file(
                r#"{"kind": "intervals", "repetitions": 4, "work_percent": 100, "work_secs": 0, "rest_percent": 50, "rest_secs": 180}"#,
            ),
            LimitError::InvalidWorkDuration,
        ),
        (
            file(
                r#"{"kind": "intervals", "repetitions": 4, "work_percent": 100, "work_secs": 180, "rest_percent": 50, "rest_secs": 21601}"#,
            ),
            LimitError::InvalidRestDuration,
        ),
        (
            file(
                r#"{"kind": "intervals", "repetitions": 99, "work_percent": 300, "work_secs": 21600, "rest_percent": 300, "rest_secs": 21600}"#,
            ),
            LimitError::BlockTooLong,
        ),
    ];
    for (text, cause) in cases {
        assert!(
            matches!(Workout::from_json(&text), Err(WorkoutError::Invalid(found)) if found == cause),
            "{text}"
        );
    }
}

#[test]
fn each_intervals_setter_changes_only_its_field() {
    let mut workout = workout("Intervals");
    workout
        .add_block(intervals(4, 100, 180, 50, 180))
        .expect("fits");
    workout.set_repetitions(0, 5).expect("fits");
    assert_eq!(workout.blocks[0], intervals(5, 100, 180, 50, 180));
    workout.set_work_target(0, 120).expect("fits");
    assert_eq!(workout.blocks[0], intervals(5, 120, 180, 50, 180));
    workout.set_work_duration(0, 60).expect("fits");
    assert_eq!(workout.blocks[0], intervals(5, 120, 60, 50, 180));
    workout.set_rest_target(0, 40).expect("fits");
    assert_eq!(workout.blocks[0], intervals(5, 120, 60, 40, 180));
    workout
        .set_rest_duration(0, 0)
        .expect("a zero rest is accepted");
    assert_eq!(workout.blocks[0], intervals(5, 120, 60, 40, 0));
    assert_eq!(workout.total_secs(), 300);
}

#[test]
fn a_refused_intervals_edit_changes_nothing() {
    let mut workout = workout("Intervals");
    workout
        .add_block(intervals(4, 100, 180, 50, 180))
        .expect("fits");
    let before = workout.blocks.clone();
    assert_eq!(
        workout.set_repetitions(0, 100),
        Err(LimitError::InvalidRepetitions)
    );
    assert_eq!(
        workout.set_work_target(0, 0),
        Err(LimitError::InvalidWorkTarget)
    );
    assert_eq!(
        workout.set_rest_target(0, 301),
        Err(LimitError::InvalidRestTarget)
    );
    assert_eq!(
        workout.set_work_duration(0, 0),
        Err(LimitError::InvalidWorkDuration)
    );
    assert_eq!(
        workout.set_rest_duration(0, 21601),
        Err(LimitError::InvalidRestDuration)
    );
    assert_eq!(
        workout.set_repetitions(0, 99),
        Err(LimitError::BlockTooLong),
        "99 repetitions of six minutes is past the block limit"
    );
    assert_eq!(
        workout.set_work_duration(0, 21600),
        Err(LimitError::BlockTooLong)
    );
    assert_eq!(workout.blocks, before);
}

#[test]
fn an_intervals_edit_that_takes_the_workout_past_six_hours_changes_nothing() {
    let mut workout = workout("Long");
    workout.add_block(steady(100, 19800)).expect("fits");
    workout
        .add_block(intervals(4, 100, 180, 50, 180))
        .expect("fits");
    assert_eq!(workout.total_secs(), 21240);
    assert_eq!(
        workout.set_repetitions(1, 6),
        Err(LimitError::WorkoutTooLong)
    );
    assert_eq!(workout.blocks[1], intervals(4, 100, 180, 50, 180));
    assert!(workout.set_repetitions(1, 5).is_ok());
    assert_eq!(workout.total_secs(), 21600);
}

#[test]
fn an_intervals_block_that_takes_the_workout_past_six_hours_is_refused() {
    let mut workout = workout("Long");
    workout.add_block(steady(100, 19800)).expect("fits");
    workout
        .add_block(intervals(4, 100, 180, 50, 180))
        .expect("fits");
    assert_eq!(
        workout.add_block(intervals(4, 100, 180, 50, 180)),
        Err(LimitError::WorkoutTooLong)
    );
    assert_eq!(workout.duplicate_block(1), Err(LimitError::WorkoutTooLong));
    assert_eq!(workout.blocks.len(), 2);
}

#[test]
fn set_duration_leaves_an_intervals_block_alone_and_is_not_a_workout_check() {
    let mut workout = workout("Long");
    workout.add_block(steady(100, 19800)).expect("fits");
    workout
        .add_block(intervals(4, 100, 180, 50, 180))
        .expect("fits");
    assert_eq!(workout.set_duration(1, 21600), Ok(()));
    assert_eq!(workout.set_duration(1, 600), Ok(()));
    assert_eq!(workout.blocks[1], intervals(4, 100, 180, 50, 180));
    assert_eq!(workout.set_duration(1, 0), Err(LimitError::InvalidDuration));
}

#[test]
fn duplicate_move_and_delete_work_for_a_mix_of_all_three_kinds() {
    let mut workout = workout("Mixed");
    workout.add_block(steady(90, 60)).expect("fits");
    workout
        .add_block(intervals(2, 100, 30, 50, 0))
        .expect("fits");
    workout.add_block(ramp(50, 100, 120)).expect("fits");
    workout.duplicate_block(1).expect("fits");
    assert_eq!(
        workout.blocks,
        vec![
            steady(90, 60),
            intervals(2, 100, 30, 50, 0),
            intervals(2, 100, 30, 50, 0),
            ramp(50, 100, 120)
        ]
    );
    workout.move_block_down(0);
    assert_eq!(
        workout.blocks,
        vec![
            intervals(2, 100, 30, 50, 0),
            steady(90, 60),
            intervals(2, 100, 30, 50, 0),
            ramp(50, 100, 120)
        ]
    );
    workout.move_block_up(3);
    assert_eq!(
        workout.blocks,
        vec![
            intervals(2, 100, 30, 50, 0),
            steady(90, 60),
            ramp(50, 100, 120),
            intervals(2, 100, 30, 50, 0)
        ]
    );
    workout.delete_block(0);
    assert_eq!(
        workout.blocks,
        vec![
            steady(90, 60),
            ramp(50, 100, 120),
            intervals(2, 100, 30, 50, 0)
        ]
    );
    assert_eq!(workout.total_secs(), 240);
}

#[test]
fn the_json_tags_a_free_ride_with_its_kind_and_its_duration() {
    let mut workout = workout("Ride");
    workout.add_block(free_ride(600)).expect("fits");
    let value: serde_json::Value =
        serde_json::from_str(&workout.to_json()).expect("the JSON parses");
    assert_eq!(
        value["blocks"][0],
        serde_json::json!({"kind": "free_ride", "duration_secs": 600})
    );
}

#[test]
fn a_workout_with_free_ride_blocks_survives_a_json_round_trip_beside_other_kinds() {
    let mut workout = workout("Mixed");
    workout.add_block(free_ride(600)).expect("fits");
    workout.add_block(steady(88, 600)).expect("fits");
    workout
        .add_block(intervals(2, 100, 30, 50, 0))
        .expect("fits");
    workout.add_block(ramp(100, 50, 300)).expect("fits");
    workout.add_block(free_ride(1)).expect("fits");
    let loaded = Workout::from_json(&workout.to_json()).expect("the written JSON is valid");
    assert_eq!(loaded, workout);
}

#[test]
fn a_file_of_steady_ramp_and_intervals_blocks_still_loads_without_free_rides() {
    let text = format!(
        r#"{{"version": 1, "id": "{ID}", "name": "Older", "description": "", "blocks": [{{"kind": "steady", "target_percent": 88, "duration_secs": 600}}, {{"kind": "ramp", "start_percent": 50, "end_percent": 100, "duration_secs": 600}}, {{"kind": "intervals", "repetitions": 4, "work_percent": 100, "work_secs": 180, "rest_percent": 50, "rest_secs": 180}}]}}"#
    );
    let workout = Workout::from_json(&text).expect("the file loads");
    assert_eq!(
        workout.blocks,
        vec![
            steady(88, 600),
            ramp(50, 100, 600),
            intervals(4, 100, 180, 50, 180)
        ]
    );
}

#[test]
fn free_rides_out_of_limits_in_a_file_make_it_unreadable() {
    let file = |blocks: &str| {
        format!(
            r#"{{"version": 1, "id": "{ID}", "name": "Ride", "description": "", "blocks": [{blocks}]}}"#
        )
    };
    let free = |secs: u32| format!(r#"{{"kind": "free_ride", "duration_secs": {secs}}}"#);
    assert!(matches!(
        Workout::from_json(&file(&free(0))),
        Err(WorkoutError::Invalid(LimitError::InvalidDuration))
    ));
    assert!(matches!(
        Workout::from_json(&file(&free(21601))),
        Err(WorkoutError::Invalid(LimitError::InvalidDuration))
    ));
    assert!(matches!(
        Workout::from_json(&file(&format!("{}, {}", free(21600), free(1)))),
        Err(WorkoutError::Invalid(LimitError::WorkoutTooLong))
    ));
    assert!(Workout::from_json(&file(&free(21600))).is_ok());
}

#[test]
fn the_target_setters_leave_a_free_ride_block_alone() {
    let mut workout = workout("Ride");
    workout.add_block(free_ride(600)).expect("fits");
    assert_eq!(workout.set_steady_target(0, 80), Ok(()));
    assert_eq!(workout.set_start(0, 80), Ok(()));
    assert_eq!(workout.set_end(0, 120), Ok(()));
    assert_eq!(workout.set_repetitions(0, 3), Ok(()));
    assert_eq!(workout.set_work_target(0, 90), Ok(()));
    assert_eq!(workout.set_work_duration(0, 60), Ok(()));
    assert_eq!(workout.set_rest_target(0, 50), Ok(()));
    assert_eq!(workout.set_rest_duration(0, 30), Ok(()));
    assert_eq!(workout.blocks, vec![free_ride(600)]);
}

#[test]
fn duplicate_move_and_delete_work_for_a_mix_of_all_four_kinds() {
    let mut workout = workout("Mixed");
    workout.add_block(steady(90, 60)).expect("fits");
    workout.add_block(free_ride(120)).expect("fits");
    workout
        .add_block(intervals(2, 100, 30, 50, 0))
        .expect("fits");
    workout.add_block(ramp(50, 100, 120)).expect("fits");
    workout.duplicate_block(1).expect("fits");
    assert_eq!(
        workout.blocks,
        vec![
            steady(90, 60),
            free_ride(120),
            free_ride(120),
            intervals(2, 100, 30, 50, 0),
            ramp(50, 100, 120)
        ]
    );
    workout.move_block_down(0);
    assert_eq!(
        workout.blocks,
        vec![
            free_ride(120),
            steady(90, 60),
            free_ride(120),
            intervals(2, 100, 30, 50, 0),
            ramp(50, 100, 120)
        ]
    );
    workout.move_block_up(2);
    assert_eq!(
        workout.blocks,
        vec![
            free_ride(120),
            free_ride(120),
            steady(90, 60),
            intervals(2, 100, 30, 50, 0),
            ramp(50, 100, 120)
        ]
    );
    workout.delete_block(1);
    assert_eq!(
        workout.blocks,
        vec![
            free_ride(120),
            steady(90, 60),
            intervals(2, 100, 30, 50, 0),
            ramp(50, 100, 120)
        ]
    );
    assert_eq!(workout.total_secs(), 360);
}

#[test]
fn a_free_ride_duration_has_the_block_limits() {
    assert_eq!(Block::free_ride(0), Err(LimitError::InvalidDuration));
    assert!(Block::free_ride(1).is_ok());
    assert!(Block::free_ride(21600).is_ok());
    assert_eq!(Block::free_ride(21601), Err(LimitError::InvalidDuration));
}

#[test]
fn a_free_ride_has_no_target_and_only_a_duration() {
    assert_eq!(free_ride(600).steady_target(), None);
    assert_eq!(free_ride(600).ramp_targets(), None);
    assert_eq!(free_ride(600).duration_secs(), 600);
}

#[test]
fn a_free_ride_counts_toward_the_six_hour_limit() {
    let mut workout = workout("Long");
    workout
        .add_block(steady(100, 10800))
        .expect("three hours fit");
    workout
        .add_block(free_ride(10800))
        .expect("six hours fit exactly");
    assert_eq!(
        workout.add_block(free_ride(1)),
        Err(LimitError::WorkoutTooLong)
    );
    assert_eq!(workout.total_secs(), 21600);
    assert_eq!(workout.blocks.len(), 2);
}

#[test]
fn the_total_time_counts_free_ride_blocks() {
    let mut workout = workout("Ride");
    workout.add_block(free_ride(600)).expect("fits");
    workout.add_block(steady(100, 300)).expect("fits");
    workout.add_block(free_ride(120)).expect("fits");
    assert_eq!(workout.total_secs(), 1020);
}

#[test]
fn set_duration_resizes_a_free_ride_block_and_refuses_a_total_past_six_hours() {
    let mut workout = workout("Ride");
    workout.add_block(steady(100, 19800)).expect("fits");
    workout.add_block(free_ride(600)).expect("fits");
    assert_eq!(workout.set_duration(1, 1800), Ok(()));
    assert_eq!(workout.blocks, vec![steady(100, 19800), free_ride(1800)]);
    assert_eq!(
        workout.set_duration(1, 1801),
        Err(LimitError::WorkoutTooLong)
    );
    assert_eq!(workout.set_duration(1, 0), Err(LimitError::InvalidDuration));
    assert_eq!(
        workout.blocks,
        vec![steady(100, 19800), free_ride(1800)],
        "the refused edits changed nothing"
    );
}

#[test]
fn a_cool_down_survives_a_json_round_trip_with_its_purpose() {
    let mut workout = workout("Ride");
    workout.add_block(steady(88, 600)).expect("fits");
    workout.add_block(cool_down(45, 300)).expect("fits");
    let text = workout.to_json();
    let value: serde_json::Value = serde_json::from_str(&text).expect("the JSON parses");
    assert_eq!(value["blocks"][1]["purpose"], "cool_down");
    let loaded = Workout::from_json(&text).expect("the written JSON is valid");
    assert_eq!(loaded, workout);
    assert_eq!(loaded.blocks[1].purpose(), Some(Purpose::CoolDown));
}

#[test]
fn a_version_one_file_without_purposes_loads_and_saves_as_the_current_version() {
    let text = r#"{
  "version": 1,
  "id": "00000000-0000-4000-8000-000000000001",
  "name": "Before purposes",
  "description": "",
  "blocks": [
    {
      "kind": "steady",
      "target_percent": 88,
      "duration_secs": 600
    },
    {
      "kind": "ramp",
      "start_percent": 50,
      "end_percent": 100,
      "duration_secs": 300
    }
  ]
}
"#;
    let workout = Workout::from_json(text).expect("the file loads");
    assert_eq!(workout.blocks, vec![steady(88, 600), ramp(50, 100, 300)]);
    assert_eq!(workout.blocks[0].purpose(), None);
    assert_eq!(workout.blocks[1].purpose(), None);
    let saved: serde_json::Value =
        serde_json::from_str(&workout.to_json()).expect("the saved JSON parses");
    assert_eq!(saved["version"], 2);
}

#[test]
fn a_cool_down_keeps_its_purpose_through_a_duration_change_a_target_change_and_a_duplicate() {
    let mut workout = workout("Ride");
    workout.add_block(cool_down(45, 300)).expect("fits");
    workout.set_duration(0, 600).expect("fits");
    assert_eq!(workout.blocks, vec![cool_down(45, 600)]);
    workout
        .set_steady_target(0, 50)
        .expect("a target of 50 is valid");
    assert_eq!(workout.blocks, vec![cool_down(50, 600)]);
    workout.duplicate_block(0).expect("fits");
    assert_eq!(workout.blocks, vec![cool_down(50, 600), cool_down(50, 600)]);
}

#[test]
fn a_labelled_ramp_keeps_its_purpose_through_a_duration_change() {
    let mut workout = workout("Ride");
    let warm_up = Block::labelled_ramp(Purpose::WarmUp, 40, 60, 600).expect("a valid ramp");
    workout.add_block(warm_up).expect("fits");
    workout.set_duration(0, 300).expect("fits");
    assert_eq!(workout.blocks[0].purpose(), Some(Purpose::WarmUp));
    assert_eq!(workout.blocks[0].duration_secs(), 300);
}

#[test]
fn a_cool_down_target_accepts_up_to_three_hundred_percent_and_refuses_more() {
    assert_eq!(
        Block::labelled_steady(Purpose::CoolDown, 301, 300),
        Err(LimitError::InvalidTarget)
    );
    let mut workout = workout("Ride");
    workout.add_block(cool_down(45, 300)).expect("fits");
    assert_eq!(workout.set_steady_target(0, 300), Ok(()));
    assert_eq!(workout.blocks, vec![cool_down(300, 300)]);
    assert_eq!(
        workout.set_steady_target(0, 301),
        Err(LimitError::InvalidTarget)
    );
    assert_eq!(
        workout.blocks,
        vec![cool_down(300, 300)],
        "the refused target changed nothing"
    );
}

#[test]
fn a_cool_down_is_only_there_when_it_is_added_and_goes_at_the_end() {
    let mut workout = workout("Ride");
    assert!(
        workout.blocks.is_empty(),
        "an empty workout has no cool-down"
    );
    workout.add_block(steady(88, 600)).expect("fits");
    assert!(workout.blocks.iter().all(|block| block.purpose().is_none()));
    workout.add_block(cool_down(45, 300)).expect("fits");
    assert_eq!(workout.blocks.last(), Some(&cool_down(45, 300)));
}

#[test]
fn each_purpose_has_the_label_the_rider_reads() {
    assert_eq!(Purpose::WarmUp.label(), "Warm-up");
    assert_eq!(Purpose::Active.label(), "Active");
    assert_eq!(Purpose::Recovery.label(), "Recovery");
    assert_eq!(Purpose::CoolDown.label(), "Cool-down");
}

#[test]
fn an_active_and_a_recovery_block_survive_a_json_round_trip_with_their_purposes() {
    let mut workout = workout("Ride");
    workout.add_block(steady(88, 600)).expect("fits");
    workout
        .add_block(labelled(Purpose::Active, 75, 300))
        .expect("fits");
    workout
        .add_block(labelled(Purpose::Recovery, 55, 180))
        .expect("fits");
    let text = workout.to_json();
    let value: serde_json::Value = serde_json::from_str(&text).expect("the JSON parses");
    assert_eq!(value["blocks"][1]["purpose"], "active");
    assert_eq!(value["blocks"][2]["purpose"], "recovery");
    let loaded = Workout::from_json(&text).expect("the written JSON is valid");
    assert_eq!(loaded, workout);
    assert_eq!(loaded.blocks[1].purpose(), Some(Purpose::Active));
    assert_eq!(loaded.blocks[2].purpose(), Some(Purpose::Recovery));
}

#[test]
fn an_active_and_a_recovery_block_keep_their_purpose_through_a_duration_change_a_target_change_and_a_duplicate()
 {
    for (purpose, percent, secs, name) in ACTIVE_AND_RECOVERY {
        let mut workout = workout("Ride");
        workout
            .add_block(labelled(purpose, percent, secs))
            .expect("fits");
        workout.set_duration(0, 600).expect("fits");
        assert_eq!(
            workout.blocks,
            vec![labelled(purpose, percent, 600)],
            "{name}: the duration change lost the purpose or the target"
        );
        workout
            .set_steady_target(0, 90)
            .expect("a target of 90 is valid");
        assert_eq!(
            workout.blocks,
            vec![labelled(purpose, 90, 600)],
            "{name}: the target change lost the purpose"
        );
        workout.duplicate_block(0).expect("fits");
        assert_eq!(
            workout.blocks,
            vec![labelled(purpose, 90, 600), labelled(purpose, 90, 600)],
            "{name}: the duplicate lost the purpose"
        );
    }
}

#[test]
fn an_active_and_a_recovery_target_accepts_up_to_three_hundred_percent_and_refuses_more() {
    for (purpose, percent, secs, name) in ACTIVE_AND_RECOVERY {
        assert_eq!(
            Block::labelled_steady(purpose, 301, secs),
            Err(LimitError::InvalidTarget),
            "{name}: a target of 301 percent was accepted"
        );
        let mut workout = workout("Ride");
        workout
            .add_block(labelled(purpose, percent, secs))
            .expect("fits");
        assert_eq!(
            workout.set_steady_target(0, 300),
            Ok(()),
            "{name}: a target of 300 percent was refused"
        );
        assert_eq!(workout.blocks, vec![labelled(purpose, 300, secs)]);
        assert_eq!(
            workout.set_steady_target(0, 301),
            Err(LimitError::InvalidTarget),
            "{name}: a target of 301 percent was accepted"
        );
        assert_eq!(
            workout.blocks,
            vec![labelled(purpose, 300, secs)],
            "{name}: the refused target changed nothing"
        );
    }
}

#[test]
fn a_steady_warm_up_at_45_percent_can_rise_to_75_percent_over_the_same_time() {
    let mut workout = workout("Ride");
    workout.add_block(warm_up(45, 300)).expect("fits");
    assert_eq!(workout.make_rising(0), Ok(()));
    assert_eq!(workout.blocks, vec![warm_up_ramp(45, 75, 300)]);
    assert_eq!(workout.total_secs(), 300, "the total length is unchanged");
}

#[test]
fn a_warm_up_near_the_top_of_the_range_rises_no_further_than_300_percent() {
    let mut workout = workout("Ride");
    workout.add_block(warm_up(280, 300)).expect("fits");
    assert_eq!(workout.make_rising(0), Ok(()));
    assert_eq!(workout.blocks, vec![warm_up_ramp(280, 300, 300)]);
}

#[test]
fn a_rising_warm_up_can_be_made_steady_at_its_start_target_over_the_same_time() {
    let mut workout = workout("Ride");
    workout.add_block(warm_up_ramp(50, 90, 420)).expect("fits");
    assert_eq!(workout.make_steady(0), Ok(()));
    assert_eq!(workout.blocks, vec![warm_up(50, 420)]);
}

#[test]
fn making_a_warm_up_rise_or_steady_leaves_every_other_block_and_a_missing_index_alone() {
    let mut workout = workout("Ride");
    workout.add_block(steady(88, 600)).expect("fits");
    workout.add_block(ramp(50, 100, 300)).expect("fits");
    workout.add_block(cool_down(45, 300)).expect("fits");
    workout.add_block(free_ride(120)).expect("fits");
    workout
        .add_block(Block::intervals(2, 120, 60, 50, 60).expect("a valid intervals block"))
        .expect("fits");
    let before = workout.blocks.clone();

    for index in [0, 1, 2, 3, 4, 9] {
        assert_eq!(workout.make_rising(index), Ok(()), "index {index}");
        assert_eq!(workout.make_steady(index), Ok(()), "index {index}");
    }
    assert_eq!(
        workout.blocks, before,
        "a block that is not a warm-up changed"
    );
}

#[test]
fn a_warm_up_already_in_the_wanted_shape_is_left_alone() {
    let mut workout = workout("Ride");
    workout.add_block(warm_up(45, 300)).expect("fits");
    workout.add_block(warm_up_ramp(50, 90, 300)).expect("fits");
    let before = workout.blocks.clone();

    assert_eq!(workout.make_steady(0), Ok(()));
    assert_eq!(workout.make_rising(1), Ok(()));
    assert_eq!(workout.blocks, before, "a warm-up in its own shape changed");
}

#[test]
fn a_rising_warm_up_survives_a_json_round_trip_as_a_ramp_with_its_purpose() {
    let mut workout = workout("Ride");
    workout.add_block(warm_up(45, 300)).expect("fits");
    workout.make_rising(0).expect("a warm-up can rise");
    let text = workout.to_json();
    let value: serde_json::Value = serde_json::from_str(&text).expect("the JSON parses");
    assert_eq!(value["blocks"][0]["kind"], "ramp");
    assert_eq!(value["blocks"][0]["purpose"], "warm_up");
    let loaded = Workout::from_json(&text).expect("the written JSON is valid");
    assert_eq!(loaded.blocks, vec![warm_up_ramp(45, 75, 300)]);
    assert_eq!(loaded.blocks[0].purpose(), Some(Purpose::WarmUp));
}

fn stepped(start: u32, end: u32, steps: u32, step_secs: u32) -> Block {
    Block::stepped_ramp(start, end, steps, step_secs).expect("a valid stepped ramp block")
}

#[test]
fn a_stepped_ramp_level_goes_in_even_stages_rounded_half_up() {
    assert_eq!(stepped_level(60, 90, 4, 0), 60);
    assert_eq!(stepped_level(60, 90, 4, 1), 70);
    assert_eq!(stepped_level(60, 90, 4, 2), 80);
    assert_eq!(stepped_level(60, 90, 4, 3), 90);
    assert_eq!(stepped_level(90, 60, 4, 0), 90);
    assert_eq!(stepped_level(90, 60, 4, 1), 80);
    assert_eq!(stepped_level(90, 60, 4, 2), 70);
    assert_eq!(stepped_level(90, 60, 4, 3), 60);
    assert_eq!(stepped_level(50, 100, 4, 1), 67);
    assert_eq!(stepped_level(50, 100, 4, 2), 83);
    assert_eq!(stepped_level(100, 50, 4, 1), 83);
    assert_eq!(stepped_level(100, 50, 4, 2), 67);
}

#[test]
fn a_stepped_ramp_has_two_to_ninety_nine_steps() {
    assert_eq!(
        Block::stepped_ramp(60, 90, 1, 60),
        Err(LimitError::InvalidSteps)
    );
    assert_eq!(
        Block::stepped_ramp(60, 90, 100, 60),
        Err(LimitError::InvalidSteps)
    );
    assert!(Block::stepped_ramp(60, 90, 2, 60).is_ok());
    assert!(Block::stepped_ramp(60, 90, 99, 60).is_ok());
    assert_eq!(parse_steps("1"), Err(LimitError::InvalidSteps));
    assert_eq!(parse_steps("100"), Err(LimitError::InvalidSteps));
    assert_eq!(parse_steps(" 2 "), Ok(2));
    assert_eq!(parse_steps("99"), Ok(99));
}

#[test]
fn a_stepped_ramp_step_lasts_one_second_to_six_hours_and_the_block_six_hours_at_most() {
    assert_eq!(
        Block::stepped_ramp(60, 90, 4, 0),
        Err(LimitError::InvalidDuration)
    );
    assert!(Block::stepped_ramp(60, 90, 4, 5400).is_ok());
    assert_eq!(
        Block::stepped_ramp(60, 90, 4, 5401),
        Err(LimitError::BlockTooLong)
    );
}

#[test]
fn a_stepped_ramp_checks_its_start_then_its_end_then_steps_then_step_duration() {
    assert_eq!(
        Block::stepped_ramp(0, 90, 4, 60),
        Err(LimitError::InvalidStartTarget)
    );
    assert_eq!(
        Block::stepped_ramp(60, 301, 4, 60),
        Err(LimitError::InvalidEndTarget)
    );
    assert_eq!(
        Block::stepped_ramp(0, 90, 1, 60),
        Err(LimitError::InvalidStartTarget)
    );
}

#[test]
fn a_stepped_ramp_lasts_its_steps_times_its_step_and_has_no_purpose() {
    let block = stepped(60, 90, 4, 60);
    assert_eq!(block.duration_secs(), 240);
    assert_eq!(block.purpose(), None);
}

#[test]
fn set_start_and_set_end_edit_a_stepped_ramp_and_refuse_out_of_limit_targets() {
    let mut workout = workout("Edit");
    workout.add_block(stepped(60, 90, 4, 60)).expect("fits");
    workout.set_start(0, 50).expect("a valid start");
    assert_eq!(workout.blocks, vec![stepped(50, 90, 4, 60)]);
    workout.set_end(0, 100).expect("a valid end");
    assert_eq!(workout.blocks, vec![stepped(50, 100, 4, 60)]);
    assert_eq!(workout.set_start(0, 0), Err(LimitError::InvalidStartTarget));
    assert_eq!(workout.set_end(0, 301), Err(LimitError::InvalidEndTarget));
    assert_eq!(
        workout.blocks,
        vec![stepped(50, 100, 4, 60)],
        "the refused edits changed nothing"
    );
}

#[test]
fn set_steps_changes_only_the_steps_and_refuses_a_count_out_of_limits_or_a_block_too_long() {
    let mut workout = workout("Edit");
    workout.add_block(stepped(60, 90, 4, 60)).expect("fits");
    workout.set_steps(0, 6).expect("a valid count");
    assert_eq!(workout.blocks, vec![stepped(60, 90, 6, 60)]);
    assert_eq!(workout.total_secs(), 360);
    assert_eq!(workout.set_steps(0, 1), Err(LimitError::InvalidSteps));
    assert_eq!(workout.set_steps(0, 100), Err(LimitError::InvalidSteps));
    assert_eq!(
        workout.blocks,
        vec![stepped(60, 90, 6, 60)],
        "the refused counts changed nothing"
    );

    let mut long = workout_with_steps_of_five_minutes();
    assert_eq!(long.set_steps(0, 73), Err(LimitError::BlockTooLong));
    assert_eq!(long.blocks, vec![stepped(60, 90, 4, 300)]);
    long.set_steps(0, 72)
        .expect("72 steps of five minutes is six hours");
    assert_eq!(long.total_secs(), 21600);
}

fn workout_with_steps_of_five_minutes() -> Workout {
    let mut workout = workout("Long");
    workout.add_block(stepped(60, 90, 4, 300)).expect("fits");
    workout
}

#[test]
fn set_steps_past_six_hours_for_the_workout_changes_nothing() {
    let mut workout = workout("Edit");
    workout.add_block(steady(100, 21300)).expect("fits");
    workout.add_block(stepped(60, 90, 4, 60)).expect("fits");
    assert_eq!(workout.set_steps(1, 9), Err(LimitError::WorkoutTooLong));
    assert_eq!(
        workout.blocks,
        vec![steady(100, 21300), stepped(60, 90, 4, 60)]
    );
    workout
        .set_steps(1, 5)
        .expect("five minutes more fits exactly");
    assert_eq!(workout.total_secs(), 21600);
}

#[test]
fn set_step_duration_changes_only_the_step_and_refuses_a_bad_duration() {
    let mut workout = workout("Edit");
    workout.add_block(stepped(60, 90, 4, 60)).expect("fits");
    workout.set_step_duration(0, 120).expect("a valid step");
    assert_eq!(workout.blocks, vec![stepped(60, 90, 4, 120)]);
    assert_eq!(workout.total_secs(), 480);
    assert_eq!(
        workout.set_step_duration(0, 0),
        Err(LimitError::InvalidDuration)
    );
    assert_eq!(
        workout.set_step_duration(0, 5401),
        Err(LimitError::BlockTooLong)
    );
    assert_eq!(workout.blocks, vec![stepped(60, 90, 4, 120)]);
}

#[test]
fn set_duration_leaves_a_stepped_ramp_alone_because_its_length_is_its_steps() {
    let mut workout = workout("Edit");
    workout.add_block(stepped(60, 90, 4, 60)).expect("fits");
    workout.set_duration(0, 600).expect("nothing to refuse");
    assert_eq!(workout.blocks, vec![stepped(60, 90, 4, 60)]);
}

#[test]
fn make_stepped_turns_a_continuous_ramp_into_four_steps_of_a_quarter_of_its_length() {
    let mut workout = workout("Ramp");
    workout.add_block(ramp(60, 90, 240)).expect("fits");
    workout.make_stepped(0).expect("fits");
    assert_eq!(workout.blocks, vec![stepped(60, 90, 4, 60)]);
}

#[test]
fn make_stepped_of_a_ten_minute_ramp_gives_four_steps_of_two_and_a_half_minutes() {
    let mut workout = workout("Ramp");
    workout.add_block(ramp(60, 90, 600)).expect("fits");
    workout.make_stepped(0).expect("fits");
    assert_eq!(workout.blocks, vec![stepped(60, 90, 4, 150)]);
}

#[test]
fn make_stepped_drops_the_seconds_that_do_not_divide_into_four_steps() {
    let mut workout = workout("Ramp");
    workout.add_block(ramp(60, 90, 243)).expect("fits");
    workout.make_stepped(0).expect("fits");
    assert_eq!(workout.blocks, vec![stepped(60, 90, 4, 60)]);
}

#[test]
fn make_stepped_leaves_a_purposed_ramp_a_steady_block_and_a_missing_index_alone() {
    let mut workout = workout("Mixed");
    workout
        .add_block(Block::labelled_ramp(Purpose::WarmUp, 60, 90, 240).expect("fits"))
        .expect("fits");
    workout.add_block(steady(70, 300)).expect("fits");
    workout.make_stepped(0).expect("nothing to change");
    workout.make_stepped(1).expect("nothing to change");
    workout.make_stepped(7).expect("no block there");
    assert_eq!(
        workout.blocks,
        vec![
            Block::labelled_ramp(Purpose::WarmUp, 60, 90, 240).expect("fits"),
            steady(70, 300)
        ]
    );
}

#[test]
fn make_stepped_past_six_hours_changes_nothing() {
    let mut workout = workout("Full");
    workout.add_block(steady(100, 21597)).expect("fits");
    workout.add_block(ramp(60, 90, 3)).expect("fits");
    assert_eq!(workout.make_stepped(1), Err(LimitError::WorkoutTooLong));
    assert_eq!(workout.blocks, vec![steady(100, 21597), ramp(60, 90, 3)]);
}

#[test]
fn make_continuous_turns_steps_back_into_a_ramp_of_their_total_length() {
    let mut workout = workout("Ramp");
    workout.add_block(stepped(90, 60, 4, 60)).expect("fits");
    workout.make_continuous(0).expect("fits");
    assert_eq!(workout.blocks, vec![ramp(90, 60, 240)]);
    assert_eq!(workout.blocks[0].purpose(), None);
}

#[test]
fn make_continuous_leaves_a_steady_block_and_a_missing_index_alone() {
    let mut workout = workout("Mixed");
    workout.add_block(steady(70, 300)).expect("fits");
    workout.make_continuous(0).expect("nothing to change");
    workout.make_continuous(3).expect("no block there");
    assert_eq!(workout.blocks, vec![steady(70, 300)]);
}

#[test]
fn a_stepped_ramp_survives_a_json_round_trip_tagged_with_its_kind_and_four_fields() {
    let mut workout = workout("Steps");
    workout.add_block(stepped(60, 90, 4, 60)).expect("fits");
    workout.add_block(stepped(90, 60, 3, 120)).expect("fits");
    let text = workout.to_json();
    let value: serde_json::Value = serde_json::from_str(&text).expect("the JSON parses");
    assert_eq!(
        value["blocks"][0],
        serde_json::json!({"kind": "stepped_ramp", "start_percent": 60, "end_percent": 90, "steps": 4, "step_secs": 60})
    );
    let loaded = Workout::from_json(&text).expect("the written JSON is valid");
    assert_eq!(loaded, workout);
}

#[test]
fn a_file_with_a_continuous_ramp_still_reads_as_a_ramp_and_saves_as_the_current_version() {
    let text = r#"{
  "version": 1,
  "id": "00000000-0000-4000-8000-000000000001",
  "name": "Continuous",
  "description": "",
  "blocks": [
    {
      "kind": "ramp",
      "start_percent": 90,
      "end_percent": 60,
      "duration_secs": 240
    }
  ]
}
"#;
    let workout = Workout::from_json(text).expect("the file loads");
    assert_eq!(workout.blocks, vec![ramp(90, 60, 240)]);
    let saved: serde_json::Value =
        serde_json::from_str(&workout.to_json()).expect("the saved JSON parses");
    assert_eq!(saved["version"], 2);
    assert_eq!(
        saved["blocks"][0],
        serde_json::json!({
            "kind": "ramp",
            "start_percent": 90,
            "end_percent": 60,
            "duration_secs": 240
        })
    );
}

#[test]
fn a_stepped_ramp_in_a_file_is_held_to_the_same_limits_as_one_made_in_code() {
    let block = |start: u32, end: u32, steps: u32, step_secs: u32| {
        format!(
            r#"{{"kind": "stepped_ramp", "start_percent": {start}, "end_percent": {end}, "steps": {steps}, "step_secs": {step_secs}}}"#
        )
    };
    let file = |blocks: &str| {
        format!(
            r#"{{"version": 1, "id": "{ID}", "name": "Steps", "description": "", "blocks": [{blocks}]}}"#
        )
    };
    let cases = [
        (file(&block(0, 90, 4, 60)), LimitError::InvalidStartTarget),
        (file(&block(60, 301, 4, 60)), LimitError::InvalidEndTarget),
        (file(&block(60, 90, 1, 60)), LimitError::InvalidSteps),
        (file(&block(60, 90, 100, 60)), LimitError::InvalidSteps),
        (file(&block(60, 90, 4, 0)), LimitError::InvalidDuration),
        (file(&block(60, 90, 4, 5401)), LimitError::BlockTooLong),
    ];
    for (text, expected) in cases {
        assert!(
            matches!(
                Workout::from_json(&text),
                Err(WorkoutError::Invalid(ref error)) if *error == expected
            ),
            "{text} was not refused with {expected:?}"
        );
    }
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

#[test]
fn a_pattern_lasts_its_repetitions_times_the_sum_of_its_parts() {
    let two_parts = pattern(4, &[part(90, 180), part(55, 180)]);
    assert_eq!(two_parts.duration_secs(), 1440);
    let three_parts = pattern(4, &[part(80, 180), part(95, 180), part(55, 180)]);
    assert_eq!(three_parts.duration_secs(), 2160);
}

#[test]
fn the_json_tags_a_pattern_with_its_kind_its_repetitions_and_its_parts() {
    let mut workout = workout("Pattern");
    workout
        .add_block(pattern(4, &[part(90, 180), part(55, 180)]))
        .expect("fits");
    let value: serde_json::Value =
        serde_json::from_str(&workout.to_json()).expect("the JSON parses");
    assert_eq!(
        value["blocks"][0],
        serde_json::json!({
            "kind": "pattern",
            "repetitions": 4,
            "parts": [
                {"target_percent": 90, "duration_secs": 180},
                {"target_percent": 55, "duration_secs": 180}
            ]
        })
    );
}

#[test]
fn a_pattern_reads_back_from_its_literal_json() {
    let text = format!(
        r#"{{"version": 1, "id": "{ID}", "name": "Pattern", "description": "", "blocks": [{{"kind":"pattern","repetitions":4,"parts":[{{"target_percent":90,"duration_secs":180}},{{"target_percent":55,"duration_secs":180}}]}}]}}"#
    );
    let loaded = Workout::from_json(&text).expect("the literal JSON is valid");
    assert_eq!(
        loaded.blocks,
        vec![pattern(4, &[part(90, 180), part(55, 180)])]
    );
}

#[test]
fn a_workout_with_a_three_part_pattern_survives_a_json_round_trip_beside_other_kinds() {
    let mut workout = workout("Mixed");
    workout.add_block(steady(88, 600)).expect("fits");
    workout
        .add_block(pattern(3, &[part(80, 180), part(95, 120), part(55, 60)]))
        .expect("fits");
    let loaded = Workout::from_json(&workout.to_json()).expect("the written JSON is valid");
    assert_eq!(loaded, workout);
}

#[test]
fn a_pattern_file_with_one_part_or_nine_parts_is_unreadable() {
    let file = |parts: &str| {
        format!(
            r#"{{"version": 1, "id": "{ID}", "name": "Bad", "description": "", "blocks": [{{"kind": "pattern", "repetitions": 4, "parts": [{parts}]}}]}}"#
        )
    };
    let one = r#"{"target_percent": 90, "duration_secs": 180}"#;
    let nine = [one; 9].join(",");
    for (text, message) in [
        (file(one), "A pattern needs at least 2 parts."),
        (file(&nine), "A pattern has at most 8 parts."),
    ] {
        match Workout::from_json(&text) {
            Err(WorkoutError::Malformed(error)) => assert!(
                error.to_string().contains(message),
                "{error} does not say {message:?}"
            ),
            other => panic!("{text} was not refused as malformed: {other:?}"),
        }
    }
}

#[test]
fn pattern_out_of_limits_in_a_file_make_it_unreadable() {
    let file = |block: &str| {
        format!(
            r#"{{"version": 1, "id": "{ID}", "name": "Bad", "description": "", "blocks": [{block}]}}"#
        )
    };
    let cases = [
        (
            file(
                r#"{"kind": "pattern", "repetitions": 0, "parts": [{"target_percent": 90, "duration_secs": 180}, {"target_percent": 55, "duration_secs": 180}]}"#,
            ),
            LimitError::InvalidRepetitions,
        ),
        (
            file(
                r#"{"kind": "pattern", "repetitions": 4, "parts": [{"target_percent": 0, "duration_secs": 180}, {"target_percent": 55, "duration_secs": 180}]}"#,
            ),
            LimitError::InvalidTarget,
        ),
        (
            file(
                r#"{"kind": "pattern", "repetitions": 4, "parts": [{"target_percent": 301, "duration_secs": 180}, {"target_percent": 55, "duration_secs": 180}]}"#,
            ),
            LimitError::InvalidTarget,
        ),
        (
            file(
                r#"{"kind": "pattern", "repetitions": 4, "parts": [{"target_percent": 90, "duration_secs": 0}, {"target_percent": 55, "duration_secs": 180}]}"#,
            ),
            LimitError::InvalidDuration,
        ),
        (
            file(
                r#"{"kind": "pattern", "repetitions": 1, "parts": [{"target_percent": 90, "duration_secs": 21600}, {"target_percent": 55, "duration_secs": 1}]}"#,
            ),
            LimitError::BlockTooLong,
        ),
    ];
    for (text, cause) in cases {
        assert!(
            matches!(Workout::from_json(&text), Err(WorkoutError::Invalid(found)) if found == cause),
            "{text}"
        );
    }
}

#[test]
fn each_pattern_setter_changes_only_its_field() {
    let mut workout = workout("Pattern");
    workout
        .add_block(pattern(4, &[part(90, 180), part(55, 180)]))
        .expect("fits");
    workout.set_repetitions(0, 5).expect("fits");
    assert_eq!(
        workout.blocks[0],
        pattern(5, &[part(90, 180), part(55, 180)])
    );
    workout.set_part_target(0, 1, 60).expect("fits");
    assert_eq!(
        workout.blocks[0],
        pattern(5, &[part(90, 180), part(60, 180)])
    );
    workout.set_part_duration(0, 0, 120).expect("fits");
    assert_eq!(
        workout.blocks[0],
        pattern(5, &[part(90, 120), part(60, 180)])
    );
    assert_eq!(workout.total_secs(), 1500);
}

#[test]
fn add_part_appends_a_copy_of_the_last_part_and_stops_at_eight_parts() {
    let mut workout = workout("Pattern");
    workout
        .add_block(pattern(4, &[part(80, 180), part(95, 120)]))
        .expect("fits");
    workout.add_part(0).expect("fits");
    assert_eq!(
        workout.blocks[0],
        pattern(4, &[part(80, 180), part(95, 120), part(95, 120)])
    );
    for _ in 0..5 {
        workout.add_part(0).expect("fits");
    }
    let mut eight = vec![part(80, 180)];
    eight.extend([part(95, 120); 7]);
    assert_eq!(workout.blocks[0], pattern(4, &eight));
    assert_eq!(workout.total_secs(), 4080);
    assert_eq!(workout.add_part(0), Err(LimitError::TooManyParts));
    assert_eq!(workout.blocks[0], pattern(4, &eight));
}

#[test]
fn remove_part_drops_that_part_and_stops_at_two_parts() {
    let mut workout = workout("Pattern");
    workout
        .add_block(pattern(4, &[part(80, 180), part(95, 120), part(55, 60)]))
        .expect("fits");
    workout.remove_part(0, 0).expect("fits");
    assert_eq!(
        workout.blocks[0],
        pattern(4, &[part(95, 120), part(55, 60)])
    );
    assert_eq!(workout.remove_part(0, 0), Err(LimitError::TooFewParts));
    assert_eq!(
        workout.blocks[0],
        pattern(4, &[part(95, 120), part(55, 60)])
    );
}

#[test]
fn a_pattern_with_a_part_added_then_removed_equals_the_original() {
    let original = pattern(4, &[part(90, 180), part(55, 180)]);
    let mut workout = workout("Pattern");
    workout.add_block(original.clone()).expect("fits");
    workout.add_part(0).expect("fits");
    workout.remove_part(0, 2).expect("fits");
    assert_eq!(workout.blocks[0], original);
}

#[test]
fn a_refused_pattern_edit_changes_nothing() {
    let mut workout = workout("Pattern");
    workout
        .add_block(pattern(4, &[part(90, 180), part(55, 180)]))
        .expect("fits");
    let before = workout.blocks.clone();
    assert_eq!(
        workout.set_repetitions(0, 100),
        Err(LimitError::InvalidRepetitions)
    );
    assert_eq!(
        workout.set_part_target(0, 0, 0),
        Err(LimitError::InvalidTarget)
    );
    assert_eq!(
        workout.set_part_target(0, 1, 301),
        Err(LimitError::InvalidTarget)
    );
    assert_eq!(
        workout.set_part_duration(0, 0, 0),
        Err(LimitError::InvalidDuration)
    );
    assert_eq!(
        workout.set_part_duration(0, 1, 21601),
        Err(LimitError::InvalidDuration)
    );
    assert_eq!(
        workout.set_repetitions(0, 99),
        Err(LimitError::BlockTooLong),
        "99 repetitions of six minutes is past the block limit"
    );
    assert_eq!(
        workout.set_part_duration(0, 0, 21600),
        Err(LimitError::BlockTooLong)
    );
    assert_eq!(workout.blocks, before);
}

#[test]
fn a_pattern_edit_that_takes_the_workout_past_six_hours_changes_nothing() {
    let mut workout = workout("Long");
    workout.add_block(steady(100, 19800)).expect("fits");
    workout
        .add_block(pattern(4, &[part(90, 180), part(55, 180)]))
        .expect("fits");
    assert_eq!(workout.total_secs(), 21240);
    assert_eq!(
        workout.set_repetitions(1, 6),
        Err(LimitError::WorkoutTooLong)
    );
    assert_eq!(workout.add_part(1), Err(LimitError::WorkoutTooLong));
    assert_eq!(
        workout.blocks[1],
        pattern(4, &[part(90, 180), part(55, 180)])
    );
    assert!(workout.set_repetitions(1, 5).is_ok());
    assert_eq!(workout.total_secs(), 21600);
}

#[test]
fn a_pattern_edit_on_a_missing_part_or_a_block_of_another_kind_changes_nothing() {
    let mut workout = workout("Mixed");
    workout.add_block(steady(88, 600)).expect("fits");
    workout
        .add_block(pattern(4, &[part(90, 180), part(55, 180)]))
        .expect("fits");
    let before = workout.blocks.clone();
    assert_eq!(workout.set_part_target(0, 0, 60), Ok(()));
    assert_eq!(workout.set_part_duration(0, 0, 60), Ok(()));
    assert_eq!(workout.add_part(0), Ok(()));
    assert_eq!(workout.remove_part(0, 0), Ok(()));
    assert_eq!(workout.set_part_target(1, 2, 60), Ok(()));
    assert_eq!(workout.set_part_duration(1, 5, 60), Ok(()));
    assert_eq!(workout.remove_part(1, 2), Ok(()));
    assert_eq!(workout.set_part_target(9, 0, 60), Ok(()));
    assert_eq!(workout.add_part(9), Ok(()));
    assert_eq!(workout.blocks, before);
}

#[test]
fn set_duration_leaves_a_pattern_alone_because_its_length_is_its_parts() {
    let mut workout = workout("Pattern");
    workout
        .add_block(pattern(4, &[part(90, 180), part(55, 180)]))
        .expect("fits");
    assert_eq!(workout.set_duration(0, 600), Ok(()));
    assert_eq!(workout.set_duration(0, 0), Err(LimitError::InvalidDuration));
    assert_eq!(
        workout.blocks[0],
        pattern(4, &[part(90, 180), part(55, 180)])
    );
}

#[test]
fn custom_range_steps_validate_and_round_trip_without_ambiguous_json_tags() {
    let target = PowerTarget::range(100, 101).expect("valid range");
    let mut step =
        WorkoutStep::new("Active", StepTarget::Power { target }, 300).expect("valid custom step");
    step.notes = "Keep it controlled".to_owned();
    step.cadence_target = Some(90);
    step.open_ended = true;

    let mut workout = workout("Range ride");
    workout
        .add_block(Block::step(step).expect("valid block"))
        .expect("fits");
    let json = workout.to_json();
    let value: serde_json::Value = serde_json::from_str(&json).expect("the JSON parses");
    assert_eq!(value["version"], 2);
    assert_eq!(
        value["blocks"][0]["step"]["target"],
        serde_json::json!({
            "kind": "power",
            "target": {"kind": "range", "lower_percent": 100, "upper_percent": 101}
        })
    );
    assert_eq!(
        Workout::from_json(&json).expect("the saved workout loads"),
        workout
    );
}

#[test]
fn a_power_range_resolves_its_exact_midpoint_before_rounding_watts() {
    let range = PowerTarget::range(100, 101).expect("valid range");
    assert_eq!(range.midpoint_watts(ftp(200)), 201);
}

#[test]
fn custom_steps_have_a_five_second_minimum_and_stepped_ramps_keep_equal_stages() {
    let target = StepTarget::Power {
        target: PowerTarget::percent(75).expect("valid target"),
    };
    assert_eq!(
        WorkoutStep::new("Short", target.clone(), 4),
        Err(LimitError::InvalidStepDuration)
    );
    assert!(WorkoutStep::new("Short", target, 5).is_ok());

    let stepped = StepTarget::SteppedRamp {
        start_percent: 60,
        end_percent: 90,
        steps: 4,
    };
    assert!(WorkoutStep::new("Ramp up", stepped.clone(), 240).is_ok());
    assert_eq!(
        WorkoutStep::new("Ramp up", stepped, 241),
        Err(LimitError::UnequalSteppedRampDuration)
    );
}

#[test]
fn a_custom_step_cadence_target_must_be_a_positive_rpm() {
    let target = StepTarget::Power {
        target: PowerTarget::percent(75).expect("valid target"),
    };
    let mut step = WorkoutStep::new("Spin", target.clone(), 300).expect("valid custom step");
    step.cadence_target = Some(0);
    assert_eq!(Block::step(step.clone()), Err(LimitError::InvalidCadence));
    let recovery = WorkoutStep::new("Easy", target, 300).expect("valid custom step");
    assert_eq!(
        Block::repeat(2, &[step.clone(), recovery]),
        Err(LimitError::InvalidCadence)
    );

    step.cadence_target = Some(90);
    let accepted = Block::step(step.clone()).expect("a cadence of 90 rpm is valid");
    assert_eq!(accepted, Block::Step { step });
}

#[test]
fn repeat_steps_are_stored_once_and_their_planned_duration_is_repeated() {
    let target = StepTarget::Power {
        target: PowerTarget::percent(75).expect("valid target"),
    };
    let steps = [
        WorkoutStep::new("Work", target.clone(), 30).expect("valid step"),
        WorkoutStep::new("Recovery", target, 30).expect("valid step"),
    ];
    let block = Block::repeat(4, &steps).expect("valid repeat");
    assert_eq!(block.duration_secs(), 240);
    let Block::Repeat {
        repetitions,
        steps: stored,
    } = block
    else {
        panic!("the new repeat uses the custom-step representation");
    };
    assert_eq!(repetitions, 4);
    assert_eq!(stored, steps);
}
