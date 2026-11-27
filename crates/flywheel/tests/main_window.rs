// Builds the real main window under Broadway and reads what the rider sees: the title in the header bar, the window's title and the size it opens at. The window starts from a valid settings file, so the first-launch prompt does not cover it.

mod common;

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use common::ui::{Ui, run};
use common::widgets::find_label;
use flywheel::{MainWindow, MainWindowInit};
use flywheel_trainer::fake::FakeBackend;
use gtk::prelude::*;
use relm4::ComponentController;
use relm4::component::Connector;
use tempfile::TempDir;

/// How long the window may take to appear on the Broadway display.
const SHOWN_DEADLINE: Duration = Duration::from_secs(10);

/// Launches the real main window on a settings file with a valid FTP, so the first-launch prompt does not cover it. The settings file and the workouts folder live in `folder`, which the caller keeps alive while the window is in use.
fn launch_main_window(ui: &Ui, folder: &TempDir) -> Connector<MainWindow> {
    let settings_path = folder.path().join("flywheel").join("settings.json");
    fs::create_dir_all(
        settings_path
            .parent()
            .expect("a settings file has a folder"),
    )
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
