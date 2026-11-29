//! A settings file or a workouts folder that the disk refuses: what the stores report, and that they leave no temporary file behind.

use std::fs;

use flywheel_core::{Block, Ftp, SaveError, Settings, SettingsStore, Workout, WorkoutStore};
use tempfile::TempDir;
use uuid::Uuid;

const ID: &str = "00000000-0000-4000-8000-0000000000a1";

fn workout() -> Workout {
    let mut workout = Workout::with_id(Uuid::parse_str(ID).expect("a valid id"), "Test Workout A")
        .expect("a valid name");
    workout
        .add_block(Block::steady(100, 300).expect("a valid block"))
        .expect("the block fits");
    workout
}

#[test]
fn the_settings_store_reports_the_path_it_was_made_for() {
    let dir = TempDir::new().expect("a temporary folder");
    let path = dir.path().join("settings.json");

    assert_eq!(SettingsStore::new(&path).path(), path);
}

#[test]
fn settings_that_cannot_replace_what_stands_at_their_path_are_not_saved_and_leave_no_temp_file() {
    let dir = TempDir::new().expect("a temporary folder");
    let path = dir.path().join("settings.json");
    fs::create_dir(&path).expect("a folder where the file belongs");

    let saved = SettingsStore::new(&path).save(&Settings::new(Ftp::new(200).expect("a valid FTP")));

    assert!(saved.is_err());
    assert!(!dir.path().join("settings.json.tmp").exists());
}

#[test]
fn a_workout_that_cannot_replace_what_stands_at_its_path_is_not_saved_and_leaves_no_temp_file() {
    let dir = TempDir::new().expect("a temporary folder");
    fs::create_dir(dir.path().join(format!("{ID}.json"))).expect("a folder where the file belongs");

    let saved = WorkoutStore::new(dir.path()).save(&workout());

    assert!(matches!(saved, Err(SaveError::Io(_))));
    assert!(!dir.path().join(format!("{ID}.json.tmp")).exists());
}

#[test]
fn a_workouts_path_that_is_not_a_folder_cannot_be_loaded() {
    let dir = TempDir::new().expect("a temporary folder");
    let path = dir.path().join("workouts");
    fs::write(&path, "not a folder").expect("a file where the folder belongs");

    assert!(WorkoutStore::new(&path).load_all().is_err());
}

#[test]
fn a_workout_file_that_cannot_be_removed_is_an_error_and_a_missing_one_is_not() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = WorkoutStore::new(dir.path());
    store
        .delete(Uuid::new_v4())
        .expect("a missing file is fine");

    fs::create_dir(dir.path().join(format!("{ID}.json"))).expect("a folder where the file belongs");

    assert!(
        store
            .delete(Uuid::parse_str(ID).expect("a valid id"))
            .is_err()
    );
}
