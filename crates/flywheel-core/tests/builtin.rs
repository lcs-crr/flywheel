//! The built-in workouts: the list that the library's FTP tests section shows, and the shape of the ramp test, which is scaled from the FTP when it is ridden.

use flywheel_core::{FtpTest, LimitError, built_in_workouts, plan};

fn ramp_test() -> flywheel_core::BuiltIn {
    built_in_workouts()
        .into_iter()
        .find(|built| built.id == "ramp-test")
        .expect("the ramp test is built in")
}

#[test]
fn the_built_ins_have_stable_ids_in_display_order() {
    let ids: Vec<&str> = built_in_workouts().iter().map(|built| built.id).collect();
    assert_eq!(
        ids,
        ["ramp-test", "twenty-minute-test", "eight-minute-test"]
    );
}

#[test]
fn the_ramp_test_is_named_and_ridden_as_a_ramp_test() {
    let built = ramp_test();
    assert_eq!(built.name, "Ramp test");
    assert_eq!(built.workout.name, "Ramp test");
    assert_eq!(built.test, Some(FtpTest::Ramp));
}

#[test]
fn the_ramp_test_passes_workout_validation() {
    assert!(ramp_test().workout.validate().is_ok());
}

#[test]
fn the_ramp_test_can_be_planned_for_a_ride() {
    assert!(plan(&ramp_test().workout).is_ok());
}

#[test]
fn the_ramp_test_opens_with_a_five_minute_warm_up_at_half_ftp() {
    let blocks = ramp_test().workout.blocks;
    assert_eq!(blocks[0].steady_target(), Some(50));
    assert_eq!(blocks[0].duration_secs(), 300);
}

#[test]
fn the_ramp_test_has_thirty_one_minute_steps_from_55_to_200_percent() {
    let blocks = ramp_test().workout.blocks;
    assert_eq!(blocks.len(), 31, "one warm-up block and thirty steps");
    let steps = &blocks[1..];
    assert_eq!(steps[0].steady_target(), Some(55));
    assert_eq!(steps[29].steady_target(), Some(200));
    for pair in steps.windows(2) {
        let (below, above) = (pair[0].clone(), pair[1].clone());
        assert_eq!(
            above.steady_target().unwrap() - below.steady_target().unwrap(),
            5,
            "each step rises by 5 points"
        );
    }
    assert!(steps.iter().all(|step| step.duration_secs() == 60));
}

#[test]
fn the_ramp_test_lasts_thirty_five_minutes() {
    assert_eq!(ramp_test().workout.total_secs(), 2100);
}

#[test]
fn a_copy_of_a_built_in_is_a_plain_workout_with_its_own_id() {
    let built = ramp_test();
    let first = built.copy("Ramp test").expect("a valid name");
    let second = built.copy("Ramp test").expect("a valid name");
    assert_eq!(first.blocks, built.workout.blocks);
    assert_eq!(first.name, "Ramp test");
    assert_ne!(first.id, built.workout.id);
    assert_ne!(first.id, second.id);
}

#[test]
fn only_the_ramp_test_can_be_copied_into_a_custom_workout() {
    let built_ins = built_in_workouts();
    for built_in in &built_ins[1..] {
        assert_eq!(
            built_in.copy("Test copy"),
            Err(LimitError::BuiltInTestCannotBeCopied),
            "{} retains its self-paced efforts as a rideable test",
            built_in.name
        );
    }
}
