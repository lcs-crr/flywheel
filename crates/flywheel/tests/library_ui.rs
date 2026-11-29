// Runs the workout library under Broadway: the empty state, the list with each total time, the unreadable-file line, deleting with Undo, and a second window on the same folder.

mod common;

use std::fs;

use adw::prelude::*;
use common::app::{
    SHOWN_DEADLINE, launch, save, saved_workouts, workout, workout_file, workouts_path,
    write_valid_settings,
};
use common::ui::run;
use common::widgets::{
    click, find_action_row, find_button, find_buttons_by_tooltip, find_entry_rows, find_label,
};
use relm4::ComponentController;
use tempfile::TempDir;
use uuid::Uuid;

#[test]
fn an_empty_library_shows_the_empty_state_and_the_new_workout_button() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "No workouts yet")
                .is_some()),
            "an empty library does not show the empty state"
        );
        assert!(
            find_button(window, "New workout").is_some(),
            "the library has no New workout button"
        );
    });
}

#[test]
fn the_library_lists_each_workout_with_its_name_and_total_time() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    save(
        &workouts,
        &workout(1, "Sweet spot", &[(88, 600), (100, 300)]),
    );
    save(&workouts, &workout(2, "Endurance", &[(65, 3600)]));
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Sweet spot")
                .is_some()),
            "the library does not list the saved workout"
        );
        let sweet_spot = find_action_row(window, "Sweet spot").expect("the row is listed");
        assert_eq!(sweet_spot.subtitle().as_deref(), Some("15:00"));
        let endurance = find_action_row(window, "Endurance").expect("the second workout is listed");
        assert_eq!(endurance.subtitle().as_deref(), Some("1:00:00"));
        assert!(
            find_label(window, "No workouts yet").is_none(),
            "the empty state shows beside the list"
        );
    });
}

#[test]
fn unreadable_workout_files_do_not_stop_the_list_and_are_reported_and_left_alone() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    save(&workouts, &workout(1, "Sweet spot", &[(88, 600)]));
    let corrupt_file = workout_file(&workouts, 2);
    let newer_file = workout_file(&workouts, 3);
    let corrupt = "{ not json";
    let newer = format!(
        r#"{{"version": 3, "id": "{}", "name": "Later", "description": "", "blocks": []}}"#,
        Uuid::from_u128(3)
    );
    fs::write(&corrupt_file, corrupt).expect("the corrupt file can be written");
    fs::write(&newer_file, &newer).expect("the newer file can be written");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Sweet spot")
                .is_some()),
            "the unreadable files stop the library from listing the saved workout"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                "2 workout files could not be read."
            )
            .is_some()),
            "the library does not say that two files could not be read"
        );
        assert_eq!(
            fs::read_to_string(&corrupt_file).expect("the corrupt file is still there"),
            corrupt,
            "the corrupt file was changed"
        );
        assert_eq!(
            fs::read_to_string(&newer_file).expect("the newer file is still there"),
            newer,
            "the newer file was changed"
        );
    });
}

#[test]
fn one_unreadable_workout_file_is_reported_in_the_singular() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    fs::create_dir_all(&workouts).expect("the workouts folder can be created");
    fs::write(workout_file(&workouts, 2), "{ not json").expect("the corrupt file can be written");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                "1 workout file could not be read."
            )
            .is_some()),
            "the library does not say that one file could not be read"
        );
        assert!(
            find_label(window, "No workouts yet").is_some(),
            "the empty state is not shown when no workout can be listed"
        );
    });
}

#[test]
fn deleting_a_workout_shows_a_toast_and_undo_brings_back_the_workout_and_its_file() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    save(&workouts, &workout(1, "Sweet spot", &[(88, 600)]));
    let file = workout_file(&workouts, 1);
    let original = fs::read_to_string(&file).expect("the workout file is readable");
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Sweet spot")
                .is_some()),
            "the library does not list the saved workout"
        );

        let delete = find_buttons_by_tooltip(window, "Delete workout");
        assert_eq!(delete.len(), 1, "each workout row has one delete button");
        click(&delete[0]);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !file.exists()),
            "deleting does not remove the workout file"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                "Deleted \"Sweet spot\""
            )
            .is_some()),
            "deleting shows no toast"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Sweet spot")
                .is_none()),
            "the deleted workout is still listed"
        );

        click(&find_button(window, "Undo").expect("the toast has an Undo button"));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || file.is_file()),
            "Undo does not write the workout file again"
        );
        assert_eq!(
            fs::read_to_string(&file).expect("the restored file is readable"),
            original,
            "Undo does not restore the file exactly"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Sweet spot")
                .is_some()),
            "Undo does not list the workout again"
        );
    });
}

#[test]
fn a_new_window_on_the_same_folder_lists_the_workouts_saved_by_the_first() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_button(window, "New workout")
                .is_some()),
            "the library has no New workout button"
        );
        click(&find_button(window, "New workout").expect("the button was just found"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !find_entry_rows(window, "Name")
                .is_empty()),
            "New workout does not open the composer"
        );
        let name = find_entry_rows(window, "Name")
            .into_iter()
            .next()
            .expect("the composer shows a Name row");
        name.set_text("Sweet spot");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_workouts(&workouts)
                .iter()
                .any(|saved| saved.name == "Sweet spot")),
            "the renamed workout is not saved"
        );
        window.destroy();
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(relaunched, "Sweet spot")
                .is_some()),
            "a new window does not list the workout saved by the first"
        );
    });
}
