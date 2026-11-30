//! A workout export must preserve its behavior and settings.

use flywheel_core::{
    Block, ExportError, Format, Ftp, PatternPart, PowerTarget, Purpose, StepTarget, Workout,
    WorkoutStep, export_workout, import_workout,
};

#[test]
fn a_steady_workout_can_be_exported_as_zwo() {
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::steady(55, 60).unwrap()).unwrap();

    let text = export_workout(Format::Zwo, &workout, None).expect("steady blocks fit ZWO");
    assert!(text.contains("Power=\"0.55\""), "{text}");
}

#[test]
fn a_stepped_ramp_is_not_silently_flattened_in_zwo() {
    let mut workout = Workout::new("Example").unwrap();
    workout
        .add_block(Block::stepped_ramp(60, 90, 4, 60).unwrap())
        .unwrap();

    let error = export_workout(Format::Zwo, &workout, None)
        .expect_err("ZWO cannot preserve a stepped ramp as a block");
    assert!(error.to_string().contains("ramp"), "{error}");
}

#[test]
fn a_blocks_purpose_is_not_silently_discarded_in_zwo() {
    let mut workout = Workout::new("Example").unwrap();
    workout
        .add_block(Block::labelled_steady(Purpose::Recovery, 55, 60).unwrap())
        .unwrap();

    let error = export_workout(Format::Zwo, &workout, None)
        .expect_err("ZWO does not preserve this block's purpose");
    assert!(error.to_string().contains("purpose"), "{error}");
}

#[test]
fn repeat_settings_are_not_silently_flattened_in_zwo() {
    let mut workout = Workout::new("Example").unwrap();
    let parts = [
        PatternPart {
            target_percent: 90,
            duration_secs: 60,
        },
        PatternPart {
            target_percent: 50,
            duration_secs: 60,
        },
    ];
    workout
        .add_block(Block::pattern(2, &parts).unwrap())
        .unwrap();

    let error = export_workout(Format::Zwo, &workout, None)
        .expect_err("ZWO cannot preserve an arbitrary repeat block");
    assert!(error.to_string().contains("repeat"), "{error}");
}

#[test]
fn erg_export_preserves_a_target_that_needs_fractional_watts() {
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::steady(55, 60).unwrap()).unwrap();

    let ftp = Ftp::new(255).unwrap();
    let text = export_workout(Format::Erg, &workout, Some(ftp))
        .expect("the ERG target can be expressed as decimal watts");
    assert!(text.contains("140.25"), "{text}");
    let reopened = import_workout(Format::Erg, &text, "Example", Some(ftp)).unwrap();
    assert_eq!(reopened.workout.blocks, workout.blocks);
}

#[test]
fn mrc_export_refuses_a_duration_the_writer_cannot_represent_exactly() {
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::steady(55, 61).unwrap()).unwrap();

    let error = export_workout(Format::Mrc, &workout, None)
        .expect_err("rounding minutes would change the duration");
    assert!(error.to_string().contains("duration"), "{error}");
}

#[test]
fn mrc_export_refuses_adjacent_blocks_that_would_merge() {
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::steady(55, 60).unwrap()).unwrap();
    workout.add_block(Block::steady(55, 120).unwrap()).unwrap();
    let error = export_workout(Format::Mrc, &workout, None)
        .expect_err("merging blocks changes where the rider can skip");
    assert!(error.to_string().contains("block"), "{error}");
}

#[test]
fn mrc_export_refuses_a_flat_ramp_that_would_become_steady() {
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::ramp(55, 55, 60).unwrap()).unwrap();
    let error = export_workout(Format::Mrc, &workout, None)
        .expect_err("a point file cannot distinguish a flat ramp from a steady block");
    assert!(error.to_string().contains("ramp"), "{error}");
}

#[test]
fn mrc_export_refuses_repeats_instead_of_losing_the_repeat_setting() {
    let mut workout = Workout::new("Example").unwrap();
    workout
        .add_block(Block::intervals(3, 110, 60, 50, 30).unwrap())
        .unwrap();

    let error = export_workout(Format::Mrc, &workout, None)
        .expect_err("MRC cannot preserve repeat settings");
    assert!(error.to_string().contains("repeat"), "{error}");
}

#[test]
fn zwo_round_trips_a_step_with_a_cadence_target() {
    let target = StepTarget::Power {
        target: PowerTarget::percent(55).unwrap(),
    };
    let mut step = WorkoutStep::new("Step", target, 60).unwrap();
    step.cadence_target = Some(90);
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::step(step).unwrap()).unwrap();
    let text = export_workout(Format::Zwo, &workout, None).unwrap();
    let reopened = import_workout(Format::Zwo, &text, "Example", None).unwrap();
    assert_eq!(reopened.workout.blocks, workout.blocks);
}

/// The blocks and steps are public, so a cadence target can be set to 0 after the step was checked. No format may write it, because the ZWO reader refuses it.
#[test]
fn a_cadence_target_of_zero_set_after_adding_a_step_is_refused_in_every_format() {
    let target = StepTarget::Power {
        target: PowerTarget::percent(55).unwrap(),
    };
    let step = WorkoutStep::new("Step", target, 60).unwrap();
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::step(step).unwrap()).unwrap();
    let Block::Step { step } = &mut workout.blocks[0] else {
        panic!("a step block");
    };
    step.cadence_target = Some(0);
    let ftp = Some(Ftp::new(200).unwrap());
    for format in [Format::Zwo, Format::Mrc, Format::Erg] {
        assert_eq!(
            export_workout(format, &workout, ftp),
            Err(ExportError::InvalidCadence),
            "{format:?}"
        );
    }
}

#[test]
fn a_cadence_target_of_zero_set_on_a_repeat_step_is_refused() {
    let step = |name, percent| {
        let target = StepTarget::Power {
            target: PowerTarget::percent(percent).unwrap(),
        };
        WorkoutStep::new(name, target, 60).unwrap()
    };
    let mut workout = Workout::new("Example").unwrap();
    workout
        .add_block(Block::repeat(3, &[step("Work", 110), step("Recovery", 55)]).unwrap())
        .unwrap();
    let Block::Repeat { steps, .. } = &mut workout.blocks[0] else {
        panic!("a repeat block");
    };
    steps[1].cadence_target = Some(0);
    assert_eq!(
        export_workout(Format::Zwo, &workout, None),
        Err(ExportError::InvalidCadence)
    );
}

#[test]
fn zwo_round_trips_a_warmup_ramp_with_cadence() {
    let target = StepTarget::Ramp {
        start_percent: 50,
        end_percent: 80,
    };
    let mut step = WorkoutStep::new("Warm-up", target, 60).unwrap();
    step.cadence_target = Some(90);
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::step(step).unwrap()).unwrap();
    let text = export_workout(Format::Zwo, &workout, None).unwrap();
    let reopened = import_workout(Format::Zwo, &text, "Example", None).unwrap();
    assert_eq!(reopened.workout.blocks, workout.blocks);
}

#[test]
fn zwo_round_trips_a_free_ride_with_cadence() {
    let mut step = WorkoutStep::new("Free ride", StepTarget::FreeRide, 60).unwrap();
    step.cadence_target = Some(90);
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::step(step).unwrap()).unwrap();
    let text = export_workout(Format::Zwo, &workout, None).unwrap();
    let reopened = import_workout(Format::Zwo, &text, "Example", None).unwrap();
    assert_eq!(reopened.workout.blocks, workout.blocks);
}

#[test]
fn zwo_preserves_a_two_step_repeat_when_its_settings_fit() {
    let step = |name, percent, duration| {
        WorkoutStep::new(
            name,
            StepTarget::Power {
                target: PowerTarget::percent(percent).unwrap(),
            },
            duration,
        )
        .unwrap()
    };
    let mut workout = Workout::new("Example").unwrap();
    workout
        .add_block(Block::repeat(3, &[step("Work", 110, 60), step("Recovery", 50, 30)]).unwrap())
        .unwrap();

    let text = export_workout(Format::Zwo, &workout, None).expect("ZWO supports two-step repeats");
    let mut reopened = import_workout(Format::Zwo, &text, "Example", None)
        .unwrap()
        .workout;
    reopened.convert_legacy_steps();
    assert_eq!(reopened.blocks, workout.blocks);
}

#[test]
fn mrc_round_trips_a_converted_legacy_steady_block() {
    let mut original = Workout::new("Example").unwrap();
    original.add_block(Block::steady(55, 60).unwrap()).unwrap();
    original.convert_legacy_steps();

    let text = export_workout(Format::Mrc, &original, None).unwrap();
    let mut reopened = import_workout(Format::Mrc, &text, "Example", None)
        .unwrap()
        .workout;
    reopened.convert_legacy_steps();
    assert_eq!(reopened.blocks, original.blocks);
}

#[test]
fn mrc_export_refuses_a_workout_description_it_cannot_preserve() {
    let mut workout = Workout::new("Example").unwrap();
    workout.set_description("Take it easy");
    workout.add_block(Block::steady(55, 60).unwrap()).unwrap();

    let error = export_workout(Format::Mrc, &workout, None)
        .expect_err("MRC's description field already holds the workout name");
    assert!(error.to_string().contains("description"), "{error}");
}

#[test]
fn zwo_refuses_a_power_range_instead_of_writing_its_midpoint() {
    let target = StepTarget::Power {
        target: PowerTarget::range(80, 90).unwrap(),
    };
    let step = WorkoutStep::new("Step", target, 60).unwrap();
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::step(step).unwrap()).unwrap();

    let error = export_workout(Format::Zwo, &workout, None).unwrap_err();
    assert!(error.to_string().contains("range"), "{error}");
}

#[test]
fn zwo_refuses_an_open_ended_step_instead_of_fixing_its_duration() {
    let target = StepTarget::Power {
        target: PowerTarget::percent(80).unwrap(),
    };
    let mut step = WorkoutStep::new("Step", target, 60).unwrap();
    step.open_ended = true;
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::step(step).unwrap()).unwrap();

    let error = export_workout(Format::Zwo, &workout, None).unwrap_err();
    assert!(error.to_string().contains("open-ended"), "{error}");
}

fn one_step_workout(step: WorkoutStep) -> Workout {
    let mut workout = Workout::new("Example").unwrap();
    workout.add_block(Block::step(step).unwrap()).unwrap();
    workout
}

#[test]
fn every_format_refuses_a_power_zone_instead_of_writing_its_midpoint() {
    let target = StepTarget::Power {
        target: PowerTarget::zone("Tempo", 76, 90).unwrap(),
    };
    let workout = one_step_workout(WorkoutStep::new("Step", target, 60).unwrap());
    let ftp = Some(Ftp::new(200).unwrap());

    for format in [Format::Zwo, Format::Mrc, Format::Erg] {
        let error = export_workout(format, &workout, ftp).unwrap_err();
        assert!(error.to_string().contains("zone"), "{format:?}: {error}");
    }
}

#[test]
fn mrc_and_erg_refuse_a_power_range() {
    let target = StepTarget::Power {
        target: PowerTarget::range(80, 90).unwrap(),
    };
    let workout = one_step_workout(WorkoutStep::new("Step", target, 60).unwrap());
    let ftp = Some(Ftp::new(200).unwrap());

    for format in [Format::Mrc, Format::Erg] {
        let error = export_workout(format, &workout, ftp).unwrap_err();
        assert!(error.to_string().contains("range"), "{format:?}: {error}");
    }
}

#[test]
fn every_format_refuses_step_notes_instead_of_dropping_them() {
    let target = StepTarget::Power {
        target: PowerTarget::percent(80).unwrap(),
    };
    let mut step = WorkoutStep::new("Step", target, 60).unwrap();
    step.notes = "Stay seated".to_owned();
    let workout = one_step_workout(step);
    let ftp = Some(Ftp::new(200).unwrap());

    for format in [Format::Zwo, Format::Mrc, Format::Erg] {
        let error = export_workout(format, &workout, ftp).unwrap_err();
        assert!(error.to_string().contains("notes"), "{format:?}: {error}");
    }
}

#[test]
fn every_format_refuses_a_custom_step_name_instead_of_dropping_it() {
    let target = StepTarget::Power {
        target: PowerTarget::percent(80).unwrap(),
    };
    let workout = one_step_workout(WorkoutStep::new("Hill climb", target, 60).unwrap());
    let ftp = Some(Ftp::new(200).unwrap());

    for format in [Format::Zwo, Format::Mrc, Format::Erg] {
        let error = export_workout(format, &workout, ftp).unwrap_err();
        assert!(error.to_string().contains("name"), "{format:?}: {error}");
    }
}

#[test]
fn mrc_and_erg_refuse_an_open_ended_step() {
    let target = StepTarget::Power {
        target: PowerTarget::percent(80).unwrap(),
    };
    let mut step = WorkoutStep::new("Step", target, 60).unwrap();
    step.open_ended = true;
    let workout = one_step_workout(step);
    let ftp = Some(Ftp::new(200).unwrap());

    for format in [Format::Mrc, Format::Erg] {
        let error = export_workout(format, &workout, ftp).unwrap_err();
        assert!(
            error.to_string().contains("open-ended"),
            "{format:?}: {error}"
        );
    }
}

#[test]
fn a_ramp_up_and_a_ramp_down_as_the_composer_adds_them_export_in_every_format() {
    let mut workout = Workout::new("Example").unwrap();
    workout
        .add_block(Block::ramp(60, 90, 240).unwrap())
        .unwrap();
    workout
        .add_block(Block::ramp(90, 60, 240).unwrap())
        .unwrap();
    let ftp = Some(Ftp::new(200).unwrap());

    let mut expected = workout.clone();
    expected.convert_legacy_steps();

    let mut mismatches = Vec::new();
    for format in [Format::Zwo, Format::Mrc, Format::Erg] {
        let text = export_workout(format, &workout, ftp)
            .unwrap_or_else(|error| panic!("{format:?} refused the export: {error}"));
        let mut imported = import_workout(format, &text, "Example", ftp)
            .unwrap_or_else(|error| panic!("{format:?} refused the import: {error}"))
            .workout;
        assert_eq!(imported.total_secs(), workout.total_secs(), "{format:?}");
        imported.convert_legacy_steps();
        if imported.blocks != expected.blocks {
            mismatches.push(format!(
                "{format:?}:\nexpected {:#?}\n     got {:#?}",
                expected.blocks, imported.blocks
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
