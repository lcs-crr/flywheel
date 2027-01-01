// Drives the ride under Broadway: the Ride buttons, the countdown, the blocks, pause and resume, stop, completion, leaving the ride and a lost trainer. The test moves the clock itself, so a ride of minutes takes well under a second, and the trainer it talks to is the fake one, whose commands and targets are checked.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use adw::prelude::*;
use common::app::{
    CountingKeeper, SHOWN_DEADLINE, save, settings_path, workout, workouts_path,
    write_valid_settings,
};
use common::ui::{Ui, run};
use common::widgets::{
    click, descendants, find_action_row, find_button, find_buttons_by_tooltip, find_label,
    press_escape,
};
use flywheel::{MainWindow, MainWindowInit, RideClock};
use flywheel_core::{Block, PatternPart, PowerTarget, Purpose, StepTarget, Workout, WorkoutStep};
use flywheel_trainer::fake::{Command, FakeBackend, Sent};
use flywheel_trainer::{Features, Reading};
use relm4::{ComponentController, Controller};
use tempfile::TempDir;

const TRAINER_A_ID: &str = "fake-trainer-1";
const TRAINER_A: &str = "Test Trainer A";
const TRAINER_B_ID: &str = "fake-trainer-2";
const TRAINER_B: &str = "Test Trainer B";
const WORKOUT: &str = "Steady ride";

const NO_TRAINER: &str = "Connect a trainer to ride this workout.";
const NO_SIMULATION: &str =
    "This trainer cannot do simulation mode, which a free-ride block needs.";

/// A clock that moves only when the test moves it, so a ride takes no real time.
#[derive(Default)]
struct ManualClock(Mutex<Duration>);

impl ManualClock {
    fn advance(&self, by: Duration) {
        *self.0.lock().expect("the clock is not poisoned") += by;
    }
}

impl RideClock for ManualClock {
    fn now(&self) -> Duration {
        *self.0.lock().expect("the clock is not poisoned")
    }
}

fn secs(count: u64) -> Duration {
    Duration::from_secs(count)
}

fn ride_features() -> Features {
    Features {
        cadence: true,
        power_measurement: true,
        power_target_setting: true,
        ..Features::default()
    }
}

/// A backend with trainer A, which can ride.
fn backend() -> Arc<FakeBackend> {
    let backend = Arc::new(FakeBackend::new());
    backend.add_trainer(TRAINER_A_ID, TRAINER_A, ride_features());
    backend
}

/// A settings folder with an FTP of 200 and one workout of the given steady blocks.
fn folder_with(blocks: &[(u32, u32)]) -> TempDir {
    folder_with_workout(&workout(1, WORKOUT, blocks))
}

/// A settings folder with an FTP of 200 and `saved` in its workouts folder.
fn folder_with_workout(saved: &Workout) -> TempDir {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(&workouts_path(&folder), saved);
    folder
}

fn launch(
    ui: &Ui,
    folder: &TempDir,
    backend: &Arc<FakeBackend>,
    clock: &Arc<ManualClock>,
) -> Controller<MainWindow> {
    launch_with_keeper(ui, folder, backend, clock, &CountingKeeper::default())
}

/// The header bar's trainer button, whose tooltip starts with "Trainer:".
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

fn trainer_row(window: &impl IsA<gtk::Widget>) -> Option<adw::ActionRow> {
    let dialog = descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::Dialog>().ok())
        .find(|dialog| dialog.is_mapped() && dialog.title().as_str() == "Trainer")?;
    descendants(&dialog)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .find(|row| row.is_mapped() && row.title().as_str() == TRAINER_A)
}

/// Connects trainer A from the trainer dialog, as the rider does.
fn connect_trainer(ui: &Ui, window: &adw::ApplicationWindow, _backend: &FakeBackend) {
    let button = status_button(window).expect("the header bar shows the trainer button");
    click(&button);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || trainer_row(window).is_some()),
        "the trainer dialog does not list system-connected trainer A"
    );
    adw::prelude::ActionRowExt::activate(&trainer_row(window).expect("row A"));
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || status_button(window).is_some_and(
            |button| button.tooltip_text().as_deref() == Some("Trainer: connected")
        )),
        "the trainer does not connect"
    );
}

/// The Ride button of the library row called `title`.
fn library_ride_button(window: &impl IsA<gtk::Widget>, title: &str) -> Option<gtk::Button> {
    let row = find_action_row(window, title)?;
    find_button(&row, "Ride")
}

/// The Ride button in the composer's header, which is not inside a library row.
fn composer_ride_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .find(|button| {
            button.is_mapped()
                && button.label().as_deref() == Some("Ride")
                && button.ancestor(adw::ActionRow::static_type()).is_none()
        })
}

fn shows(window: &impl IsA<gtk::Widget>, text: &str) -> bool {
    find_label(window, text).is_some()
}

fn wait_for_label(ui: &Ui, window: &impl IsA<gtk::Widget>, text: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || shows(window, text)),
        "{text:?} is not shown"
    );
}

fn wait_for_commands(ui: &Ui, backend: &FakeBackend, expected: &[Command]) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || {
            backend
                .last_connected()
                .is_some_and(|fake| fake.commands() == expected)
        }),
        "the trainer did not receive {expected:?}; it received {:?}",
        backend.last_connected().map(|fake| fake.commands())
    );
}

fn wait_for_targets(ui: &Ui, backend: &FakeBackend, expected: &[u16]) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || {
            backend
                .last_connected()
                .is_some_and(|fake| fake.target_history() == expected)
        }),
        "the trainer did not get the targets {expected:?}"
    );
}

/// Moves the clock on by `by`, then lets the ride's timer see it.
fn advance(ui: &Ui, clock: &ManualClock, by: Duration) {
    clock.advance(by);
    ui.pump_for(Duration::from_millis(250));
}

#[test]
fn the_ride_button_is_disabled_with_a_reason_until_a_trainer_connects() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "the library does not list the workout with a Ride button"
        );
        let ride = library_ride_button(&window, WORKOUT).expect("the Ride button");
        assert!(!ride.is_sensitive(), "Ride is enabled without a trainer");
        assert_eq!(ride.tooltip_text().as_deref(), Some(NO_TRAINER));

        connect_trainer(ui, &window, &backend);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some_and(|button| button.is_sensitive())),
            "Ride stays disabled after the trainer connects"
        );
    });
}

#[test]
fn the_composer_ride_button_shows_its_reason_beside_it() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            find_action_row(&window, WORKOUT).is_some()
        }));
        click_row(&window, WORKOUT);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || composer_ride_button(&window).is_some()),
            "the composer has no Ride button"
        );
        let ride = composer_ride_button(&window).expect("the composer Ride button");
        assert!(!ride.is_sensitive(), "Ride is enabled without a trainer");
        assert!(shows(&window, NO_TRAINER), "the composer does not say why");
    });
}

#[test]
fn the_composer_ride_follows_the_trainer_connection() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        // The trainer button is in the library header only, so the trainer connects before the composer opens.
        connect_trainer(ui, &window, &backend);
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            find_action_row(&window, WORKOUT).is_some()
        }));
        click_row(&window, WORKOUT);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || composer_ride_button(&window)
                .is_some_and(|button| button.is_sensitive())),
            "the composer Ride is not enabled with a trainer"
        );
        assert!(
            !shows(&window, NO_TRAINER),
            "the composer gives a reason with a trainer connected"
        );

        backend.set_system_connected(TRAINER_A_ID, false);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || composer_ride_button(&window)
                .is_some_and(|button| !button.is_sensitive())),
            "the composer Ride stays enabled after the trainer is lost"
        );
        assert!(
            shows(&window, NO_TRAINER),
            "the composer does not say why after the trainer is lost"
        );
    });
}

/// Opens the library row called `title`, as the rider taps it.
fn click_row(window: &impl IsA<gtk::Widget>, title: &str) {
    let row = find_action_row(window, title).expect("the library row");
    adw::prelude::ActionRowExt::activate(&row);
}

/// Starts the ride of the workout called `name` from the library, with the trainer connected.
fn start_ride(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend, name: &str) {
    connect_trainer(ui, window, backend);
    // The trainer dialog stays shown after connecting and shows the same readings, so it is closed here. Otherwise a label that the test waits for could come from the dialog instead of the ride page.
    close_open_dialogs(ui, window);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || library_ride_button(window, name)
            .is_some_and(|button| button.is_sensitive())),
        "Ride is not enabled"
    );
    click(&library_ride_button(window, name).expect("the Ride button"));
    wait_for_label(ui, window, "Starting in 5");
}

#[test]
fn the_countdown_counts_down_and_the_trainer_starts_before_the_first_block() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        wait_for_commands(ui, &backend, &[Command::Start]);
        wait_for_targets(ui, &backend, &[]);

        advance(ui, &clock, secs(1));
        wait_for_label(ui, &window, "Starting in 4");

        advance(ui, &clock, secs(4));
        wait_for_label(ui, &window, "Block 1 of 1");
        wait_for_targets(ui, &backend, &[100]);
    });
}

#[test]
fn the_live_ride_status_and_controls_stay_visible_at_the_minimum_window_size() {
    run(|ui| {
        let folder = folder_with(&[(50, 60), (60, 60), (70, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        window.set_default_size(360, 294);

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Target 50% (100 W)");
        wait_for_label(ui, &window, "1:00 left in block");
        backend
            .last_connected()
            .expect("the trainer")
            .inject_reading(power(180));
        wait_for_label(ui, &window, "180 W");

        assert_eq!((window.width(), window.height()), (360, 294));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ["Pause", "Stop"].into_iter().all(
                |label| find_button(&window, label).is_some_and(|button| button.width() > 0)
            ))
        );
        for label in ["Target 50% (100 W)", "1:00 left in block", "180 W"] {
            let widget = find_label(&window, label).expect("the visible ride status");
            let bounds = widget.compute_bounds(&window).expect("status bounds");
            assert!(
                bounds.y() >= 0.0 && bounds.y() + bounds.height() <= window.height() as f32,
                "{label:?} is outside the minimum window: {bounds:?}"
            );
        }
        for label in ["Pause", "Stop"] {
            let button = find_button(&window, label).expect("the ride control");
            let bounds = button.compute_bounds(&window).expect("control bounds");
            assert!(
                bounds.y() >= 0.0 && bounds.y() + bounds.height() <= window.height() as f32,
                "{label:?} is outside the minimum window: {bounds:?}, widget {}x{}",
                button.width(),
                button.height()
            );
        }

        let graph = descendants(&window)
            .into_iter()
            .find(|widget| widget.widget_name() == "ride-profile")
            .expect("the ride graph");
        let scrolled = graph
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
            .expect("the ride details scroller");
        let adjustment = scrolled.vadjustment();
        assert!(
            adjustment.upper() > adjustment.page_size(),
            "the details and graph do not overflow the minimum window"
        );
        adjustment.set_value(adjustment.upper() - adjustment.page_size());
        ui.pump_for(Duration::from_millis(100));
        for label in [
            "Target 50% (100 W)",
            "1:00 left in block",
            "180 W",
            "Pause",
            "Stop",
        ] {
            let widget = find_label(&window, label)
                .map(|label| label.upcast::<gtk::Widget>())
                .or_else(|| find_button(&window, label).map(|button| button.upcast()))
                .expect("the pinned ride status or control");
            let bounds = widget
                .compute_bounds(&window)
                .expect("pinned widget bounds");
            assert!(
                bounds.y() >= 0.0 && bounds.y() + bounds.height() <= window.height() as f32,
                "scrolling the graph hid {label:?}: {bounds:?}"
            );
        }

        window.set_default_size(640, 480);
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.width() == 640
            && window.height() == 480
            && graph.is_mapped()));
        assert!(shows(&window, "180 W"), "resizing reset the live power");
        assert!(
            shows(&window, "1:00 left in block"),
            "resizing reset the ride clock"
        );

        window.set_default_size(1000, 700);
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.width() == 1000
            && graph.is_mapped()));
        wait_for_label(ui, &window, "180 W");
        let bounds = |text| {
            find_label(&window, text)
                .unwrap()
                .compute_bounds(&window)
                .unwrap()
        };
        let watts = bounds("180 W");
        let step = bounds("1:00 left in block");
        let workout = bounds("3:00 left in workout");
        assert!(
            watts.x() + watts.width() <= step.x() && step.x() + step.width() <= workout.x(),
            "expected three columns: {watts:?} {step:?} {workout:?}"
        );
        assert!((watts.y() - step.y()).abs() < 5.0 && (step.y() - workout.y()).abs() < 5.0);
        assert!(graph.height() > 140);
    });
}

#[test]
fn the_current_part_countdown_stays_with_the_pinned_ride_status() {
    run(|ui| {
        let folder = TempDir::new().expect("a temporary folder");
        write_valid_settings(&folder);
        let mut saved = workout(1, WORKOUT, &[]);
        saved
            .add_block(Block::intervals(2, 100, 10, 50, 5).expect("valid intervals"))
            .expect("room for intervals");
        save(&workouts_path(&folder), &saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        window.set_default_size(360, 294);

        start_ride(ui, &window, &backend, WORKOUT);
        assert!(!shows(&window, "Target 100% (200 W)"));
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Target 100% (200 W)");
        advance(ui, &clock, secs(4));
        wait_for_label(ui, &window, "0:06 left in step");
        assert_eq!((window.width(), window.height()), (360, 294));
        assert!(
            find_label(&window, "0:06 left in step").is_some(),
            "the current work part's time left is not pinned"
        );

        click(&find_button(&window, "Stop").expect("the Stop control"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !shows(&window, "Target 100% (200 W)")),
            "the pinned status remains visible after the ride ends"
        );
    });
}

#[test]
fn two_blocks_send_their_targets_in_order_and_the_trainer_stops_at_the_end() {
    run(|ui| {
        let folder = folder_with(&[(50, 60), (100, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_targets(ui, &backend, &[100]);
        wait_for_label(ui, &window, "Target 50% (100 W)");

        advance(ui, &clock, secs(60));
        wait_for_targets(ui, &backend, &[100, 200]);
        wait_for_label(ui, &window, "Target 100% (200 W)");
        wait_for_label(ui, &window, "Block 2 of 2");

        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Workout complete");
        wait_for_label(ui, &window, "Elapsed 2:00");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
        assert_eq!(
            backend
                .last_connected()
                .expect("the trainer")
                .target_history(),
            vec![100, 200],
            "the targets are not in order"
        );

        click(&find_button(&window, "Back to library").expect("the complete screen button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "the button does not return to the library"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !shows(&window, "Workout complete")),
            "the complete screen is still shown after Back to library"
        );
    });
}

#[test]
fn pause_freezes_the_ride_and_resume_sends_the_block_target_again() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(15));
        wait_for_label(ui, &window, "Elapsed 0:10");

        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");
        advance(ui, &clock, secs(30));
        assert!(shows(&window, "Elapsed 0:10"), "the paused ride moved on");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Pause]);

        click(&find_button(&window, "Resume").expect("the Resume button"));
        wait_for_label(ui, &window, "Pause");
        wait_for_targets(ui, &backend, &[100, 100]);
        wait_for_commands(
            ui,
            &backend,
            &[Command::Start, Command::Pause, Command::Start],
        );
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Elapsed 0:15");
    });
}

#[test]
fn stop_stops_the_trainer_and_returns_to_the_library_without_the_complete_screen() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(10));
        wait_for_targets(ui, &backend, &[100]);

        click(&find_button(&window, "Stop").expect("the Stop button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "Stop does not return to the library"
        );
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
        assert!(
            !shows(&window, "Workout complete"),
            "Stop showed the complete screen"
        );
    });
}

#[test]
fn the_back_button_asks_and_stop_ride_stops_the_trainer_once() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(15));
        wait_for_label(ui, &window, "Elapsed 0:10");

        press_back(&window);
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, STOP_RIDE).expect("the Stop ride button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "the library does not show again"
        );
        wait_for_stop_once(ui, &backend);
    });
}

#[test]
fn closing_the_window_during_a_ride_stops_the_trainer() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(10));
        wait_for_targets(ui, &backend, &[100]);

        close_open_dialogs(ui, &window);
        window.close();
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, STOP_RIDE).expect("the Stop ride button"));
        wait_for_stop_once(ui, &backend);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !window.is_visible()),
            "the window stays open after the ride stopped"
        );
    });
}

/// Closes the dialogs that are still open, such as the trainer dialog that connecting a trainer leaves shown, and waits until they are gone. The rider closes them before closing the window.
fn close_open_dialogs(ui: &Ui, window: &impl IsA<gtk::Widget>) {
    let open_dialogs = || {
        descendants(window)
            .into_iter()
            .filter_map(|widget| widget.downcast::<adw::Dialog>().ok())
            .filter(|dialog| dialog.is_mapped())
            .collect::<Vec<_>>()
    };
    for dialog in open_dialogs() {
        dialog.close();
    }
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || open_dialogs().is_empty()),
        "a dialog stays open"
    );
}

#[test]
fn a_lost_trainer_pauses_the_ride_and_says_so() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(15));
        wait_for_label(ui, &window, "Elapsed 0:10");

        backend.set_system_connected(TRAINER_A_ID, false);
        wait_for_label(ui, &window, TRAINER_LOST);
        wait_for_label(ui, &window, "Resume");

        advance(ui, &clock, secs(30));
        assert!(
            shows(&window, "Elapsed 0:10"),
            "the ride moved on after the trainer was lost"
        );
    });
}

/// The bytes of every file in the flywheel folder of `folder`, which holds the settings and the workouts, sorted by path.
fn snapshot(folder: &TempDir) -> Vec<(PathBuf, Vec<u8>)> {
    fn collect(dir: &Path, files: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.expect("a folder entry").path();
            if path.is_dir() {
                collect(&path, files);
            } else {
                let bytes = fs::read(&path).expect("a file can be read");
                files.push((path, bytes));
            }
        }
    }
    let mut files = Vec::new();
    collect(&folder.path().join("flywheel"), &mut files);
    files.sort();
    files
}

#[test]
fn a_lost_trainer_waits_for_a_manual_connection_in_bluetooth_settings() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        let before = backend.connect_attempts();
        backend.set_system_connected(TRAINER_A_ID, false);
        wait_for_label(ui, &window, TRAINER_LOST);
        advance(ui, &clock, secs(60));
        // The reconnect retry uses real time, not the manual ride clock, so cover its interval here.
        ui.pump_for(Duration::from_secs(3));
        assert_eq!(
            backend.connect_attempts(),
            before,
            "the ride retried automatically"
        );
        assert!(
            shows(&window, "Elapsed 0:10"),
            "the ride moved while disconnected"
        );
    });
}

#[test]
fn a_different_trainer_arriving_leaves_the_lost_ride_paused() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        backend.set_system_connected(TRAINER_A_ID, false);
        wait_for_label(ui, &window, TRAINER_LOST);
        let attempts = backend.connect_attempts();

        // A different trainer becomes available in Bluetooth Settings while the ride waits for the one it lost.
        backend.add_trainer(TRAINER_B_ID, TRAINER_B, ride_features());
        ui.pump_for(Duration::from_secs(3));

        assert_eq!(
            backend.connect_attempts(),
            attempts,
            "Flywheel attached to a different trainer while waiting for the lost one"
        );
        assert!(
            shows(&window, TRAINER_LOST),
            "the page stopped waiting for the lost trainer"
        );
        assert!(
            find_button(&window, "Resume").is_some_and(|button| !button.is_sensitive()),
            "Resume is available before the lost trainer is back"
        );
        advance(ui, &clock, secs(30));
        assert!(
            shows(&window, "Elapsed 0:10"),
            "the ride moved on after a different trainer arrived"
        );
    });
}

#[test]
fn stopping_while_the_trainer_is_lost_leaves_the_ride_and_stops_waiting() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        backend.set_system_connected(TRAINER_A_ID, false);
        wait_for_label(ui, &window, TRAINER_LOST);
        let attempts = backend.connect_attempts();

        click(&find_button(&window, "Stop").expect("the Stop button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "Stop does not leave the ride while the trainer is lost"
        );
        ui.pump_for(Duration::from_secs(3));
        assert_eq!(
            backend.connect_attempts(),
            attempts,
            "Flywheel kept waiting for the trainer after the ride ended"
        );
    });
}

#[test]
fn the_trainer_picker_is_not_available_during_a_ride() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        // The picker lives in the library's header, which the ride page replaces. That is what keeps Stop using trainer and Forget trainer away from a running ride.
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || status_button(&window).is_none()),
            "the trainer picker stays reachable during a ride"
        );

        click(&find_button(&window, "Stop").expect("the Stop button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "Stop does not return to the library"
        );
        click(&status_button(&window).expect("the trainer button is back in the library"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || {
                find_button(&window, "Stop using trainer")
                    .is_some_and(|button| button.is_sensitive())
            }),
            "Stop using trainer is not offered once the ride has ended"
        );
        assert!(
            find_button(&window, "Forget trainer").is_some_and(|button| button.is_sensitive()),
            "Forget trainer is not offered once the ride has ended"
        );
    });
}

#[test]
fn a_ride_leaves_the_settings_and_the_workouts_folders_unchanged() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        connect_trainer(ui, &window, &backend);
        let before = snapshot(&folder);

        click(&library_ride_button(&window, WORKOUT).expect("the Ride button"));
        wait_for_label(ui, &window, "Starting in 5");
        advance(ui, &clock, secs(15));
        wait_for_label(ui, &window, "Elapsed 0:10");
        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Workout complete");
        click(&find_button(&window, "Back to library").expect("the Back to library button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "the library does not show again"
        );
        assert_eq!(
            snapshot(&folder),
            before,
            "the ride changed the settings or the workouts"
        );
    });
}

#[test]
fn a_ramp_workout_has_an_enabled_ride_button_once_a_trainer_connects() {
    run(|ui| {
        let ramp = Block::ramp(50, 100, 60).expect("a valid ramp");
        let folder = folder_with_workout(&workout_with("Ramp ride", ramp));
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        connect_trainer(ui, &window, &backend);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, "Ramp ride")
                .is_some_and(|button| button.is_sensitive())),
            "Ride is not enabled for a workout with a ramp"
        );
    });
}

#[test]
fn an_intervals_workout_has_an_enabled_ride_button_once_a_trainer_connects() {
    run(|ui| {
        let intervals = Block::intervals(3, 120, 30, 50, 60).expect("a valid intervals block");
        let folder = folder_with_workout(&workout_with("Intervals ride", intervals));
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        connect_trainer(ui, &window, &backend);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(
                &window,
                "Intervals ride"
            )
            .is_some_and(|button| button.is_sensitive())),
            "Ride is not enabled for a workout with intervals"
        );
    });
}

#[test]
fn a_ramp_block_sends_a_target_each_second_and_ends_on_its_end_level() {
    run(|ui| {
        let ramp = Block::ramp(50, 100, 4).expect("a valid ramp");
        let folder = folder_with_workout(&workout_with("Ramp ride", ramp));
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Ramp ride");
        advance(ui, &clock, secs(5));
        wait_for_targets(ui, &backend, &[100]);
        wait_for_label(ui, &window, "Target 50% (100 W)");
        assert!(!shows_a_part_label(&window), "a ramp shows a part label");

        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[100, 125]);
        wait_for_label(ui, &window, "Target 63% (125 W)");
        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[100, 125, 150]);
        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[100, 125, 150, 175]);
        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[100, 125, 150, 175, 200]);

        wait_for_label(ui, &window, "Workout complete");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

#[test]
fn a_stepped_ramp_up_then_a_continuous_ramp_down_sends_each_step_then_each_second() {
    run(|ui| {
        let stepped = Block::stepped_ramp(50, 100, 2, 2).expect("a valid stepped ramp");
        let down = Block::ramp(80, 40, 4).expect("a valid ramp");
        let mut saved = workout_with("Stepped ramp ride", stepped);
        saved.add_block(down).expect("room for the ramp");
        let folder = folder_with_workout(&saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Stepped ramp ride");
        advance(ui, &clock, secs(5));
        wait_for_targets(ui, &backend, &[100]);
        advance(ui, &clock, secs(2));
        wait_for_targets(ui, &backend, &[100, 200]);
        advance(ui, &clock, secs(2));
        wait_for_targets(ui, &backend, &[100, 200, 160]);
        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[100, 200, 160, 140]);
        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[100, 200, 160, 140, 120]);
        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[100, 200, 160, 140, 120, 100]);
        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[100, 200, 160, 140, 120, 100, 80]);

        wait_for_label(ui, &window, "Workout complete");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

#[test]
fn intervals_show_each_work_and_rest_part_and_send_its_target() {
    run(|ui| {
        let intervals = Block::intervals(2, 100, 10, 50, 5).expect("a valid intervals block");
        let folder = folder_with_workout(&workout_with("Intervals ride", intervals));
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Intervals ride");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Work 1 of 2");
        wait_for_label(ui, &window, "Target 100% (200 W)");
        wait_for_targets(ui, &backend, &[200]);

        advance(ui, &clock, secs(10));
        wait_for_label(ui, &window, "Rest 1 of 2");
        wait_for_label(ui, &window, "Target 50% (100 W)");
        wait_for_targets(ui, &backend, &[200, 100]);

        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Work 2 of 2");
        wait_for_targets(ui, &backend, &[200, 100, 200]);

        advance(ui, &clock, secs(10));
        wait_for_label(ui, &window, "Rest 2 of 2");
        wait_for_targets(ui, &backend, &[200, 100, 200, 100]);

        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Workout complete");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

#[test]
fn a_free_ride_on_a_trainer_without_simulation_gives_its_reason_on_the_ride_button() {
    run(|ui| {
        let free = Block::free_ride(600).expect("a valid free ride");
        let folder = folder_with_workout(&workout_with("Free ride", free));
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        connect_trainer(ui, &window, &backend);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, "Free ride")
                .is_some()),
            "the library does not list the free-ride workout with a Ride button"
        );
        let ride = library_ride_button(&window, "Free ride").expect("the Ride button");
        assert!(
            !ride.is_sensitive(),
            "Ride is enabled for a free ride on a trainer that cannot simulate"
        );
        assert_eq!(ride.tooltip_text().as_deref(), Some(NO_SIMULATION));
    });
}

/// Features of a trainer that can also simulate a road, which a free-ride block needs.
fn simulating_features() -> Features {
    Features {
        simulation_parameters: true,
        ..ride_features()
    }
}

/// A backend with trainer A, which can ride and simulate a road.
fn simulating_backend() -> Arc<FakeBackend> {
    let backend = Arc::new(FakeBackend::new());
    backend.add_trainer(TRAINER_A_ID, TRAINER_A, simulating_features());
    backend
}

/// The text of the grade label for `percent`, with a true minus sign as the buttons have.
fn grade_text(percent: i32) -> String {
    if percent < 0 {
        format!("Grade −{}%", percent.unsigned_abs())
    } else {
        format!("Grade {percent}%")
    }
}

/// Presses the grade button `label`, then waits until the grade shows `percent`.
fn press_grade(ui: &Ui, window: &impl IsA<gtk::Widget>, label: &str, percent: i32) {
    click(&find_button(window, label).expect("the grade button"));
    wait_for_label(ui, window, &grade_text(percent));
}

/// Waits until the trainer has been sent `expected`, in order, among its targets, grades and run commands.
fn wait_for_sent(ui: &Ui, backend: &FakeBackend, expected: &[Sent]) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || backend
            .last_connected()
            .is_some_and(|fake| fake.sent() == expected)),
        "the trainer did not receive {expected:?}; it received {:?}",
        backend.last_connected().map(|fake| fake.sent())
    );
}

#[test]
fn a_free_ride_sends_its_grade_between_the_targets_in_order() {
    run(|ui| {
        let mut saved = workout(1, WORKOUT, &[(50, 60)]);
        saved
            .add_block(Block::free_ride(60).expect("a valid free ride"))
            .expect("room for the block");
        saved
            .add_block(Block::steady(100, 60).expect("a valid block"))
            .expect("room for the block");
        let folder = folder_with_workout(&saved);
        let backend = simulating_backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_targets(ui, &backend, &[100]);
        assert!(
            find_button(&window, "Grade +1%").is_none(),
            "the grade buttons show in a steady block"
        );

        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Free ride");
        wait_for_label(ui, &window, "Grade 0%");
        wait_for_sent(
            ui,
            &backend,
            &[Sent::Run(Command::Start), Sent::Target(100), Sent::Grade(0)],
        );
        press_grade(ui, &window, "Grade +1%", 1);
        press_grade(ui, &window, "Grade +1%", 2);

        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Target 100% (200 W)");
        wait_for_sent(
            ui,
            &backend,
            &[
                Sent::Run(Command::Start),
                Sent::Target(100),
                Sent::Grade(0),
                Sent::Grade(1),
                Sent::Grade(2),
                Sent::Target(200),
            ],
        );
    });
}

#[test]
fn a_second_free_ride_starts_at_grade_zero() {
    run(|ui| {
        let mut saved = workout_with(
            "Two free rides",
            Block::free_ride(60).expect("a valid free ride"),
        );
        saved
            .add_block(Block::free_ride(60).expect("a valid free ride"))
            .expect("room for the second block");
        let folder = folder_with_workout(&saved);
        let backend = simulating_backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Two free rides");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Grade 0%");
        press_grade(ui, &window, "Grade +1%", 1);

        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Grade 0%");
        press_grade(ui, &window, "Grade −1%", -1);
        wait_for_sent(
            ui,
            &backend,
            &[
                Sent::Run(Command::Start),
                Sent::Grade(0),
                Sent::Grade(1),
                Sent::Grade(0),
                Sent::Grade(-1),
            ],
        );
    });
}

#[test]
fn the_grade_goes_down_to_minus_ten_and_its_button_is_insensitive_there() {
    run(|ui| {
        let coast = workout_with("Coast", Block::free_ride(600).expect("a valid free ride"));
        let folder = folder_with_workout(&coast);
        let backend = simulating_backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Coast");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Grade 0%");
        for percent in (-10..0).rev() {
            press_grade(ui, &window, "Grade −1%", percent);
        }
        assert!(
            !find_button(&window, "Grade −1%")
                .expect("the Easier grade button")
                .is_sensitive(),
            "Easier is enabled at -10%"
        );

        let mut expected = vec![Sent::Run(Command::Start), Sent::Grade(0)];
        expected.extend((-10..0).rev().map(Sent::Grade));
        wait_for_sent(ui, &backend, &expected);
    });
}

#[test]
fn a_steady_block_shows_no_grade_buttons() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = simulating_backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_targets(ui, &backend, &[100]);

        assert!(find_button(&window, "Grade +1%").is_none());
        assert!(find_button(&window, "Grade −1%").is_none());
    });
}

#[test]
fn pausing_a_free_ride_and_resuming_starts_the_trainer_then_sends_the_grade() {
    run(|ui| {
        let coast = workout_with("Coast", Block::free_ride(600).expect("a valid free ride"));
        let folder = folder_with_workout(&coast);
        let backend = simulating_backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Coast");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Grade 0%");
        press_grade(ui, &window, "Grade +1%", 1);

        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");
        press_grade(ui, &window, "Grade +1%", 2);
        click(&find_button(&window, "Resume").expect("the Resume button"));

        wait_for_sent(
            ui,
            &backend,
            &[
                Sent::Run(Command::Start),
                Sent::Grade(0),
                Sent::Grade(1),
                Sent::Run(Command::Pause),
                Sent::Run(Command::Start),
                Sent::Grade(2),
            ],
        );
    });
}

#[test]
fn skipping_out_of_a_free_ride_sends_the_next_target_and_harder_is_insensitive_during_it() {
    run(|ui| {
        let mut saved = workout_with("Coast", Block::free_ride(60).expect("a valid free ride"));
        saved
            .add_block(Block::steady(100, 60).expect("a valid block"))
            .expect("room for the block");
        let folder = folder_with_workout(&saved);
        let backend = simulating_backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Coast");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Grade 0%");
        press_grade(ui, &window, "Grade +1%", 1);
        assert!(
            !find_button(&window, "Intensity +5%")
                .expect("the Harder button")
                .is_sensitive(),
            "Harder is enabled during a free ride"
        );

        click(&skip_button(&window));
        wait_for_label(ui, &window, "Target 100% (200 W)");
        wait_for_sent(
            ui,
            &backend,
            &[
                Sent::Run(Command::Start),
                Sent::Grade(0),
                Sent::Grade(1),
                Sent::Target(200),
            ],
        );
    });
}

#[test]
fn a_zero_second_rest_is_neither_shown_nor_sent() {
    run(|ui| {
        let sprints = Block::intervals(2, 100, 5, 50, 0).expect("a valid intervals block");
        let folder = folder_with_workout(&workout_with("Sprints", sprints));
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Sprints");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Work 1 of 2");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Work 2 of 2");
        wait_for_targets(ui, &backend, &[200, 200]);
        assert!(!shows(&window, "Rest 1 of 2"), "a 0 s rest is shown");

        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Workout complete");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

/// A workout called `name` with the one block `block`.
fn workout_with(name: &str, block: Block) -> Workout {
    let mut saved = workout(5, name, &[]);
    saved.add_block(block).expect("room for the block");
    saved
}

/// Whether a part label, "Work n of m", "Rest n of m" or "Part n of m, repetition r of k", is shown.
fn shows_a_part_label(window: &impl IsA<gtk::Widget>) -> bool {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
        .any(|label| {
            label.is_mapped()
                && (label.text().starts_with("Work ")
                    || label.text().starts_with("Rest ")
                    || label.text().starts_with("Part "))
        })
}

/// A pattern block whose parts are given as (target percent, duration in seconds), in order.
fn pattern(repetitions: u32, parts: &[(u32, u32)]) -> Block {
    let parts: Vec<PatternPart> = parts
        .iter()
        .map(|&(target_percent, duration_secs)| PatternPart {
            target_percent,
            duration_secs,
        })
        .collect();
    Block::pattern(repetitions, &parts).expect("a valid pattern block")
}

/// Advances the ride of a pattern whose parts each last 5 seconds, one part at a time, after its countdown. After each part starts it waits for that part's label and for `targets[..step]` to be sent, where `step` is the part's place in the whole pattern.
fn walk_pattern(
    ui: &Ui,
    window: &adw::ApplicationWindow,
    clock: &ManualClock,
    backend: &FakeBackend,
    parts: usize,
    repetitions: usize,
    targets: &[u16],
) {
    for step in 1..=targets.len() {
        advance(ui, clock, secs(5));
        let part = (step - 1) % parts + 1;
        let repetition = (step - 1) / parts + 1;
        wait_for_label(
            ui,
            window,
            &format!("Part {part} of {parts}, repetition {repetition} of {repetitions}"),
        );
        wait_for_targets(ui, backend, &targets[..step]);
    }
}

/// A reading with only power in it.
fn power(watts: i16) -> Reading {
    Reading {
        power_watts: Some(watts),
        ..Reading::default()
    }
}

/// Whether a heart rate, "n bpm" or a dash for a stale one, is shown.
fn shows_heart_rate(window: &impl IsA<gtk::Widget>) -> bool {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
        .any(|label| label.is_mapped() && label.text().ends_with(" bpm"))
}

fn skip_button(window: &impl IsA<gtk::Widget>) -> gtk::Button {
    find_button(window, "Skip block").expect("the Skip block button")
}

fn advance_step_button(window: &impl IsA<gtk::Widget>) -> gtk::Button {
    find_button(window, "Advance step").expect("the Advance step button")
}

/// Presses the intensity button `label`, then waits until the intensity shows `percent`.
fn press_intensity(ui: &Ui, window: &impl IsA<gtk::Widget>, label: &str, percent: u32) {
    click(&find_button(window, label).expect("the intensity button"));
    wait_for_label(ui, window, &format!("Intensity {percent}%"));
}

/// Starts the ride of `name` from the library, which the trainer is already connected for, and waits for the countdown.
fn click_ride(ui: &Ui, window: &adw::ApplicationWindow, name: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || library_ride_button(window, name)
            .is_some_and(|button| button.is_sensitive())),
        "Ride is not enabled"
    );
    click(&library_ride_button(window, name).expect("the Ride button"));
    wait_for_label(ui, window, "Starting in 5");
}

#[test]
fn live_power_cadence_and_heart_rate_show_once_the_trainer_reports_them() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "— W");
        wait_for_label(ui, &window, "— rpm");
        assert!(
            !shows_heart_rate(&window),
            "a heart rate is shown before the trainer reports one"
        );

        backend
            .last_connected()
            .expect("the trainer")
            .inject_reading(Reading {
                power_watts: Some(210),
                cadence_rpm: Some(90.0),
                heart_rate_bpm: Some(140),
                ..Reading::default()
            });
        wait_for_label(ui, &window, "210 W");
        wait_for_label(ui, &window, "90 rpm");
        wait_for_label(ui, &window, "140 bpm");
    });
}

#[test]
fn power_is_the_average_of_the_last_three_seconds_and_drops_out_after_them() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        let fake = backend.last_connected().expect("the trainer");
        // The watts here are not 100 or 200, which the target label shows for this ride's blocks, so a match is the power label.
        // The first sample arrives at 5 s into the ride.
        fake.inject_reading(power(180));
        wait_for_label(ui, &window, "180 W");

        // The second arrives at 6 s, so the mean of 180 and 240 is 210.
        advance(ui, &clock, secs(1));
        fake.inject_reading(power(240));
        wait_for_label(ui, &window, "210 W");

        // At 8 s the first sample is exactly 3 s old, which is still in the window.
        advance(ui, &clock, secs(2));
        wait_for_label(ui, &window, "210 W");

        // At 9 s the first sample is 4 s old and has left, so only 240 is averaged.
        advance(ui, &clock, secs(1));
        wait_for_label(ui, &window, "240 W");

        // At 10 s the second sample is 4 s old too, and nothing is left.
        advance(ui, &clock, secs(1));
        wait_for_label(ui, &window, "— W");
    });
}

#[test]
fn the_next_line_shows_the_upcoming_rest_inside_the_last_block() {
    run(|ui| {
        let mut saved = workout(7, "Mixed ride", &[(50, 60)]);
        saved
            .add_block(Block::ramp(50, 100, 600).expect("a valid ramp"))
            .expect("room for the ramp");
        saved
            .add_block(Block::intervals(4, 100, 180, 50, 180).expect("valid intervals"))
            .expect("room for the intervals");
        let folder = folder_with_workout(&saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Mixed ride");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Next: Ramp 50% to 100%, 10:00");

        click(&skip_button(&window));
        wait_for_label(ui, &window, "Block 2 of 3");
        wait_for_label(ui, &window, "Next: Work, 3:00");

        click(&skip_button(&window));
        wait_for_label(ui, &window, "Block 3 of 3");
        wait_for_label(ui, &window, "Next: Rest, 3:00");
        advance(ui, &clock, secs(180));
        wait_for_label(ui, &window, "Next: Work, 3:00");
        advance(ui, &clock, secs(1080));
        wait_for_label(ui, &window, "Next: Finish");
    });
}

#[test]
fn skip_block_jumps_to_the_next_block_and_sends_its_target() {
    run(|ui| {
        let folder = folder_with(&[(50, 60), (100, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_targets(ui, &backend, &[100]);
        wait_for_label(ui, &window, "2:00 left in workout");
        wait_for_label(ui, &window, "1:00 left in block");

        click(&skip_button(&window));
        wait_for_label(ui, &window, "Block 2 of 2");
        wait_for_label(ui, &window, "Target 100% (200 W)");
        wait_for_label(ui, &window, "1:00 left in workout");
        wait_for_targets(ui, &backend, &[100, 200]);
    });
}

#[test]
fn skipping_the_last_block_completes_the_ride_and_stops_the_trainer() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 1");

        click(&skip_button(&window));
        wait_for_label(ui, &window, "Workout complete");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

#[test]
fn skip_block_is_insensitive_in_the_countdown_and_enabled_once_riding() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        assert!(
            !skip_button(&window).is_sensitive(),
            "Skip block is enabled in the countdown"
        );

        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 1");
        assert!(
            skip_button(&window).is_sensitive(),
            "Skip block is disabled while riding"
        );
    });
}

#[test]
fn the_rider_can_advance_an_open_ended_step_after_its_estimate() {
    run(|ui| {
        let open = WorkoutStep {
            notes: "Stay smooth until you are ready.".to_owned(),
            cadence_target: Some(90),
            open_ended: true,
            ..WorkoutStep::new(
                "Open step",
                StepTarget::Power {
                    target: PowerTarget::range(100, 101).expect("a valid range"),
                },
                10,
            )
            .expect("a valid step")
        };
        let next = WorkoutStep::new(
            "Next step",
            StepTarget::Power {
                target: PowerTarget::Percent { percent: 75 },
            },
            20,
        )
        .expect("a valid step");
        let mut workout = Workout::new("Open ride").expect("a valid name");
        workout
            .add_block(Block::step(open).expect("a valid step block"))
            .expect("room for the step");
        workout
            .add_block(Block::step(next).expect("a valid step block"))
            .expect("room for the next step");
        let folder = folder_with_workout(&workout);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Open ride");
        advance(ui, &clock, secs(5));
        wait_for_targets(ui, &backend, &[201]);
        wait_for_label(ui, &window, "Block 1 of 2 · Open step");
        wait_for_label(ui, &window, "Stay smooth until you are ready.");
        wait_for_label(ui, &window, "Target 100–101% (201 W)");
        wait_for_label(ui, &window, "0:30 left in workout");

        backend
            .last_connected()
            .expect("the trainer")
            .inject_reading(Reading {
                cadence_rpm: Some(88.0),
                ..Reading::default()
            });
        wait_for_label(ui, &window, "Cadence target 90 rpm · 88 rpm");

        advance(ui, &clock, secs(12));
        wait_for_label(ui, &window, "Advance step");
        wait_for_label(ui, &window, "Block 1 of 2 · Open step");
        wait_for_label(ui, &window, "0:20 left in workout");
        click(&advance_step_button(&window));
        wait_for_label(ui, &window, "Block 2 of 2 · Next step");
        wait_for_label(ui, &window, "Target 75% (150 W)");
        wait_for_targets(ui, &backend, &[201, 150]);
    });
}

#[test]
fn long_step_notes_wrap_on_the_ride_screen() {
    run(|ui| {
        let note = "Spin easy and keep the cadence steady while you settle in";
        let settle = WorkoutStep {
            notes: note.to_owned(),
            ..WorkoutStep::new(
                "Settle in",
                StepTarget::Power {
                    target: PowerTarget::Percent { percent: 60 },
                },
                60,
            )
            .expect("a valid step")
        };
        let mut workout = Workout::new("Settle ride").expect("a valid name");
        workout
            .add_block(Block::step(settle).expect("a valid step block"))
            .expect("room for the step");
        let folder = folder_with_workout(&workout);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Settle ride");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 1 · Settle in");
        wait_for_label(ui, &window, note);
        let notes = find_label(&window, note).expect("the step notes");
        assert!(notes.wraps(), "the step notes do not wrap");
    });
}

#[test]
fn advancing_the_last_open_ended_step_completes_the_ride() {
    run(|ui| {
        let open = WorkoutStep {
            open_ended: true,
            ..WorkoutStep::new(
                "Open finish",
                StepTarget::Power {
                    target: PowerTarget::percent(80).expect("a valid target"),
                },
                10,
            )
            .expect("a valid step")
        };
        let mut workout = Workout::new("Open finish ride").expect("a valid name");
        workout
            .add_block(Block::step(open).expect("a valid step block"))
            .expect("room for the step");
        let folder = folder_with_workout(&workout);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Open finish ride");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 1 · Open finish");
        wait_for_targets(ui, &backend, &[160]);
        advance(ui, &clock, secs(12));
        wait_for_label(ui, &window, "Advance step");

        click(&advance_step_button(&window));
        wait_for_label(ui, &window, "Workout complete");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

#[test]
fn harder_and_easier_change_the_intensity_and_the_target_by_five_percent() {
    run(|ui| {
        let folder = folder_with(&[(100, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Intensity 100%");
        wait_for_targets(ui, &backend, &[200]);

        press_intensity(ui, &window, "Intensity +5%", 105);
        wait_for_label(ui, &window, "Target 100% (210 W)");
        wait_for_targets(ui, &backend, &[200, 210]);

        press_intensity(ui, &window, "Intensity −5%", 100);
        wait_for_targets(ui, &backend, &[200, 210, 200]);
    });
}

#[test]
fn the_intensity_stops_at_50_and_150_percent_and_its_button_is_insensitive_there() {
    run(|ui| {
        let folder = folder_with(&[(100, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Intensity 100%");

        for percent in (105..=150).step_by(5) {
            press_intensity(ui, &window, "Intensity +5%", percent);
        }
        assert!(
            !find_button(&window, "Intensity +5%")
                .expect("the Harder button")
                .is_sensitive(),
            "Harder is enabled at 150%"
        );

        for percent in (50..=145).rev().step_by(5) {
            press_intensity(ui, &window, "Intensity −5%", percent);
        }
        assert!(
            !find_button(&window, "Intensity −5%")
                .expect("the Easier button")
                .is_sensitive(),
            "Easier is enabled at 50%"
        );
    });
}

#[test]
fn a_nudge_lasts_for_one_ride_and_a_new_ride_starts_at_100_percent() {
    run(|ui| {
        let folder = folder_with(&[(100, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Intensity 100%");
        press_intensity(ui, &window, "Intensity +5%", 105);

        click(&find_button(&window, "Stop").expect("the Stop button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some_and(|button| button.is_sensitive())),
            "the library does not offer Ride again"
        );

        click_ride(ui, &window, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Intensity 100%");
    });
}

const STOP_QUESTION: &str = "Stop the ride?";
const KEEP_RIDING: &str = "Keep riding";
const STOP_RIDE: &str = "Stop ride";
const TRAINER_LOST: &str = "The trainer disconnected. Reconnect in Bluetooth Settings.";

/// The ride page's back button, which the ride's header bar shows.
fn ride_back_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    find_buttons_by_tooltip(window, "Back").into_iter().next()
}

/// Presses the ride's back button, as the rider does.
fn press_back(window: &impl IsA<gtk::Widget>) {
    click(&ride_back_button(window).expect("the ride has a back button"));
}

/// How many "Stop the ride?" dialogs are open. A dialog that is stacked behind another is not mapped, so it is counted as a dialog and not as a visible label.
fn stop_dialogs(window: &impl IsA<gtk::Widget>) -> usize {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::AlertDialog>().ok())
        .filter(|dialog| dialog.heading().as_deref() == Some(STOP_QUESTION))
        .count()
}

/// Waits until the trainer has been told to stop once, and checks that it is not told again.
fn wait_for_stop_once(ui: &Ui, backend: &FakeBackend) {
    wait_for_commands(ui, backend, &[Command::Start, Command::Stop]);
    ui.pump_for(Duration::from_millis(250));
    wait_for_commands(ui, backend, &[Command::Start, Command::Stop]);
}

/// Starts the ride of the one-block workout, and moves it on to 0:10 of riding.
fn ride_for_ten_seconds(
    ui: &Ui,
    window: &adw::ApplicationWindow,
    backend: &FakeBackend,
    clock: &ManualClock,
) {
    start_ride(ui, window, backend, WORKOUT);
    advance(ui, clock, secs(15));
    wait_for_label(ui, window, "Elapsed 0:10");
}

#[test]
fn the_back_button_asks_first_and_keep_riding_leaves_the_trainer_alone() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        press_back(&window);
        wait_for_label(ui, &window, STOP_QUESTION);
        ui.pump_for(Duration::from_millis(250));
        wait_for_commands(ui, &backend, &[Command::Start]);

        click(&find_button(&window, KEEP_RIDING).expect("the Keep riding button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !shows(&window, STOP_QUESTION)),
            "the dialog stays open after Keep riding"
        );
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Elapsed 0:15");
        wait_for_commands(ui, &backend, &[Command::Start]);
    });
}

#[test]
fn dismissing_the_stop_dialog_without_a_choice_keeps_riding() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        press_back(&window);
        wait_for_label(ui, &window, STOP_QUESTION);
        let dialog = descendants(&window)
            .into_iter()
            .find_map(|widget| widget.downcast::<adw::AlertDialog>().ok())
            .expect("the stop dialog");
        // A dialog that closes without a chosen response answers with its close response, as Escape and the window's close do.
        dialog.force_close();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !shows(&window, STOP_QUESTION)),
            "the dialog stays open after it is dismissed"
        );
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Elapsed 0:15");
        wait_for_commands(ui, &backend, &[Command::Start]);
    });
}

#[test]
fn escape_asks_first_and_stop_ride_stops_the_trainer_once() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        press_escape(&window, WORKOUT);
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, STOP_RIDE).expect("the Stop ride button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "the library does not show again"
        );
        wait_for_stop_once(ui, &backend);
    });
}

#[test]
fn only_one_stop_dialog_is_open_at_a_time() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        press_back(&window);
        wait_for_label(ui, &window, STOP_QUESTION);
        ride_back_button(&window)
            .expect("the ride has a back button")
            .emit_clicked();
        press_escape(&window, WORKOUT);
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(
            stop_dialogs(&window),
            1,
            "more than one Stop dialog is open"
        );
        wait_for_commands(ui, &backend, &[Command::Start]);
    });
}

#[test]
fn closing_the_window_asks_first_and_keep_riding_keeps_the_window_open() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        close_open_dialogs(ui, &window);
        window.close();
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, KEEP_RIDING).expect("the Keep riding button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !shows(&window, STOP_QUESTION)),
            "the dialog stays open after Keep riding"
        );
        ui.pump_for(Duration::from_millis(250));
        assert!(window.is_visible(), "the window closed after Keep riding");
        wait_for_commands(ui, &backend, &[Command::Start]);
    });
}

#[test]
fn the_stop_button_leaves_without_asking() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        click(&find_button(&window, "Stop").expect("the Stop button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "Stop does not return to the library"
        );
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(stop_dialogs(&window), 0, "Stop asked first");
        wait_for_stop_once(ui, &backend);
    });
}

#[test]
fn back_to_library_on_the_complete_page_leaves_without_asking() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        ride_for_ten_seconds(ui, &window, &backend, &clock);

        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Workout complete");
        click(&find_button(&window, "Back to library").expect("the complete screen button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "the button does not return to the library"
        );
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(stop_dialogs(&window), 0, "the complete page asked first");
        wait_for_stop_once(ui, &backend);
    });
}

/// Launches the window with `keeper` as its screen keeper, so the test can count the holds.
fn launch_with_keeper(
    ui: &Ui,
    folder: &TempDir,
    backend: &Arc<FakeBackend>,
    clock: &Arc<ManualClock>,
    keeper: &CountingKeeper,
) -> Controller<MainWindow> {
    let controller = ui
        .launch::<MainWindow>(MainWindowInit {
            settings_path: settings_path(folder),
            workouts_dir: workouts_path(folder),
            trainer_backend: backend.clone(),
            ride_clock: clock.clone(),
            screen_keeper: Rc::new(keeper.clone()),
        })
        .detach();
    controller.widget().present();
    controller
}

#[test]
fn the_screen_is_kept_awake_from_the_first_countdown_tick_until_the_ride_page_closes() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let keeper = CountingKeeper::default();
        let controller = launch_with_keeper(ui, &folder, &backend, &clock, &keeper);
        let window = controller.widget().clone();
        assert_eq!(keeper.holds(), 0, "the screen is held before any ride");

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(1));
        assert_eq!(keeper.holds(), 1, "the screen is not held during the ride");

        click(&find_button(&window, "Stop").expect("the Stop button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || library_ride_button(&window, WORKOUT)
                .is_some()),
            "Stop does not return to the library"
        );
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(
            keeper.holds(),
            0,
            "the screen is still held after the ride page closed"
        );
    });
}

#[test]
fn a_cool_down_block_is_named_on_the_ride_screen_and_sends_its_target() {
    run(|ui| {
        let mut saved = workout(1, WORKOUT, &[(50, 60)]);
        saved
            .add_block(
                Block::labelled_steady(Purpose::CoolDown, 45, 300).expect("a valid cool-down"),
            )
            .expect("room for the cool-down");
        let folder = folder_with_workout(&saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_targets(ui, &backend, &[100]);
        wait_for_label(ui, &window, "Block 1 of 2");

        advance(ui, &clock, secs(60));
        wait_for_targets(ui, &backend, &[100, 90]);
        wait_for_label(ui, &window, "Block 2 of 2 · Cool-down");
        wait_for_label(ui, &window, "Target 45% (90 W)");
    });
}

#[test]
fn an_active_then_a_recovery_block_is_named_on_the_ride_screen_and_sends_its_targets() {
    run(|ui| {
        let mut saved = workout(1, WORKOUT, &[]);
        saved
            .add_block(
                Block::labelled_steady(Purpose::Active, 75, 300).expect("a valid active block"),
            )
            .expect("room for the active block");
        saved
            .add_block(
                Block::labelled_steady(Purpose::Recovery, 55, 180).expect("a valid recovery block"),
            )
            .expect("room for the recovery block");
        let folder = folder_with_workout(&saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_targets(ui, &backend, &[150]);
        wait_for_label(ui, &window, "Block 1 of 2 · Active");

        advance(ui, &clock, secs(300));
        wait_for_targets(ui, &backend, &[150, 110]);
        wait_for_label(ui, &window, "Block 2 of 2 · Recovery");
        wait_for_label(ui, &window, "Target 55% (110 W)");
    });
}

#[test]
fn a_rising_warm_up_is_named_on_the_ride_screen_and_sends_targets_that_climb_from_45_to_75_percent()
{
    run(|ui| {
        let mut saved = workout(1, WORKOUT, &[]);
        saved
            .add_block(
                Block::labelled_ramp(Purpose::WarmUp, 45, 75, 4).expect("a valid warm-up ramp"),
            )
            .expect("room for the warm-up");
        saved
            .add_block(Block::steady(50, 60).expect("a valid steady block"))
            .expect("room for the steady block");
        let folder = folder_with_workout(&saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_targets(ui, &backend, &[90]);
        wait_for_label(ui, &window, "Block 1 of 2 · Warm-up");
        wait_for_label(ui, &window, "Target 45% (90 W)");

        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[90, 105]);
        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[90, 105, 120]);
        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[90, 105, 120, 135]);
        // The last second of the warm-up sends its end level, and the steady block that follows sends its own target in the same tick.
        advance(ui, &clock, secs(1));
        wait_for_targets(ui, &backend, &[90, 105, 120, 135, 150, 100]);
        wait_for_label(ui, &window, "Block 2 of 2");
    });
}

#[test]
fn a_two_part_pattern_shows_each_part_of_every_repetition_and_sends_its_targets() {
    run(|ui| {
        let folder = folder_with_workout(&workout_with(
            "Pattern ride",
            pattern(2, &[(90, 5), (55, 5)]),
        ));
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Pattern ride");
        walk_pattern(ui, &window, &clock, &backend, 2, 2, &[180, 110, 180, 110]);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Workout complete");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

#[test]
fn a_three_part_pattern_shows_each_part_and_sends_its_target_in_every_repetition() {
    run(|ui| {
        let folder = folder_with_workout(&workout_with(
            "Pattern ride",
            pattern(2, &[(80, 5), (95, 5), (55, 5)]),
        ));
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Pattern ride");
        walk_pattern(
            ui,
            &window,
            &clock,
            &backend,
            3,
            2,
            &[160, 190, 110, 160, 190, 110],
        );
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Workout complete");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

#[test]
fn a_pattern_of_four_parts_with_an_edited_part_sends_the_edited_target_in_the_first_and_last_repetition()
 {
    run(|ui| {
        let mut saved = workout_with("Pattern ride", pattern(2, &[(90, 5), (55, 5)]));
        saved.add_part(0).expect("a third part fits");
        saved.add_part(0).expect("a fourth part fits");
        saved
            .set_part_target(0, 1, 70)
            .expect("70 percent is a valid target");
        saved
            .set_part_target(0, 3, 100)
            .expect("100 percent is a valid target");
        let folder = folder_with_workout(&saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Pattern ride");
        walk_pattern(
            ui,
            &window,
            &clock,
            &backend,
            4,
            2,
            &[180, 140, 110, 200, 180, 140, 110, 200],
        );
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Workout complete");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

#[test]
fn a_nudge_applies_to_every_part_of_a_pattern_and_rounds_half_up() {
    run(|ui| {
        let folder = folder_with_workout(&workout_with(
            "Pattern ride",
            pattern(2, &[(90, 5), (55, 5)]),
        ));
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Pattern ride");
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Target 90% (180 W)");
        wait_for_targets(ui, &backend, &[180]);

        press_intensity(ui, &window, "Intensity +5%", 105);
        wait_for_label(ui, &window, "Target 90% (189 W)");
        wait_for_targets(ui, &backend, &[180, 189]);

        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Target 55% (116 W)");
        wait_for_targets(ui, &backend, &[180, 189, 116]);

        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Part 1 of 2, repetition 2 of 2");
        wait_for_targets(ui, &backend, &[180, 189, 116, 189]);
    });
}
