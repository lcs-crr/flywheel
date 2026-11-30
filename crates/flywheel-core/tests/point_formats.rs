//! The MRC and ERG workout files: what Flywheel writes, what it reads back, and the conversion between percent of FTP and watts.

use flywheel_core::{
    Block, ExportError, Format, Ftp, ImportError, ImportNote, ImportedWorkout, MAX_FILE_BYTES,
    PatternPart, Workout, export_workout, import_workout,
};

/// The expected text of an MRC file named `name` whose data rows are `rows`, each without its line break.
fn mrc_expected(name: &str, rows: &[&str]) -> String {
    let mut text = format!(
        "[COURSE HEADER]\nVERSION = 2\nUNITS = ENGLISH\nDESCRIPTION = {name}\nFILE NAME = {name}.mrc\nMINUTES PERCENT\n[END COURSE HEADER]\n[COURSE DATA]\n"
    );
    for row in rows {
        text.push_str(row);
        text.push('\n');
    }
    text.push_str("[END COURSE DATA]\n");
    text
}

/// The expected text of an ERG file named `name` at `ftp` watts whose data rows are `rows`, each without its line break.
fn erg_expected(name: &str, ftp: u32, rows: &[&str]) -> String {
    let mut text = format!(
        "[COURSE HEADER]\nVERSION = 2\nUNITS = ENGLISH\nDESCRIPTION = {name}\nFILE NAME = {name}.erg\nFTP = {ftp}\nMINUTES WATTS\n[END COURSE HEADER]\n[COURSE DATA]\n"
    );
    for row in rows {
        text.push_str(row);
        text.push('\n');
    }
    text.push_str("[END COURSE DATA]\n");
    text
}

/// A workout named "Test Workout A" with the given blocks.
fn workout_with(blocks: &[Block]) -> Workout {
    let mut workout = Workout::new("Test Workout A").unwrap();
    for block in blocks {
        workout.add_block(block.clone()).unwrap();
    }
    workout
}

fn ftp(watts: i64) -> Ftp {
    Ftp::new(watts).unwrap()
}

#[test]
fn a_steady_block_is_written_as_two_points_at_its_percent_of_ftp() {
    let workout = workout_with(&[Block::steady(55, 300).unwrap()]);
    assert_eq!(
        export_workout(Format::Mrc, &workout, None)
            .expect("MRC export")
            .text,
        concat!(
            "[COURSE HEADER]\n",
            "VERSION = 2\n",
            "UNITS = ENGLISH\n",
            "DESCRIPTION = Test Workout A\n",
            "FILE NAME = Test Workout A.mrc\n",
            "MINUTES PERCENT\n",
            "[END COURSE HEADER]\n",
            "[COURSE DATA]\n",
            "0.00\t55.00\n",
            "5.00\t55.00\n",
            "[END COURSE DATA]\n",
        )
    );
}

#[test]
fn a_ramp_block_is_written_from_its_start_percent_to_its_end_percent() {
    let workout = workout_with(&[Block::ramp(50, 100, 300).unwrap()]);
    assert_eq!(
        export_workout(Format::Mrc, &workout, None)
            .expect("MRC export")
            .text,
        mrc_expected("Test Workout A", &["0.00\t50.00", "5.00\t100.00"])
    );
}

#[test]
fn a_workout_of_several_blocks_is_written_in_order_with_a_step_where_the_power_changes() {
    let workout = workout_with(&[
        Block::steady(50, 300).unwrap(),
        Block::ramp(50, 100, 300).unwrap(),
        Block::steady(120, 600).unwrap(),
    ]);
    assert_eq!(
        export_workout(Format::Mrc, &workout, None)
            .expect("MRC export")
            .text,
        mrc_expected(
            "Test Workout A",
            &[
                "0.00\t50.00",
                "5.00\t50.00",
                "10.00\t100.00",
                "10.00\t120.00",
                "20.00\t120.00",
            ],
        )
    );
}

#[test]
fn mrc_refuses_intervals() {
    let workout = workout_with(&[Block::intervals(3, 110, 60, 50, 30).unwrap()]);
    assert_eq!(
        export_workout(Format::Mrc, &workout, None),
        Err(ExportError::Repeat)
    );
}

#[test]
fn mrc_refuses_intervals_without_rest() {
    let workout = workout_with(&[Block::intervals(3, 110, 60, 50, 0).unwrap()]);
    assert_eq!(
        export_workout(Format::Mrc, &workout, None),
        Err(ExportError::Repeat)
    );
}

#[test]
fn a_workout_with_a_free_ride_block_is_refused_as_mrc() {
    let workout = workout_with(&[
        Block::steady(55, 300).unwrap(),
        Block::free_ride(600).unwrap(),
    ]);
    assert_eq!(
        export_workout(Format::Mrc, &workout, None),
        Err(ExportError::FreeRideBlock)
    );
}

#[test]
fn a_workout_with_a_free_ride_block_is_refused_as_erg_even_with_an_ftp() {
    let workout = workout_with(&[Block::free_ride(600).unwrap()]);
    assert_eq!(
        export_workout(Format::Erg, &workout, Some(ftp(200))),
        Err(ExportError::FreeRideBlock)
    );
}

#[test]
fn a_free_ride_block_is_reported_before_a_missing_ftp_for_erg() {
    let workout = workout_with(&[Block::free_ride(600).unwrap()]);
    assert_eq!(
        export_workout(Format::Erg, &workout, None),
        Err(ExportError::FreeRideBlock)
    );
}

#[test]
fn an_erg_file_gives_watts_at_the_current_ftp_and_names_that_ftp_in_its_header() {
    let workout = workout_with(&[Block::steady(55, 300).unwrap()]);
    assert_eq!(
        export_workout(Format::Erg, &workout, Some(ftp(200)))
            .expect("ERG export")
            .text,
        erg_expected("Test Workout A", 200, &["0.00\t110", "5.00\t110"])
    );
}

#[test]
fn an_erg_ramp_is_written_in_watts_from_its_start_to_its_end() {
    let workout = workout_with(&[Block::ramp(50, 100, 300).unwrap()]);
    assert_eq!(
        export_workout(Format::Erg, &workout, Some(ftp(250)))
            .expect("ERG export")
            .text,
        erg_expected("Test Workout A", 250, &["0.00\t125", "5.00\t250"])
    );
}

#[test]
fn erg_watts_preserve_fractional_targets() {
    let workout = workout_with(&[Block::steady(3, 60).unwrap()]);
    assert_eq!(
        export_workout(Format::Erg, &workout, Some(ftp(150)))
            .expect("ERG export")
            .text,
        erg_expected("Test Workout A", 150, &["0.00\t4.50", "1.00\t4.50"])
    );
}

#[test]
fn an_erg_file_is_refused_without_an_ftp() {
    let workout = workout_with(&[Block::steady(55, 300).unwrap()]);
    assert_eq!(
        export_workout(Format::Erg, &workout, None),
        Err(ExportError::FtpNeeded)
    );
}

#[test]
fn the_refusals_say_what_the_rider_should_do() {
    assert_eq!(
        ExportError::FreeRideBlock.to_string(),
        "This workout has a free-ride block, which MRC and ERG files cannot hold. Use ZWO to export it."
    );
    assert_eq!(
        ExportError::FtpNeeded.to_string(),
        "Set your FTP in Preferences to export an ERG file."
    );
}

#[test]
fn tabs_and_line_breaks_in_a_name_are_written_as_spaces() {
    let mut workout = Workout::new("Test\tWorkout\nA").unwrap();
    workout.add_block(Block::steady(55, 300).unwrap()).unwrap();
    assert_eq!(
        export_workout(Format::Mrc, &workout, None)
            .expect("MRC export")
            .text,
        mrc_expected("Test Workout A", &["0.00\t55.00", "5.00\t55.00"])
    );
}

#[test]
fn a_format_is_found_from_its_extension_without_case() {
    assert_eq!(Format::from_extension("mrc"), Some(Format::Mrc));
    assert_eq!(Format::from_extension("MRC"), Some(Format::Mrc));
    assert_eq!(Format::from_extension("Erg"), Some(Format::Erg));
    assert_eq!(Format::from_extension("zwo"), Some(Format::Zwo));
    assert_eq!(Format::from_extension("txt"), None);
    assert_eq!(Format::from_extension(""), None);
}

#[test]
fn a_format_names_its_extension_and_its_label() {
    assert_eq!(Format::Mrc.extension(), "mrc");
    assert_eq!(Format::Mrc.label(), "Mac/PC MRC workout (.mrc)");
    assert_eq!(Format::Erg.extension(), "erg");
    assert_eq!(Format::Erg.label(), "ERG workout, watts (.erg)");
    assert_eq!(Format::Zwo.label(), "Zwift workout (.zwo)");
}

/// Reads an MRC file named "Test Workout A" whose data rows are `rows`, with the fallback name "File Name".
fn read_mrc(rows: &[&str]) -> Result<ImportedWorkout, ImportError> {
    import_workout(
        Format::Mrc,
        &mrc_expected("Test Workout A", rows),
        "File Name",
        None,
    )
}

/// The blocks of an imported workout, in order.
fn blocks_of(imported: &ImportedWorkout) -> Vec<Block> {
    imported.workout.blocks.clone()
}

#[test]
fn an_mrc_file_is_read_as_its_steady_ramp_and_steady_blocks_with_a_step_between_the_last_two() {
    let imported = read_mrc(&[
        "0.00\t50.00",
        "5.00\t50.00",
        "10.00\t100.00",
        "10.00\t120.00",
        "15.00\t120.00",
    ])
    .expect("the file is read");
    assert_eq!(imported.workout.name, "Test Workout A");
    assert_eq!(
        blocks_of(&imported),
        vec![
            Block::steady(50, 300).unwrap(),
            Block::ramp(50, 100, 300).unwrap(),
            Block::steady(120, 300).unwrap(),
        ]
    );
    assert_eq!(imported.notes, vec![]);
}

#[test]
fn equal_power_points_in_a_row_merge_into_one_steady_block() {
    let imported = read_mrc(&["0.00\t50.00", "5.00\t50.00", "10.00\t50.00"]).unwrap();
    assert_eq!(blocks_of(&imported), vec![Block::steady(50, 600).unwrap()]);
}

#[test]
fn a_step_leaves_no_block_and_the_next_block_starts_at_the_power_after_the_step() {
    let imported = read_mrc(&[
        "0.00\t50.00",
        "5.00\t100.00",
        "5.00\t120.00",
        "10.00\t120.00",
    ])
    .unwrap();
    assert_eq!(
        blocks_of(&imported),
        vec![
            Block::ramp(50, 100, 300).unwrap(),
            Block::steady(120, 300).unwrap(),
        ]
    );
}

#[test]
fn a_point_that_goes_back_in_time_is_refused() {
    let result = read_mrc(&["0.00\t50.00", "5.00\t50.00", "3.00\t80.00", "10.00\t50.00"]);
    let error = result.expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("point"), "{error}");
}

#[test]
fn zero_power_is_refused() {
    let result = read_mrc(&["0.00\t0.00", "5.00\t0.00"]);
    let error = result.expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("power"), "{error}");
}

#[test]
fn power_above_the_limit_is_refused() {
    let result = read_mrc(&["0.00\t400.00", "5.00\t400.00"]);
    let error = result.expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("power"), "{error}");
}

#[test]
fn fractional_power_is_refused() {
    let result = read_mrc(&["0.00\t50.50", "5.00\t50.49"]);
    let error = result.expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("power"), "{error}");
}

#[test]
fn fractional_seconds_are_refused() {
    let result = read_mrc(&["0.00\t50.00", "0.025\t50.00"]);
    let error = result.expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("duration"), "{error}");
}

#[test]
fn a_subsecond_segment_is_refused() {
    let result = read_mrc(&["0.00\t50.00", "0.008\t50.00", "5.00\t80.00"]);
    let error = result.expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("duration"), "{error}");
}

#[test]
fn a_segment_longer_than_six_hours_is_refused() {
    let result = read_mrc(&["0.00\t50.00", "400.00\t50.00"]);
    let error = result.expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("duration"), "{error}");
}

#[test]
fn a_workout_longer_than_six_hours_is_refused() {
    let result = read_mrc(&[
        "0.00\t50.00",
        "200.00\t50.00",
        "200.00\t80.00",
        "300.00\t80.00",
        "300.00\t100.00",
        "400.00\t100.00",
    ]);
    let error = result.expect_err("the workout must be imported without changes");
    assert!(error.to_string().contains("block"), "{error}");
}

/// An ERG file at `ftp` watts whose data rows are `rows`, read with the rider's FTP as `current`.
fn read_erg(current: Option<Ftp>, text: &str) -> Result<ImportedWorkout, ImportError> {
    import_workout(Format::Erg, text, "File Name", current)
}

#[test]
fn a_file_with_no_header_is_read_from_its_data_rows_and_takes_the_fallback_name() {
    let imported = import_workout(Format::Mrc, "0.00\t50.00\n5.00\t50.00\n", "File Name", None)
        .expect("the file is read");
    assert_eq!(imported.workout.name, "File Name");
    assert_eq!(blocks_of(&imported), vec![Block::steady(50, 300).unwrap()]);
    assert_eq!(imported.notes, vec![ImportNote::NameMissing]);
}

#[test]
fn the_header_keys_may_come_in_any_order() {
    let text = "[COURSE HEADER]\nFILE NAME = test-workout-a.mrc\nMINUTES PERCENT\nVERSION = 2\nDESCRIPTION = Test Workout A\n[END COURSE HEADER]\n[COURSE DATA]\n0.00\t50.00\n5.00\t50.00\n[END COURSE DATA]\n";
    let imported = import_workout(Format::Mrc, text, "File Name", None).unwrap();
    assert_eq!(imported.workout.name, "Test Workout A");
    assert_eq!(blocks_of(&imported), vec![Block::steady(50, 300).unwrap()]);
    assert_eq!(imported.notes, vec![]);
}

#[test]
fn extra_header_lines_comments_and_blank_lines_are_ignored() {
    let text = "; A comment line.\n\n[COURSE HEADER]\nVERSION = 2\nCOMMENT = Synthetic test file\n\nDESCRIPTION = Test Workout A\n[END COURSE HEADER]\n; A comment in the data.\n[COURSE DATA]\n0.00\t50.00\n\n5.00\t50.00\n[END COURSE DATA]\n";
    let imported = import_workout(Format::Mrc, text, "File Name", None).unwrap();
    assert_eq!(imported.workout.name, "Test Workout A");
    assert_eq!(blocks_of(&imported), vec![Block::steady(50, 300).unwrap()]);
    assert_eq!(imported.notes, vec![]);
}

#[test]
fn a_file_with_crlf_line_endings_is_read() {
    let text =
        mrc_expected("Test Workout A", &["0.00\t50.00", "5.00\t50.00"]).replace('\n', "\r\n");
    let imported = import_workout(Format::Mrc, &text, "File Name", None).unwrap();
    assert_eq!(imported.workout.name, "Test Workout A");
    assert_eq!(blocks_of(&imported), vec![Block::steady(50, 300).unwrap()]);
}

#[test]
fn keywords_and_sections_are_read_whatever_their_case() {
    let text = "[course header]\nversion = 2\ndescription = Test Workout A\nfile name = test-workout-a.mrc\nminutes percent\n[end course header]\n[Course Data]\n0.00\t50.00\n5.00\t50.00\n[end course data]\n";
    let imported = import_workout(Format::Mrc, text, "File Name", None).unwrap();
    assert_eq!(imported.workout.name, "Test Workout A");
    assert_eq!(blocks_of(&imported), vec![Block::steady(50, 300).unwrap()]);
}

#[test]
fn tabs_and_spaces_both_separate_the_columns() {
    let imported = read_mrc(&["0.00 50.00", "5.00\t50.00"]).unwrap();
    assert_eq!(blocks_of(&imported), vec![Block::steady(50, 300).unwrap()]);
}

#[test]
fn a_decimal_comma_is_refused_with_the_number_of_the_line_it_is_on() {
    let text = "[COURSE HEADER]\nDESCRIPTION = Test Workout A\n[END COURSE HEADER]\n[COURSE DATA]\n0,00\t50.00\n5.00\t50.00\n[END COURSE DATA]\n";
    assert_eq!(
        import_workout(Format::Mrc, text, "File Name", None),
        Err(ImportError::DecimalComma { line: 5 })
    );
}

#[test]
fn an_unknown_section_is_refused() {
    let text = "[COURSE DATA]\n0.00\t50.00\n[TEXT EVENT]\n1.00\t80.00\n[END TEXT EVENT]\n5.00\t50.00\n[END COURSE DATA]\n";
    let error = import_workout(Format::Mrc, text, "Example", None).unwrap_err();
    assert!(error.to_string().contains("section"), "{error}");
}

#[test]
fn an_unreadable_line_is_refused() {
    let text = "[COURSE DATA]\n0.00\t50.00\nnot a point\n5.00\t50.00\n";
    let error = import_workout(Format::Mrc, text, "Example", None).unwrap_err();
    assert!(error.to_string().contains("line"), "{error}");
}

#[test]
fn a_file_with_one_point_is_refused() {
    assert_eq!(read_mrc(&["0.00\t50.00"]), Err(ImportError::TooFewPoints));
}

#[test]
fn points_that_all_share_one_time_make_no_block_and_are_refused() {
    assert_eq!(
        read_mrc(&["0.00\t50.00", "0.00\t80.00"]),
        Err(ImportError::NoBlocks)
    );
}

#[test]
fn a_file_over_two_mebibytes_is_refused_before_it_is_read() {
    let text = "x".repeat(MAX_FILE_BYTES + 1);
    assert_eq!(
        import_workout(Format::Mrc, &text, "File Name", None),
        Err(ImportError::TooLarge)
    );
}

#[test]
fn the_name_is_the_description_then_the_file_name_then_the_fallback() {
    let described = read_mrc(&["0.00\t50.00", "5.00\t50.00"]).unwrap();
    assert_eq!(described.workout.name, "Test Workout A");

    let named = "[COURSE HEADER]\nFILE NAME = Test Workout B.mrc\n[END COURSE HEADER]\n0.00\t50.00\n5.00\t50.00\n";
    let named = import_workout(Format::Mrc, named, "Fallback", None).unwrap();
    assert_eq!(named.workout.name, "Test Workout B");
    assert_eq!(named.notes, vec![]);

    let unnamed =
        import_workout(Format::Mrc, "0.00\t50.00\n5.00\t50.00\n", "Fallback", None).unwrap();
    assert_eq!(unnamed.workout.name, "Fallback");
    assert_eq!(unnamed.notes, vec![ImportNote::NameMissing]);
}

#[test]
fn a_file_with_no_name_and_no_fallback_is_called_imported_workout() {
    let imported = import_workout(Format::Mrc, "0.00\t50.00\n5.00\t50.00\n", "", None).unwrap();
    assert_eq!(imported.workout.name, "Imported workout");
    assert_eq!(imported.notes, vec![ImportNote::NameMissing]);
}

#[test]
fn a_name_longer_than_100_characters_is_cut_with_a_note() {
    let long = "A".repeat(120);
    let text = format!(
        "[COURSE HEADER]\nDESCRIPTION = {long}\n[END COURSE HEADER]\n0.00\t50.00\n5.00\t50.00\n"
    );
    let imported = import_workout(Format::Mrc, &text, "File Name", None).unwrap();
    assert_eq!(imported.workout.name, "A".repeat(100));
    assert_eq!(imported.notes, vec![ImportNote::NameCut]);
}

#[test]
fn an_erg_file_is_read_as_percent_of_the_current_ftp_with_a_conversion_note() {
    let text = erg_expected("Test Workout A", 200, &["0.00\t110", "5.00\t110"]);
    let imported = read_erg(Some(ftp(200)), &text).unwrap();
    assert_eq!(blocks_of(&imported), vec![Block::steady(55, 300).unwrap()]);
    assert_eq!(imported.notes, vec![ImportNote::WattsConverted(200)]);
}

#[test]
fn an_erg_file_written_for_another_ftp_gets_a_second_note_naming_its_ftp() {
    let text = erg_expected("Test Workout A", 250, &["0.00\t120", "5.00\t120"]);
    let imported = read_erg(Some(ftp(200)), &text).unwrap();
    assert_eq!(blocks_of(&imported), vec![Block::steady(60, 300).unwrap()]);
    assert_eq!(
        imported.notes,
        vec![ImportNote::WattsConverted(200), ImportNote::FtpDiffers(250)]
    );
}

#[test]
fn erg_watts_that_need_percent_rounding_are_refused() {
    let text = erg_expected("Example", 200, &["0.00\t101", "5.00\t150"]);
    let error = read_erg(Some(ftp(200)), &text).unwrap_err();
    assert!(error.to_string().contains("power"), "{error}");
}

#[test]
fn zero_erg_power_is_refused() {
    let text = erg_expected("Example", 200, &["0.00\t0", "5.00\t0"]);
    let error = read_erg(Some(ftp(200)), &text).unwrap_err();
    assert!(error.to_string().contains("power"), "{error}");
}

#[test]
fn an_erg_file_without_a_header_ftp_gets_only_the_conversion_note() {
    let text = "[COURSE HEADER]\nDESCRIPTION = Test Workout A\n[END COURSE HEADER]\n[COURSE DATA]\n0.00\t110\n5.00\t110\n";
    let imported = read_erg(Some(ftp(200)), text).unwrap();
    assert_eq!(imported.notes, vec![ImportNote::WattsConverted(200)]);
}

#[test]
fn an_erg_file_is_refused_without_an_ftp_and_the_refusal_says_to_set_one() {
    let text = erg_expected("Test Workout A", 200, &["0.00\t110", "5.00\t110"]);
    assert_eq!(read_erg(None, &text), Err(ImportError::FtpNeeded));
    assert_eq!(
        ImportError::FtpNeeded.to_string(),
        "Set your FTP in Preferences to import an ERG file, because its targets are in watts."
    );
}

#[test]
fn steady_and_ramp_blocks_round_trip_through_mrc_unchanged() {
    let original = workout_with(&[
        Block::steady(50, 300).unwrap(),
        Block::ramp(50, 100, 600).unwrap(),
        Block::steady(120, 300).unwrap(),
        Block::ramp(120, 60, 300).unwrap(),
    ]);
    let text = export_workout(Format::Mrc, &original, None)
        .expect("MRC export")
        .text;
    let imported = import_workout(Format::Mrc, &text, "File Name", None).unwrap();
    assert_eq!(imported.workout.name, original.name);
    assert_eq!(imported.workout.blocks, original.blocks);
    assert_eq!(imported.notes, vec![]);
}

#[test]
fn an_erg_file_round_trips_at_an_ftp_of_250_for_percents_that_are_whole_watts() {
    let original = workout_with(&[
        Block::steady(40, 300).unwrap(),
        Block::ramp(40, 80, 300).unwrap(),
    ]);
    let text = export_workout(Format::Erg, &original, Some(ftp(250)))
        .expect("ERG export")
        .text;
    let imported = read_erg(Some(ftp(250)), &text).unwrap();
    assert_eq!(imported.workout.blocks, original.blocks);
    assert_eq!(imported.notes, vec![ImportNote::WattsConverted(250)]);
}

#[test]
fn an_erg_file_round_trips_at_an_ftp_of_200_for_percents_that_are_whole_watts() {
    let original = workout_with(&[
        Block::steady(55, 300).unwrap(),
        Block::ramp(50, 100, 300).unwrap(),
    ]);
    let text = export_workout(Format::Erg, &original, Some(ftp(200)))
        .expect("ERG export")
        .text;
    let imported = read_erg(Some(ftp(200)), &text).unwrap();
    assert_eq!(imported.workout.blocks, original.blocks);
    assert_eq!(imported.notes, vec![ImportNote::WattsConverted(200)]);
}

#[test]
fn mrc_does_not_flatten_intervals() {
    let workout = workout_with(&[Block::intervals(3, 110, 60, 50, 30).unwrap()]);
    assert_eq!(
        export_workout(Format::Mrc, &workout, None),
        Err(ExportError::Repeat)
    );
}

#[test]
fn mrc_does_not_merge_intervals_without_rest() {
    let workout = workout_with(&[Block::intervals(3, 110, 60, 50, 0).unwrap()]);
    assert_eq!(
        export_workout(Format::Mrc, &workout, None),
        Err(ExportError::Repeat)
    );
}

#[test]
fn adjacent_steady_blocks_are_refused_when_the_boundary_would_be_lost() {
    let original = workout_with(&[
        Block::steady(50, 300).unwrap(),
        Block::steady(50, 300).unwrap(),
    ]);
    assert_eq!(
        export_workout(Format::Mrc, &original, None),
        Err(ExportError::BlockBoundary)
    );
}

#[test]
fn a_flat_ramp_is_refused_when_it_would_become_steady() {
    let original = workout_with(&[Block::ramp(50, 50, 300).unwrap()]);
    assert_eq!(
        export_workout(Format::Mrc, &original, None),
        Err(ExportError::FlatRamp)
    );
}

#[test]
fn mrc_refuses_a_stepped_ramp() {
    let workout = workout_with(&[Block::stepped_ramp(60, 90, 4, 60).unwrap()]);
    assert_eq!(
        export_workout(Format::Mrc, &workout, None),
        Err(ExportError::SteppedRamp)
    );
}

#[test]
fn erg_refuses_a_stepped_ramp() {
    let workout = workout_with(&[Block::stepped_ramp(90, 60, 4, 60).unwrap()]);
    assert_eq!(
        export_workout(Format::Erg, &workout, Some(ftp(200))),
        Err(ExportError::SteppedRamp)
    );
}

#[test]
fn mrc_refuses_a_pattern() {
    let part = |target_percent, duration_secs| PatternPart {
        target_percent,
        duration_secs,
    };
    let workout = workout_with(&[Block::pattern(2, &[part(90, 60), part(55, 60)]).unwrap()]);
    assert_eq!(
        export_workout(Format::Mrc, &workout, None),
        Err(ExportError::Repeat)
    );
}

#[test]
fn a_number_of_more_than_eighteen_digits_refuses_the_import_instead_of_leaving_its_line_out() {
    let error = read_mrc(&["0.00\t50.00", "1.00\t1234567890123456789", "5.00\t50.00"])
        .expect_err("a line that cannot be read cannot be left out silently");
    assert!(
        error
            .to_string()
            .contains("1 unreadable line was left out."),
        "{error}"
    );
}

#[test]
fn a_section_header_inside_an_unknown_section_does_not_end_it_and_the_import_is_refused() {
    let text = "[COURSE HEADER]\nDESCRIPTION = Test Workout A\n[END COURSE HEADER]\n[COURSE DATA]\n0.00\t50.00\n[TEXT EVENT]\n1.00\t80.00\n[NOTE]\n2.00\t80.00\n[END TEXT EVENT]\n5.00\t50.00\n[END COURSE DATA]\n";
    let error = import_workout(Format::Mrc, text, "File Name", None)
        .expect_err("an unknown section cannot be left out silently");
    assert!(
        error
            .to_string()
            .contains("1 unknown section was left out."),
        "{error}"
    );
}
