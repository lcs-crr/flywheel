//! An edit that names a block that is not there, or a block of another kind, is not an error: it changes nothing. The composer relies on this when a row is removed while its field still has focus.

use flywheel_core::{Block, Workout, WorkoutError};

/// A workout with a steady block, a ramp, an intervals block and a stepped ramp, in that order.
fn workout_of_each_kind() -> Workout {
    let mut workout = Workout::new("Test Workout A").expect("a valid name");
    for block in [
        Block::steady(55, 300).expect("a valid steady block"),
        Block::ramp(50, 100, 300).expect("a valid ramp block"),
        Block::intervals(3, 100, 60, 50, 60).expect("a valid intervals block"),
        Block::stepped_ramp(50, 100, 4, 60).expect("a valid stepped ramp"),
    ] {
        workout.add_block(block).expect("the block fits");
    }
    workout
}

#[test]
fn an_edit_at_an_index_past_the_last_block_changes_nothing() {
    let mut workout = workout_of_each_kind();
    let before = workout.clone();
    let past = 4;

    workout.duplicate_block(past).expect("nothing to refuse");
    workout.set_duration(past, 600).expect("nothing to refuse");
    workout.set_repetitions(past, 4).expect("nothing to refuse");
    workout
        .set_work_target(past, 100)
        .expect("nothing to refuse");
    workout
        .set_work_duration(past, 60)
        .expect("nothing to refuse");
    workout
        .set_rest_target(past, 50)
        .expect("nothing to refuse");
    workout
        .set_rest_duration(past, 60)
        .expect("nothing to refuse");
    workout.set_steps(past, 4).expect("nothing to refuse");
    workout
        .set_step_duration(past, 60)
        .expect("nothing to refuse");

    assert_eq!(workout, before);
}

#[test]
fn an_intervals_edit_on_a_block_of_another_kind_changes_nothing() {
    let mut workout = workout_of_each_kind();
    let before = workout.clone();

    for index in [0, 1, 3] {
        workout
            .set_repetitions(index, 4)
            .expect("nothing to refuse");
        workout
            .set_work_target(index, 100)
            .expect("nothing to refuse");
        workout
            .set_work_duration(index, 60)
            .expect("nothing to refuse");
        workout
            .set_rest_target(index, 50)
            .expect("nothing to refuse");
        workout
            .set_rest_duration(index, 60)
            .expect("nothing to refuse");
    }

    assert_eq!(workout, before);
}

#[test]
fn a_stepped_ramp_edit_on_a_block_of_another_kind_changes_nothing() {
    let mut workout = workout_of_each_kind();
    let before = workout.clone();

    for index in [0, 1, 2] {
        workout.set_steps(index, 5).expect("nothing to refuse");
        workout
            .set_step_duration(index, 30)
            .expect("nothing to refuse");
    }

    assert_eq!(workout, before);
}

#[test]
fn a_file_from_a_version_before_the_first_is_refused_as_unsupported() {
    assert!(matches!(
        Workout::from_json(r#"{"version":0}"#),
        Err(WorkoutError::UnsupportedVersion { found: 0 })
    ));
}
