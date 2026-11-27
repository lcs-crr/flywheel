//! The settings file: its JSON shape, what counts as valid, and how it is saved and loaded.

use std::fs;

use flywheel_core::{
    Ftp, LoadOutcome, RememberedTrainer, RememberedWindow, Settings, SettingsError, SettingsStore,
};
use tempfile::TempDir;

fn ftp(watts: i64) -> Ftp {
    Ftp::new(watts).expect("a valid FTP")
}

fn remembered() -> RememberedTrainer {
    RememberedTrainer {
        id: "fake-trainer-1".to_owned(),
        name: "Test Trainer A".to_owned(),
    }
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

#[test]
fn a_file_from_before_trainers_loads_with_no_remembered_trainer() {
    let settings = Settings::from_json(r#"{ "version": 1, "ftp": 240 }"#).expect("the file loads");
    assert_eq!(settings.ftp, ftp(240));
    assert_eq!(settings.trainer, None);
}

#[test]
fn settings_without_a_trainer_are_written_with_only_the_version_and_ftp() {
    let value: serde_json::Value =
        serde_json::from_str(&Settings::new(ftp(250)).to_json()).expect("the JSON parses");
    assert_eq!(value, serde_json::json!({ "version": 1, "ftp": 250 }));
}

#[test]
fn a_remembered_trainer_survives_a_json_round_trip() {
    let mut settings = Settings::new(ftp(250));
    settings.trainer = Some(remembered());

    let loaded = Settings::from_json(&settings.to_json()).expect("the written JSON is valid");

    assert_eq!(loaded, settings);
}

#[test]
fn debug_output_leaves_the_remembered_trainer_out() {
    let mut settings = Settings::new(ftp(250));
    settings.trainer = Some(remembered());

    let text = format!("{settings:?}");

    assert!(!text.contains("fake-trainer-1"));
    assert!(!text.contains("Test Trainer A"));
}

#[test]
fn a_remembered_trainer_is_saved_beside_the_ftp() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = store_in(&dir);
    let mut settings = Settings::new(ftp(230));
    settings.trainer = Some(remembered());

    store.save(&settings).expect("the settings are saved");

    let LoadOutcome::Valid(loaded) = store.load() else {
        panic!("the saved settings do not load");
    };
    assert_eq!(loaded.ftp, ftp(230));
    assert_eq!(loaded.trainer, Some(remembered()));
}

#[test]
fn a_file_from_before_window_sizes_loads_with_no_window() {
    let settings = Settings::from_json(r#"{ "version": 1, "ftp": 240 }"#).expect("the file loads");
    assert_eq!(settings.ftp, ftp(240));
    assert_eq!(settings.window, None);
    assert_eq!(Settings::VERSION, 1);
}

#[test]
fn settings_without_a_window_are_written_without_a_window_key() {
    let value: serde_json::Value =
        serde_json::from_str(&Settings::new(ftp(250)).to_json()).expect("the JSON parses");
    assert!(
        value.get("window").is_none(),
        "the file has a window key: {value}"
    );
}

#[test]
fn a_remembered_window_survives_a_json_round_trip() {
    let mut settings = Settings::new(ftp(250));
    settings.window = Some(RememberedWindow::new(1000, 700));

    let loaded = Settings::from_json(&settings.to_json()).expect("the written JSON is valid");

    assert_eq!(loaded, settings);
}

#[test]
fn a_remembered_window_is_saved_beside_the_ftp() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = store_in(&dir);
    let mut settings = Settings::new(ftp(230));
    settings.window = Some(RememberedWindow::new(1000, 700));

    store.save(&settings).expect("the settings are saved");

    let LoadOutcome::Valid(loaded) = store.load() else {
        panic!("the saved settings do not load");
    };
    assert_eq!(loaded.ftp, ftp(230));
    assert_eq!(loaded.window, Some(RememberedWindow::new(1000, 700)));
}

#[test]
fn a_window_of_1000_by_700_and_one_of_exactly_400_by_300_are_valid() {
    assert_eq!(RememberedWindow::new(1000, 700).size(), Some((1000, 700)));
    assert_eq!(RememberedWindow::new(400, 300).size(), Some((400, 300)));
}

#[test]
fn a_window_with_a_side_under_the_minimum_or_not_positive_is_refused() {
    for (width, height) in [
        (0, 700),
        (1000, 0),
        (-5, 700),
        (1000, -5),
        (399, 300),
        (400, 299),
    ] {
        assert_eq!(
            RememberedWindow::new(width, height).size(),
            None,
            "a {width} by {height} window was accepted"
        );
    }
}

#[test]
fn a_window_from_this_release_with_an_unknown_field_still_loads() {
    let text = r#"{ "version": 1, "ftp": 240, "window": { "width": 1000, "height": 700 }, "a_field_from_a_later_release": true }"#;
    let settings = Settings::from_json(text).expect("the file loads");
    assert_eq!(settings.ftp, ftp(240));
    assert_eq!(settings.window, Some(RememberedWindow::new(1000, 700)));
}

#[test]
fn a_window_with_a_zero_or_negative_size_loads_but_is_refused() {
    let dir = TempDir::new().expect("a temporary folder");
    fs::write(
        dir.path().join("settings.json"),
        r#"{ "version": 1, "ftp": 200, "window": { "width": -5, "height": 0 } }"#,
    )
    .expect("the file is written");

    let LoadOutcome::Valid(settings) = store_in(&dir).load() else {
        panic!("settings with a zero or negative window do not load");
    };
    assert_eq!(settings.ftp, ftp(200));
    let window = settings.window.expect("the window is there");
    assert_eq!(window.size(), None);
}

#[test]
fn a_window_that_cannot_be_read_costs_the_rider_nothing_but_the_size() {
    // Each of these is a `window` value that is not a pair of whole numbers that fit in 32 bits: a width past that range, a missing side, a fractional size, a size that is text, and a value that is not an object.
    for window in [
        r#"{ "width": 3000000000, "height": 700 }"#,
        r#"{ "height": 700 }"#,
        r#"{ "width": 1000.5, "height": 700 }"#,
        r#"{ "width": "wide", "height": 700 }"#,
        r#""wide""#,
    ] {
        let dir = TempDir::new().expect("a temporary folder");
        let text = format!(
            r#"{{ "version": 1, "ftp": 240, "trainer": {{ "id": "fake-trainer-1", "name": "Test Trainer A" }}, "window": {window} }}"#
        );
        fs::write(dir.path().join("settings.json"), text).expect("the file is written");

        let LoadOutcome::Valid(settings) = store_in(&dir).load() else {
            panic!("settings with the window {window} do not load");
        };
        assert_eq!(settings.ftp, ftp(240), "the FTP is lost for {window}");
        assert_eq!(
            settings.trainer,
            Some(remembered()),
            "the remembered trainer is lost for {window}"
        );
        assert_eq!(settings.window, None, "the window {window} is not dropped");
    }
}

#[test]
fn a_window_saved_before_the_maximized_state_loads_as_not_maximized() {
    let text = r#"{ "version": 1, "ftp": 240, "window": { "width": 1000, "height": 700 } }"#;
    let settings = Settings::from_json(text).expect("the file loads");
    let window = settings.window.expect("the window is there");
    assert_eq!(window.size(), Some((1000, 700)));
    assert!(
        !window.maximized,
        "a window saved without a maximized key loaded as maximized"
    );
}

#[test]
fn a_maximized_window_survives_a_json_round_trip() {
    let mut settings = Settings::new(ftp(250));
    settings.window = Some(RememberedWindow {
        maximized: true,
        ..RememberedWindow::new(1000, 700)
    });

    let loaded = Settings::from_json(&settings.to_json()).expect("the written JSON is valid");

    assert_eq!(loaded, settings);
}

#[test]
fn a_maximized_window_is_saved_beside_the_ftp() {
    let dir = TempDir::new().expect("a temporary folder");
    let store = store_in(&dir);
    let mut settings = Settings::new(ftp(230));
    settings.window = Some(RememberedWindow {
        maximized: true,
        ..RememberedWindow::new(1000, 700)
    });

    store.save(&settings).expect("the settings are saved");

    let LoadOutcome::Valid(loaded) = store.load() else {
        panic!("the saved settings do not load");
    };
    assert_eq!(loaded.ftp, ftp(230));
    assert_eq!(
        loaded.window,
        Some(RememberedWindow {
            maximized: true,
            ..RememberedWindow::new(1000, 700)
        })
    );
}

#[test]
fn a_window_that_is_not_maximized_is_written_without_a_maximized_key() {
    let mut settings = Settings::new(ftp(250));
    settings.window = Some(RememberedWindow::new(1000, 700));

    let value: serde_json::Value =
        serde_json::from_str(&settings.to_json()).expect("the JSON parses");

    assert_eq!(
        value["window"],
        serde_json::json!({ "width": 1000, "height": 700 }),
        "the window is not written as it was before the maximized state"
    );
}

#[test]
fn a_maximized_window_is_written_with_a_maximized_key() {
    let mut settings = Settings::new(ftp(250));
    settings.window = Some(RememberedWindow {
        maximized: true,
        ..RememberedWindow::new(1000, 700)
    });

    let value: serde_json::Value =
        serde_json::from_str(&settings.to_json()).expect("the JSON parses");

    assert_eq!(
        value["window"],
        serde_json::json!({ "width": 1000, "height": 700, "maximized": true })
    );
}

#[test]
fn a_maximized_window_with_a_zero_size_loads_as_maximized_with_no_size() {
    let dir = TempDir::new().expect("a temporary folder");
    fs::write(
        dir.path().join("settings.json"),
        r#"{ "version": 1, "ftp": 200, "window": { "width": 0, "height": 0, "maximized": true } }"#,
    )
    .expect("the file is written");

    let LoadOutcome::Valid(settings) = store_in(&dir).load() else {
        panic!("settings with a maximized window of zero size do not load");
    };
    assert_eq!(settings.ftp, ftp(200));
    let window = settings.window.expect("the window is there");
    assert!(window.maximized);
    assert_eq!(window.size(), None);
}
