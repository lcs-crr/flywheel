//! Helpers for the app tests: the main window on temporary settings and workouts folders, the workout files the tests write and read, and the Preferences dialog that the rider opens from the menu.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use flywheel::{MainWindow, MainWindowInit, ScreenHold, ScreenKeeper};
use flywheel_core::{Block, PowerTarget, StepTarget, Workout, WorkoutStore};
use flywheel_trainer::fake::FakeBackend;
use gtk::prelude::WidgetExt;
use relm4::Controller;
use tempfile::TempDir;
use uuid::Uuid;

use super::ui::Ui;
use super::widgets::descendants;

/// How long a window, a dialog, a toast or a file may take to change on the Broadway display.
pub const SHOWN_DEADLINE: Duration = Duration::from_secs(10);

/// The settings file of a test, in a folder of its own.
pub fn settings_path(folder: &TempDir) -> PathBuf {
    folder.path().join("flywheel").join("settings.json")
}

/// The workouts folder of a test, beside its settings file.
pub fn workouts_path(folder: &TempDir) -> PathBuf {
    folder.path().join("flywheel").join("workouts")
}

/// Writes a settings file with FTP 200, so the window opens without the first-launch prompt.
pub fn write_valid_settings(folder: &TempDir) {
    let path = settings_path(folder);
    fs::create_dir_all(path.parent().expect("a settings file has a folder"))
        .expect("the settings folder can be created");
    fs::write(&path, r#"{"version": 1, "ftp": 200}"#).expect("the settings file can be written");
}

/// The FTP in the settings file of a test, or None when the file is missing or holds no FTP.
pub fn saved_ftp(folder: &TempDir) -> Option<u64> {
    let text = fs::read_to_string(settings_path(folder)).ok()?;
    serde_json::from_str::<serde_json::Value>(&text).ok()?["ftp"].as_u64()
}

/// Launches the main window on the settings and workouts folders of a test. The controller keeps the window and its model alive.
pub fn launch(ui: &Ui, folder: &TempDir) -> Controller<MainWindow> {
    ui.launch::<MainWindow>(MainWindowInit {
        settings_path: settings_path(folder),
        workouts_dir: workouts_path(folder),
        trainer_backend: Arc::new(FakeBackend::new()),
        ride_clock: Arc::new(flywheel::MonotonicClock::new()),
        screen_keeper: Rc::new(CountingKeeper::default()),
    })
    .detach()
}

/// A screen keeper that counts the holds that are alive, so a test can see whether the screen is held. Clones share the count.
#[derive(Clone, Default)]
pub struct CountingKeeper(Rc<Cell<usize>>);

impl CountingKeeper {
    /// How many holds are alive.
    pub fn holds(&self) -> usize {
        self.0.get()
    }
}

/// A hold that counts while it is alive.
struct CountingHold(Rc<Cell<usize>>);

impl ScreenHold for CountingHold {}

impl Drop for CountingHold {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

impl ScreenKeeper for CountingKeeper {
    fn keep_awake(&self) -> Box<dyn ScreenHold> {
        self.0.set(self.0.get() + 1);
        Box::new(CountingHold(self.0.clone()))
    }
}

/// A workout with the id number `number`, the name `name`, and steady blocks given as (target percent, duration in seconds).
pub fn workout(number: u128, name: &str, blocks: &[(u32, u32)]) -> Workout {
    let mut workout = Workout::with_id(Uuid::from_u128(number), name).expect("the name is valid");
    for &(percent, secs) in blocks {
        workout
            .add_block(Block::steady(percent, secs).expect("the block is valid"))
            .expect("the block fits in the workout");
    }
    workout
}

/// Saves `workout` in the workouts folder `dir`.
pub fn save(dir: &Path, workout: &Workout) {
    WorkoutStore::new(dir)
        .save(workout)
        .expect("the workout is saved");
}

/// The file that holds the workout with the id number `number` in the folder `dir`.
pub fn workout_file(dir: &Path, number: u128) -> PathBuf {
    dir.join(format!("{}.json", Uuid::from_u128(number)))
}

/// The one workout file in the folder `dir`, for a test that saved a single workout.
pub fn only_workout_file(dir: &Path) -> PathBuf {
    fs::read_dir(dir)
        .expect("the workouts folder exists")
        .map(|entry| entry.expect("a folder entry").path())
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .expect("a workout file is saved")
}

/// The workouts saved in the folder `dir`, read the way the app reads them.
pub fn saved_workouts(dir: &Path) -> Vec<Workout> {
    WorkoutStore::new(dir)
        .load_all()
        .expect("the workouts folder is read")
        .workouts
}

/// The blocks of the only saved workout, or None while no single workout is saved.
pub fn saved_block_list(dir: &Path) -> Option<Vec<Block>> {
    let workouts = saved_workouts(dir);
    let [workout] = workouts.as_slice() else {
        return None;
    };
    Some(workout.blocks.clone())
}

/// The steady blocks of the only saved workout, as (target percent, duration in seconds), or None while no single workout is saved. A custom step with one percentage target counts as a steady block of that percentage and its planned duration. A ramp block has two targets, so a test that saves one reads it with `saved_block_list`.
pub fn saved_blocks(dir: &Path) -> Option<Vec<(u32, u32)>> {
    saved_block_list(dir).map(|blocks| {
        blocks
            .into_iter()
            .map(|block| match block {
                Block::Steady {
                    target_percent,
                    duration_secs,
                    ..
                } => (target_percent, duration_secs),
                Block::Step { step } => match step.target {
                    StepTarget::Power {
                        target: PowerTarget::Percent { percent },
                    } => (percent, step.duration_secs),
                    _ => panic!(
                        "the workout has a step without a single percentage target, which saved_blocks cannot show"
                    ),
                },
                Block::Repeat { .. } => {
                    panic!("the workout has a repeat block, which saved_blocks cannot show")
                }
                Block::Ramp { .. } => {
                    panic!("the workout has a ramp block, which saved_blocks cannot show")
                }
                Block::SteppedRamp { .. } => {
                    panic!("the workout has a stepped ramp block, which saved_blocks cannot show")
                }
                Block::Intervals { .. } => {
                    panic!("the workout has an intervals block, which saved_blocks cannot show")
                }
                Block::Pattern { .. } => {
                    panic!("the workout has a pattern block, which saved_blocks cannot show")
                }
                Block::FreeRide { .. } => {
                    panic!("the workout has a free-ride block, which saved_blocks cannot show")
                }
            })
            .collect()
    })
}

/// The FTP entry the rider can see, in Preferences.
pub fn ftp_row(root: &impl IsA<gtk::Widget>) -> Option<adw::EntryRow> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::EntryRow>().ok())
        .find(|row| row.is_mapped() && row.title().as_str() == "FTP")
}

/// Chooses Preferences from the primary menu as the rider does: the first item of the shown main menu button must be Preferences, and choosing it runs its action. The row export menus of the library are not the main menu, so they are skipped.
pub fn choose_preferences(window: &adw::ApplicationWindow) {
    let menu_button = descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::MenuButton>().ok())
        .find(|button| button.is_mapped() && button.tooltip_text().as_deref() == Some("Main menu"))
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
