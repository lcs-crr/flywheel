//! The ZWO workout files: what Flywheel writes, what it reads back, and how the names of imported workouts are kept apart.

use flywheel_core::{
    Block, Format, ImportError, ImportNote, ImportedWorkout, MAX_FILE_BYTES, PatternPart, Purpose,
    Workout, export_workout, import_workout, unique_name,
};

#[test]
fn a_steady_block_is_written_as_a_steady_state_element_with_its_fraction_of_ftp() {
    let mut workout = Workout::new("Test Workout A").unwrap();
    workout.add_block(Block::steady(55, 300).unwrap()).unwrap();
    assert_eq!(
        export_workout(Format::Zwo, &workout, None)
            .expect("ZWO export")
            .text,
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<workout_file>\n",
            "  <name>Test Workout A</name>\n",
            "  <sportType>bike</sportType>\n",
            "  <workout>\n",
            "    <SteadyState Duration=\"300\" Power=\"0.55\"/>\n",
            "  </workout>\n",
            "</workout_file>\n",
        )
    );
}

/// A workout with the given blocks, named "Test Workout A".
fn workout_with(blocks: &[Block]) -> Workout {
    let mut workout = Workout::new("Test Workout A").unwrap();
    for block in blocks {
        workout.add_block(block.clone()).unwrap();
    }
    workout
}

/// The `<workout>` element lines of a file written for `blocks`, between its tags.
fn written_blocks(blocks: &[Block]) -> String {
    let text = export_workout(Format::Zwo, &workout_with(blocks), None)
        .expect("ZWO export")
        .text;
    let start = text.find("  <workout>\n").unwrap() + "  <workout>\n".len();
    let end = text.find("  </workout>\n").unwrap();
    text[start..end].to_string()
}

#[test]
fn a_rising_ramp_preserves_its_unlabelled_purpose() {
    assert_eq!(
        written_blocks(&[Block::ramp(50, 90, 600).unwrap()]),
        "    <Ramp Duration=\"600\" PowerLow=\"0.5\" PowerHigh=\"0.9\"/>\n"
    );
}

#[test]
fn a_falling_ramp_preserves_its_unlabelled_purpose() {
    assert_eq!(
        written_blocks(&[Block::ramp(90, 50, 600).unwrap()]),
        "    <Ramp Duration=\"600\" PowerLow=\"0.9\" PowerHigh=\"0.5\"/>\n"
    );
}

#[test]
fn a_flat_ramp_is_written_with_equal_ends() {
    assert_eq!(
        written_blocks(&[Block::ramp(70, 70, 120).unwrap()]),
        "    <Ramp Duration=\"120\" PowerLow=\"0.7\" PowerHigh=\"0.7\"/>\n"
    );
}

#[test]
fn an_intervals_block_is_written_as_intervals_t_even_with_no_rest() {
    assert_eq!(
        written_blocks(&[Block::intervals(3, 110, 60, 50, 0).unwrap()]),
        "    <IntervalsT Repeat=\"3\" OnDuration=\"60\" OffDuration=\"0\" OnPower=\"1.1\" OffPower=\"0.5\"/>\n"
    );
}

#[test]
fn a_free_ride_block_is_written_as_free_ride_with_its_duration() {
    assert_eq!(
        written_blocks(&[Block::free_ride(300).unwrap()]),
        "    <FreeRide Duration=\"300\"/>\n"
    );
}

#[test]
fn a_four_kind_workout_is_written_in_block_order() {
    let text = export_workout(
        Format::Zwo,
        &workout_with(&[
            Block::steady(55, 300).unwrap(),
            Block::ramp(50, 90, 600).unwrap(),
            Block::ramp(90, 50, 600).unwrap(),
            Block::intervals(3, 110, 60, 50, 0).unwrap(),
            Block::free_ride(300).unwrap(),
        ]),
        None,
    )
    .expect("ZWO export")
    .text;
    assert_eq!(
        text,
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<workout_file>\n",
            "  <name>Test Workout A</name>\n",
            "  <sportType>bike</sportType>\n",
            "  <workout>\n",
            "    <SteadyState Duration=\"300\" Power=\"0.55\"/>\n",
            "    <Ramp Duration=\"600\" PowerLow=\"0.5\" PowerHigh=\"0.9\"/>\n",
            "    <Ramp Duration=\"600\" PowerLow=\"0.9\" PowerHigh=\"0.5\"/>\n",
            "    <IntervalsT Repeat=\"3\" OnDuration=\"60\" OffDuration=\"0\" OnPower=\"1.1\" OffPower=\"0.5\"/>\n",
            "    <FreeRide Duration=\"300\"/>\n",
            "  </workout>\n",
            "</workout_file>\n",
        )
    );
}

#[test]
fn a_percent_is_written_as_a_fraction_with_at_most_two_decimals() {
    assert_eq!(
        written_blocks(&[
            Block::steady(5, 60).unwrap(),
            Block::steady(50, 60).unwrap(),
            Block::steady(100, 60).unwrap(),
            Block::steady(105, 60).unwrap(),
            Block::steady(300, 60).unwrap(),
        ]),
        concat!(
            "    <SteadyState Duration=\"60\" Power=\"0.05\"/>\n",
            "    <SteadyState Duration=\"60\" Power=\"0.5\"/>\n",
            "    <SteadyState Duration=\"60\" Power=\"1\"/>\n",
            "    <SteadyState Duration=\"60\" Power=\"1.05\"/>\n",
            "    <SteadyState Duration=\"60\" Power=\"3\"/>\n",
        )
    );
}

#[test]
fn a_name_and_a_description_are_written_with_their_markup_characters_escaped() {
    let mut workout = Workout::new("A & B <C>").unwrap();
    workout.set_description("Easy & \"fun\"");
    let text = export_workout(Format::Zwo, &workout, None)
        .expect("ZWO export")
        .text;
    assert!(
        text.contains("  <name>A &amp; B &lt;C&gt;</name>\n"),
        "{text}"
    );
    assert!(text.contains("  <description>Easy &amp; "), "{text}");
}

/// A file with the given name element and workout body, as a Zwift file has them.
fn zwo_file(name: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<workout_file>\n  <name>{name}</name>\n  <workout>\n{body}  </workout>\n</workout_file>\n"
    )
}

/// Reads `text` as a ZWO file, with "File Name" as the name of the file.
fn read(text: &str) -> ImportedWorkout {
    import_workout(Format::Zwo, text, "File Name", None).unwrap()
}

#[test]
fn a_four_kind_workout_survives_a_round_trip_with_no_notes() {
    let mut original = workout_with(&[
        Block::steady(55, 300).unwrap(),
        Block::ramp(50, 90, 600).unwrap(),
        Block::ramp(90, 50, 600).unwrap(),
        Block::intervals(3, 110, 60, 50, 0).unwrap(),
        Block::free_ride(300).unwrap(),
    ]);
    original.set_description("Four kinds");
    let imported = read(
        &export_workout(Format::Zwo, &original, None)
            .expect("ZWO export")
            .text,
    );
    assert_eq!(imported.workout.name, original.name);
    assert_eq!(imported.workout.description, "Four kinds");
    assert_eq!(imported.workout.blocks, original.blocks);
    assert_eq!(imported.notes, Vec::<ImportNote>::new());
}

#[test]
fn every_element_kind_is_read_as_its_block() {
    let imported = read(&zwo_file(
        "Test Workout A",
        concat!(
            "    <SteadyState Duration=\"300\" Power=\"0.55\"/>\n",
            "    <SolidState Duration=\"120\" Power=\"0.8\"/>\n",
            "    <Warmup Duration=\"600\" PowerLow=\"0.5\" PowerHigh=\"0.9\"/>\n",
            "    <Cooldown Duration=\"600\" PowerLow=\"0.9\" PowerHigh=\"0.5\"/>\n",
            "    <Ramp Duration=\"60\" PowerLow=\"0.5\" PowerHigh=\"0.75\"/>\n",
            "    <IntervalsT Repeat=\"3\" OnDuration=\"60\" OffDuration=\"30\" OnPower=\"1.1\" OffPower=\"0.5\"/>\n",
            "    <FreeRide Duration=\"300\"/>\n",
        ),
    ));
    assert_eq!(
        imported.workout.blocks,
        vec![
            Block::steady(55, 300).unwrap(),
            Block::steady(80, 120).unwrap(),
            Block::labelled_ramp(Purpose::WarmUp, 50, 90, 600).unwrap(),
            Block::labelled_ramp(Purpose::CoolDown, 90, 50, 600).unwrap(),
            Block::ramp(50, 75, 60).unwrap(),
            Block::intervals(3, 110, 60, 50, 30).unwrap(),
            Block::free_ride(300).unwrap(),
        ]
    );
    assert_eq!(imported.notes, Vec::<ImportNote>::new());
}

#[test]
fn a_timed_text_event_is_refused() {
    let text = zwo_file(
        "Example",
        r#"<SteadyState Duration="60" Power="0.5"><textevent timeoffset="30" message="Go"/></SteadyState>"#,
    );
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("text"), "{error}");
}

#[test]
fn the_name_and_description_are_read_trimmed() {
    let text = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<workout_file>\n  <name>  Test Workout A  </name>\n  <description>  Easy day  </description>\n  <workout>\n    <FreeRide Duration=\"60\"/>\n  </workout>\n</workout_file>\n";
    let imported = read(text);
    assert_eq!(imported.workout.name, "Test Workout A");
    assert_eq!(imported.workout.description, "Easy day");
    assert_eq!(imported.notes, Vec::<ImportNote>::new());
}

/// The one block of a file that holds `elements` inside its workout.
fn read_blocks(elements: &str) -> Vec<Block> {
    read(&zwo_file("Test Workout A", elements)).workout.blocks
}

#[test]
fn power_above_the_limit_is_refused() {
    let text = zwo_file("Example", r#"<SteadyState Duration="60" Power="3.5"/>"#);
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("power"), "{error}");
}

#[test]
fn zero_power_is_refused() {
    let text = zwo_file("Example", r#"<SteadyState Duration="60" Power="0"/>"#);
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("power"), "{error}");
}

#[test]
fn fractional_percent_power_is_refused() {
    let text = zwo_file("Example", r#"<SteadyState Duration="60" Power="0.755"/>"#);
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("power"), "{error}");
}

#[test]
fn zero_duration_is_refused() {
    let text = zwo_file("Example", r#"<FreeRide Duration="0"/>"#);
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("duration"), "{error}");
}

#[test]
fn duration_over_six_hours_is_refused() {
    let text = zwo_file("Example", r#"<FreeRide Duration="30000"/>"#);
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("duration"), "{error}");
}

#[test]
fn fractional_seconds_are_refused() {
    let text = zwo_file("Example", r#"<FreeRide Duration="59.5"/>"#);
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("duration"), "{error}");
}

#[test]
fn repeat_count_outside_limits_is_refused() {
    let text = zwo_file(
        "Example",
        r#"<IntervalsT Repeat="150" OnDuration="60" OffDuration="30" OnPower="1.1" OffPower="0.5"/>"#,
    );
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("repeat"), "{error}");
}

#[test]
fn a_missing_repeat_is_one_repetition_with_no_note() {
    let imported = read(&zwo_file(
        "Test Workout A",
        "    <IntervalsT OnDuration=\"60\" OffDuration=\"30\" OnPower=\"1.1\" OffPower=\"0.5\"/>\n",
    ));
    assert_eq!(
        imported.workout.blocks,
        vec![Block::intervals(1, 110, 60, 50, 30).unwrap()]
    );
    assert_eq!(imported.notes, Vec::<ImportNote>::new());
}

#[test]
fn a_cadence_range_is_refused_when_it_cannot_be_represented() {
    let text = zwo_file(
        "Example",
        r#"<SteadyState Duration="60" Power="0.5" CadenceLow="80" CadenceHigh="100"/>"#,
    );
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("cadence"), "{error}");
}

#[test]
fn text_events_are_refused() {
    let text = zwo_file(
        "Example",
        r#"<FreeRide Duration="60"/><textevent timeoffset="30" message="Hold"/>"#,
    );
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("text"), "{error}");
}

#[test]
fn unknown_elements_are_refused() {
    let text = zwo_file(
        "Example",
        r#"<Surprise Duration="60"/><FreeRide Duration="60"/>"#,
    );
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("element"), "{error}");
}

#[test]
fn unrecognized_settings_are_refused() {
    let text = zwo_file(
        "Example",
        r#"<FreeRide Duration="60" FlatRoad="0" pace="0" Zone="2" show_avg="1"/>"#,
    );
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("setting"), "{error}");
}

#[test]
fn a_cooldown_falls_from_its_power_low_to_its_power_high() {
    assert_eq!(
        read_blocks("    <Cooldown Duration=\"30\" PowerLow=\"1\" PowerHigh=\"0.25\"/>\n"),
        vec![Block::labelled_ramp(Purpose::CoolDown, 100, 25, 30).unwrap()]
    );
}

#[test]
fn a_warmup_rises_from_its_power_low_to_its_power_high() {
    assert_eq!(
        read_blocks("    <Warmup Duration=\"30\" PowerLow=\"0.5\" PowerHigh=\"1.5\"/>\n"),
        vec![Block::labelled_ramp(Purpose::WarmUp, 50, 150, 30).unwrap()]
    );
}

#[test]
fn a_warmup_without_a_power_high_is_flat_at_its_power_low() {
    assert_eq!(
        read_blocks("    <Warmup Duration=\"120\" PowerLow=\"0.5\"/>\n"),
        vec![Block::labelled_ramp(Purpose::WarmUp, 50, 50, 120).unwrap()]
    );
}

#[test]
fn repeats_exceeding_six_hours_are_refused() {
    let text = zwo_file(
        "Example",
        r#"<IntervalsT Repeat="10" OnDuration="3000" OffDuration="0" OnPower="1.1" OffPower="0.5"/>"#,
    );
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("repeat"), "{error}");
}

#[test]
fn a_repetition_over_six_hours_is_refused() {
    let text = zwo_file(
        "Example",
        r#"<IntervalsT Repeat="2" OnDuration="21600" OffDuration="1" OnPower="1.1" OffPower="0.5"/><FreeRide Duration="60"/>"#,
    );
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("block"), "{error}");
}

#[test]
fn a_workout_over_six_hours_is_refused() {
    let text = zwo_file(
        "Example",
        r#"<FreeRide Duration="7200"/><FreeRide Duration="7200"/><FreeRide Duration="7200"/><FreeRide Duration="7200"/>"#,
    );
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("block"), "{error}");
}

#[test]
fn a_file_with_no_readable_block_is_refused() {
    assert_eq!(
        import_workout(
            Format::Zwo,
            &zwo_file("Test Workout A", ""),
            "File Name",
            None
        ),
        Err(ImportError::NoBlocks)
    );
    assert_eq!(
        import_workout(
            Format::Zwo,
            &zwo_file("Test Workout A", "    <Surprise Duration=\"60\"/>\n"),
            "File Name",
            None
        ),
        Err(ImportError::NoBlocks)
    );
}

#[test]
fn an_invalid_power_is_refused() {
    let text = zwo_file(
        "Example",
        r#"<SteadyState Duration="60" Power="abc"/><FreeRide Duration="60"/>"#,
    );
    let error = import_workout(Format::Zwo, &text, "Example", None)
        .expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("element"), "{error}");
}

#[test]
fn a_name_longer_than_100_characters_is_cut_and_trimmed_with_a_note() {
    let long = format!("{} {}", "A".repeat(99), "B".repeat(10));
    let imported = read(&zwo_file(&long, "    <FreeRide Duration=\"60\"/>\n"));
    assert_eq!(imported.workout.name, "A".repeat(99));
    assert_eq!(imported.notes, vec![ImportNote::NameCut]);
}

#[test]
fn a_name_of_exactly_100_characters_is_kept_with_no_note() {
    let name = "A".repeat(100);
    let imported = read(&zwo_file(&name, "    <FreeRide Duration=\"60\"/>\n"));
    assert_eq!(imported.workout.name, name);
    assert!(imported.notes.is_empty(), "notes: {:?}", imported.notes);
}

#[test]
fn a_missing_name_with_no_file_name_is_called_imported_workout() {
    let text = "<workout_file><workout><FreeRide Duration=\"60\"/></workout></workout_file>";
    let imported = import_workout(Format::Zwo, text, "", None).unwrap();
    assert_eq!(imported.workout.name, "Imported workout");
    assert_eq!(imported.notes, vec![ImportNote::NameMissing]);
}

#[test]
fn names_with_markup_characters_survive_a_round_trip() {
    let mut original = Workout::new("A & B <C> \"D\" 'E'").unwrap();
    original.add_block(Block::free_ride(60).unwrap()).unwrap();
    let imported = read(
        &export_workout(Format::Zwo, &original, None)
            .expect("ZWO export")
            .text,
    );
    assert_eq!(imported.workout.name, "A & B <C> \"D\" 'E'");
}

#[test]
fn entity_and_character_references_in_a_name_are_read() {
    let text = "<workout_file><name>Fish &amp; Chips &#65;</name><workout><FreeRide Duration=\"60\"/></workout></workout_file>";
    assert_eq!(read(text).workout.name, "Fish & Chips A");
}

#[test]
fn a_byte_order_mark_before_the_file_is_skipped() {
    let text = format!(
        "\u{feff}{}",
        zwo_file("Test Workout A", "    <FreeRide Duration=\"60\"/>\n")
    );
    assert_eq!(read(&text).workout.name, "Test Workout A");
}

#[test]
fn text_or_references_outside_the_root_element_are_not_xml() {
    let body = "<workout_file><workout><FreeRide Duration=\"60\"/></workout></workout_file>";
    for text in [
        format!("junk{body}"),
        format!("{body}junk"),
        format!("&amp;{body}"),
        format!("<![CDATA[junk]]>{body}"),
    ] {
        assert_eq!(
            import_workout(Format::Zwo, &text, "File Name", None),
            Err(ImportError::NotXml),
            "accepted: {text}"
        );
    }
}

#[test]
fn malformed_truncated_and_mismatched_xml_is_not_xml() {
    let good = zwo_file("Test Workout A", "    <FreeRide Duration=\"60\"/>\n");
    let truncated = &good[..good.len() / 2];
    let mismatched = "<workout_file><name>x</workout_file>";
    let duplicate_attribute = zwo_file(
        "Test Workout A",
        "    <FreeRide Duration=\"60\" Duration=\"90\"/>\n",
    );
    let unknown_entity = zwo_file("Fish &nbsp; Chips", "    <FreeRide Duration=\"60\"/>\n");
    for text in [truncated, mismatched, &duplicate_attribute, &unknown_entity] {
        assert_eq!(
            import_workout(Format::Zwo, text, "File Name", None),
            Err(ImportError::NotXml),
            "{text}"
        );
    }
}

#[test]
fn a_file_whose_root_is_not_workout_file_is_refused() {
    let text = "<plan><workout><FreeRide Duration=\"60\"/></workout></plan>";
    assert_eq!(
        import_workout(Format::Zwo, text, "File Name", None),
        Err(ImportError::WrongRoot)
    );
}

#[test]
fn a_file_over_two_mebibytes_is_refused_before_it_is_read() {
    let text = " ".repeat(MAX_FILE_BYTES + 1);
    assert_eq!(
        import_workout(Format::Zwo, &text, "File Name", None),
        Err(ImportError::TooLarge)
    );
}

#[test]
fn a_file_of_exactly_the_size_limit_is_read() {
    let valid = zwo_file(
        "Test Workout A",
        "    <SteadyState Duration=\"300\" Power=\"0.55\"/>\n",
    );
    let padding = " ".repeat(MAX_FILE_BYTES - valid.len());
    let text = valid.replacen("<workout_file>", &format!("<workout_file>{padding}"), 1);
    assert_eq!(text.len(), MAX_FILE_BYTES);
    assert_eq!(read(&text).workout.name, "Test Workout A");
}

#[test]
fn deeply_nested_unknown_elements_are_refused_and_excessive_depth_has_a_limit() {
    let nested = |levels: usize| {
        format!(
            "<workout_file><workout><SteadyState Duration=\"300\" Power=\"0.55\">{}{}</SteadyState></workout></workout_file>",
            "<a>".repeat(levels),
            "</a>".repeat(levels)
        )
    };
    assert!(matches!(
        import_workout(Format::Zwo, &nested(29), "Example", None),
        Err(ImportError::Unrepresentable { .. })
    ));
    assert_eq!(
        import_workout(Format::Zwo, &nested(30), "Example", None),
        Err(ImportError::TooDeep)
    );
}

#[test]
fn elements_nested_too_deeply_are_refused() {
    let text = format!("{}{}", "<a>".repeat(40), "</a>".repeat(40));
    assert_eq!(
        import_workout(Format::Zwo, &text, "File Name", None),
        Err(ImportError::TooDeep)
    );
}

#[test]
fn a_document_with_a_doctype_is_refused_so_its_entities_are_never_read() {
    let text = "<!DOCTYPE workout_file [<!ENTITY boom \"boom\">]>\n<workout_file><name>&boom;</name><workout><FreeRide Duration=\"60\"/></workout></workout_file>";
    assert_eq!(
        import_workout(Format::Zwo, text, "File Name", None),
        Err(ImportError::DocType)
    );
}

#[test]
fn each_note_says_what_changed_with_its_count() {
    assert_eq!(
        ImportNote::PowerClamped(1).to_string(),
        "1 power target was held within 1% to 300% of FTP."
    );
    assert_eq!(
        ImportNote::PowerClamped(2).to_string(),
        "2 power targets were held within 1% to 300% of FTP."
    );
    assert_eq!(
        ImportNote::TextDropped(2).to_string(),
        "2 text events were left out."
    );
    assert_eq!(
        ImportNote::TooLongDropped(1).to_string(),
        "1 block was left out, as the workout would pass six hours."
    );
    assert_eq!(
        ImportNote::NameCut.to_string(),
        "The name was cut to 100 characters."
    );
}

#[test]
fn a_format_names_the_extension_of_its_files() {
    assert_eq!(Format::Zwo.extension(), "zwo");
}

#[test]
fn a_name_is_kept_when_no_other_workout_has_it() {
    assert_eq!(unique_name("Test Workout A", ["Other"]), "Test Workout A");
    assert_eq!(
        unique_name("Test Workout A", Vec::<&str>::new()),
        "Test Workout A"
    );
}

#[test]
fn a_clashing_name_gets_the_first_free_number_in_brackets() {
    assert_eq!(
        unique_name("Test Workout A", ["Test Workout A"]),
        "Test Workout A (2)"
    );
    assert_eq!(
        unique_name("Test Workout A", ["Test Workout A", "Test Workout A (2)"]),
        "Test Workout A (3)"
    );
    assert_eq!(
        unique_name("Test Workout A", ["Test Workout A", "Test Workout A (3)"]),
        "Test Workout A (2)"
    );
}

#[test]
fn a_clash_ignores_case() {
    assert_eq!(
        unique_name("Test Workout A", ["test WORKOUT a"]),
        "Test Workout A (2)"
    );
}

#[test]
fn a_name_of_100_characters_is_shortened_so_the_number_still_fits() {
    let name = "A".repeat(100);
    let renamed = unique_name(&name, [name.as_str()]);
    assert_eq!(renamed, format!("{} (2)", "A".repeat(96)));
    assert_eq!(renamed.chars().count(), 100);
}

#[test]
fn a_missing_or_blank_name_takes_the_file_name_with_a_note() {
    let body = "    <FreeRide Duration=\"60\"/>\n";
    let missing = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<workout_file>\n  <workout>\n    <FreeRide Duration=\"60\"/>\n  </workout>\n</workout_file>\n";
    for text in [missing.to_string(), zwo_file("   ", body)] {
        let imported = read(&text);
        assert_eq!(imported.workout.name, "File Name");
        assert_eq!(imported.notes, vec![ImportNote::NameMissing]);
    }
}

#[test]
fn a_stepped_ramp_up_is_refused_by_zwo() {
    let workout = workout_with(&[Block::stepped_ramp(60, 90, 4, 60).unwrap()]);
    assert_eq!(
        export_workout(Format::Zwo, &workout, None),
        Err(flywheel_core::ExportError::SteppedRamp)
    );
}

#[test]
fn a_stepped_ramp_down_is_refused_by_zwo() {
    let workout = workout_with(&[Block::stepped_ramp(90, 60, 4, 60).unwrap()]);
    assert_eq!(
        export_workout(Format::Zwo, &workout, None),
        Err(flywheel_core::ExportError::SteppedRamp)
    );
}

#[test]
fn a_pattern_is_refused_by_zwo() {
    let part = |target_percent, duration_secs| PatternPart {
        target_percent,
        duration_secs,
    };
    let workout = workout_with(&[Block::pattern(2, &[part(90, 180), part(55, 180)]).unwrap()]);
    assert_eq!(
        export_workout(Format::Zwo, &workout, None),
        Err(flywheel_core::ExportError::Repeat)
    );
}

#[test]
fn an_attribute_with_no_digits_refuses_the_import_instead_of_dropping_its_element() {
    for power in ["", "."] {
        let body = format!(
            "    <SteadyState Duration=\"300\" Power=\"{power}\"/>\n    <FreeRide Duration=\"60\"/>\n"
        );
        let error = import_workout(
            Format::Zwo,
            &zwo_file("Test Workout A", &body),
            "File Name",
            None,
        )
        .expect_err("an element that cannot be read cannot be left out silently");
        assert!(
            error
                .to_string()
                .contains("1 unreadable element was left out."),
            "{power:?}: {error}"
        );
    }
}

#[test]
fn a_name_written_as_cdata_is_read_as_its_text() {
    let text = "<workout_file><name><![CDATA[Test Workout A]]></name><workout><FreeRide Duration=\"60\"/></workout></workout_file>";
    let imported = read(text);
    assert_eq!(imported.workout.name, "Test Workout A");
    assert_eq!(imported.notes, Vec::new());
}

#[test]
fn a_document_with_no_root_or_with_two_roots_is_not_xml() {
    for text in [
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<workout_file/><workout_file/>",
    ] {
        assert_eq!(
            import_workout(Format::Zwo, text, "File Name", None),
            Err(ImportError::NotXml),
            "{text}"
        );
    }
}
