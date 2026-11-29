//! The workouts folder: one JSON file per workout, saved atomically, loaded with the unreadable files reported, and deleted.

use std::fs;
use std::path::Path;

use flywheel_core::{Block, LimitError, Purpose, SaveError, Workout, WorkoutError, WorkoutStore};
use tempfile::TempDir;
use uuid::Uuid;

const FIRST: &str = "00000000-0000-4000-8000-0000000000a1";
const SECOND: &str = "00000000-0000-4000-8000-0000000000b2";

fn workout(id: &str, name: &str) -> Workout {
    let mut workout =
        Workout::with_id(Uuid::parse_str(id).expect("a valid id"), name).expect("a valid name");
    workout
        .add_block(Block::steady(100, 300).expect("a valid block"))
        .expect("the block fits");
    workout
}

fn workout_with_ramp(id: &str, name: &str) -> Workout {
    let mut workout =
        Workout::with_id(Uuid::parse_str(id).expect("a valid id"), name).expect("a valid name");
    workout
        .add_block(Block::ramp(50, 100, 600).expect("a valid ramp block"))
        .expect("the block fits");
    workout
}

fn workout_with_cool_down(id: &str, name: &str) -> Workout {
    let mut workout =
        Workout::with_id(Uuid::parse_str(id).expect("a valid id"), name).expect("a valid name");
    workout
        .add_block(Block::labelled_steady(Purpose::CoolDown, 45, 300).expect("a valid block"))
        .expect("the block fits");
    workout
}

fn workout_with_active_and_recovery(id: &str, name: &str) -> Workout {
    let mut workout =
        Workout::with_id(Uuid::parse_str(id).expect("a valid id"), name).expect("a valid name");
    workout
        .add_block(Block::labelled_steady(Purpose::Active, 75, 300).expect("a valid block"))
        .expect("the block fits");
    workout
        .add_block(Block::labelled_steady(Purpose::Recovery, 55, 180).expect("a valid block"))
        .expect("the block fits");
    workout
}

fn workout_with_warm_up(id: &str, name: &str, block: Block) -> Workout {
    let mut workout =
        Workout::with_id(Uuid::parse_str(id).expect("a valid id"), name).expect("a valid name");
    workout.add_block(block).expect("the block fits");
    workout
}

fn workout_with_intervals(id: &str, name: &str) -> Workout {
    let mut workout =
        Workout::with_id(Uuid::parse_str(id).expect("a valid id"), name).expect("a valid name");
    workout
        .add_block(Block::intervals(4, 100, 180, 50, 0).expect("a valid intervals block"))
        .expect("the block fits");
    workout
}

fn workout_with_free_ride(id: &str, name: &str) -> Workout {
    let mut workout =
        Workout::with_id(Uuid::parse_str(id).expect("a valid id"), name).expect("a valid name");
    workout
        .add_block(Block::free_ride(600).expect("a valid free-ride block"))
        .expect("the block fits");
    workout
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("the folder exists")
        .map(|entry| {
            entry
                .expect("a folder entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn a_saved_workout_is_listed_again_with_the_same_content() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = WorkoutStore::new(dir.path().join("workouts"));
    let saved = workout(FIRST, "Sweet spot");
    store.save(&saved).expect("the workout is saved");

    let loaded = store.load_all().expect("the folder is read");
    assert_eq!(loaded.workouts, vec![saved]);
    assert!(loaded.skipped.is_empty());
}

#[test]
fn a_saved_ramp_is_listed_again_with_the_same_content() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = WorkoutStore::new(dir.path().join("workouts"));
    let saved = workout_with_ramp(FIRST, "Warm up");
    store.save(&saved).expect("the workout is saved");

    let loaded = store.load_all().expect("the folder is read");
    assert_eq!(loaded.workouts, vec![saved]);
    assert!(loaded.skipped.is_empty());
}

#[test]
fn a_saved_cool_down_is_listed_again_with_its_purpose() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = WorkoutStore::new(dir.path().join("workouts"));
    let saved = workout_with_cool_down(FIRST, "Easy ride");
    store.save(&saved).expect("the workout is saved");

    let loaded = store.load_all().expect("the folder is read");
    assert_eq!(loaded.workouts, vec![saved]);
    assert_eq!(
        loaded.workouts[0].blocks[0].purpose(),
        Some(Purpose::CoolDown)
    );
    assert!(loaded.skipped.is_empty());
}

#[test]
fn a_saved_active_and_recovery_block_are_listed_again_in_order_with_their_purposes() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = WorkoutStore::new(dir.path().join("workouts"));
    let saved = workout_with_active_and_recovery(FIRST, "Hard and easy");
    store.save(&saved).expect("the workout is saved");

    let loaded = store.load_all().expect("the folder is read");
    assert_eq!(loaded.workouts, vec![saved]);
    assert_eq!(
        loaded.workouts[0].blocks[0].purpose(),
        Some(Purpose::Active),
        "the first block lost its Active purpose"
    );
    assert_eq!(
        loaded.workouts[0].blocks[1].purpose(),
        Some(Purpose::Recovery),
        "the second block lost its Recovery purpose"
    );
    assert!(loaded.skipped.is_empty());
}

#[test]
fn a_saved_steady_and_rising_warm_up_are_listed_again_with_their_purpose_and_shape() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = WorkoutStore::new(dir.path().join("workouts"));
    let steady = workout_with_warm_up(
        FIRST,
        "Steady warm-up",
        Block::labelled_steady(Purpose::WarmUp, 45, 300).expect("a valid block"),
    );
    let rising = workout_with_warm_up(
        SECOND,
        "Rising warm-up",
        Block::labelled_ramp(Purpose::WarmUp, 45, 75, 300).expect("a valid block"),
    );
    store.save(&steady).expect("the workout is saved");
    store.save(&rising).expect("the workout is saved");

    let loaded = store.load_all().expect("the folder is read");
    assert_eq!(loaded.workouts, vec![rising, steady]);
    assert_eq!(
        loaded.workouts[0].blocks[0].purpose(),
        Some(Purpose::WarmUp)
    );
    assert_eq!(
        loaded.workouts[1].blocks[0].purpose(),
        Some(Purpose::WarmUp)
    );
    assert!(loaded.skipped.is_empty());
}

#[test]
fn a_ramp_with_a_target_out_of_limits_is_skipped_and_reported_and_left_alone() {
    let dir = TempDir::new().expect("a temporary folder");
    let folder = dir.path().join("workouts");
    let store = WorkoutStore::new(&folder);
    store.save(&workout(FIRST, "Valid")).expect("saved");

    let bad = format!(
        r#"{{"version": 1, "id": "{SECOND}", "name": "Bad ramp", "description": "", "blocks": [{{"kind": "ramp", "start_percent": 0, "end_percent": 100, "duration_secs": 300}}]}}"#
    );
    let file = folder.join(format!("{SECOND}.json"));
    fs::write(&file, &bad).expect("the file is written");

    let loaded = store.load_all().expect("the folder is read");
    let names: Vec<&str> = loaded.workouts.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["Valid"]);
    assert_eq!(loaded.skipped.len(), 1);
    assert_eq!(loaded.skipped[0].file_name, format!("{SECOND}.json"));
    assert!(matches!(
        loaded.skipped[0].cause,
        WorkoutError::Invalid(LimitError::InvalidStartTarget)
    ));
    assert_eq!(
        fs::read_to_string(&file).expect("the file is still there"),
        bad,
        "the skipped ramp file was changed"
    );
}

#[test]
fn a_saved_free_ride_is_listed_again_with_the_same_content() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = WorkoutStore::new(dir.path().join("workouts"));
    let saved = workout_with_free_ride(FIRST, "Free");
    store.save(&saved).expect("the workout is saved");

    let loaded = store.load_all().expect("the folder is read");
    assert_eq!(loaded.workouts, vec![saved]);
    assert!(loaded.skipped.is_empty());
}

#[test]
fn a_free_ride_with_a_duration_out_of_limits_is_skipped_and_reported_and_left_alone() {
    let dir = TempDir::new().expect("a temporary folder");
    let folder = dir.path().join("workouts");
    let store = WorkoutStore::new(&folder);
    store.save(&workout(FIRST, "Valid")).expect("saved");

    let bad = format!(
        r#"{{"version": 1, "id": "{SECOND}", "name": "Bad ride", "description": "", "blocks": [{{"kind": "free_ride", "duration_secs": 21601}}]}}"#
    );
    let file = folder.join(format!("{SECOND}.json"));
    fs::write(&file, &bad).expect("the file is written");

    let loaded = store.load_all().expect("the folder is read");
    let names: Vec<&str> = loaded.workouts.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["Valid"]);
    assert_eq!(loaded.skipped.len(), 1);
    assert_eq!(loaded.skipped[0].file_name, format!("{SECOND}.json"));
    assert!(matches!(
        loaded.skipped[0].cause,
        WorkoutError::Invalid(LimitError::InvalidDuration)
    ));
    assert_eq!(
        fs::read_to_string(&file).expect("the file is still there"),
        bad,
        "the skipped free-ride file was changed"
    );
}

#[test]
fn a_saved_intervals_block_with_a_zero_rest_is_listed_again_with_the_same_content() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = WorkoutStore::new(dir.path().join("workouts"));
    let saved = workout_with_intervals(FIRST, "Intervals");
    store.save(&saved).expect("the workout is saved");

    let loaded = store.load_all().expect("the folder is read");
    assert_eq!(loaded.workouts, vec![saved]);
    assert!(loaded.skipped.is_empty());
}

#[test]
fn an_intervals_block_with_repetitions_out_of_limits_is_skipped_and_left_alone() {
    let dir = TempDir::new().expect("a temporary folder");
    let folder = dir.path().join("workouts");
    let store = WorkoutStore::new(&folder);
    store.save(&workout(FIRST, "Valid")).expect("saved");

    let bad = format!(
        r#"{{"version": 1, "id": "{SECOND}", "name": "Bad intervals", "description": "", "blocks": [{{"kind": "intervals", "repetitions": 100, "work_percent": 100, "work_secs": 180, "rest_percent": 50, "rest_secs": 180}}]}}"#
    );
    let file = folder.join(format!("{SECOND}.json"));
    fs::write(&file, &bad).expect("the file is written");

    let loaded = store.load_all().expect("the folder is read");
    let names: Vec<&str> = loaded.workouts.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["Valid"]);
    assert_eq!(loaded.skipped.len(), 1);
    assert!(matches!(
        loaded.skipped[0].cause,
        WorkoutError::Invalid(LimitError::InvalidRepetitions)
    ));
    assert_eq!(
        fs::read_to_string(&file).expect("the file is still there"),
        bad,
        "the skipped intervals file was changed"
    );
}

#[test]
fn a_missing_folder_is_an_empty_library_not_an_error() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = WorkoutStore::new(dir.path().join("never-created"));
    let loaded = store.load_all().expect("a missing folder is not an error");
    assert!(loaded.workouts.is_empty());
    assert!(loaded.skipped.is_empty());
}

#[test]
fn save_creates_the_folder_with_one_json_file_per_workout() {
    let dir = TempDir::new().expect("a temporary folder");
    let folder = dir.path().join("data").join("flywheel").join("workouts");
    let store = WorkoutStore::new(&folder);
    store
        .save(&workout(FIRST, "One"))
        .expect("the workout is saved");
    store
        .save(&workout(SECOND, "Two"))
        .expect("the workout is saved");
    assert_eq!(
        names(&folder),
        [format!("{FIRST}.json"), format!("{SECOND}.json")]
    );
}

#[test]
fn saving_again_replaces_the_workout_in_place() {
    let dir = TempDir::new().expect("a temporary folder");
    let folder = dir.path().join("workouts");
    let store = WorkoutStore::new(&folder);
    store.save(&workout(FIRST, "Old")).expect("saved");
    store.save(&workout(FIRST, "New")).expect("saved again");

    assert_eq!(names(&folder), [format!("{FIRST}.json")]);
    let loaded = store.load_all().expect("the folder is read");
    assert_eq!(loaded.workouts.len(), 1);
    assert_eq!(loaded.workouts[0].name, "New");
}

#[test]
fn an_invalid_workout_is_refused_and_leaves_no_file() {
    let dir = TempDir::new().expect("a temporary folder");
    let folder = dir.path().join("workouts");
    let store = WorkoutStore::new(&folder);
    let mut invalid = workout(FIRST, "Fine");
    invalid.name = String::new();
    assert!(matches!(
        store.save(&invalid),
        Err(SaveError::Invalid(LimitError::NameEmpty))
    ));
    assert!(!folder.exists() || names(&folder).is_empty());
}

#[test]
fn delete_removes_the_file_and_deleting_again_is_not_an_error() {
    let dir = TempDir::new().expect("a temporary folder");
    let folder = dir.path().join("workouts");
    let store = WorkoutStore::new(&folder);
    store.save(&workout(FIRST, "Gone")).expect("saved");

    store
        .delete(Uuid::parse_str(FIRST).expect("a valid id"))
        .expect("the file is deleted");
    assert!(names(&folder).is_empty());
    assert!(store.load_all().expect("read").workouts.is_empty());

    store
        .delete(Uuid::parse_str(FIRST).expect("a valid id"))
        .expect("a file that is already gone is not an error");
}

#[test]
fn corrupt_newer_and_mismatched_files_are_skipped_and_reported_and_left_alone() {
    let dir = TempDir::new().expect("a temporary folder");
    let folder = dir.path().join("workouts");
    let store = WorkoutStore::new(&folder);
    store.save(&workout(FIRST, "Valid")).expect("saved");

    let corrupt = format!("{SECOND}.json");
    let newer = "00000000-0000-4000-8000-0000000000c3.json".to_owned();
    // A file whose name does not match the id inside it is never loaded: saving or deleting it would touch another file.
    let mismatched = "renamed.json".to_owned();
    let contents = [
        (corrupt.clone(), "{ not json".to_owned()),
        (
            newer.clone(),
            r#"{"version": 3, "id": "00000000-0000-4000-8000-0000000000c3", "name": "Later", "description": "", "blocks": [{"kind": "ramp"}]}"#.to_owned(),
        ),
        (
            mismatched.clone(),
            format!(r#"{{"version": 1, "id": "{SECOND}", "name": "Moved", "description": "", "blocks": []}}"#),
        ),
    ];
    for (file, text) in &contents {
        fs::write(folder.join(file), text).expect("the file is written");
    }

    let loaded = store.load_all().expect("the folder is read");
    assert_eq!(
        loaded
            .workouts
            .iter()
            .map(|w| w.name.as_str())
            .collect::<Vec<_>>(),
        ["Valid"]
    );

    let mut skipped: Vec<(&str, bool)> = loaded
        .skipped
        .iter()
        .map(|skip| {
            (
                skip.file_name.as_str(),
                matches!(skip.cause, WorkoutError::Malformed(_)),
            )
        })
        .collect();
    skipped.sort();
    assert_eq!(
        skipped,
        [
            (corrupt.as_str(), true),
            (newer.as_str(), false),
            (mismatched.as_str(), false),
        ],
        "the skipped files and their causes"
    );
    assert!(matches!(
        loaded
            .skipped
            .iter()
            .find(|skip| skip.file_name == newer)
            .map(|skip| &skip.cause),
        Some(WorkoutError::NewerVersion {
            found: 3,
            supported: 2
        })
    ));
    assert!(matches!(
        loaded
            .skipped
            .iter()
            .find(|skip| skip.file_name == mismatched)
            .map(|skip| &skip.cause),
        Some(WorkoutError::IdMismatch { .. })
    ));

    for (file, text) in &contents {
        assert_eq!(
            fs::read_to_string(folder.join(file)).expect("the file is still there"),
            *text,
            "{file} was changed"
        );
    }
}

#[test]
fn temporary_files_and_folders_in_the_workouts_folder_are_ignored() {
    let dir = TempDir::new().expect("a temporary folder");
    let folder = dir.path().join("workouts");
    let store = WorkoutStore::new(&folder);
    store.save(&workout(FIRST, "Real")).expect("saved");
    fs::write(folder.join(format!("{SECOND}.json.tmp")), "half written").expect("written");
    fs::create_dir(folder.join("folder.json")).expect("a folder");

    let loaded = store.load_all().expect("read");
    assert_eq!(loaded.workouts.len(), 1);
    assert!(loaded.skipped.is_empty());
}

#[test]
fn loaded_workouts_come_back_sorted_by_name() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = WorkoutStore::new(dir.path().join("workouts"));
    store.save(&workout(FIRST, "beta")).expect("saved");
    store.save(&workout(SECOND, "Alpha")).expect("saved");
    let names: Vec<String> = store
        .load_all()
        .expect("read")
        .workouts
        .into_iter()
        .map(|w| w.name)
        .collect();
    assert_eq!(names, ["Alpha", "beta"]);
}
