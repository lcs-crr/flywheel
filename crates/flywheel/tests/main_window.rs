// Builds the real main window under Broadway and reads what the rider sees: the title in the header bar and the window's title. The window starts from a valid settings file, so the first-launch prompt does not cover it.

mod common;

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use common::ui::run;
use common::widgets::find_label;
use flywheel::{MainWindow, MainWindowInit};
use flywheel_trainer::fake::FakeBackend;
use gtk::prelude::*;
use relm4::ComponentController;
use tempfile::TempDir;

/// How long the window may take to appear on the Broadway display.
const SHOWN_DEADLINE: Duration = Duration::from_secs(10);

#[test]
fn main_window_shows_flywheel_in_its_header_bar() {
    run(|ui| {
        let folder = TempDir::new().expect("a temporary folder");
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
        let connector = ui.launch::<MainWindow>(MainWindowInit {
            settings_path,
            workouts_dir,
            trainer_backend: Arc::new(FakeBackend::new()),
            ride_clock: Arc::new(flywheel::MonotonicClock::new()),
            screen_keeper: std::rc::Rc::new(common::app::CountingKeeper::default()),
        });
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
