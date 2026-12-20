// Runs the import and export of workout files under Broadway: the Import item in the main menu, the summary of an import, the names that are taken, the export of a workout to ZWO, MRC or ERG, the refusal of a free-ride workout by the formats that cannot hold it, and the export to a path that cannot be written.

mod common;

use std::fs;

use adw::prelude::*;
use common::app::{
    SHOWN_DEADLINE, launch, save, saved_workouts, workout, workouts_path, write_valid_settings,
};
use common::ui::run;
use common::widgets::{
    click, find_action_row, find_button, find_label, find_menu_buttons_by_tooltip,
};
use flywheel::MainInput;
use flywheel_core::{
    Block, ExportError, Format, ImportError, MAX_FILE_BYTES, PowerTarget, Purpose, StepTarget,
    WorkoutStep,
};
use relm4::ComponentController;
use tempfile::TempDir;
use uuid::Uuid;

/// A Zwift workout file with one steady block, named Test Workout A. It is made up for the tests.
const STEADY_ZWO: &str = "<workout_file>\n  <name>Test Workout A</name>\n  <workout>\n    <SteadyState Duration=\"300\" Power=\"0.55\"/>\n  </workout>\n</workout_file>\n";

/// The text that exporting the steady workout of the tests writes, as Zwift reads it.
const EXPORTED_STEADY_ZWO: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<workout_file>\n  <name>Test Workout A</name>\n  <sportType>bike</sportType>\n  <workout>\n    <SteadyState Duration=\"300\" Power=\"0.55\"/>\n  </workout>\n</workout_file>\n";

/// An MRC file with one steady block of 300 seconds at 55 percent, named Test Workout M. It is made up for the tests.
const STEADY_MRC: &str = "[COURSE HEADER]\nVERSION = 2\nDESCRIPTION = Test Workout M\nMINUTES PERCENT\n[END COURSE HEADER]\n[COURSE DATA]\n0.00\t55.00\n5.00\t55.00\n[END COURSE DATA]\n";

/// An ERG file at an FTP of 200 W with one steady block of 300 seconds at 110 W, named Test Workout E. It is made up for the tests.
const STEADY_ERG: &str = "[COURSE HEADER]\nVERSION = 2\nDESCRIPTION = Test Workout E\nFTP = 200\nMINUTES WATTS\n[END COURSE HEADER]\n[COURSE DATA]\n0.00\t110\n5.00\t110\n[END COURSE DATA]\n";

/// The text that exporting the steady workout of the tests writes as MRC.
const EXPORTED_STEADY_MRC: &str = "[COURSE HEADER]\nVERSION = 2\nUNITS = ENGLISH\nDESCRIPTION = Test Workout A\nFILE NAME = Test Workout A.mrc\nMINUTES PERCENT\n[END COURSE HEADER]\n[COURSE DATA]\n0.00\t55.00\n5.00\t55.00\n[END COURSE DATA]\n";

/// The text that exporting the steady workout of the tests writes as ERG, at the FTP of 200 W that the settings give.
const EXPORTED_STEADY_ERG: &str = "[COURSE HEADER]\nVERSION = 2\nUNITS = ENGLISH\nDESCRIPTION = Test Workout A\nFILE NAME = Test Workout A.erg\nFTP = 200\nMINUTES WATTS\n[END COURSE HEADER]\n[COURSE DATA]\n0.00\t110\n5.00\t110\n[END COURSE DATA]\n";

/// The message that refuses to export a workout with a free-ride block to MRC or ERG.
const FREE_RIDE_MESSAGE: &str = "This workout has a free-ride block, which MRC and ERG files cannot hold. Use ZWO to export it.";

/// The label and action of each item of the menu of `button`, in order.
fn menu_items(button: &gtk::MenuButton) -> Vec<(String, String)> {
    let menu = button.menu_model().expect("the menu button has a menu");
    (0..menu.n_items())
        .map(|item| {
            let attribute = |name: &str| {
                menu.item_attribute_value(item, name, None)
                    .and_then(|value| value.str().map(str::to_owned))
                    .unwrap_or_default()
            };
            (attribute("label"), attribute("action"))
        })
        .collect()
}

#[test]
fn the_library_and_composer_main_menus_end_with_about_flywheel() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !find_menu_buttons_by_tooltip(
                window,
                "Main menu"
            )
            .is_empty()),
            "the library does not show the main menu"
        );
        let menu = find_menu_buttons_by_tooltip(window, "Main menu")
            .into_iter()
            .next()
            .expect("the main menu is shown");
        let items = menu_items(&menu);
        assert_eq!(
            items
                .iter()
                .map(|(label, _)| label.as_str())
                .collect::<Vec<_>>(),
            ["Preferences", "Import…", "About Flywheel"]
        );
        assert_eq!(items[0].1, "win.preferences");
        assert_eq!(items[1].1, "win.import");
        WidgetExt::activate_action(&menu, &items[2].1, None)
            .expect("the About Flywheel menu item opens the dialog");

        let about = window
            .visible_dialog()
            .and_downcast::<adw::AboutDialog>()
            .expect("About Flywheel presents a standard About dialog");
        assert_eq!(about.application_name(), "Flywheel");
        assert_eq!(about.application_icon(), flywheel::APP_ID);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &about,
                env!("CARGO_PKG_VERSION")
            )
            .is_some()),
            "the About dialog does not show the running version"
        );
        assert_eq!(about.license_type(), gtk::License::Gpl30);
        assert_eq!(
            about.issue_url(),
            "https://github.com/lcs-crr/flywheel/issues"
        );

        assert!(about.close());
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.visible_dialog().is_none()));
        click(&find_button(window, "New workout").expect("the library can start a workout"));
        assert!(ui.wait_until(SHOWN_DEADLINE, || !menu.is_mapped()));

        let composer_menu = find_menu_buttons_by_tooltip(window, "Main menu")
            .into_iter()
            .next()
            .expect("the composer shows the main menu");
        let items = menu_items(&composer_menu);
        assert_eq!(
            items
                .iter()
                .map(|(label, _)| label.as_str())
                .collect::<Vec<_>>(),
            ["Preferences", "About Flywheel"]
        );
        WidgetExt::activate_action(&composer_menu, &items[1].1, None)
            .expect("the composer menu can open About Flywheel");
        assert!(
            window
                .visible_dialog()
                .is_some_and(|dialog| dialog.is::<adw::AboutDialog>())
        );
    });
}

#[test]
fn importing_saves_the_good_files_and_the_summary_says_why_a_broken_one_was_not() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let chosen = folder.path().join("chosen");
    fs::create_dir_all(&chosen).expect("the chosen folder can be created");
    let good = chosen.join("steady.zwo");
    fs::write(&good, STEADY_ZWO).expect("the good file can be written");
    let broken = chosen.join("broken.zwo");
    fs::write(&broken, "<workout_file><name>cut short").expect("the broken file can be written");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        controller.emit(MainInput::ImportFiles(vec![good, broken]));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "steady.zwo")
                .is_some()),
            "the import shows no summary row for the good file"
        );
        let good_row = find_action_row(window, "steady.zwo").expect("the good file has a row");
        assert_eq!(
            good_row.subtitle().as_deref(),
            Some("Imported as \"Test Workout A\".")
        );
        let broken_row = find_action_row(window, "broken.zwo").expect("the broken file has a row");
        assert_eq!(
            broken_row.subtitle().as_deref(),
            Some("The file is not well-formed XML.")
        );
        assert!(
            find_action_row(window, "Test Workout A").is_some(),
            "the library does not list the imported workout"
        );
        let saved = saved_workouts(&workouts_path(&folder));
        assert_eq!(
            saved
                .iter()
                .map(|workout| workout.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Test Workout A"],
            "only the good file is saved"
        );
    });
}

#[test]
fn a_name_that_is_taken_gets_the_first_free_number_in_brackets() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    save(&workouts, &workout(1, "Test Workout A", &[(55, 300)]));
    let chosen = folder.path().join("chosen");
    fs::create_dir_all(&chosen).expect("the chosen folder can be created");
    let first = chosen.join("first.zwo");
    fs::write(&first, STEADY_ZWO).expect("the first file can be written");
    let second = chosen.join("second.zwo");
    fs::write(&second, STEADY_ZWO).expect("the second file can be written");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        controller.emit(MainInput::ImportFiles(vec![first, second]));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "second.zwo")
                .is_some()),
            "the import shows no summary row for the second file"
        );
        let first_row = find_action_row(window, "first.zwo").expect("the first file has a row");
        assert_eq!(
            first_row.subtitle().as_deref(),
            Some("Imported as \"Test Workout A (2)\".")
        );
        let second_row = find_action_row(window, "second.zwo").expect("the second file has a row");
        assert_eq!(
            second_row.subtitle().as_deref(),
            Some("Imported as \"Test Workout A (3)\".")
        );
        let mut names: Vec<String> = saved_workouts(&workouts)
            .into_iter()
            .map(|workout| workout.name)
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["Test Workout A", "Test Workout A (2)", "Test Workout A (3)"]
        );
    });
}

#[test]
fn each_workout_row_offers_an_export_menu_with_the_zwo_mrc_and_erg_formats() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(
        &workouts_path(&folder),
        &workout(1, "Test Workout A", &[(55, 300)]),
    );
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !find_menu_buttons_by_tooltip(
                window,
                "Export workout"
            )
            .is_empty()),
            "the row shows no Export workout menu"
        );
        let export = find_menu_buttons_by_tooltip(window, "Export workout");
        assert_eq!(export.len(), 1, "one row has one export menu");
        assert_eq!(
            menu_items(&export[0]),
            vec![
                (
                    "Zwift workout (.zwo)".to_owned(),
                    "row.export-zwo".to_owned()
                ),
                (
                    "Mac/PC MRC workout (.mrc)".to_owned(),
                    "row.export-mrc".to_owned()
                ),
                (
                    "ERG workout, watts (.erg)".to_owned(),
                    "row.export-erg".to_owned()
                ),
            ]
        );
    });
}

#[test]
fn import_and_export_actions_are_available_in_the_minimum_sized_window() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(
        &workouts_path(&folder),
        &workout(1, "Test Workout A", &[(55, 300)]),
    );
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.set_default_size(360, 294);
        window.present();
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.is_mapped()
            && find_action_row(window, "Test Workout A").is_some()));
        assert_eq!(
            (window.width(), window.height()),
            (360, 294),
            "the actual library window allocation differs from its requested size"
        );

        let main_menu = find_menu_buttons_by_tooltip(window, "Main menu")
            .into_iter()
            .next()
            .expect("the library menu is reachable");
        assert!(
            menu_items(&main_menu)
                .iter()
                .any(|(label, action)| label == "Import…" && action == "win.import"),
            "the import action is missing at 360 by 294"
        );

        let export_menu = find_menu_buttons_by_tooltip(window, "Export workout")
            .into_iter()
            .next()
            .expect("the saved workout has an export menu");
        let scrolled = common::widgets::descendants(window)
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
            .find(|scrolled| export_menu.is_ancestor(scrolled))
            .expect("the workout row is in a scrollable library viewport");
        let adjustment = scrolled.vadjustment();
        adjustment.set_value((adjustment.upper() - adjustment.page_size()).max(0.0));
        let bounds = export_menu
            .compute_bounds(&scrolled)
            .expect("the export menu is in the library scroll viewport");
        assert!(
            bounds.x() >= 0.0 && bounds.x() + bounds.width() <= 360.0,
            "the export menu lies outside the available window width: {bounds:?}"
        );
        assert!(
            bounds.y() >= 0.0 && bounds.y() + bounds.height() <= scrolled.height() as f32,
            "the export menu cannot be brought into the visible viewport: {bounds:?} in {} pixels",
            scrolled.height()
        );
        assert!(
            menu_items(&export_menu)
                .iter()
                .any(|(label, action)| label.contains("Zwift") && action == "row.export-zwo"),
            "the export action is missing at 360 by 294"
        );
    });
}

#[test]
fn exporting_writes_the_workout_as_zwift_text_and_says_so() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(
        &workouts_path(&folder),
        &workout(1, "Test Workout A", &[(55, 300)]),
    );
    let exports = folder.path().join("exports");
    fs::create_dir_all(&exports).expect("the exports folder can be created");
    let target = exports.join("steady.zwo");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Test Workout A")
                .is_some()),
            "the library does not list the workout"
        );
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Zwo,
            path: target.clone(),
        });

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                "Exported \"Test Workout A\"."
            )
            .is_some()),
            "the export shows no toast"
        );
        assert_eq!(
            fs::read_to_string(&target).expect("the export is written"),
            EXPORTED_STEADY_ZWO
        );
    });
}

#[test]
fn an_export_to_a_folder_that_does_not_exist_says_so_and_creates_nothing() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(
        &workouts_path(&folder),
        &workout(1, "Test Workout A", &[(55, 300)]),
    );
    let missing = folder.path().join("missing");
    let target = missing.join("steady.zwo");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Test Workout A")
                .is_some()),
            "the library does not list the workout"
        );
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Zwo,
            path: target.clone(),
        });

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                "Could not write the file."
            )
            .is_some()),
            "the failed export shows no toast"
        );
        assert!(!missing.exists(), "the export made the folder");
        assert!(!target.exists(), "the export wrote a file");
    });
}

#[test]
fn importing_an_mrc_and_an_erg_file_saves_both_and_the_erg_summary_names_the_conversion() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let chosen = folder.path().join("chosen");
    fs::create_dir_all(&chosen).expect("the chosen folder can be created");
    let mrc = chosen.join("steady.mrc");
    fs::write(&mrc, STEADY_MRC).expect("the MRC file can be written");
    let erg = chosen.join("steady.erg");
    fs::write(&erg, STEADY_ERG).expect("the ERG file can be written");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        controller.emit(MainInput::ImportFiles(vec![mrc, erg]));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "steady.erg")
                .is_some()),
            "the import shows no summary row for the ERG file"
        );
        let mrc_row = find_action_row(window, "steady.mrc").expect("the MRC file has a row");
        assert_eq!(
            mrc_row.subtitle().as_deref(),
            Some("Imported as \"Test Workout M\".")
        );
        let erg_row = find_action_row(window, "steady.erg").expect("the ERG file has a row");
        assert_eq!(
            erg_row.subtitle().as_deref(),
            Some(
                "Imported as \"Test Workout E\". Converted watts to percent of your FTP of 200 W."
            )
        );
        let mut names: Vec<String> = saved_workouts(&workouts_path(&folder))
            .into_iter()
            .map(|workout| workout.name)
            .collect();
        names.sort();
        assert_eq!(names, ["Test Workout E", "Test Workout M"]);
    });
}

#[test]
fn an_uppercase_extension_is_read_and_an_unknown_extension_is_reported_while_the_others_import() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let chosen = folder.path().join("chosen");
    fs::create_dir_all(&chosen).expect("the chosen folder can be created");
    let upper = chosen.join("UPPER.MRC");
    fs::write(&upper, STEADY_MRC).expect("the MRC file can be written");
    let notes = chosen.join("notes.txt");
    fs::write(&notes, "Not a workout.").expect("the text file can be written");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        controller.emit(MainInput::ImportFiles(vec![upper, notes]));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "notes.txt")
                .is_some()),
            "the import shows no summary row for the text file"
        );
        let upper_row = find_action_row(window, "UPPER.MRC").expect("the MRC file has a row");
        assert_eq!(
            upper_row.subtitle().as_deref(),
            Some("Imported as \"Test Workout M\".")
        );
        let notes_row = find_action_row(window, "notes.txt").expect("the text file has a row");
        assert_eq!(notes_row.subtitle().as_deref(), Some("Unknown file type."));
        let saved: Vec<String> = saved_workouts(&workouts_path(&folder))
            .into_iter()
            .map(|workout| workout.name)
            .collect();
        assert_eq!(saved, ["Test Workout M"]);
    });
}

#[test]
fn exporting_writes_mrc_and_erg_text_with_the_erg_watts_at_the_current_ftp() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(
        &workouts_path(&folder),
        &workout(1, "Test Workout A", &[(55, 300)]),
    );
    let exports = folder.path().join("exports");
    fs::create_dir_all(&exports).expect("the exports folder can be created");
    let mrc = exports.join("steady.mrc");
    let erg = exports.join("steady.erg");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Test Workout A")
                .is_some()),
            "the library does not list the workout"
        );
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Mrc,
            path: mrc.clone(),
        });
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || fs::read_to_string(&mrc)
                .is_ok_and(|text| text == EXPORTED_STEADY_MRC)),
            "the MRC export is not written as expected"
        );
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Erg,
            path: erg.clone(),
        });
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || fs::read_to_string(&erg)
                .is_ok_and(|text| text == EXPORTED_STEADY_ERG)),
            "the ERG export is not written as expected"
        );
    });
}

#[test]
fn a_free_ride_workout_is_refused_by_mrc_and_erg_with_a_message_and_no_file() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let mut free = workout(1, "Test Workout F", &[]);
    free.blocks
        .push(Block::free_ride(300).expect("the block is valid"));
    save(&workouts_path(&folder), &free);
    let exports = folder.path().join("exports");
    fs::create_dir_all(&exports).expect("the exports folder can be created");
    let mrc = exports.join("free.mrc");
    let erg = exports.join("free.erg");
    let zwo = exports.join("free.zwo");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Test Workout F")
                .is_some()),
            "the library does not list the workout"
        );
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Mrc,
            path: mrc.clone(),
        });
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, FREE_RIDE_MESSAGE)
                .is_some()),
            "the MRC export shows no message about the free-ride block"
        );
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Erg,
            path: erg.clone(),
        });
        // The ZWO export runs after the two refusals, so its toast shows that they were handled.
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Zwo,
            path: zwo.clone(),
        });
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                "Exported \"Test Workout F\"."
            )
            .is_some()),
            "the ZWO export of the free-ride workout shows no toast"
        );
        assert!(!mrc.exists(), "the refused MRC export wrote a file");
        assert!(!erg.exists(), "the refused ERG export wrote a file");
        assert!(zwo.exists(), "the ZWO export wrote no file");
    });
}

/// A workout of four steps that the composer labelled Warm-up, Active, Recovery and Cool-down. Each step's name is one that no format gives back.
fn labelled_workout(number: u128, name: &str) -> flywheel_core::Workout {
    let mut labelled = workout(number, name, &[]);
    for (purpose, percent, secs) in [
        (Purpose::WarmUp, 55, 300),
        (Purpose::Active, 105, 300),
        (Purpose::Recovery, 50, 180),
        (Purpose::CoolDown, 45, 300),
    ] {
        let block = Block::labelled_steady(purpose, percent, secs)
            .expect("the block is valid")
            .into_custom_steps();
        labelled
            .add_block(block)
            .expect("the block fits in the workout");
    }
    labelled
}

#[test]
fn exporting_a_workout_with_step_names_writes_the_file_and_says_what_was_left_out() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(
        &workouts_path(&folder),
        &labelled_workout(1, "Test Workout L"),
    );
    let exports = folder.path().join("exports");
    fs::create_dir_all(&exports).expect("the exports folder can be created");
    let target = exports.join("labelled.mrc");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Test Workout L")
                .is_some()),
            "the library does not list the workout"
        );
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Mrc,
            path: target.clone(),
        });

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                "Exported \"Test Workout L\". 4 step names were left out."
            )
            .is_some()),
            "the export does not say that the step names were left out"
        );
        let text = fs::read_to_string(&target).expect("the export is written");
        assert!(
            text.contains("0.00\t55.00"),
            "the file lacks the steps: {text}"
        );
        assert!(
            !text.contains("Warm-up"),
            "the file holds a step name: {text}"
        );
    });
}

#[test]
fn a_labelled_workout_that_a_format_cannot_hold_is_refused_for_its_real_reason_with_no_file() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let mut ranged = workout(1, "Test Workout R", &[]);
    let target = StepTarget::Power {
        target: PowerTarget::range(80, 90).expect("the range is valid"),
    };
    let mut step = WorkoutStep::new("Hill climb", target, 300).expect("the step is valid");
    step.notes = "Stay seated".to_owned();
    ranged
        .add_block(Block::step(step).expect("the block is valid"))
        .expect("the block fits in the workout");
    save(&workouts_path(&folder), &ranged);
    let exports = folder.path().join("exports");
    fs::create_dir_all(&exports).expect("the exports folder can be created");
    let mrc = exports.join("ranged.mrc");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Test Workout R")
                .is_some()),
            "the library does not list the workout"
        );
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Mrc,
            path: mrc.clone(),
        });

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                &ExportError::PowerRange.to_string()
            )
            .is_some()),
            "the export does not say that the power range stops it"
        );
        assert!(!mrc.exists(), "the refused export wrote a file");
    });
}

#[test]
fn a_labelled_workout_that_cannot_be_written_does_not_say_its_step_names_were_left_out() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(
        &workouts_path(&folder),
        &labelled_workout(1, "Test Workout L"),
    );
    let missing = folder.path().join("missing");
    let target = missing.join("labelled.mrc");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Test Workout L")
                .is_some()),
            "the library does not list the workout"
        );
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Mrc,
            path: target.clone(),
        });

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                "Could not write the file."
            )
            .is_some()),
            "the failed export shows no toast"
        );
        assert!(
            find_label(
                window,
                "Exported \"Test Workout L\". 4 step names were left out."
            )
            .is_none(),
            "the failed export claims it was written"
        );
    });
}

#[test]
fn a_file_that_is_too_large_not_text_or_missing_is_refused_with_its_reason() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let chosen = folder.path().join("chosen");
    fs::create_dir_all(&chosen).expect("the chosen folder can be created");
    let large = chosen.join("large.zwo");
    fs::write(&large, vec![b' '; MAX_FILE_BYTES + 1]).expect("the large file can be written");
    let binary_zwo = chosen.join("binary.zwo");
    fs::write(&binary_zwo, [0xff, 0xfe, 0xfd]).expect("the ZWO file can be written");
    let binary_mrc = chosen.join("binary.mrc");
    fs::write(&binary_mrc, [0xff, 0xfe, 0xfd]).expect("the MRC file can be written");
    let missing = chosen.join("missing.zwo");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        controller.emit(MainInput::ImportFiles(vec![
            large, binary_zwo, binary_mrc, missing,
        ]));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "missing.zwo")
                .is_some()),
            "the import shows no summary row for the missing file"
        );
        for (file, reason) in [
            ("large.zwo", ImportError::TooLarge.to_string()),
            ("binary.zwo", ImportError::NotXml.to_string()),
            ("binary.mrc", ImportError::NotText.to_string()),
            ("missing.zwo", "The file could not be opened.".to_owned()),
        ] {
            let row = find_action_row(window, file)
                .unwrap_or_else(|| panic!("the import shows no summary row for {file}"));
            assert_eq!(row.subtitle().as_deref(), Some(reason.as_str()), "{file}");
        }
    });
}

#[test]
fn exporting_as_erg_with_no_ftp_set_says_an_ftp_is_needed_and_writes_no_file() {
    let folder = TempDir::new().expect("a temporary folder");
    save(
        &workouts_path(&folder),
        &workout(1, "Test Workout A", &[(55, 300)]),
    );
    let exports = folder.path().join("exports");
    fs::create_dir_all(&exports).expect("the exports folder can be created");
    let erg = exports.join("steady.erg");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Test Workout A")
                .is_some()),
            "the library does not list the workout"
        );
        controller.emit(MainInput::ExportWorkout {
            id: Uuid::from_u128(1),
            format: Format::Erg,
            path: erg.clone(),
        });

        let message = ExportError::FtpNeeded.to_string();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, &message).is_some()),
            "the ERG export shows no message that an FTP is needed"
        );
        assert!(!erg.exists(), "the refused ERG export wrote a file");
    });
}
