// Drives the trainer status button and its dialog under Broadway, against the fake backend and against settings files in temporary folders. The error texts are written out here on purpose, so that changing the wording in the app fails these tests.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use common::ui::{Ui, run};
use common::widgets::{click, descendants, find_button, find_label};
use flywheel::{MainWindow, MainWindowInit};
use flywheel_trainer::fake::FakeBackend;
use flywheel_trainer::{ConnectionState, Feature, Features, Reading, Trainer};
use gtk::prelude::WidgetExt;
use relm4::{ComponentController, Controller};
use serde_json::{Value, json};
use tempfile::TempDir;

/// How long the window, the dialog or the settings file may take to change on the Broadway display.
const SHOWN_DEADLINE: Duration = Duration::from_secs(10);

const TRAINER_A: &str = "Test Trainer A";
const TRAINER_B: &str = "Test Trainer B";
const TRAINER_C: &str = "Test Trainer C";

const BLUETOOTH_OFF: &str = "Bluetooth is off, or no Bluetooth adapter was found. Turn Bluetooth on in your system settings, or plug in an adapter, then try again.";
const MISSING_TARGET_POWER: &str =
    "This trainer does not support target power control, which Flywheel needs.";
const HELD_BY_ANOTHER_APP: &str =
    "Another app is already controlling this trainer. Close it, then try again.";

fn ride_features() -> Features {
    Features {
        cadence: true,
        power_measurement: true,
        power_target_setting: true,
        ..Features::default()
    }
}

/// A backend with three synthetic system-connected trainers. A and B can ride. C has no target power control.
fn backend() -> Arc<FakeBackend> {
    let backend = Arc::new(FakeBackend::new());
    backend.add_trainer("fake-trainer-1", TRAINER_A, ride_features());
    backend.add_trainer("fake-trainer-2", TRAINER_B, ride_features());
    backend.add_trainer(
        "fake-trainer-3",
        TRAINER_C,
        ride_features().without(Feature::PowerTargetSetting),
    );
    backend
}

/// The settings file of a test, in a folder of its own.
fn settings_path(folder: &TempDir) -> PathBuf {
    folder.path().join("flywheel").join("settings.json")
}

/// Writes `text` as the settings file at `path`, creating its folder first.
fn write_settings(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a settings file has a folder"))
        .expect("the settings folder can be created");
    fs::write(path, text).expect("the settings file can be written");
}

/// The settings file as JSON.
fn saved(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("the settings file is readable"))
        .expect("the settings file is JSON")
}

/// Launches the main window on the settings file at `path`, with `backend` as its trainers.
fn launch(ui: &Ui, path: &Path, backend: &Arc<FakeBackend>) -> Controller<MainWindow> {
    ui.launch::<MainWindow>(MainWindowInit {
        settings_path: path.to_path_buf(),
        workouts_dir: path.with_file_name("workouts"),
        trainer_backend: backend.clone(),
        ride_clock: Arc::new(flywheel::MonotonicClock::new()),
        screen_keeper: std::rc::Rc::new(common::app::CountingKeeper::default()),
    })
    .detach()
}

/// The header bar's trainer button, which is the one whose tooltip starts with "Trainer:".
fn status_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .find(|button| {
            button.is_mapped()
                && button
                    .tooltip_text()
                    .is_some_and(|text| text.starts_with("Trainer:"))
        })
}

/// Whether the trainer button shows exactly `tooltip`.
fn shows_tooltip(window: &impl IsA<gtk::Widget>, tooltip: &str) -> bool {
    status_button(window).is_some_and(|button| button.tooltip_text().as_deref() == Some(tooltip))
}

/// The trainer dialog over the window, if one is open.
fn trainer_dialog(window: &impl IsA<gtk::Widget>) -> Option<adw::Dialog> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::Dialog>().ok())
        .find(|dialog| dialog.is_mapped() && dialog.title().as_str() == "Trainer")
}

/// The row of the trainer named `name` in the open trainer dialog.
fn trainer_row(window: &impl IsA<gtk::Widget>, name: &str) -> Option<adw::ActionRow> {
    let dialog = trainer_dialog(window)?;
    descendants(&dialog)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .find(|row| row.is_mapped() && row.title().as_str() == name)
}

/// How many trainer rows the open trainer dialog shows.
fn trainer_row_count(window: &impl IsA<gtk::Widget>) -> usize {
    trainer_dialog(window).map_or(0, |dialog| {
        descendants(&dialog)
            .into_iter()
            .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
            .filter(|row| row.is_mapped())
            .count()
    })
}

/// Whether the open trainer dialog shows `text` inline, which is where an error belongs.
fn shown_inline(window: &impl IsA<gtk::Widget>, text: &str) -> bool {
    trainer_dialog(window).is_some_and(|dialog| find_label(&dialog, text).is_some())
}

/// Opens the trainer dialog by pressing the header button, as the rider does.
fn open_trainer_dialog(ui: &Ui, window: &adw::ApplicationWindow) {
    let button = status_button(window).expect("the header bar shows the trainer button");
    click(&button);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || trainer_dialog(window).is_some()),
        "the trainer button does not open the dialog"
    );
}

/// The FTP entry in Preferences.
fn ftp_row(root: &impl IsA<gtk::Widget>) -> Option<adw::EntryRow> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::EntryRow>().ok())
        .find(|row| row.is_mapped() && row.title().as_str() == "FTP")
}

/// Chooses Preferences from the primary menu, as the rider does.
fn choose_preferences(window: &adw::ApplicationWindow) {
    let menu_button = descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::MenuButton>().ok())
        .find(|button| button.is_mapped())
        .expect("the header bar shows the primary menu");
    let menu = menu_button
        .menu_model()
        .expect("the primary menu has items");
    let attribute = |name: &str| {
        menu.item_attribute_value(0, name, None)
            .and_then(|value| value.str().map(str::to_owned))
    };
    let action = attribute("action").expect("the Preferences item has an action");
    WidgetExt::activate_action(window, &action, None).expect("the Preferences action exists");
}

/// Writes a valid settings file with an FTP of `ftp` and the trainer A remembered.
fn write_settings_with_trainer(path: &Path, ftp: u32) {
    write_settings(
        path,
        &json!({
            "version": 1,
            "ftp": ftp,
            "trainer": {"id": "fake-trainer-1", "name": TRAINER_A}
        })
        .to_string(),
    );
}

#[test]
fn the_header_button_opens_the_trainer_dialog() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
    let backend = backend();
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shows_tooltip(
                window,
                "Trainer: disconnected"
            )),
            "the header bar has no trainer button that says the trainer is disconnected"
        );

        open_trainer_dialog(ui, window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_A).is_some()),
            "the dialog does not show the system-connected trainer"
        );
    });
}

#[test]
fn trainer_choices_scroll_at_the_minimum_phone_window_size() {
    run(|ui| {
        let folder = TempDir::new().expect("a temporary folder");
        let path = settings_path(&folder);
        write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
        let backend = Arc::new(FakeBackend::new());
        for index in 0..18 {
            backend.add_trainer(
                &format!("fake-trainer-{index}"),
                &format!("Synthetic trainer {index}"),
                ride_features(),
            );
        }

        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.set_default_size(360, 294);
        window.present();
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.is_mapped()));
        open_trainer_dialog(ui, window);

        assert!(ui.wait_until(SHOWN_DEADLINE, || trainer_row_count(window) == 18));
        let dialog = trainer_dialog(window).expect("the trainer dialog is open");
        let scrolled = descendants(&dialog)
            .into_iter()
            .find_map(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
            .expect("trainer choices are in a scrollable viewport");
        let adjustment = scrolled.vadjustment();
        assert!(
            adjustment.upper() > adjustment.page_size(),
            "the trainer choices cannot scroll to trainers below the viewport"
        );
    });
}

#[test]
fn the_picker_follows_system_connections_and_hides_unused_offline_trainers() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
    let backend = backend();
    backend.set_system_connected("fake-trainer-3", false);
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        open_trainer_dialog(ui, window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_A).is_some()
                && trainer_row(window, TRAINER_B).is_some()),
            "the dialog does not list both system-connected trainers"
        );
        assert_eq!(trainer_row_count(window), 2);
        assert!(trainer_row(window, TRAINER_C).is_none());
        backend.set_system_connected("fake-trainer-2", false);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_B).is_none()),
            "an unused trainer stays visible after Bluetooth disconnects"
        );
        backend.set_system_connected("fake-trainer-2", true);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_B).is_some()),
            "a trainer does not reappear after reconnecting in Bluetooth Settings"
        );
    });
}

#[test]
fn a_previously_used_unavailable_trainer_is_disabled_and_marked_disconnected() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(
        &path,
        &json!({
            "version": 1,
            "ftp": 200,
            "trainer_history": [{"id": "fake-trainer-1", "name": TRAINER_A}]
        })
        .to_string(),
    );
    let backend = backend();
    backend.set_system_connected("fake-trainer-1", false);
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        open_trainer_dialog(ui, window);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_A).is_some()),
            "the dialog does not show the unavailable remembered trainer"
        );
        let row = trainer_row(window, TRAINER_A).expect("the unavailable row was just found");
        assert_eq!(row.subtitle().as_deref(), Some("Disconnected"));
        assert!(
            !row.is_sensitive(),
            "an unavailable trainer can be selected"
        );
        assert!(
            find_button(window, "Troubleshoot trainer connection").is_some(),
            "the dialog has no trainer connection troubleshooting link"
        );
    });
}

#[test]
fn picking_a_trainer_connects_and_live_power_and_cadence_update() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
    let backend = backend();
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        open_trainer_dialog(ui, window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_A).is_some()),
            "the dialog does not list the system-connected trainer"
        );

        adw::prelude::ActionRowExt::activate(&trainer_row(window, TRAINER_A).expect("row A"));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shows_tooltip(
                window,
                "Trainer: connected"
            )),
            "picking the trainer does not connect it"
        );
        let fake = backend.last_connected().expect("the pick made a link");
        fake.inject_reading(Reading {
            power_watts: Some(208),
            cadence_rpm: Some(90.0),
            ..Reading::default()
        });
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "208 W").is_some()
                && find_label(window, "90 rpm").is_some()),
            "the dialog does not show the live power and cadence"
        );
        assert!(
            find_label(window, TRAINER_A).is_some(),
            "the connected dialog does not name the trainer"
        );
    });
}

#[test]
fn a_picked_trainer_is_remembered_and_the_ftp_is_kept() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(
        &path,
        &json!({
            "version": 1,
            "ftp": 240,
            "trainer_history": [
                {"id": "fake-trainer-2", "name": TRAINER_B},
                {"id": "fake-trainer-1", "name": TRAINER_A}
            ]
        })
        .to_string(),
    );
    let backend = backend();
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        open_trainer_dialog(ui, window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_A).is_some()),
            "the dialog does not list the system-connected trainer"
        );

        adw::prelude::ActionRowExt::activate(&trainer_row(window, TRAINER_A).expect("row A"));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved(&path).get("trainer").is_some()),
            "the picked trainer is not written to the settings file"
        );
        assert_eq!(
            saved(&path),
            json!({
                "version": 1,
                "ftp": 240,
                "trainer": {"id": "fake-trainer-1", "name": TRAINER_A},
                "trainer_history": [
                    {"id": "fake-trainer-1", "name": TRAINER_A},
                    {"id": "fake-trainer-2", "name": TRAINER_B}
                ]
            })
        );
    });
}

#[test]
fn a_remembered_trainer_waits_until_it_is_live_then_reconnects_without_the_dialog() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
    let backend = backend();
    run(move |ui| {
        let first = launch(ui, &path, &backend);
        let window = first.widget();
        window.present();
        open_trainer_dialog(ui, window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_A).is_some()),
            "the dialog does not list the system-connected trainer"
        );
        adw::prelude::ActionRowExt::activate(&trainer_row(window, TRAINER_A).expect("row A"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved(&path).get("trainer").is_some()),
            "the picked trainer is not written to the settings file"
        );
        assert_eq!(backend.connect_attempts(), 1);
        backend.set_system_connected("fake-trainer-1", false);
        window.destroy();
        drop(first);

        let second = launch(ui, &path, &backend);
        let relaunched = second.widget();
        relaunched.present();

        ui.pump_for(Duration::from_millis(700));
        assert_eq!(
            backend.connect_attempts(),
            1,
            "the remembered trainer is connected before the system reports it live"
        );
        assert!(
            trainer_dialog(relaunched).is_none(),
            "waiting for the remembered trainer opens the picker"
        );
        backend.set_system_connected("fake-trainer-1", true);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shows_tooltip(
                relaunched,
                "Trainer: connected"
            )),
            "the new window does not reconnect to the remembered trainer"
        );
        assert_eq!(
            backend.connect_attempts(),
            2,
            "the new window did not connect once more"
        );
        assert!(
            trainer_dialog(relaunched).is_none(),
            "the trainer dialog opened on its own"
        );
    });
}

#[test]
fn stop_drops_the_link_and_keeps_the_remembered_trainer_without_reconnecting() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings_with_trainer(&path, 200);
    let backend = backend();
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shows_tooltip(
                window,
                "Trainer: connected"
            )),
            "the remembered trainer does not reconnect at launch"
        );
        let fake = backend.last_connected().expect("the launch made a link");
        open_trainer_dialog(ui, window);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_button(window, "Stop using trainer")
                .is_some()),
            "the dialog has no Stop using trainer button"
        );
        click(&find_button(window, "Stop using trainer").expect("the Stop button was just found"));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shows_tooltip(
                window,
                "Trainer: disconnected"
            )),
            "Stop does not drop the link"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || *fake.connection_state().borrow()
                == ConnectionState::Disconnected),
            "the trainer is still connected after Stop"
        );
        assert_eq!(
            saved(&path)["trainer"]["id"],
            json!("fake-trainer-1"),
            "Stop forgot the remembered trainer"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_A)
                .is_some_and(|row| row.is_sensitive())),
            "Stop removed the trainer from the selectable rows"
        );
        backend.set_system_connected("fake-trainer-1", false);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_A)
                .is_some_and(|row| !row.is_sensitive()
                    && row
                        .subtitle()
                        .is_some_and(|subtitle| subtitle.as_str() == "Disconnected"))),
            "the trainer does not become a disabled row when its system link drops"
        );
        backend.set_system_connected("fake-trainer-1", true);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_A)
                .is_some_and(|row| row.is_sensitive())),
            "the trainer does not become selectable again when its system link returns"
        );
        ui.pump_for(Duration::from_millis(700));
        assert_eq!(
            backend.connect_attempts(),
            1,
            "Stop selected the remembered trainer again in the same launch"
        );
    });
}

#[test]
fn forget_disconnects_and_clears_the_file_entry() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings_with_trainer(&path, 200);
    let backend = backend();
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shows_tooltip(
                window,
                "Trainer: connected"
            )),
            "the remembered trainer does not reconnect at launch"
        );
        let fake = backend.last_connected().expect("the launch made a link");
        open_trainer_dialog(ui, window);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_button(window, "Forget trainer")
                .is_some()),
            "the dialog has no Forget trainer button"
        );
        click(&find_button(window, "Forget trainer").expect("the Forget button was just found"));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved(&path)
                == json!({"version": 1, "ftp": 200})),
            "Forget does not clear the trainer from the settings file"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shows_tooltip(
                window,
                "Trainer: disconnected"
            )),
            "Forget does not disconnect the trainer"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || *fake.connection_state().borrow()
                == ConnectionState::Disconnected),
            "the trainer is still connected after Forget"
        );
    });
}

#[test]
fn bluetooth_off_shows_its_message_inline_and_no_toast() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
    let backend = backend();
    backend.set_bluetooth_available(false);
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        open_trainer_dialog(ui, window);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shown_inline(window, BLUETOOTH_OFF)),
            "Bluetooth being off is not shown inline in the dialog"
        );
        assert_no_toast(window, BLUETOOTH_OFF);
    });
}

#[test]
fn a_trainer_without_target_power_shows_the_missing_feature_inline() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
    let backend = backend();
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        open_trainer_dialog(ui, window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_C).is_some()),
            "the dialog does not list the system-connected trainer"
        );

        adw::prelude::ActionRowExt::activate(&trainer_row(window, TRAINER_C).expect("row C"));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shown_inline(
                window,
                MISSING_TARGET_POWER
            )),
            "the missing feature is not shown inline in the dialog"
        );
        assert_no_toast(window, MISSING_TARGET_POWER);
        assert!(
            shows_tooltip(window, "Trainer: disconnected"),
            "a refused trainer leaves the link up"
        );
    });
}

#[test]
fn a_trainer_held_by_another_app_shows_its_message_inline() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
    let backend = backend();
    backend.refuse_control("fake-trainer-2");
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        open_trainer_dialog(ui, window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trainer_row(window, TRAINER_B).is_some()),
            "the dialog does not list the system-connected trainer"
        );

        adw::prelude::ActionRowExt::activate(&trainer_row(window, TRAINER_B).expect("row B"));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shown_inline(window, HELD_BY_ANOTHER_APP)),
            "the trainer held by another app is not shown inline in the dialog"
        );
        assert_no_toast(window, HELD_BY_ANOTHER_APP);
    });
}

#[test]
fn a_launch_failure_is_silent_until_the_dialog_opens() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings_with_trainer(&path, 200);
    let backend = backend();
    backend.refuse_control("fake-trainer-1");
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || backend.connect_attempts() == 1),
            "the remembered trainer is not tried at launch"
        );
        ui.pump_for(Duration::from_millis(300));

        assert!(
            trainer_dialog(window).is_none(),
            "a launch failure opened the dialog"
        );
        assert!(
            find_label(window, HELD_BY_ANOTHER_APP).is_none(),
            "a launch failure showed its message before the dialog opened"
        );
        assert!(
            shows_tooltip(window, "Trainer: disconnected"),
            "a failed launch does not leave the trainer disconnected"
        );

        open_trainer_dialog(ui, window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shown_inline(window, HELD_BY_ANOTHER_APP)),
            "opening the dialog does not show the launch failure"
        );
        assert!(
            shown_inline(window, HELD_BY_ANOTHER_APP),
            "opening the dialog clears the launch failure"
        );
    });
}

#[test]
fn changing_the_ftp_keeps_the_remembered_trainer() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings_with_trainer(&path, 200);
    let backend = backend();
    run(move |ui| {
        let controller = launch(ui, &path, &backend);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shows_tooltip(
                window,
                "Trainer: connected"
            )),
            "the remembered trainer does not reconnect at launch"
        );

        choose_preferences(window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ftp_row(window).is_some()),
            "Preferences does not show the FTP entry"
        );
        ftp_row(window)
            .expect("Preferences has an FTP entry")
            .set_text("250");

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved(&path)["ftp"] == json!(250)),
            "the Preferences change is not saved"
        );
        assert_eq!(
            saved(&path),
            json!({
                "version": 1,
                "ftp": 250,
                "trainer": {"id": "fake-trainer-1", "name": TRAINER_A},
                "trainer_history": [{"id": "fake-trainer-1", "name": TRAINER_A}]
            }),
            "saving the FTP dropped the remembered trainer"
        );
    });
}

/// A trainer error belongs inline in the dialog, not in a toast. The window has a toast overlay for the workout deletes, so this checks the message itself: it is shown once in the window, which is the label in the dialog.
fn assert_no_toast(window: &impl IsA<gtk::Widget>, text: &str) {
    let shown = descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
        .filter(|label| label.is_mapped() && label.text() == text)
        .count();
    assert_eq!(
        shown, 1,
        "the message is shown {shown} times in the window, so it may also be a toast"
    );
}
