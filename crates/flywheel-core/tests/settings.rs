//! The settings file: its JSON shape, what counts as valid, and how it is saved and loaded.

use std::fs;

use flywheel_core::{Ftp, LoadOutcome, Settings, SettingsError, SettingsStore};
use tempfile::TempDir;

fn ftp(watts: i64) -> Ftp {
    Ftp::new(watts).expect("a valid FTP")
}

fn store_in(dir: &TempDir) -> SettingsStore {
    SettingsStore::new(dir.path().join("settings.json"))
}

#[test]
fn settings_survive_a_json_round_trip() {
    let settings = Settings::new(ftp(250));
    let loaded = Settings::from_json(&settings.to_json()).expect("the written JSON is valid");
    assert_eq!(loaded, settings);
}

#[test]
fn settings_are_written_with_schema_version_one() {
    let value: serde_json::Value =
        serde_json::from_str(&Settings::new(ftp(250)).to_json()).expect("the JSON parses");
    assert_eq!(value["version"], 1);
    assert_eq!(value["ftp"], 250);
}

#[test]
fn a_version_one_file_with_an_unknown_field_still_loads() {
    let text = r#"{ "version": 1, "ftp": 240, "a_field_from_a_later_release": true }"#;
    let settings = Settings::from_json(text).expect("the file loads");
    assert_eq!(settings.ftp, ftp(240));
}

#[test]
fn a_missing_file_means_no_valid_settings() {
    let dir = TempDir::new().expect("a temporary folder");
    assert!(matches!(
        store_in(&dir).load(),
        LoadOutcome::NoValidSettings(SettingsError::Missing)
    ));
}

#[test]
fn an_empty_file_means_no_valid_settings() {
    let dir = TempDir::new().expect("a temporary folder");
    fs::write(dir.path().join("settings.json"), "").expect("the file is written");
    assert!(matches!(
        store_in(&dir).load(),
        LoadOutcome::NoValidSettings(SettingsError::Malformed(_))
    ));
}

#[test]
fn corrupt_json_means_no_valid_settings() {
    let dir = TempDir::new().expect("a temporary folder");
    fs::write(
        dir.path().join("settings.json"),
        r#"{ "version": 1, "ftp": "#,
    )
    .expect("the file is written");
    assert!(matches!(
        store_in(&dir).load(),
        LoadOutcome::NoValidSettings(SettingsError::Malformed(_))
    ));
}

#[test]
fn an_out_of_range_ftp_in_the_file_means_no_valid_settings() {
    for watts in [49, 601] {
        let dir = TempDir::new().expect("a temporary folder");
        let text = format!(r#"{{ "version": 1, "ftp": {watts} }}"#);
        fs::write(dir.path().join("settings.json"), text).expect("the file is written");
        assert!(
            matches!(
                store_in(&dir).load(),
                LoadOutcome::NoValidSettings(SettingsError::Malformed(_))
            ),
            "an FTP of {watts} W in the file loaded"
        );
    }
}

#[test]
fn a_newer_schema_version_means_no_valid_settings() {
    let dir = TempDir::new().expect("a temporary folder");
    fs::write(
        dir.path().join("settings.json"),
        r#"{ "version": 2, "ftp": 240 }"#,
    )
    .expect("the file is written");
    assert!(matches!(
        store_in(&dir).load(),
        LoadOutcome::NoValidSettings(SettingsError::NewerVersion {
            found: 2,
            supported: 1
        })
    ));
}

#[test]
fn a_settings_path_that_cannot_be_read_means_no_valid_settings() {
    let dir = TempDir::new().expect("a temporary folder");
    // A folder where the file should be cannot be read as text, whoever runs the test.
    fs::create_dir_all(dir.path().join("settings.json")).expect("the folder is created");
    assert!(matches!(
        store_in(&dir).load(),
        LoadOutcome::NoValidSettings(SettingsError::Unreadable(_))
    ));
}

#[test]
fn save_creates_the_folder_and_leaves_no_temp_file_behind() {
    let dir = TempDir::new().expect("a temporary folder");
    let folder = dir.path().join("config").join("flywheel");
    let store = SettingsStore::new(folder.join("settings.json"));

    store
        .save(&Settings::new(ftp(230)))
        .expect("the settings are saved");

    let names: Vec<String> = fs::read_dir(&folder)
        .expect("the folder exists")
        .map(|entry| {
            entry
                .expect("a folder entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(names, ["settings.json"]);
    assert!(matches!(store.load(), LoadOutcome::Valid(settings) if settings.ftp == ftp(230)));
}

#[test]
fn saving_again_replaces_the_previous_ftp() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = store_in(&dir);
    store
        .save(&Settings::new(ftp(200)))
        .expect("the first save");
    store
        .save(&Settings::new(ftp(250)))
        .expect("the second save");
    assert!(matches!(store.load(), LoadOutcome::Valid(settings) if settings.ftp == ftp(250)));
}
