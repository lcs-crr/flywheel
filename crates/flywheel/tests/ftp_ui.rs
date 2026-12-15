// Runs the first-launch prompt and the Preferences dialog under Broadway, against settings files in temporary folders.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use common::ui::{Ui, run};
use common::widgets::{
    click, descendants, find_button, find_buttons_by_tooltip, find_combo_rows, find_entry_rows,
    find_label,
};
use flywheel::{MainWindow, MainWindowInit, application};
use flywheel_core::Ftp;
use flywheel_trainer::fake::FakeBackend;
use gtk::prelude::WidgetExt;
use relm4::{ComponentController, Controller};
use serde_json::json;
use tempfile::TempDir;

/// How long the window, a dialog or the settings file may take to change on the Broadway display.
const SHOWN_DEADLINE: Duration = Duration::from_secs(10);

/// The hint the prompt shows, and the Preferences dialog shows while its value is invalid.
const HINT: &str = "Enter a whole number of watts from 50 to 600.";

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

/// Launches the main window on the settings file at `path`. The controller keeps the window and its model alive.
fn launch(ui: &Ui, path: &Path) -> Controller<MainWindow> {
    ui.launch::<MainWindow>(MainWindowInit {
        settings_path: path.to_path_buf(),
        workouts_dir: path.with_file_name("workouts"),
        trainer_backend: Arc::new(FakeBackend::new()),
        ride_clock: Arc::new(flywheel::MonotonicClock::new()),
        screen_keeper: std::rc::Rc::new(common::app::CountingKeeper::default()),
    })
    .detach()
}

/// The FTP entry the rider can see, in the prompt or in Preferences.
fn ftp_row(root: &impl IsA<gtk::Widget>) -> Option<adw::EntryRow> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::EntryRow>().ok())
        .find(|row| row.is_mapped() && row.title().as_str() == "FTP")
}

/// The dialog over the window, which is the prompt or Preferences.
fn open_dialog(root: &impl IsA<gtk::Widget>) -> Option<adw::Dialog> {
    descendants(root)
        .into_iter()
        .find_map(|widget| widget.downcast::<adw::Dialog>().ok())
}

/// The FTP in the settings file, or None when the file is missing or does not hold an FTP.
fn saved_ftp(path: &Path) -> Option<u64> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<serde_json::Value>(&text).ok()?["ftp"].as_u64()
}

/// Chooses Preferences from the primary menu as the rider does: the first item must be Preferences, and choosing it runs its action.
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
    assert_eq!(
        attribute("label").as_deref(),
        Some("Preferences"),
        "the first item of the primary menu is not Preferences"
    );
    let action = attribute("action").expect("the Preferences item has an action");
    WidgetExt::activate_action(window, &action, None).expect("the Preferences action exists");
}

#[test]
fn a_first_launch_asks_for_the_ftp_and_continue_saves_the_prefilled_200() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &path);
        let window = controller.widget();
        window.present();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
            "the first launch does not ask for the FTP"
        );
        let button = find_button(window, "Continue").expect("the prompt has a Continue button");
        assert!(
            button.is_sensitive(),
            "the prefilled 200 is valid, so Continue is insensitive"
        );
        assert!(
            !path.exists(),
            "the settings file is written before Continue is pressed"
        );

        click(&button);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || path.is_file()),
            "Continue does not write the settings file"
        );
        let saved: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(&path).expect("the settings file is readable"),
        )
        .expect("the settings file is JSON");
        assert_eq!(saved, json!({"version": 1, "ftp": 200}));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_none()),
            "the prompt stays open after Continue"
        );
        assert_eq!(
            controller.model().ftp(),
            Some(Ftp::new(200).expect("200 is in range"))
        );
    });
}

#[test]
fn the_first_launch_ftp_edit_stays_visible_when_the_viewport_shrinks() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &path);
        let window = controller.widget();
        window.set_default_size(420, 520);
        window.present();
        assert!(ui.wait_until(SHOWN_DEADLINE, || ftp_row(window).is_some()));

        let row = ftp_row(window).expect("the prompt has an FTP entry");
        let viewport = row
            .ancestor(gtk::Viewport::static_type())
            .and_downcast::<gtk::Viewport>()
            .expect("the FTP field is in a viewport");
        row.set_text("275");
        row.grab_focus();
        let focus = gtk::prelude::GtkWindowExt::focus(window).expect("the FTP field has focus");
        assert!(focus.is_ancestor(&row));

        window.set_default_size(360, 220);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || {
                (window.width(), window.height()) == (360, 220)
                    && focus.is_mapped()
                    && focus.compute_bounds(&viewport).is_some_and(|bounds| {
                        bounds.y() >= 0.0
                            && bounds.y() + bounds.height() <= viewport.height() as f32
                    })
            }),
            "focused FTP bounds {:?} inside {}px viewport with {}×{} window",
            focus.compute_bounds(&viewport),
            viewport.height(),
            window.width(),
            window.height()
        );

        window.set_default_size(420, 520);
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            (window.width(), window.height()) == (420, 520)
                && ftp_row(window).as_ref() == Some(&row)
                && find_button(window, "Continue").is_some()
        }));
        assert_eq!(row.text(), "275");
        click(&find_button(window, "Continue").expect("the prompt has a Continue button"));
        assert!(ui.wait_until(SHOWN_DEADLINE, || saved_ftp(&path) == Some(275)));
    });
}

#[test]
fn an_ftp_outside_50_to_600_or_not_a_whole_number_keeps_continue_insensitive() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &path);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
            "the first launch does not ask for the FTP"
        );
        let row = ftp_row(window).expect("the prompt has an FTP entry");
        let button = find_button(window, "Continue").expect("the prompt has a Continue button");

        for text in ["601", "49", "", "2.5", "abc"] {
            row.set_text(text);
            assert!(
                ui.wait_until(SHOWN_DEADLINE, || !button.is_sensitive()),
                "Continue stays sensitive for {text:?}"
            );
        }
        row.set_text("600");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || button.is_sensitive()),
            "Continue stays insensitive for the bound 600"
        );
        assert!(!path.exists(), "an invalid entry was saved");
    });
}

#[test]
fn a_valid_settings_file_opens_the_window_without_the_prompt() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    let original = r#"{"version": 1, "ftp": 250}"#;
    write_settings(&path, original);
    run(move |ui| {
        let controller = launch(ui, &path);
        let window = controller.widget();
        window.present();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Flywheel").is_some()),
            "the main window is not shown"
        );
        assert!(
            find_label(window, HINT).is_none(),
            "a valid settings file still shows the first-launch prompt"
        );
        assert_eq!(
            controller.model().ftp(),
            Some(Ftp::new(250).expect("250 is in range"))
        );
        assert_eq!(
            fs::read_to_string(&path).expect("the settings file is readable"),
            original,
            "a valid settings file was rewritten at startup"
        );
    });
}

#[test]
fn a_corrupt_settings_file_asks_for_the_ftp_and_is_replaced_on_continue() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    let corrupt = "{ not json";
    write_settings(&path, corrupt);
    run(move |ui| {
        let controller = launch(ui, &path);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
            "a corrupt settings file does not ask for the FTP"
        );
        assert_eq!(
            fs::read_to_string(&path).expect("the settings file is readable"),
            corrupt,
            "the corrupt file was rewritten before Continue"
        );

        click(&find_button(window, "Continue").expect("the prompt has a Continue button"));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_ftp(&path) == Some(200)),
            "Continue does not replace the corrupt file"
        );
    });
}

#[test]
fn a_newer_settings_file_is_asked_about_but_never_overwritten() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    let newer = r#"{"version": 2, "ftp": 250, "units": "metric"}"#;
    write_settings(&path, newer);
    run(move |ui| {
        let controller = launch(ui, &path);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
            "a newer settings file does not ask for the FTP"
        );

        click(&find_button(window, "Continue").expect("the prompt has a Continue button"));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_none()),
            "the prompt stays open after Continue"
        );
        assert_eq!(
            fs::read_to_string(&path).expect("the settings file is readable"),
            newer,
            "a newer settings file was overwritten"
        );
        assert_eq!(
            controller.model().ftp(),
            Some(Ftp::new(200).expect("200 is in range")),
            "the FTP entered at the prompt is not kept for this run"
        );
    });
}

#[test]
fn the_first_launch_prompt_cannot_be_dismissed_before_a_valid_ftp() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &path);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
            "the first launch does not ask for the FTP"
        );
        let dialog = open_dialog(window).expect("the prompt is a dialog over the window");
        ftp_row(window)
            .expect("the prompt has an FTP entry")
            .set_text("49");
        dialog.close();
        ui.pump_for(Duration::from_secs(1));

        assert!(
            find_label(window, HINT).is_some(),
            "the prompt was dismissed with an invalid FTP"
        );
        assert!(!path.exists(), "the prompt saved an invalid FTP");
        assert_eq!(controller.model().ftp(), None);
    });
}

#[test]
fn a_preferences_change_is_saved_and_still_there_after_a_relaunch() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
    run(move |ui| {
        let first = launch(ui, &path);
        let window = first.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Flywheel").is_some()),
            "the main window is not shown"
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
            ui.wait_until(SHOWN_DEADLINE, || saved_ftp(&path) == Some(250)),
            "the Preferences change is not saved"
        );
        assert!(
            find_label(window, HINT).is_none(),
            "a valid value shows the hint"
        );

        open_dialog(window).expect("Preferences is open").close();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ftp_row(window).is_none()),
            "Preferences does not close"
        );
        window.destroy();
        drop(first);

        let second = launch(ui, &path);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(relaunched, "Flywheel")
                .is_some()),
            "the relaunched main window is not shown"
        );
        assert!(
            find_label(relaunched, HINT).is_none(),
            "the relaunch asks for the FTP again"
        );
        assert_eq!(
            second.model().ftp(),
            Some(Ftp::new(250).expect("250 is in range"))
        );
    });
}

#[test]
fn an_invalid_preferences_value_is_rejected_and_the_last_valid_one_stays_saved() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
    run(move |ui| {
        let controller = launch(ui, &path);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Flywheel").is_some()),
            "the main window is not shown"
        );
        choose_preferences(window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ftp_row(window).is_some()),
            "Preferences does not show the FTP entry"
        );
        let row = ftp_row(window).expect("Preferences has an FTP entry");

        row.set_text("49");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
            "an invalid value does not show the hint"
        );
        assert_eq!(saved_ftp(&path), Some(200), "an invalid value was saved");
        assert_eq!(
            controller.model().ftp(),
            Some(Ftp::new(200).expect("200 is in range"))
        );

        row.set_text("250");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_none()),
            "a valid value keeps the hint"
        );
        assert_eq!(saved_ftp(&path), Some(250));

        row.set_text("601");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
            "an out-of-range value does not show the hint"
        );
        assert_eq!(
            saved_ftp(&path),
            Some(250),
            "an out-of-range value replaced the saved FTP"
        );
    });
}

#[test]
fn the_application_binds_ctrl_comma_to_preferences() {
    run(|_ui| {
        let app = application();
        let accels: Vec<String> = app
            .accels_for_action("win.preferences")
            .iter()
            .map(|accel| accel.to_string())
            .collect();
        // GTK stores `<Ctrl>comma` under its canonical name, `<Control>comma`, which is the same key.
        assert_eq!(accels, ["<Control>comma"]);
    });
}

/// Launches the window on `path`, opens Preferences and returns the standard-zone choice.
fn open_standard_zones(ui: &Ui, path: &Path) -> (Controller<MainWindow>, adw::ComboRow) {
    let controller = launch(ui, path);
    let window = controller.widget();
    window.present();
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Flywheel").is_some()),
        "the main window is not shown"
    );
    choose_preferences(window);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || !find_combo_rows(
            window,
            "Standard zones"
        )
        .is_empty()),
        "Preferences does not offer the standard-zone choice"
    );
    let choice = find_combo_rows(window, "Standard zones")
        .into_iter()
        .next()
        .expect("Preferences has a standard-zone choice");
    (controller, choice)
}

/// The power-zone card with the title `title`, which is the zone's name.
fn zone_card(root: &impl IsA<gtk::Widget>, title: &str) -> Option<adw::PreferencesGroup> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::PreferencesGroup>().ok())
        .find(|group| group.is_mapped() && group.title().as_str() == title)
}

/// The power zones in the settings file, or none when the file is missing or holds none.
fn saved_power_zones(path: &Path) -> Vec<flywheel_core::PowerZone> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    flywheel_core::Settings::from_json(&text)
        .map_or_else(|_| Vec::new(), |settings| settings.power_zones)
}

#[test]
fn preferences_applies_each_standard_zone_set_and_confirms_a_replacement() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(&path, r#"{"version": 1, "ftp": 200}"#);
    run(move |ui| {
        let (controller, choice) = open_standard_zones(ui, &path);
        let window = controller.widget();
        let apply = || {
            find_button(window, "Apply standard zones").expect("Preferences has an Apply button")
        };

        let apply_and_confirm = |index: u32, expected: Vec<flywheel_core::PowerZone>| {
            choice.set_selected(index);
            click(&apply());
            assert!(
                ui.wait_until(SHOWN_DEADLINE, || find_button(window, "Replace").is_some()),
                "a non-empty list does not ask for confirmation"
            );
            click(&find_button(window, "Replace").expect("the confirmation has a Replace button"));
            assert!(
                ui.wait_until(SHOWN_DEADLINE, || saved_power_zones(&path) == expected),
                "confirming does not save the chosen standard zones"
            );
        };

        assert_eq!(
            choice.selected(),
            0,
            "Preferences does not start at six zones"
        );
        click(&apply());
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_power_zones(&path)
                == flywheel_core::StandardZoneCount::Six.zones()),
            "applying six zones to an empty list does not save them"
        );
        assert!(
            find_button(window, "Replace").is_none(),
            "an empty list asked for confirmation"
        );
        assert!(
            zone_card(window, "Active recovery").is_some(),
            "the first card is not titled by its zone's name"
        );
        assert!(
            zone_card(window, "Zone 1").is_none(),
            "the first card is still titled by its position"
        );

        let name = find_entry_rows(window, "Name")
            .into_iter()
            .next()
            .expect("the first zone has a name field");
        name.set_text("Easy spinning");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_power_zones(&path)
                .first()
                .is_some_and(|zone| zone.name() == "Easy spinning")),
            "editing an applied zone is not saved"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || zone_card(window, "Easy spinning")
                .is_some()),
            "the card title does not follow a rename"
        );
        assert!(
            zone_card(window, "Active recovery").is_none(),
            "the card keeps its old title after a rename"
        );

        let remove = find_buttons_by_tooltip(window, "Remove power zone")
            .into_iter()
            .next()
            .expect("the first zone has a remove button");
        click(&remove);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_power_zones(&path).len() == 5),
            "removing an applied zone is not saved"
        );

        apply_and_confirm(0, flywheel_core::StandardZoneCount::Six.zones());
        apply_and_confirm(1, flywheel_core::StandardZoneCount::Seven.zones());
        apply_and_confirm(2, flywheel_core::StandardZoneCount::Eight.zones());
        assert!(
            zone_card(window, "Sweet spot").is_some(),
            "the eight-zone set does not show Sweet spot"
        );
    });
}

#[test]
fn cancelling_a_standard_zone_replacement_keeps_the_current_zones() {
    let folder = TempDir::new().expect("a temporary folder");
    let path = settings_path(&folder);
    write_settings(
        &path,
        r#"{"version": 1, "ftp": 200, "power_zones": [{"name": "My zone", "lower_percent": 80, "upper_percent": 90}]}"#,
    );
    run(move |ui| {
        let (controller, choice) = open_standard_zones(ui, &path);
        let window = controller.widget();
        assert!(
            zone_card(window, "My zone").is_some(),
            "Preferences does not show the saved zone"
        );

        choice.set_selected(2);
        click(
            &find_button(window, "Apply standard zones").expect("Preferences has an Apply button"),
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_button(window, "Cancel").is_some()),
            "a non-empty list does not ask for confirmation"
        );
        click(&find_button(window, "Cancel").expect("the confirmation has a Cancel button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_button(window, "Cancel").is_none()),
            "the confirmation stays open after Cancel"
        );

        assert_eq!(
            saved_power_zones(&path).len(),
            1,
            "Cancel replaced the saved zones"
        );
        assert_eq!(saved_power_zones(&path)[0].name(), "My zone");
        assert!(
            zone_card(window, "Sweet spot").is_none(),
            "Cancel applied the eight-zone set"
        );
    });
}
