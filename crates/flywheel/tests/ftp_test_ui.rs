// Drives the FTP tests under Broadway: the read-only FTP tests section of the library, the duplicate that saves an editable ramp test, the ramp test ride, the score dialog that offers a new FTP, the shortfall that ends a test, and leaving a test without a score. The test moves the clock itself, so a 35-minute test takes seconds, and the trainer it talks to is the fake one, whose commands, targets and readings are checked.

mod common;

use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use adw::prelude::*;
use common::app::{
    CountingKeeper, SHOWN_DEADLINE, save, saved_ftp, saved_workouts, settings_path, workout,
    workouts_path, write_valid_settings,
};
use common::ui::{Ui, run};
use common::widgets::{
    click, descendants, find_button, find_buttons_by_tooltip, find_label, press_escape,
};
use flywheel::{MainWindow, MainWindowInit, RideClock};
use flywheel_core::Workout;
use flywheel_trainer::fake::{Command, FakeBackend};
use flywheel_trainer::{Features, Reading};
use relm4::{ComponentController, Controller};
use tempfile::TempDir;

const TRAINER_A_ID: &str = "fake-trainer-1";
const TRAINER_A: &str = "Test Trainer A";
const RAMP: &str = "Ramp test";

const NO_TRAINER: &str = "Connect a trainer to ride this workout.";
const LOCKED: &str = "Not available during an FTP test";
const SHORTFALL_NOTE: &str = "Power stayed below the target, so the test ended.";
const STOP_QUESTION: &str = "Stop the ride?";
const KEEP_RIDING: &str = "Keep riding";
const STOP_RIDE: &str = "Stop ride";
const TRAINER_LOST: &str = "The trainer disconnected. Reconnect in Bluetooth Settings.";
const RECONNECTED: &str = "Trainer reconnected. Press Resume to continue.";
const NO_RESULT: &str = "No FTP result";
const NO_RESULT_BODY: &str = "The test needs at least one full minute of power above the warm-up.";
const SCORE_HEADING: &str = "Set your FTP to 150 W?";
const SCORE_BODY: &str =
    "Your best minute averaged 200 W, and 75% of that is 150 W. Your current FTP is 200 W.";
const FULL_HEADING: &str = "Set your FTP to 300 W?";
const FULL_BODY: &str =
    "Your best minute averaged 400 W, and 75% of that is 300 W. Your current FTP is 200 W.";

/// The warm-up of the ramp test, in seconds of ride time. The first step starts when it ends.
const WARM_UP_SECS: u64 = 300;

/// How far the clock moves between two readings of a test ride. The power log needs readings spanning 58 s inside a minute to score it, so readings this close together keep the best minute whole.
const READING_GAP: u64 = 29;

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

/// A settings folder with an FTP of 200 and no saved workouts.
fn folder_with_nothing() -> TempDir {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    folder
}

/// A settings folder with an FTP of 200 and `saved` in its workouts folder.
fn folder_with_workout(saved: &Workout) -> TempDir {
    let folder = folder_with_nothing();
    save(&workouts_path(&folder), saved);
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
fn connect_trainer(ui: &Ui, window: &adw::ApplicationWindow) {
    let button = status_button(window).expect("the header bar shows the trainer button");
    click(&button);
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

/// The rows titled `RAMP` that are shown, in tree order: the built-in test first, then any saved copies.
fn ramp_rows(window: &impl IsA<gtk::Widget>) -> Vec<adw::ActionRow> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .filter(|row| row.is_mapped() && row.title().as_str() == RAMP)
        .collect()
}

/// The titles of the rows in the FTP tests section, in tree order.
fn ftp_test_titles(window: &impl IsA<gtk::Widget>) -> Vec<String> {
    let Some(row) = ramp_rows(window).into_iter().next() else {
        return Vec::new();
    };
    let Some(list) = row
        .parent()
        .and_then(|parent| parent.downcast::<gtk::ListBox>().ok())
    else {
        return Vec::new();
    };
    descendants(&list)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .filter(|row| row.is_mapped())
        .map(|row| row.title().to_string())
        .collect()
}

/// The Ride button of the built-in ramp test, which is the first row titled `RAMP`, in the FTP tests section above the workouts.
fn ramp_ride_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    let row = ramp_rows(window).into_iter().next()?;
    find_button(&row, "Ride")
}

/// The Duplicate button of the built-in ramp test.
fn ramp_duplicate_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    let row = ramp_rows(window).into_iter().next()?;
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

/// A reading of `watts` from the trainer.
fn power(watts: i16) -> Reading {
    Reading {
        power_watts: Some(watts),
        ..Reading::default()
    }
}

/// Rides `seconds` at `watts`, with a reading each time the clock moves on, `READING_GAP` seconds at a time.
fn ride_at_power(ui: &Ui, clock: &ManualClock, backend: &FakeBackend, watts: i16, seconds: u64) {
    let mut left = seconds;
    while left > 0 {
        let by = left.min(READING_GAP);
        clock.advance(secs(by));
        backend
            .last_connected()
            .expect("the trainer is connected")
            .inject_reading(power(watts));
        ui.pump_for(Duration::from_millis(250));
        left -= by;
    }
}

/// The watts that the ramp test asks for in its step `index`, counted from 0 at the first step (55%): 110 W at an FTP of 200 W, rising 10 W a step to 400 W at 200%.
fn step_watts(index: u64) -> i16 {
    i16::try_from(110 + 10 * index.min(29)).expect("the watts fit")
}

/// Rides from ride time `from` to `to`, moving the clock `gap` seconds at a time. Each move brings a reading of the watts that the step at the new time asks for, so the rider holds every target.
fn ride_on_targets(
    ui: &Ui,
    clock: &ManualClock,
    backend: &FakeBackend,
    from: u64,
    to: u64,
    gap: u64,
) {
    let mut at = from;
    while at < to {
        let by = (to - at).min(gap);
        at += by;
        clock.advance(secs(by));
        let index = (at - WARM_UP_SECS) / 60;
        backend
            .last_connected()
            .expect("the trainer is connected")
            .inject_reading(power(step_watts(index)));
        ui.pump_for(Duration::from_millis(250));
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

/// Closes the dialogs that are still open, such as the trainer dialog that connecting a trainer leaves shown, and waits until they are gone. The rider closes them before pressing anything else.
fn close_open_dialogs(ui: &Ui, window: &impl IsA<gtk::Widget>) {
    for dialog in open_dialogs(window) {
        dialog.close();
    }
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || open_dialogs(window).is_empty()),
        "a dialog stays open"
    );
}

/// The title of the page that the window's navigation view shows.
fn visible_page_title(window: &impl IsA<gtk::Widget>) -> Option<String> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::NavigationView>().ok())
        .find(|view| view.is_mapped())
        .and_then(|view| view.visible_page())
        .map(|page| page.title().to_string())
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

/// Starts the ramp test from the library with the trainer connected, and waits for its countdown.
fn start_ramp_test(ui: &Ui, window: &adw::ApplicationWindow) {
    connect_trainer(ui, window);
    // The trainer dialog stays shown after connecting, so it is closed here. Otherwise a label that the test waits for could come from the dialog instead of the ride page.
    close_open_dialogs(ui, window);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || ramp_ride_button(window)
            .is_some_and(|button| button.is_sensitive())),
        "Ride is not enabled"
    );
    click(&ramp_ride_button(window).expect("the Ride button"));
    wait_for_label(ui, window, "Starting in 5");
}

/// Rides from the start of the countdown to the first step: the 300 s warm-up, in minute steps, which the test does not score. The first step is then being ridden at 110 W.
fn ride_to_first_step(
    ui: &Ui,
    clock: &ManualClock,
    window: &adw::ApplicationWindow,
    backend: &FakeBackend,
) {
    advance(ui, clock, secs(5));
    wait_for_targets(ui, backend, &[100]);
    for _ in 0..5 {
        advance(ui, clock, secs(60));
    }
    wait_for_label(ui, window, "Target 55% (110 W)");
    wait_for_targets(ui, backend, &[100, 110]);
}

/// Opens the first dialog over the window, which is the score or the no-result dialog.
fn dialog_over(window: &impl IsA<gtk::Widget>) -> adw::Dialog {
    open_dialogs(window)
        .into_iter()
        .next()
        .expect("a dialog is shown over the window")
}

#[test]
fn the_ftp_tests_section_lists_the_ramp_test_as_a_read_only_row() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        wait_for_label(ui, &window, "FTP tests");
        assert_eq!(
            ftp_test_titles(&window),
            [RAMP],
            "the FTP tests section lists more than the ramp test"
        );
        let row = ramp_rows(&window)
            .into_iter()
            .next()
            .expect("the ramp test row");
        assert!(!row.is_activatable(), "the ramp test row can be activated");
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
fn the_ramp_test_ride_button_says_why_it_is_off_until_a_trainer_connects() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_ride_button(&window).is_some()),
            "the ramp test has no Ride button"
        );
        let button = ramp_ride_button(&window).expect("the Ride button");
        assert!(!button.is_sensitive(), "Ride is enabled without a trainer");
        assert_eq!(button.tooltip_text().as_deref(), Some(NO_TRAINER));

        connect_trainer(ui, &window);
        close_open_dialogs(ui, &window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_ride_button(&window)
                .is_some_and(|button| button.is_sensitive())),
            "Ride stays disabled once a trainer connects"
        );
    });
}

#[test]
fn duplicating_the_ramp_test_saves_an_editable_copy_and_the_library_stays_visible() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_duplicate_button(&window).is_some()),
            "the ramp test has no Duplicate button"
        );
        click(&ramp_duplicate_button(&window).expect("the Duplicate button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_names(&folder) == [RAMP]),
            "Duplicate did not save a ramp test"
        );
        ui.pump_for(Duration::from_millis(250));

        assert_eq!(
            visible_page_title(&window).as_deref(),
            Some("Flywheel"),
            "Duplicate opened a page instead of keeping the library visible"
        );
        assert!(
            open_dialogs(&window).is_empty(),
            "Duplicate opened a dialog"
        );
        let saved = saved_workouts(&workouts_path(&folder));
        assert_eq!(saved.len(), 1, "Duplicate wrote more than the copy");
        assert_eq!(
            saved[0].blocks.len(),
            31,
            "the copy has the ramp test's blocks"
        );
        assert_eq!(saved[0].name, RAMP);
        let rows = ramp_rows(&window);
        assert_eq!(
            rows.len(),
            2,
            "the copy is not listed beside the built-in test"
        );
        assert!(rows[1].is_activatable(), "the copy is not editable");
    });
}

#[test]
fn a_second_duplicate_is_named_ramp_test_with_the_next_number() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        for expected in [
            vec![RAMP.to_owned()],
            vec![RAMP.to_owned(), format!("{RAMP} (2)")],
        ] {
            assert!(
                ui.wait_until(SHOWN_DEADLINE, || ramp_duplicate_button(&window).is_some()),
                "the ramp test has no Duplicate button"
            );
            click(&ramp_duplicate_button(&window).expect("the Duplicate button"));
            assert!(
                ui.wait_until(SHOWN_DEADLINE, || saved_names(&folder) == expected),
                "the saved names are not {expected:?}; they are {:?}",
                saved_names(&folder)
            );
        }
        assert_eq!(visible_page_title(&window).as_deref(), Some("Flywheel"));
    });
}

#[test]
fn a_duplicate_skips_a_saved_workout_that_already_has_the_name() {
    run(|ui| {
        let saved = workout(1, RAMP, &[(50, 60)]);
        let folder = folder_with_workout(&saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_duplicate_button(&window).is_some()),
            "the ramp test has no Duplicate button"
        );
        click(&ramp_duplicate_button(&window).expect("the Duplicate button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_names(&folder)
                == [RAMP.to_owned(), format!("{RAMP} (2)")]),
            "the copy is not named after the saved workout; the names are {:?}",
            saved_names(&folder)
        );
    });
}

#[test]
fn the_ramp_test_rides_its_warm_up_at_the_ftp_and_then_its_first_step() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 31");
        wait_for_label(ui, &window, "Target 50% (100 W)");
        wait_for_commands(ui, &backend, &[Command::Start]);
        wait_for_targets(ui, &backend, &[100]);

        for _ in 0..5 {
            advance(ui, &clock, secs(60));
        }
        wait_for_label(ui, &window, "Block 2 of 31");
        wait_for_label(ui, &window, "Target 55% (110 W)");
        wait_for_targets(ui, &backend, &[100, 110]);
        wait_for_commands(ui, &backend, &[Command::Start]);
    });
}

#[test]
fn skip_and_the_intensity_buttons_are_insensitive_with_the_reason_during_an_ftp_test() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 31");

        for label in ["Skip block", "Intensity −5%", "Intensity +5%"] {
            let button = find_button(&window, label).expect("the button is shown");
            assert!(!button.is_sensitive(), "{label} is enabled during the test");
            assert_eq!(button.tooltip_text().as_deref(), Some(LOCKED), "{label}");
        }
        assert_eq!(find_buttons_by_tooltip(&window, LOCKED).len(), 3);
    });
}

#[test]
fn pause_and_resume_work_during_an_ftp_test() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        advance(ui, &clock, secs(5));
        advance(ui, &clock, secs(10));
        wait_for_label(ui, &window, "Elapsed 0:10");

        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");
        advance(ui, &clock, secs(30));
        assert!(shows(&window, "Elapsed 0:10"), "the paused test moved on");
        wait_for_commands(ui, &backend, &[Command::Start, Command::Pause]);

        click(&find_button(&window, "Resume").expect("the Resume button"));
        wait_for_label(ui, &window, "Pause");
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
fn stop_scores_the_best_minute_and_keep_leaves_the_ftp_alone() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        ride_to_first_step(ui, &clock, &window, &backend);
        ride_at_power(ui, &clock, &backend, 200, 90);

        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, SCORE_HEADING);
        wait_for_label(ui, &window, SCORE_BODY);
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);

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
fn set_ftp_to_the_score_saves_it_and_stops_the_trainer_once() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        ride_to_first_step(ui, &clock, &window, &backend);
        ride_at_power(ui, &clock, &backend, 200, 90);

        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, SCORE_HEADING);
        click(&find_button(&window, "Set FTP to 150 W").expect("the Set FTP button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_ftp(&folder) == Some(150)),
            "the FTP is not set to 150 W"
        );
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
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

        start_ramp_test(ui, &window);
        ride_to_first_step(ui, &clock, &window, &backend);
        ride_at_power(ui, &clock, &backend, 200, 90);

        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, SCORE_HEADING);
        // Escape on a dialog closes it, which is what `close` does here.
        dialog_over(&window).close();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_dialogs(&window).is_empty()),
            "the score dialog stays open"
        );
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(saved_ftp(&folder), Some(200), "Escape changed the FTP");
    });
}

#[test]
fn stopping_before_a_full_minute_above_the_warm_up_says_there_is_no_result() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        ride_to_first_step(ui, &clock, &window, &backend);
        ride_at_power(ui, &clock, &backend, 200, 20);

        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        assert!(
            !shows(&window, SCORE_HEADING),
            "a score is offered without a full minute"
        );

        click(&find_button(&window, "Close").expect("the Close button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_dialogs(&window).is_empty()),
            "the no-result dialog stays open"
        );
        assert_eq!(saved_ftp(&folder), Some(200));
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

        start_ramp_test(ui, &window);
        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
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

        start_ramp_test(ui, &window);
        advance(ui, &clock, secs(5));
        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Block 1 of 31");

        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_label(ui, &window, NO_RESULT_BODY);
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
        assert_eq!(saved_ftp(&folder), Some(200));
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

        start_ramp_test(ui, &window);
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
        wait_for_label(ui, &window, "Block 1 of 31");
    });
}

#[test]
fn a_full_ramp_test_ends_on_its_last_step_and_offers_the_score() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        ride_to_first_step(ui, &clock, &window, &backend);
        // The rider holds every step's target, so no step is short. The last step, at 200% of FTP, is the best minute: 400 W, which scores 300 W.
        ride_on_targets(ui, &clock, &backend, WARM_UP_SECS, 2040, 60);
        ride_on_targets(ui, &clock, &backend, 2040, 2100, READING_GAP);

        wait_for_label(ui, &window, "Workout complete");
        wait_for_label(ui, &window, "Elapsed 35:00");
        wait_for_label(ui, &window, FULL_HEADING);
        wait_for_label(ui, &window, FULL_BODY);
        assert!(
            !shows(&window, SHORTFALL_NOTE),
            "a full test shows the shortfall note"
        );
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

#[test]
fn power_below_the_target_for_ten_seconds_ends_the_test_and_says_so() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        ride_to_first_step(ui, &clock, &window, &backend);

        // No power is sent, so the test counts 0 W. The step's first 5 s are grace, so the shortfall starts at 5 s and ends at 15 s.
        for _ in 0..9 {
            advance(ui, &clock, secs(1));
        }
        assert!(
            !shows(&window, "Workout complete"),
            "the test ended before 15 s of the step"
        );

        for _ in 0..6 {
            advance(ui, &clock, secs(1));
        }
        wait_for_label(ui, &window, "Workout complete");
        wait_for_label(ui, &window, SHORTFALL_NOTE);
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);

        click(&find_button(&window, "Close").expect("the Close button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_dialogs(&window).is_empty()),
            "the no-result dialog stays open"
        );
        click(&find_button(&window, "Back to library").expect("the complete page button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_ride_button(&window).is_some()),
            "Back to library does not return to the library"
        );
        advance(ui, &clock, secs(5));
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}

#[test]
fn a_pause_starts_the_shortfall_count_again_on_resume() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        ride_to_first_step(ui, &clock, &window, &backend);

        // The first five seconds of a step are grace, so the eight seconds before the pause count three seconds of shortfall, and the pause clears them. Paused time does not move the ride's clock, so after the resume the shortfall needs its full ten seconds again: eight seconds are not enough, and eleven are.
        for _ in 0..8 {
            advance(ui, &clock, secs(1));
        }
        click(&find_button(&window, "Pause").expect("the Pause button"));
        for _ in 0..10 {
            advance(ui, &clock, secs(1));
        }
        click(&find_button(&window, "Resume").expect("the Resume button"));
        for _ in 0..8 {
            advance(ui, &clock, secs(1));
        }
        assert!(
            !shows(&window, "Workout complete"),
            "the shortfall counted the time before the pause"
        );

        for _ in 0..3 {
            advance(ui, &clock, secs(1));
        }
        wait_for_label(ui, &window, "Workout complete");
        wait_for_label(ui, &window, SHORTFALL_NOTE);
        wait_for_label(ui, &window, NO_RESULT);
        wait_for_commands(
            ui,
            &backend,
            &[
                Command::Start,
                Command::Pause,
                Command::Start,
                Command::Stop,
            ],
        );

        click(&find_button(&window, "Close").expect("the Close button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_dialogs(&window).is_empty()),
            "the no-result dialog is still shown"
        );
    });
}

/// Presses the ride's back button, as the rider does.
fn press_back(window: &impl IsA<gtk::Widget>) {
    let back = find_buttons_by_tooltip(window, "Back")
        .into_iter()
        .next()
        .expect("the ride has a back button");
    click(&back);
}

/// The headings of every alert dialog in the window's tree, shown or not, so that a dialog that is stacked out of sight is still seen.
fn alert_headings(window: &impl IsA<gtk::Widget>) -> Vec<String> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::AlertDialog>().ok())
        .filter_map(|dialog| dialog.heading().map(|heading| heading.to_string()))
        .collect()
}

/// Waits until the trainer has been told to stop once, and checks that it is not told again.
fn wait_for_stop_once(ui: &Ui, backend: &FakeBackend) {
    wait_for_commands(ui, backend, &[Command::Start, Command::Stop]);
    ui.pump_for(Duration::from_millis(250));
    wait_for_commands(ui, backend, &[Command::Start, Command::Stop]);
}

#[test]
fn the_back_button_asks_first_and_stop_ride_leaves_an_ftp_test_without_a_score() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        ride_to_first_step(ui, &clock, &window, &backend);
        ride_at_power(ui, &clock, &backend, 200, 90);

        press_back(&window);
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, KEEP_RIDING).expect("the Keep riding button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_dialogs(&window).is_empty()),
            "the stop dialog stays open after Keep riding"
        );
        wait_for_commands(ui, &backend, &[Command::Start]);

        press_escape(&window, RAMP);
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, STOP_RIDE).expect("the Stop ride button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_ride_button(&window).is_some()),
            "the library does not show again"
        );
        wait_for_stop_once(ui, &backend);
        ui.pump_for(Duration::from_millis(250));
        assert!(
            alert_headings(&window)
                .iter()
                .all(|heading| heading == STOP_QUESTION),
            "leaving the test opened a score dialog"
        );
        assert_eq!(
            saved_ftp(&folder),
            Some(200),
            "leaving the test changed the FTP"
        );
    });
}

#[test]
fn closing_the_window_during_an_ftp_test_asks_first_and_stop_ride_stops_the_trainer_once() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        ride_to_first_step(ui, &clock, &window, &backend);
        ride_at_power(ui, &clock, &backend, 200, 90);

        close_open_dialogs(ui, &window);
        window.close();
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, STOP_RIDE).expect("the Stop ride button"));
        wait_for_stop_once(ui, &backend);
        ui.pump_for(Duration::from_millis(250));
        assert!(
            !alert_headings(&window)
                .iter()
                .any(|heading| heading.starts_with("Set your FTP") || heading == NO_RESULT),
            "closing the window during the test opened a score dialog"
        );
        assert_eq!(
            saved_ftp(&folder),
            Some(200),
            "closing the window changed the FTP"
        );
    });
}

#[test]
fn a_drop_during_an_ftp_test_is_a_pause_and_the_new_trainers_power_scores() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window);
        ride_to_first_step(ui, &clock, &window, &backend);
        // Power before the drop is high, so a minute that ran across the drop would score above the 200 W the new trainer holds.
        ride_at_power(ui, &clock, &backend, 300, 29);

        backend.set_system_connected(TRAINER_A_ID, false);
        wait_for_label(ui, &window, TRAINER_LOST);
        backend.set_system_connected(TRAINER_A_ID, true);
        wait_for_label(ui, &window, RECONNECTED);
        click(&find_button(&window, "Resume").expect("the Resume button"));
        wait_for_label(ui, &window, "Pause");

        ride_at_power(ui, &clock, &backend, 200, 90);
        click(&find_button(&window, "Stop").expect("the Stop button"));
        wait_for_label(ui, &window, SCORE_HEADING);
        wait_for_label(ui, &window, SCORE_BODY);
        wait_for_commands(ui, &backend, &[Command::Start, Command::Stop]);
    });
}
