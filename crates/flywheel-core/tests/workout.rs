//! The workout model: its limits, the steady block, the watts a target resolves to, the editing rules, and the JSON file format.

use flywheel_core::{
    Block, Ftp, LimitError, Workout, WorkoutError, parse_block_duration, parse_target_percent,
    sort_workouts, target_watts,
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
    assert_eq!(value["version"], 1);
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
    let text = format!(
        r#"{{"version": 1, "id": "{ID}", "name": "Ramp", "description": "",
            "blocks": [{{"kind": "ramp", "start_percent": 50, "end_percent": 90, "duration_secs": 300}}]}}"#
    );
    assert!(matches!(
        Workout::from_json(&text),
        Err(WorkoutError::Malformed(_))
    ));
}

#[test]
fn a_newer_version_is_reported_as_newer_even_when_its_blocks_have_unknown_kinds() {
    let text = format!(
        r#"{{"version": 2, "id": "{ID}", "name": "Future", "description": "",
            "blocks": [{{"kind": "ramp", "start_percent": 50}}]}}"#
    );
    assert!(matches!(
        Workout::from_json(&text),
        Err(WorkoutError::NewerVersion {
            found: 2,
            supported: 1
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
    workout.set_target(0, 120).expect("a valid target");
    assert_eq!(workout.blocks, vec![steady(120, 60), steady(70, 90)]);
    assert_eq!(workout.set_target(0, 301), Err(LimitError::InvalidTarget));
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
