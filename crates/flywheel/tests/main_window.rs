// Builds the real main window under Broadway and reads what the rider sees: the title in the header bar, the window's title and the size it opens at. The window starts from a valid settings file, so the first-launch prompt does not cover it.

mod common;

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use common::app::{choose_preferences, settings_path};
use common::ui::{Ui, run};
use common::widgets::{
    click, descendants, find_button, find_buttons_by_tooltip, find_entry_rows, find_label,
};
use flywheel::{MainWindow, MainWindowInit};
use flywheel_core::{PowerZone, Settings};
use flywheel_trainer::fake::FakeBackend;
use relm4::ComponentController;
use relm4::component::Connector;
use serde_json::json;
use tempfile::TempDir;

/// How long the window may take to appear on the Broadway display.
const SHOWN_DEADLINE: Duration = Duration::from_secs(10);

/// Launches the real main window on a settings file with a valid FTP, so the first-launch prompt does not cover it. The settings file and the workouts folder live in `folder`, which the caller keeps alive while the window is in use.
fn launch_main_window(ui: &Ui, folder: &TempDir) -> Connector<MainWindow> {
    let settings_path = settings_path(folder);
    fs::create_dir_all(settings_path.parent().expect("settings have a folder"))
        .expect("the settings folder can be created");
    fs::write(&settings_path, r#"{"version": 1, "ftp": 200}"#)
        .expect("the settings file can be written");

    let workouts_dir = folder.path().join("workouts");
    ui.launch::<MainWindow>(MainWindowInit {
        settings_path,
        workouts_dir,
        trainer_backend: Arc::new(FakeBackend::new()),
        ride_clock: Arc::new(flywheel::MonotonicClock::new()),
        screen_keeper: std::rc::Rc::new(common::app::CountingKeeper::default()),
    })
}

fn preferences_dialog(
    window: &impl gtk::prelude::IsA<gtk::Widget>,
) -> Option<adw::PreferencesDialog> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::PreferencesDialog>().ok())
        .find(|dialog| dialog.is_mapped())
}

fn saved_power_zones(path: &std::path::Path) -> Option<Vec<PowerZone>> {
    let text = fs::read_to_string(path).ok()?;
    Settings::from_json(&text)
        .ok()
        .map(|settings| settings.power_zones)
}

#[test]
fn main_window_shows_flywheel_in_its_header_bar() {
    run(|ui| {
        let folder = TempDir::new().expect("a temporary folder");
        let connector = launch_main_window(ui, &folder);
        let window = connector.widget();
        window.present();

        let shown = ui.wait_until(SHOWN_DEADLINE, || {
            window.is_mapped() && find_label(window, "Flywheel").is_some()
        });

        assert!(
            shown,
            "the window does not show the label Flywheel in its header bar"
        );
        assert_eq!(window.title().as_deref(), Some("Flywheel"));
    });
}

#[test]
fn main_window_opens_at_1000_by_700_when_nothing_is_saved() {
    run(|ui| {
        let folder = TempDir::new().expect("a temporary folder");
        let connector = launch_main_window(ui, &folder);
        let window = connector.widget();
        window.present();

        let mapped = ui.wait_until(SHOWN_DEADLINE, || window.is_mapped());

        assert!(mapped, "the main window is not mapped");
        assert_eq!(
            window.default_size(),
            (1000, 700),
            "the main window does not open at 1000 by 700"
        );
    });
}

#[test]
fn configured_power_zones_are_saved_from_preferences() {
    run(|ui| {
        let folder = TempDir::new().expect("a temporary folder");
        let connector = launch_main_window(ui, &folder);
        let window = connector.widget();
        window.present();
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.is_mapped()));
        choose_preferences(window);

        assert!(ui.wait_until(SHOWN_DEADLINE, || preferences_dialog(window).is_some()));
        let dialog = preferences_dialog(window).expect("Preferences is open");
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            find_button(&dialog, "Add power zone").is_some()
        }));
        click(&find_button(&dialog, "Add power zone").expect("the add-zone button"));

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_entry_rows(&dialog, "Name").len()
                == 1)
        );
        find_entry_rows(&dialog, "Name")[0].set_text("Endurance");
        find_entry_rows(&dialog, "Lower FTP target")[0].set_text("56");
        find_entry_rows(&dialog, "Upper FTP target")[0].set_text("75");

        let path = settings_path(&folder);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || {
                saved_power_zones(&path)
                    == Some(vec![
                        PowerZone::new("Endurance", 56, 75).expect("a valid power zone"),
                    ])
            }),
            "Preferences did not save the configured zone"
        );

        find_entry_rows(&dialog, "Upper FTP target")[0].set_text("0");
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            find_label(
                &dialog,
                "Use whole FTP percentages from 1 to 300, with the lower target at or below the upper target.",
            )
            .is_some()
        }));
        assert_eq!(
            saved_power_zones(&path),
            Some(vec![
                PowerZone::new("Endurance", 56, 75).expect("a valid power zone")
            ]),
            "Preferences saved an invalid power-zone range"
        );
        find_entry_rows(&dialog, "Upper FTP target")[0].set_text("75");
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            find_label(
                &dialog,
                "Use whole FTP percentages from 1 to 300, with the lower target at or below the upper target.",
            )
            .is_none()
        }));

        dialog.close();
        assert!(ui.wait_until(SHOWN_DEADLINE, || preferences_dialog(window).is_none()));
        choose_preferences(window);
        assert!(ui.wait_until(SHOWN_DEADLINE, || preferences_dialog(window).is_some()));
        let reopened = preferences_dialog(window).expect("Preferences reopened");
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            find_entry_rows(&reopened, "Name").len() == 1
                && find_entry_rows(&reopened, "Lower FTP target").len() == 1
                && find_entry_rows(&reopened, "Upper FTP target").len() == 1
        }));
        assert_eq!(find_entry_rows(&reopened, "Name")[0].text(), "Endurance");
        assert_eq!(
            find_entry_rows(&reopened, "Lower FTP target")[0].text(),
            "56"
        );
        assert_eq!(
            find_entry_rows(&reopened, "Upper FTP target")[0].text(),
            "75"
        );

        click(
            find_buttons_by_tooltip(&reopened, "Remove power zone")
                .first()
                .expect("the zone has a remove button"),
        );
        assert!(ui.wait_until(SHOWN_DEADLINE, || saved_power_zones(&path)
            == Some(Vec::new())));
        reopened.close();
        assert!(ui.wait_until(SHOWN_DEADLINE, || preferences_dialog(window).is_none()));
        choose_preferences(window);
        assert!(ui.wait_until(SHOWN_DEADLINE, || preferences_dialog(window).is_some()));
        let reopened = preferences_dialog(window).expect("Preferences reopened after removal");
        assert!(find_entry_rows(&reopened, "Name").is_empty());
    });
}

#[test]
fn a_focused_zone_draft_stays_visible_through_a_short_viewport_and_growth() {
    run(|ui| {
        let folder = TempDir::new().expect("a temporary folder");
        let path = settings_path(&folder);
        fs::create_dir_all(path.parent().expect("settings have a folder"))
            .expect("the settings folder can be created");
        let zones: Vec<_> = (0..6)
            .map(|index| {
                json!({
                    "name": format!("Zone {index}"),
                    "lower_percent": index * 10 + 1,
                    "upper_percent": index * 10 + 9,
                })
            })
            .collect();
        fs::write(
            &path,
            json!({"version": 1, "ftp": 200, "power_zones": zones}).to_string(),
        )
        .expect("the settings file can be written");
        let connector = ui
            .launch::<MainWindow>(MainWindowInit {
                settings_path: path,
                workouts_dir: folder.path().join("workouts"),
                trainer_backend: Arc::new(FakeBackend::new()),
                ride_clock: Arc::new(flywheel::MonotonicClock::new()),
                screen_keeper: std::rc::Rc::new(common::app::CountingKeeper::default()),
            })
            .detach();
        let window = connector.widget();
        window.set_default_size(420, 520);
        window.present();
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.width() == 420
            && window.height() == 520));
        choose_preferences(window);
        assert!(ui.wait_until(SHOWN_DEADLINE, || preferences_dialog(window).is_some()));
        let dialog = preferences_dialog(window).expect("Preferences is open");
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            find_entry_rows(&dialog, "Lower FTP target").len() == 6
        }));

        let lower = find_entry_rows(&dialog, "Lower FTP target")[5].clone();
        lower.set_text("");
        let input = descendants(&lower)
            .into_iter()
            .find_map(|widget| widget.downcast::<gtk::Text>().ok())
            .expect("the lower-bound row has a text entry");
        input.grab_focus();
        assert!(
            input.has_focus(),
            "the lower-bound field did not receive focus"
        );
        window.set_default_size(360, 294);
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.width() == 360
            && window.height() == 294));
        let scrolled = descendants(&dialog)
            .into_iter()
            .find_map(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
            .expect("Preferences has a scrollable page");
        let visible = ui.wait_until(SHOWN_DEADLINE, || {
            input.compute_bounds(&scrolled).is_some_and(|visible| {
                visible.y() >= 0.0 && visible.y() + visible.height() <= scrolled.height() as f32
            })
        });
        assert!(
            visible,
            "the focused lower-bound input remains outside the viewport after reflow: {:?}, adjustment {}/{}",
            input.compute_bounds(&scrolled),
            scrolled.vadjustment().value(),
            scrolled.vadjustment().upper()
        );

        window.set_default_size(420, 520);
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.width() == 420
            && window.height() == 520));
        assert_eq!(lower.text(), "", "growing the window discards the draft");
        assert_eq!(dialog.width(), 420);
        assert_eq!(dialog.height(), 520);
    });
}

#[test]
fn removing_a_saved_zone_saves_at_once_while_a_new_zone_is_still_blank() {
    run(|ui| {
        let folder = TempDir::new().expect("a temporary folder");
        let connector = launch_main_window(ui, &folder);
        let window = connector.widget();
        window.present();
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.is_mapped()));
        choose_preferences(window);
        assert!(ui.wait_until(SHOWN_DEADLINE, || preferences_dialog(window).is_some()));
        let dialog = preferences_dialog(window).expect("Preferences is open");
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            find_button(&dialog, "Add power zone").is_some()
        }));
        click(&find_button(&dialog, "Add power zone").expect("the add-zone button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_entry_rows(&dialog, "Name").len()
                == 1)
        );
        find_entry_rows(&dialog, "Name")[0].set_text("Endurance");
        find_entry_rows(&dialog, "Lower FTP target")[0].set_text("56");
        find_entry_rows(&dialog, "Upper FTP target")[0].set_text("75");
        let path = settings_path(&folder);
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            saved_power_zones(&path)
                == Some(vec![
                    PowerZone::new("Endurance", 56, 75).expect("a valid power zone"),
                ])
        }));

        // A second zone is added and left blank, which cannot be saved yet.
        click(&find_button(&dialog, "Add power zone").expect("the add-zone button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_entry_rows(&dialog, "Name").len()
                == 2)
        );

        // Removing the first zone leaves only the blank one, so nothing remains saved.
        click(
            find_buttons_by_tooltip(&dialog, "Remove power zone")
                .first()
                .expect("the first zone has a remove button"),
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_entry_rows(&dialog, "Name").len()
                == 1)
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_power_zones(&path)
                == Some(Vec::new())),
            "the removed zone is still saved while another zone is blank"
        );
    });
}
