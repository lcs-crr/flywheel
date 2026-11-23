// Runs the import and export of Zwift workout files under Broadway: the Import item in the main menu, the summary of an import, the names that are taken, and the export of a workout to a file or to a path that cannot be written.

mod common;

use std::fs;

use adw::prelude::*;
use common::app::{
    SHOWN_DEADLINE, launch, save, saved_workouts, workout, workouts_path, write_valid_settings,
};
use common::ui::run;
use common::widgets::{find_action_row, find_label, find_menu_buttons_by_tooltip};
use flywheel::MainInput;
use flywheel_core::Format;
use relm4::ComponentController;
use tempfile::TempDir;
use uuid::Uuid;

/// A Zwift workout file with one steady block, named Test Workout A. It is made up for the tests.
const STEADY_ZWO: &str = "<workout_file>\n  <name>Test Workout A</name>\n  <workout>\n    <SteadyState Duration=\"300\" Power=\"0.55\"/>\n  </workout>\n</workout_file>\n";

/// The text that exporting the steady workout of the tests writes, as Zwift reads it.
const EXPORTED_STEADY_ZWO: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<workout_file>\n  <name>Test Workout A</name>\n  <sportType>bike</sportType>\n  <workout>\n    <SteadyState Duration=\"300\" Power=\"0.55\"/>\n  </workout>\n</workout_file>\n";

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
fn the_main_menu_lists_preferences_then_import() {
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
        assert_eq!(
            menu_items(&menu),
            vec![
                ("Preferences".to_owned(), "win.preferences".to_owned()),
                ("Import…".to_owned(), "win.import".to_owned()),
            ]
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
fn each_workout_row_offers_an_export_menu_with_the_zwo_format() {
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
        let menu = export[0].menu_model().expect("the export menu has items");
        assert_eq!(menu.n_items(), 1);
        let label = menu
            .item_attribute_value(0, "label", None)
            .and_then(|value| value.str().map(str::to_owned));
        let action = menu
            .item_attribute_value(0, "action", None)
            .and_then(|value| value.str().map(str::to_owned));
        assert_eq!(label.as_deref(), Some("Zwift workout (.zwo)"));
        assert_eq!(action.as_deref(), Some("row.export-zwo"));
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
