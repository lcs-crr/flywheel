// Drives the 20-minute test under Broadway: its row in the FTP tests section, its duplicate, its warm-up and effort, the score dialog that offers a new FTP, a pause in the effort that voids it, and the ways a ride ends without a score. The test moves the clock itself, so a 35-minute ride takes seconds, and the trainer it talks to is the fake one, whose commands and readings are checked.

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

const NO_SIMULATION: &str =
    "This trainer cannot do simulation mode, which a free-ride block needs.";
const LOCKED: &str = "Not available during an FTP test";
const STOP_QUESTION: &str = "Stop the ride?";
const KEEP_RIDING: &str = "Keep riding";
const STOP_RIDE: &str = "Stop ride";
const NO_RESULT: &str = "No FTP result";
const NO_RESULT_BODY: &str = "The test needs the whole effort to ride to its end.";
const VOID: &str = "The test is void";
const VOID_BODY: &str = "The ride paused in the effort, which voids the test, so it gives no FTP. Restart begins the test again from its warm-up.";
const SHORTFALL_NOTE: &str = "Power stayed below the target, so the test ended.";
const SET_HEADING: &str = "Set your FTP to 190 W?";
const SET_BODY: &str =
    "Your effort averaged 200 W, and 95% of that is 190 W. Your current FTP is 200 W.";

/// The gap between the effort's readings, in seconds. Every second of the effort then has a reading that holds it, so the average is the power of the readings.
const READING_GAP: u64 = 5;
/// The readings of a full effort: 1200 s of effort at `READING_GAP`.
const EFFORT_READINGS: u64 = 240;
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

/// A backend with trainer A, which can ride and simulate a road, which the free effort needs.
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
        .filter(|title| title == RAMP || title == TWENTY)
        .collect()
}

/// The Ride button of the built-in 20-minute test, which is its row in the FTP tests section.
fn twenty_ride_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    let row = rows_titled(window, TWENTY).into_iter().next()?;
    find_button(&row, "Ride")
}

/// The Duplicate button of the built-in 20-minute test.
fn twenty_duplicate_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    let row = rows_titled(window, TWENTY).into_iter().next()?;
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

/// The blocks of the 20-minute test: the warm-up, then one free effort of 20 minutes.
fn expected_blocks() -> Vec<Block> {
    vec![
        Block::steady(55, 600).expect("a valid block"),
        Block::steady(75, 120).expect("a valid block"),
        Block::steady(100, 60).expect("a valid block"),
        Block::steady(50, 120).expect("a valid block"),
        Block::free_ride(1200).expect("a valid block"),
    ]
}

/// Starts the 20-minute test from the library with the trainer connected, and waits for its countdown.
fn start_twenty_test(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend) {
    connect_trainer(ui, window, backend);
    // The trainer dialog stays shown after connecting, so it is closed here, as the other FTP test tests do.
    close_open_dialogs(ui, window);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || twenty_ride_button(window)
            .is_some_and(|button| button.is_sensitive())),
        "Ride is not enabled"
    );
    click(&twenty_ride_button(window).expect("the Ride button"));
    wait_for_label(ui, window, "Starting in 5");
}

/// Rides from the start of the countdown into the second block of the warm-up, the 75% block that begins at ride time 10:00.
fn ride_to_second_block(ui: &Ui, clock: &ManualClock, window: &impl IsA<gtk::Widget>) {
    advance(ui, clock, secs(5));
    wait_for_label(ui, window, "Target 55% (110 W)");
    advance(ui, clock, secs(600));
    wait_for_label(ui, window, "Target 75% (150 W)");
}

/// Rides from the start of the countdown to the effort, which begins at ride time 15:00, after the 900 s warm-up that is never scored.
fn ride_to_effort(ui: &Ui, clock: &ManualClock, window: &impl IsA<gtk::Widget>) {
    ride_to_second_block(ui, clock, window);
    advance(ui, clock, secs(120));
    wait_for_label(ui, window, "Target 100% (200 W)");
    advance(ui, clock, secs(60));
    wait_for_label(ui, window, "Target 50% (100 W)");
    advance(ui, clock, secs(120));
    wait_for_label(ui, window, "Elapsed 15:00");
}

/// Rides `count` readings of `watts`, `READING_GAP` seconds apart. The first is taken where the clock stands, so a ride at the effort's start begins with it.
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

/// Rides the whole effort at `watts`, so that every second of it has a reading, and then lets the clock run out the effort.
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
fn the_20_minute_test_is_listed_after_the_ramp_test_with_ride_and_duplicate_only() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        wait_for_label(ui, &window, "FTP tests");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ftp_test_titles(&window)
                == [RAMP, TWENTY]),
            "the FTP tests are not the ramp test, then the 20-minute test"
        );
        let row = rows_titled(&window, TWENTY)
            .into_iter()
            .next()
            .expect("the 20-minute test row");
        assert!(
            !row.is_activatable(),
            "the 20-minute test row can be activated"
        );
        assert_eq!(
            row.subtitle().as_deref(),
            Some("35:00"),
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
fn duplicating_the_20_minute_test_saves_an_editable_copy_with_the_same_blocks() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        wait_for_label(ui, &window, "FTP tests");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || twenty_duplicate_button(&window)
                .is_some()),
            "the 20-minute test has no Duplicate button"
        );
        click(&twenty_duplicate_button(&window).expect("the Duplicate button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_names(&folder)
                == vec![TWENTY.to_owned()]),
            "the copy is not saved as 20-minute test"
        );
        let saved = saved_workouts(&workouts_path(&folder));
        assert_eq!(saved[0].blocks, expected_blocks());
        assert!(
            twenty_ride_button(&window).is_some(),
            "the library does not stay visible"
        );
    });
}

#[test]
fn the_20_minute_test_says_why_its_ride_is_off_on_a_trainer_that_cannot_simulate() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend_without_simulation();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        connect_trainer(ui, &window, &backend);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || twenty_ride_button(&window).is_some()),
            "the 20-minute test has no Ride button"
        );
        let ride = twenty_ride_button(&window).expect("the Ride button");
        assert!(
            !ride.is_sensitive(),
            "Ride is enabled for a free effort on a trainer that cannot simulate"
        );
        assert_eq!(ride.tooltip_text().as_deref(), Some(NO_SIMULATION));
    });
}

#[test]
fn the_20_minute_test_counts_down_then_rides_its_first_block_at_the_ftp() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 5");
        wait_for_label(ui, &window, "Target 55% (110 W)");
        wait_for_targets(ui, &backend, &[110]);
    });
}

#[test]
fn skip_and_the_intensity_buttons_are_insensitive_with_the_reason_during_the_20_minute_test() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 5");

        for label in ["Skip block", "Intensity −5%", "Intensity +5%"] {
            let button = find_button(&window, label).expect("the button is shown");
            assert!(!button.is_sensitive(), "{label} is enabled during the test");
            assert_eq!(button.tooltip_text().as_deref(), Some(LOCKED), "{label}");
        }
    });
}

#[test]
fn the_grade_buttons_show_in_the_effort() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        ride_to_effort(ui, &clock, &window);
        assert!(
            find_button(&window, "Grade −1%").is_some(),
            "the effort does not show the grade buttons"
        );
        assert!(find_button(&window, "Grade +1%").is_some());
    });
}

#[test]
fn stopping_during_the_countdown_says_there_is_no_result_and_stops_once() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        wait_for_stops(ui, &backend, 1);
        assert_eq!(saved_ftp(&folder), Some(200));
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

        start_twenty_test(ui, &window, &backend);
        ride_to_second_block(ui, &clock, &window);
        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        wait_for_stops(ui, &backend, 1);
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn stopping_in_the_effort_says_there_is_no_result_and_stops_once() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        ride_to_effort(ui, &clock, &window);
        ride_readings(ui, &clock, &backend, 200, 4);
        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        wait_for_stops(ui, &backend, 1);
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn stopping_after_most_of_the_effort_still_says_there_is_no_result() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        ride_to_effort(ui, &clock, &window);
        // Two hundred readings 5 s apart hold about 1000 s of the 1200 s effort, so a partial average would be a valid FTP.
        ride_readings(ui, &clock, &backend, 200, 200);
        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        wait_for_stops(ui, &backend, 1);
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn pausing_in_the_warm_up_is_allowed_and_shows_no_void_dialog() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        ride_to_second_block(ui, &clock, &window);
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
    });
}

#[test]
fn pausing_in_the_effort_voids_the_test_and_abort_leaves_without_a_score() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        ride_to_effort(ui, &clock, &window);
        ride_readings(ui, &clock, &backend, 200, 4);
        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_heading(ui, &window, VOID);
        wait_for_label(ui, &window, VOID_BODY);
        click(&find_button(&window, "Abort").expect("the Abort button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || twenty_ride_button(&window).is_some()),
            "Abort does not leave the test"
        );
        wait_for_stops(ui, &backend, 1);
        ui.pump_for(Duration::from_millis(250));
        assert!(
            !alert_headings(&window)
                .iter()
                .any(|heading| heading == SET_HEADING || heading == NO_RESULT),
            "aborting the test opened a score dialog"
        );
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn a_full_effort_after_a_restart_offers_95_percent_and_set_saves_it() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        ride_to_effort(ui, &clock, &window);
        // Four readings at 300 W, which a restart must not carry into the score of the new ride.
        ride_readings(ui, &clock, &backend, 300, 4);
        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_heading(ui, &window, VOID);
        wait_for_label(ui, &window, VOID_BODY);
        click(&find_button(&window, "Restart").expect("the Restart button"));
        wait_for_label(ui, &window, "Starting in 5");
        wait_for_stops(ui, &backend, 1);

        ride_to_effort(ui, &clock, &window);
        ride_full_effort(ui, &clock, &backend, 200);
        wait_for_label(ui, &window, "Workout complete");
        wait_for_heading(ui, &window, SET_HEADING);
        wait_for_label(ui, &window, SET_BODY);

        click(&find_button(&window, "Set FTP to 190 W").expect("the Set FTP button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_ftp(&folder) == Some(190)),
            "the FTP is not set to 190 W"
        );
        wait_for_stops(ui, &backend, 2);
    });
}

#[test]
fn keep_on_a_full_effort_leaves_the_ftp_alone() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        ride_to_effort(ui, &clock, &window);
        ride_full_effort(ui, &clock, &backend, 200);
        wait_for_heading(ui, &window, SET_HEADING);
        wait_for_label(ui, &window, SET_BODY);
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
fn a_trainer_drop_in_the_effort_voids_the_test_once() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        ride_to_effort(ui, &clock, &window);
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
            ui.wait_until(SHOWN_DEADLINE, || twenty_ride_button(&window).is_some()),
            "Abort does not leave the test"
        );
        assert_eq!(saved_ftp(&folder), Some(200));
    });
}

#[test]
fn back_in_the_effort_asks_first_and_stop_ride_leaves_without_a_score() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        ride_to_effort(ui, &clock, &window);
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
            ui.wait_until(SHOWN_DEADLINE, || twenty_ride_button(&window).is_some()),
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

#[test]
fn a_warm_up_without_power_does_not_end_the_test_as_a_shortfall() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        // The clock moves in steps shorter than a block, so the ride sees each second of the warm-up with no power in it.
        advance(ui, &clock, secs(5));
        for _ in 0..6 {
            advance(ui, &clock, secs(10));
        }
        ui.pump_for(Duration::from_millis(250));
        assert!(
            !shows(&window, SHORTFALL_NOTE),
            "a warm-up without power ended the test as a shortfall"
        );
        wait_for_label(ui, &window, "Block 1 of 5");
    });
}

#[test]
fn the_warm_up_targets_are_the_scaled_percentages_of_the_ftp() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_twenty_test(ui, &window, &backend);
        ride_to_second_block(ui, &clock, &window);
        wait_for_targets(ui, &backend, &[110, 150]);
    });
}
