//! Opening a workout turns its legacy blocks into custom steps. That conversion must never change what a workout exports as, so a workout a rider could export before opening it still exports after, in every format, and a workout that was refused is still refused.

use flywheel_core::{
    Block, Format, Ftp, LimitError, PatternPart, Purpose, Workout, WorkoutStep, export_workout,
};

const FORMATS: [Format; 3] = [Format::Zwo, Format::Mrc, Format::Erg];

fn pattern(parts: &[(u32, u32)]) -> Block {
    let parts: Vec<PatternPart> = parts
        .iter()
        .map(|&(target_percent, duration_secs)| PatternPart {
            target_percent,
            duration_secs,
        })
        .collect();
    Block::pattern(3, &parts).expect("a valid pattern")
}

/// One block of every legacy kind, with the name of the kind.
fn legacy_blocks() -> Vec<(&'static str, Block)> {
    vec![
        ("steady", Block::steady(75, 300).unwrap()),
        (
            "warm-up",
            Block::labelled_steady(Purpose::WarmUp, 45, 300).unwrap(),
        ),
        (
            "active",
            Block::labelled_steady(Purpose::Active, 75, 300).unwrap(),
        ),
        (
            "recovery",
            Block::labelled_steady(Purpose::Recovery, 55, 180).unwrap(),
        ),
        (
            "cool-down",
            Block::labelled_steady(Purpose::CoolDown, 45, 300).unwrap(),
        ),
        ("ramp up", Block::ramp(60, 90, 240).unwrap()),
        ("ramp down", Block::ramp(90, 60, 240).unwrap()),
        (
            "warm-up ramp",
            Block::labelled_ramp(Purpose::WarmUp, 45, 75, 300).unwrap(),
        ),
        (
            "cool-down ramp",
            Block::labelled_ramp(Purpose::CoolDown, 75, 45, 300).unwrap(),
        ),
        ("stepped ramp", Block::stepped_ramp(60, 90, 4, 60).unwrap()),
        ("intervals", Block::intervals(4, 110, 60, 55, 120).unwrap()),
        (
            "intervals without rest",
            Block::intervals(4, 110, 60, 55, 0).unwrap(),
        ),
        ("pattern", pattern(&[(80, 180), (95, 180), (55, 180)])),
        ("free ride", Block::free_ride(600).unwrap()),
    ]
}

fn workout_of(block: &Block) -> Workout {
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(block.clone()).unwrap();
    workout
}

#[test]
fn converting_never_changes_whether_a_workout_exports_or_what_it_writes() {
    let ftp = Some(Ftp::new(200).unwrap());
    let mut mismatches = Vec::new();
    for (kind, block) in legacy_blocks() {
        let legacy = workout_of(&block);
        let mut converted = legacy.clone();
        converted.convert_legacy_steps();
        for format in FORMATS {
            let before = export_workout(format, &legacy, ftp);
            let after = export_workout(format, &converted, ftp);
            // A refused workout may name another reason after converting, as a block with a purpose is refused for its purpose and its step for the step's name. Only the refusal itself and what an accepted workout writes must stay the same.
            let same = match (&before, &after) {
                (Ok(before), Ok(after)) => before == after,
                (Err(_), Err(_)) => true,
                _ => false,
            };
            if !same {
                mismatches.push(format!(
                    "{kind} as {format:?}: before {before:?}, after {after:?}"
                ));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "converting changed an export:\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn converting_twice_changes_nothing_more() {
    for (kind, block) in legacy_blocks() {
        let mut once = workout_of(&block);
        once.convert_legacy_steps();
        let mut twice = once.clone();
        assert!(
            !twice.convert_legacy_steps(),
            "{kind} was converted a second time"
        );
        assert_eq!(once.blocks, twice.blocks, "{kind}");
    }
}

#[test]
fn every_legacy_kind_but_an_intervals_block_without_rest_becomes_a_custom_step() {
    for (kind, block) in legacy_blocks() {
        let converted = block.clone().into_custom_steps();
        let custom = matches!(converted, Block::Step { .. } | Block::Repeat { .. });
        assert_eq!(
            custom,
            kind != "intervals without rest",
            "{kind} became {converted:?}"
        );
    }
}

#[test]
fn intervals_without_rest_stay_as_they_are_because_a_repeat_needs_two_steps() {
    let block = Block::intervals(4, 110, 60, 55, 0).unwrap();
    assert_eq!(block.clone().into_custom_steps(), block);
    let mut workout = workout_of(&block);
    assert!(!workout.convert_legacy_steps());
    assert_eq!(workout.blocks, vec![block]);
    export_workout(Format::Zwo, &workout, None).expect("they still export as ZWO intervals");
}

#[test]
fn a_repeat_of_one_step_is_refused() {
    let step = WorkoutStep::new(
        "Step 1",
        flywheel_core::StepTarget::Power {
            target: flywheel_core::PowerTarget::percent(90).unwrap(),
        },
        60,
    )
    .unwrap();
    assert_eq!(
        Block::repeat(2, &[step]).unwrap_err(),
        LimitError::TooFewRepeatSteps
    );
}
