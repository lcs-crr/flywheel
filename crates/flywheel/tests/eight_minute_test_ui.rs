// Drives the 8-minute test under Broadway: its row in the FTP tests section, its duplicate, its two efforts, the score dialog that offers a new FTP, the pauses that void it in either effort, and the ways a ride ends without a score. The test moves the clock itself, so the 49-minute ride takes seconds, and the trainer it talks to is the fake one, whose commands and readings are checked. Only one test rides both efforts in full; the others score from the effort they ride and jump over the rest, which is the same rule the core tests check.

mod common;

use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use adw::prelude::*;
use common::app::{
    CountingKeeper, SHOWN_DEADLINE, saved_ftp, saved_workouts, settings_path, workouts_path,
    write_valid_settings,
};
use common::ui::{Ui, run};
use common::widgets::{click, descendants, find_button, find_buttons_by_tooltip, find_label};
use flywheel::{MainWindow, MainWindowInit, RideClock};
use flywheel_core::Block;
use flywheel_trainer::fake::{Command, FakeBackend};
use flywheel_trainer::{Features, Reading};
use relm4::{ComponentController, Controller};
use tempfile::TempDir;

const TRAINER_A_ID: &str = "fake-trainer-1";
const TRAINER_A: &str = "Test Trainer A";
const RAMP: &str = "Ramp test";
const TWENTY: &str = "20-minute test";
const EIGHT: &str = "8-minute test";

const NO_SIMULATION: &str =
    "This trainer cannot do simulation mode, which a free-ride block needs.";
const LOCKED: &str = "Not available during an FTP test";
const STOP_QUESTION: &str = "Stop the ride?";
const KEEP_RIDING: &str = "Keep riding";
const STOP_RIDE: &str = "Stop ride";
const NO_RESULT: &str = "No FTP result";
const NO_RESULT_BODY: &str = "The test needs both efforts to ride to their end.";
const NO_VALID_FTP_BODY: &str = "The efforts did not give a valid FTP.";
const VOID: &str = "The test is void";
const VOID_BODY: &str = "The ride paused in the effort, which voids the test, so it gives no FTP. Restart begins the test again from its warm-up.";
const SET_FROM_BOTH_HEADING: &str = "Set your FTP to 189 W?";
const SET_FROM_BOTH_BODY: &str =
    "Your better effort averaged 210 W, and 90% of that is 189 W. Your current FTP is 200 W.";
const SET_FROM_SECOND_HEADING: &str = "Set your FTP to 180 W?";
const SET_FROM_SECOND_BODY: &str =
    "Your better effort averaged 200 W, and 90% of that is 180 W. Your current FTP is 200 W.";

/// The gap between the effort's readings, in seconds. Every second of the effort then has a reading that holds it, so the average is the power of the readings.
const READING_GAP: u64 = 5;
/// The readings of a full effort: 480 s of effort at `READING_GAP`.
const EFFORT_READINGS: u64 = 96;
/// How long the page takes in each reading before the clock moves on. A reading that arrives late would shift the average.
const READING_PUMP: Duration = Duration::from_millis(100);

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

fn simulating_features() -> Features {
    Features {
        cadence: true,
        power_measurement: true,
        power_target_setting: true,
        simulation_parameters: true,
        ..Features::default()
    }
}

fn plain_features() -> Features {
    Features {
        cadence: true,
        power_measurement: true,
        power_target_setting: true,
        ..Features::default()
    }
}

/// A backend with trainer A, which can ride and simulate a road, which the free efforts need.
fn backend() -> Arc<FakeBackend> {
    let backend = Arc::new(FakeBackend::new());
    backend.add_trainer(TRAINER_A_ID, TRAINER_A, simulating_features());
    backend
}

/// A backend with trainer A, which can ride but cannot simulate.
fn backend_without_simulation() -> Arc<FakeBackend> {
    let backend = Arc::new(FakeBackend::new());
    backend.add_trainer(TRAINER_A_ID, TRAINER_A, plain_features());
    backend
}

/// A settings folder with an FTP of 200 and no saved workouts.
fn folder_with_nothing() -> TempDir {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    folder
}

fn launch(
    ui: &Ui,
    folder: &TempDir,
    backend: &Arc<FakeBackend>,
    clock: &Arc<ManualClock>,
) -> Controller<MainWindow> {
    let controller = ui
        .launch::<MainWindow>(MainWindowInit {
            settings_path: settings_path(folder),
            workouts_dir: workouts_path(folder),
            trainer_backend: backend.clone(),
            ride_clock: clock.clone(),
            screen_keeper: Rc::new(CountingKeeper::default()),
        })
        .detach();
    controller.widget().present();
    controller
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
fn connect_trainer(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend) {
    let button = status_button(window).expect("the header bar shows the trainer button");
    click(&button);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || backend.active_scans() == 1),
        "the dialog does not start a scan"
    );
    backend.show(TRAINER_A_ID);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || trainer_row(window).is_some()),
        "the trainer dialog does not list trainer A"
    );
    adw::prelude::ActionRowExt::activate(&trainer_row(window).expect("row A"));
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || status_button(window).is_some_and(
            |button| button.tooltip_text().as_deref() == Some("Trainer: connected")
        )),
        "the trainer does not connect"
    );
}

/// The rows titled `title` that are shown, in tree order.
fn rows_titled(window: &impl IsA<gtk::Widget>, title: &str) -> Vec<adw::ActionRow> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .filter(|row| row.is_mapped() && row.title().as_str() == title)
        .collect()
}

/// The titles of the FTP test rows that are shown, in tree order.
fn ftp_test_titles(window: &impl IsA<gtk::Widget>) -> Vec<String> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .filter(|row| row.is_mapped())
        .map(|row| row.title().to_string())
        .filter(|title| title == RAMP || title == TWENTY || title == EIGHT)
        .collect()
}

/// The Ride button of the built-in 8-minute test, which is its row in the FTP tests section.
fn eight_ride_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    let row = rows_titled(window, EIGHT).into_iter().next()?;
    find_button(&row, "Ride")
}

/// The Duplicate button of the built-in 8-minute test.
fn eight_duplicate_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    let row = rows_titled(window, EIGHT).into_iter().next()?;
    find_button(&row, "Duplicate")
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

/// How many times the trainer has been told to stop.
fn stops(backend: &FakeBackend) -> usize {
    backend.last_connected().map_or(0, |fake| {
        fake.commands()
            .iter()
            .filter(|command| **command == Command::Stop)
            .count()
    })
}

/// Waits until the trainer has been told to stop `count` times, and checks that it is not told again.
fn wait_for_stops(ui: &Ui, backend: &FakeBackend, count: usize) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || stops(backend) == count),
        "the trainer was told to stop {} times, not {count}",
        stops(backend)
    );
    ui.pump_for(Duration::from_millis(250));
    assert_eq!(stops(backend), count, "the trainer was told to stop again");
}

/// Moves the clock on by `by`, then lets the ride's timer see it.
fn advance(ui: &Ui, clock: &ManualClock, by: Duration) {
    clock.advance(by);
    ui.pump_for(Duration::from_millis(250));
}

/// A reading of `watts` from the trainer.
fn power(watts: i16) -> Reading {
    Reading {
        power_watts: Some(watts),
        ..Reading::default()
    }
}

/// The dialogs that are shown over the window.
fn open_dialogs(window: &impl IsA<gtk::Widget>) -> Vec<adw::Dialog> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::Dialog>().ok())
        .filter(|dialog| dialog.is_mapped())
        .collect()
}

/// Closes the dialogs that are still open, such as the trainer dialog that connecting a trainer leaves shown, and waits until they are gone.
fn close_open_dialogs(ui: &Ui, window: &impl IsA<gtk::Widget>) {
    for dialog in open_dialogs(window) {
        dialog.close();
    }
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || open_dialogs(window).is_empty()),
        "a dialog stays open"
    );
}

/// The headings of every alert dialog in the window's tree, shown or not, so that a dialog stacked out of sight is still seen.
fn alert_headings(window: &impl IsA<gtk::Widget>) -> Vec<String> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::AlertDialog>().ok())
        .filter_map(|dialog| dialog.heading().map(|heading| heading.to_string()))
        .collect()
}

/// Waits until an alert dialog with `heading` is in the window.
fn wait_for_heading(ui: &Ui, window: &impl IsA<gtk::Widget>, heading: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || alert_headings(window)
            .iter()
            .any(|shown| shown == heading)),
        "the dialog {heading:?} is not shown"
    );
}

/// The names of the saved workouts, sorted, so that the order they are read in does not matter.
fn saved_names(folder: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = saved_workouts(&workouts_path(folder))
        .into_iter()
        .map(|workout| workout.name)
        .collect();
    names.sort();
    names
}

/// The blocks of the 8-minute test: the warm-up, the routine, the first effort, the recovery and the second effort.
fn expected_blocks() -> Vec<Block> {
    vec![
        Block::steady(55, 600).expect("a valid block"),
        Block::steady(75, 60).expect("a valid block"),
        Block::steady(50, 60).expect("a valid block"),
        Block::steady(75, 120).expect("a valid block"),
        Block::steady(50, 60).expect("a valid block"),
        Block::steady(110, 60).expect("a valid block"),
        Block::steady(50, 120).expect("a valid block"),
        Block::steady(110, 60).expect("a valid block"),
        Block::steady(50, 240).expect("a valid block"),
        Block::free_ride(480).expect("a valid block"),
        Block::steady(50, 600).expect("a valid block"),
        Block::free_ride(480).expect("a valid block"),
    ]
}

/// Starts the 8-minute test from the library with the trainer connected, and waits for its countdown.
fn start_eight_test(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend) {
    connect_trainer(ui, window, backend);
    // The trainer dialog stays shown after connecting, so it is closed here, as the other FTP test tests do.
    close_open_dialogs(ui, window);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || eight_ride_button(window)
            .is_some_and(|button| button.is_sensitive())),
        "Ride is not enabled"
    );
    click(&eight_ride_button(window).expect("the Ride button"));
    wait_for_label(ui, window, "Starting in 5");
}

/// Rides from the start of the countdown into the warm-up, the first block at 55% (110 W).
fn ride_into_warm_up(ui: &Ui, clock: &ManualClock, window: &impl IsA<gtk::Widget>) {
    advance(ui, clock, secs(5));
    wait_for_label(ui, window, "Block 1 of 12");
    wait_for_label(ui, window, "Target 55% (110 W)");
}

/// Rides from the warm-up to the first effort, which begins at ride time 23:00, after the warm-up and the routine that are never scored.
fn ride_to_first_effort(ui: &Ui, clock: &ManualClock, window: &impl IsA<gtk::Widget>) {
    ride_into_warm_up(ui, clock, window);
    advance(ui, clock, secs(1380));
    wait_for_label(ui, window, "Block 10 of 12");
    wait_for_label(ui, window, "Elapsed 23:00");
}

/// Rides from the warm-up to the second effort, which begins at ride time 41:00, after the recovery that is never scored.
fn ride_to_second_effort(ui: &Ui, clock: &ManualClock, window: &impl IsA<gtk::Widget>) {
    ride_into_warm_up(ui, clock, window);
    advance(ui, clock, secs(2460));
    wait_for_label(ui, window, "Block 12 of 12");
    wait_for_label(ui, window, "Elapsed 41:00");
}

/// Rides on from the first effort, which the clock stands at the start of, to the second effort at ride time 41:00. The ride is not restarted, so the warm-up is not ridden again.
fn ride_on_to_second_effort(ui: &Ui, clock: &ManualClock, window: &impl IsA<gtk::Widget>) {
    advance(ui, clock, secs(1080));
    wait_for_label(ui, window, "Block 12 of 12");
    wait_for_label(ui, window, "Elapsed 41:00");
}

/// Rides `count` readings of `watts`, `READING_GAP` seconds apart. The first is taken where the clock stands, so a ride at an effort's start begins with it.
fn ride_readings(ui: &Ui, clock: &ManualClock, backend: &FakeBackend, watts: i16, count: u64) {
    for index in 0..count {
        if index > 0 {
            clock.advance(secs(READING_GAP));
        }
        backend
            .last_connected()
            .expect("the trainer is connected")
            .inject_reading(power(watts));
        ui.pump_for(READING_PUMP);
    }
}

/// Rides the whole of the effort that the clock stands at the start of, at `watts`, and then lets the clock run out the effort.
fn ride_full_effort(ui: &Ui, clock: &ManualClock, backend: &FakeBackend, watts: i16) {
    ride_readings(ui, clock, backend, watts, EFFORT_READINGS);
    advance(ui, clock, secs(READING_GAP));
}

/// Presses the ride's back button, as the rider does.
fn press_back(window: &impl IsA<gtk::Widget>) {
    let back = find_buttons_by_tooltip(window, "Back")
        .into_iter()
        .next()
        .expect("the ride has a back button");
    click(&back);
}

#[test]
fn the_8_minute_test_is_listed_after_the_20_minute_test_with_ride_and_duplicate_only() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        wait_for_label(ui, &window, "FTP tests");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ftp_test_titles(&window)
                == [RAMP, TWENTY, EIGHT]),
            "the FTP tests are not the ramp test, the 20-minute test, then the 8-minute test"
        );
        let row = rows_titled(&window, EIGHT)
            .into_iter()
            .next()
            .expect("the 8-minute test row");
        assert!(
            !row.is_activatable(),
            "the 8-minute test row can be activated"
        );
        assert_eq!(
            row.subtitle().as_deref(),
            Some("49:00"),
            "the row does not show the test's total time"
        );
        let buttons: Vec<Option<String>> = descendants(&row)
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
            .map(|button| button.label().map(|label| label.to_string()))
            .collect();
        assert_eq!(
            buttons,
            vec![Some("Ride".to_owned()), Some("Duplicate".to_owned())],
            "the row offers more than Ride and Duplicate"
        );
        assert!(
            !descendants(&row)
                .iter()
                .any(|widget| widget.is::<gtk::MenuButton>()),
            "the row has an export menu"
        );
    });
}

#[test]
fn duplicating_the_8_minute_test_saves_an_editable_copy_with_the_same_blocks() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        wait_for_label(ui, &window, "FTP tests");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || eight_duplicate_button(&window).is_some()),
            "the 8-minute test has no Duplicate button"
        );
        click(&eight_duplicate_button(&window).expect("the Duplicate button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_names(&folder)
                == vec![EIGHT.to_owned()]),
            "the copy is not saved as 8-minute test"
        );
        let saved = saved_workouts(&workouts_path(&folder));
        assert_eq!(saved[0].blocks, expected_blocks());
        assert!(
            eight_ride_button(&window).is_some(),
            "the library does not stay visible"
        );
    });
}

#[test]
fn the_8_minute_test_says_why_its_ride_is_off_on_a_trainer_that_cannot_simulate() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend_without_simulation();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        connect_trainer(ui, &window, &backend);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || eight_ride_button(&window).is_some()),
            "the 8-minute test has no Ride button"
        );
        let ride = eight_ride_button(&window).expect("the Ride button");
        assert!(
            !ride.is_sensitive(),
            "Ride is enabled for free efforts on a trainer that cannot simulate"
        );
        assert_eq!(ride.tooltip_text().as_deref(), Some(NO_SIMULATION));
    });
}

#[test]
fn the_8_minute_test_counts_down_then_rides_its_warm_up_at_the_ftp() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_into_warm_up(ui, &clock, &window);
        wait_for_targets(ui, &backend, &[110]);
    });
}

#[test]
fn skip_and_the_intensity_buttons_are_insensitive_with_the_reason_during_the_8_minute_test() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_into_warm_up(ui, &clock, &window);

        for label in ["Skip block", "Intensity −5%", "Intensity +5%"] {
            let button = find_button(&window, label).expect("the button is shown");
            assert!(!button.is_sensitive(), "{label} is enabled during the test");
            assert_eq!(button.tooltip_text().as_deref(), Some(LOCKED), "{label}");
        }
    });
}

#[test]
fn the_grade_buttons_work_in_both_efforts_and_start_at_zero_in_each() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_first_effort(ui, &clock, &window);
        wait_for_label(ui, &window, "Grade 0%");
        click(&find_button(&window, "Grade +1%").expect("the Grade +1% button"));
        wait_for_label(ui, &window, "Grade 1%");

        ride_on_to_second_effort(ui, &clock, &window);
        wait_for_label(ui, &window, "Grade 0%");
        click(&find_button(&window, "Grade −1%").expect("the Grade −1% button"));
        wait_for_label(ui, &window, "Grade −1%");
    });
}

#[test]
fn stopping_in_the_warm_up_says_there_is_no_result_and_stops_once() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_into_warm_up(ui, &clock, &window);
        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        wait_for_stops(ui, &backend, 1);
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn stopping_in_the_first_effort_says_there_is_no_result_and_stops_once() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_first_effort(ui, &clock, &window);
        ride_readings(ui, &clock, &backend, 200, 4);
        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        wait_for_stops(ui, &backend, 1);
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn stopping_in_the_recovery_says_there_is_no_result_and_stops_once() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        // The first effort is ridden in full, so a stop in the recovery has a usable average to score if it were scored.
        ride_to_first_effort(ui, &clock, &window);
        ride_full_effort(ui, &clock, &backend, 200);
        wait_for_label(ui, &window, "Block 11 of 12");
        wait_for_label(ui, &window, "Elapsed 31:00");
        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        wait_for_stops(ui, &backend, 1);
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn stopping_in_the_second_effort_says_there_is_no_result_and_stops_once() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_second_effort(ui, &clock, &window);
        ride_readings(ui, &clock, &backend, 200, 4);
        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        wait_for_stops(ui, &backend, 1);
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn pausing_in_the_warm_up_or_the_recovery_is_allowed_and_shows_no_void_dialog() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_into_warm_up(ui, &clock, &window);
        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");
        ui.pump_for(Duration::from_millis(250));
        assert!(
            !alert_headings(&window)
                .iter()
                .any(|heading| heading == VOID),
            "pausing in the warm-up voids the test"
        );
        click(&find_button(&window, "Resume").expect("the Resume button"));
        wait_for_label(ui, &window, "Pause");

        advance(ui, &clock, secs(1380));
        wait_for_label(ui, &window, "Elapsed 23:00");
        advance(ui, &clock, secs(480));
        wait_for_label(ui, &window, "Block 11 of 12");
        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");
        ui.pump_for(Duration::from_millis(250));
        assert!(
            !alert_headings(&window)
                .iter()
                .any(|heading| heading == VOID),
            "pausing in the recovery voids the test"
        );
    });
}

#[test]
fn pausing_in_the_first_effort_voids_the_test_and_abort_leaves_without_a_score() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_first_effort(ui, &clock, &window);
        ride_readings(ui, &clock, &backend, 200, 4);
        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_heading(ui, &window, VOID);
        wait_for_label(ui, &window, VOID_BODY);
        click(&find_button(&window, "Abort").expect("the Abort button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || eight_ride_button(&window).is_some()),
            "Abort does not leave the test"
        );
        wait_for_stops(ui, &backend, 1);
        ui.pump_for(Duration::from_millis(250));
        assert!(
            !alert_headings(&window)
                .iter()
                .any(|heading| heading.starts_with("Set your FTP to ") || heading == NO_RESULT),
            "aborting the test opened a score dialog"
        );
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn pausing_in_the_second_effort_voids_the_test() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_second_effort(ui, &clock, &window);
        ride_readings(ui, &clock, &backend, 200, 4);
        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_heading(ui, &window, VOID);
        wait_for_label(ui, &window, VOID_BODY);
        click(&find_button(&window, "Abort").expect("the Abort button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || eight_ride_button(&window).is_some()),
            "Abort does not leave the test"
        );
        wait_for_stops(ui, &backend, 1);
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn a_full_ride_of_both_efforts_offers_the_better_average_less_10_percent_and_set_saves_it() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_first_effort(ui, &clock, &window);
        ride_full_effort(ui, &clock, &backend, 200);
        wait_for_label(ui, &window, "Block 11 of 12");
        advance(ui, &clock, secs(600));
        wait_for_label(ui, &window, "Block 12 of 12");
        ride_full_effort(ui, &clock, &backend, 210);
        wait_for_label(ui, &window, "Workout complete");
        wait_for_heading(ui, &window, SET_FROM_BOTH_HEADING);
        wait_for_label(ui, &window, SET_FROM_BOTH_BODY);
        wait_for_stops(ui, &backend, 1);

        click(&find_button(&window, "Set FTP to 189 W").expect("the Set FTP button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_ftp(&folder) == Some(189)),
            "the FTP is not set to 189 W"
        );
        wait_for_stops(ui, &backend, 1);
    });
}

#[test]
fn keep_on_a_finished_test_leaves_the_ftp_alone() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_second_effort(ui, &clock, &window);
        // Only the second effort has readings, so it is the better effort and sets the score.
        ride_full_effort(ui, &clock, &backend, 200);
        wait_for_heading(ui, &window, SET_FROM_SECOND_HEADING);
        wait_for_label(ui, &window, SET_FROM_SECOND_BODY);
        click(&find_button(&window, "Keep 200 W").expect("the Keep button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_dialogs(&window).is_empty()),
            "the score dialog stays open"
        );
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(saved_ftp(&folder), Some(200), "Keep changed the FTP");
    });
}

#[test]
fn escape_on_the_score_dialog_changes_nothing() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_second_effort(ui, &clock, &window);
        ride_full_effort(ui, &clock, &backend, 200);
        wait_for_heading(ui, &window, SET_FROM_SECOND_HEADING);
        // Escape on a dialog closes it, which is what `close` does here.
        open_dialogs(&window)
            .into_iter()
            .next()
            .expect("the score dialog is open")
            .close();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_dialogs(&window).is_empty()),
            "the score dialog stays open"
        );
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(saved_ftp(&folder), Some(200), "Escape changed the FTP");
    });
}

#[test]
fn a_finished_ride_whose_better_effort_is_out_of_range_says_the_efforts_gave_no_valid_ftp() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_second_effort(ui, &clock, &window);
        // Only the second effort has readings, at 40 W, so the better effort scores 36 W, below the valid range, and the ride still ran to its end.
        ride_full_effort(ui, &clock, &backend, 40);
        wait_for_heading(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_VALID_FTP_BODY);
        wait_for_stops(ui, &backend, 1);
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn a_restart_after_a_voided_effort_scores_only_the_new_attempt() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_first_effort(ui, &clock, &window);
        // A whole first effort at 400 W, which a restart must not carry into the score of the new ride.
        ride_readings(ui, &clock, &backend, 400, EFFORT_READINGS);
        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_heading(ui, &window, VOID);
        wait_for_label(ui, &window, VOID_BODY);
        click(&find_button(&window, "Restart").expect("the Restart button"));
        wait_for_label(ui, &window, "Starting in 5");
        wait_for_stops(ui, &backend, 1);

        // The new attempt rides its first effort without readings, so only its second effort can score.
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 12");
        advance(ui, &clock, secs(2460));
        wait_for_label(ui, &window, "Block 12 of 12");
        ride_full_effort(ui, &clock, &backend, 200);
        wait_for_label(ui, &window, "Workout complete");
        wait_for_heading(ui, &window, SET_FROM_SECOND_HEADING);
        wait_for_label(ui, &window, SET_FROM_SECOND_BODY);
        wait_for_stops(ui, &backend, 2);
    });
}

#[test]
fn a_trainer_drop_in_the_second_effort_voids_the_test_once() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_second_effort(ui, &clock, &window);
        ride_readings(ui, &clock, &backend, 200, 4);
        backend
            .last_connected()
            .expect("the trainer")
            .drop_connection();
        wait_for_heading(ui, &window, VOID);
        wait_for_label(ui, &window, VOID_BODY);
        ui.pump_for(Duration::from_millis(500));
        let voids = alert_headings(&window)
            .iter()
            .filter(|heading| *heading == VOID)
            .count();
        assert_eq!(voids, 1, "the drop showed the void dialog {voids} times");

        click(&find_button(&window, "Abort").expect("the Abort button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || eight_ride_button(&window).is_some()),
            "Abort does not leave the test"
        );
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn back_in_the_first_effort_asks_first_and_stop_ride_leaves_without_a_score() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_eight_test(ui, &window, &backend);
        ride_to_first_effort(ui, &clock, &window);
        ride_readings(ui, &clock, &backend, 200, 4);

        press_back(&window);
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, KEEP_RIDING).expect("the Keep riding button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_dialogs(&window).is_empty()),
            "the stop dialog stays open after Keep riding"
        );
        assert_eq!(stops(&backend), 0, "Keep riding stopped the trainer");

        press_back(&window);
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, STOP_RIDE).expect("the Stop ride button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || eight_ride_button(&window).is_some()),
            "the library does not show again"
        );
        wait_for_stops(ui, &backend, 1);
        ui.pump_for(Duration::from_millis(250));
        assert!(
            alert_headings(&window)
                .iter()
                .all(|heading| heading == STOP_QUESTION),
            "leaving the test opened a score dialog"
        );
        assert_eq!(saved_ftp(&folder), Some(200), "leaving changed the FTP");
    });
}
