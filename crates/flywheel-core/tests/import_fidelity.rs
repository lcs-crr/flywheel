//! Files must not import when doing so would silently change their workout.

use flywheel_core::{Format, ImportError, import_workout};

#[test]
fn a_representable_zwo_workout_imports_successfully() {
    let text = r#"<workout_file><name>Example</name><workout>
        <SteadyState Duration="60" Power="0.55"/>
    </workout></workout_file>"#;

    let imported = import_workout(Format::Zwo, text, "Example", None)
        .expect("a supported workout should import");
    assert_eq!(imported.workout.name, "Example");
    assert_eq!(imported.workout.total_secs(), 60);
}

#[test]
fn a_non_cycling_zwo_workout_is_refused() {
    let text = r#"<workout_file><name>Example</name><sportType>run</sportType><workout>
        <SteadyState Duration="60" Power="0.55"/>
    </workout></workout_file>"#;

    let error = import_workout(Format::Zwo, text, "Example", None)
        .expect_err("running workouts cannot be represented as cycling workouts");
    assert!(error.to_string().contains("sport"), "{error}");
}

#[test]
fn a_zwo_with_multiple_workouts_is_refused() {
    let text = r#"<workout_file><name>Example</name>
        <workout><SteadyState Duration="60" Power="0.55"/></workout>
        <workout><SteadyState Duration="60" Power="0.75"/></workout>
    </workout_file>"#;
    let error = import_workout(Format::Zwo, text, "Example", None)
        .expect_err("separate workouts must not be silently combined");
    match error {
        ImportError::Unrepresentable { reason } => {
            assert!(reason.contains("multiple workouts"), "{reason}");
        }
        other => panic!("expected an unrepresentable file, got {other:?}"),
    }
}

#[test]
fn a_custom_step_shorter_than_five_seconds_is_refused() {
    // A cadence target makes the step a custom step, and a custom step lasts at least five seconds.
    let text = r#"<workout_file><name>Example</name><workout>
        <SteadyState Duration="4" Power="0.55" Cadence="90"/>
    </workout></workout_file>"#;
    let error = import_workout(Format::Zwo, text, "Example", None)
        .expect_err("custom steps must last at least five seconds");
    // The step fails its own limits, so it is left out and the file is left with nothing to ride.
    assert_eq!(
        error.to_string(),
        "The file has no blocks that Flywheel can read."
    );
}

#[test]
fn a_block_shorter_than_five_seconds_still_imports_as_it_always_did() {
    // A plain steady block is not a custom step, so the five-second minimum does not apply to it.
    let text = r#"<workout_file><name>Example</name><workout>
        <SteadyState Duration="4" Power="0.55"/>
    </workout></workout_file>"#;
    let imported = import_workout(Format::Zwo, text, "Example", None)
        .expect("a four second block was always importable");
    assert_eq!(imported.workout.blocks.len(), 1);
    assert_eq!(imported.workout.blocks[0].duration_secs(), 4);
    assert!(imported.notes.is_empty(), "{:?}", imported.notes);
}

#[test]
fn a_zwo_with_an_unknown_block_is_refused_instead_of_losing_it() {
    let text = r#"<workout_file><name>Example</name><workout>
        <SteadyState Duration="60" Power="0.5"/>
        <Unknown Duration="60" Power="1"/>
    </workout></workout_file>"#;

    let error = import_workout(Format::Zwo, text, "Example", None)
        .expect_err("an unknown block cannot be represented faithfully");
    assert!(error.to_string().contains("element"), "{error}");
}

#[test]
fn a_zwo_with_a_cadence_target_preserves_it() {
    let text = r#"<workout_file><name>Example</name><workout>
        <SteadyState Duration="60" Power="0.5" Cadence="90"/>
    </workout></workout_file>"#;

    let imported = import_workout(Format::Zwo, text, "Example", None)
        .expect("the cadence target can be represented");
    match &imported.workout.blocks[0] {
        flywheel_core::Block::Step { step } => assert_eq!(step.cadence_target, Some(90)),
        _ => panic!("the cadence target must be retained"),
    }
}

#[test]
fn a_whole_cadence_written_with_decimal_zeroes_is_preserved() {
    let text = r#"<workout_file><name>Example</name><workout>
        <SteadyState Duration="60" Power="0.5" Cadence="90.0"/>
    </workout></workout_file>"#;
    let imported = import_workout(Format::Zwo, text, "Example", None).unwrap();
    match &imported.workout.blocks[0] {
        flywheel_core::Block::Step { step } => assert_eq!(step.cadence_target, Some(90)),
        _ => panic!("the cadence target must be retained"),
    }
}

#[test]
fn a_zwo_with_an_unrecognized_block_setting_is_refused() {
    let text = r#"<workout_file><name>Example</name><workout>
        <SteadyState Duration="60" Power="0.5" UnknownSetting="1"/>
    </workout></workout_file>"#;

    let error = import_workout(Format::Zwo, text, "Example", None)
        .expect_err("an unknown setting cannot be represented faithfully");
    assert!(error.to_string().contains("setting"), "{error}");
}

#[test]
fn a_zwo_power_that_cannot_be_expressed_as_a_whole_percentage_is_refused() {
    let text = r#"<workout_file><name>Example</name><workout>
        <SteadyState Duration="60" Power="0.555"/>
    </workout></workout_file>"#;

    let error = import_workout(Format::Zwo, text, "Example", None)
        .expect_err("rounding a power target changes the workout");
    assert!(error.to_string().contains("power"), "{error}");
}

#[test]
fn a_zwo_duration_that_is_not_a_whole_second_is_refused() {
    let text = r#"<workout_file><name>Example</name><workout>
        <SteadyState Duration="60.5" Power="0.55"/>
    </workout></workout_file>"#;

    let error = import_workout(Format::Zwo, text, "Example", None)
        .expect_err("rounding a duration changes the workout");
    assert!(error.to_string().contains("duration"), "{error}");
}

#[test]
fn a_zwo_repeat_count_that_is_not_whole_is_refused() {
    let text = r#"<workout_file><name>Example</name><workout>
        <IntervalsT Repeat="1.5" OnDuration="60" OffDuration="60" OnPower="1" OffPower="0.5"/>
    </workout></workout_file>"#;

    let error = import_workout(Format::Zwo, text, "Example", None)
        .expect_err("rounding a repeat count changes the workout");
    assert!(error.to_string().contains("repeat"), "{error}");
}

#[test]
fn an_mrc_target_that_is_not_a_whole_percentage_is_refused() {
    let text = "[COURSE DATA]\n0 50.5\n1 50.5\n[END COURSE DATA]\n";

    let error = import_workout(Format::Mrc, text, "Example", None)
        .expect_err("rounding a target changes the workout");
    assert!(error.to_string().contains("power"), "{error}");
}

#[test]
fn an_mrc_segment_that_is_not_a_whole_second_is_refused() {
    let text = "[COURSE DATA]\n0 50\n0.05 50\n0.075 60\n[END COURSE DATA]\n";

    let error = import_workout(Format::Mrc, text, "Example", None)
        .expect_err("rounding a segment changes the workout");
    assert!(error.to_string().contains("duration"), "{error}");
}

#[test]
fn an_mrc_workout_with_a_nonzero_start_time_is_refused() {
    let text = "[COURSE DATA]\n1 50\n2 50\n[END COURSE DATA]\n";

    let error = import_workout(Format::Mrc, text, "Example", None)
        .expect_err("dropping the first minute changes the workout");
    assert!(error.to_string().contains("start"), "{error}");
}

#[test]
fn an_unrecognized_mrc_setting_is_refused() {
    let text = "[COURSE HEADER]\nUNKNOWN_SETTING = 1\n[END COURSE HEADER]\n[COURSE DATA]\n0 50\n1 50\n[END COURSE DATA]\n";

    let error = import_workout(Format::Mrc, text, "Example", None)
        .expect_err("an unrecognized setting cannot be preserved");
    assert!(error.to_string().contains("line"), "{error}");
}

#[test]
fn an_mrc_with_watt_columns_is_refused() {
    let text = "[COURSE HEADER]\nMINUTES WATTS\n[END COURSE HEADER]\n[COURSE DATA]\n0 100\n1 100\n[END COURSE DATA]\n";
    let error = import_workout(Format::Mrc, text, "Example", None)
        .expect_err("watt targets must not be read as FTP percentages");
    assert!(error.to_string().contains("unit"), "{error}");
}

#[test]
fn a_zwo_warmup_keeps_its_purpose() {
    let text = r#"<workout_file><name>Example</name><workout>
        <Warmup Duration="60" PowerLow="0.5" PowerHigh="0.8"/>
    </workout></workout_file>"#;
    let imported = import_workout(Format::Zwo, text, "Example", None).unwrap();
    assert_eq!(
        imported.workout.blocks[0].purpose(),
        Some(flywheel_core::Purpose::WarmUp)
    );
}

#[test]
fn a_zwo_step_text_event_is_refused_instead_of_dropping_the_message() {
    let text = r#"<workout_file><name>Example</name><workout>
        <SteadyState Duration="60" Power="0.5"><textevent timeoffset="30" message="Go"/></SteadyState>
    </workout></workout_file>"#;

    let error = import_workout(Format::Zwo, text, "Example", None)
        .expect_err("a text event cannot be represented faithfully");
    match error {
        ImportError::Unrepresentable { reason } => {
            assert_eq!(reason, "1 text event was left out.");
        }
        other => panic!("expected an unrepresentable file, got {other:?}"),
    }
}
