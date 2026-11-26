// Checks the ride page's profile graph under Broadway: it is shown on an ordinary ride and on an FTP test, it sits between the readings and the buttons, its now marker follows the ride clock and holds through a pause, its stretch and axis follow the workout, it reads out the workout, and it is hidden once the ride is over or stopped. The test moves the clock itself, so a ride of half an hour takes well under a second.

mod common;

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
};
use flywheel::{MainWindow, MainWindowInit, RideClock};
use flywheel_core::{
    Ftp, RAMP_END_PERCENT, RAMP_START_PERCENT, RAMP_STEP_PERCENT, RAMP_STEP_SECS,
    RAMP_WARM_UP_PERCENT, RAMP_WARM_UP_SECS, Workout, summary,
};
use flywheel_trainer::Features;
use flywheel_trainer::fake::FakeBackend;
use relm4::{ComponentController, Controller};
use tempfile::TempDir;

const TRAINER_A_ID: &str = "fake-trainer-1";
const TRAINER_A: &str = "Test Trainer A";
const WORKOUT: &str = "Steady ride";
const RAMP: &str = "Ramp test";
const GRAPH: &str = "ride-profile";
const STOP_QUESTION: &str = "Stop the ride?";
const STOP_RIDE: &str = "Stop ride";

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

/// The Ride button of the library row called `title`.
fn library_ride_button(window: &impl IsA<gtk::Widget>, title: &str) -> Option<gtk::Button> {
    let row = find_action_row(window, title)?;
    find_button(&row, "Ride")
}

/// The Ride button of the built-in ramp test, which is the first row titled `RAMP`, in the FTP tests section above the workouts.
fn ramp_rows(window: &impl IsA<gtk::Widget>) -> Vec<adw::ActionRow> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .filter(|row| row.is_mapped() && row.title().as_str() == RAMP)
        .collect()
}

fn ramp_ride_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    let row = ramp_rows(window).into_iter().next()?;
    find_button(&row, "Ride")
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

/// Moves the clock on by `by`, then lets the ride's timer see it.
fn advance(ui: &Ui, clock: &ManualClock, by: Duration) {
    clock.advance(by);
    ui.pump_for(Duration::from_millis(250));
}

/// Closes the dialogs that are still open, such as the trainer dialog that connecting a trainer leaves shown, and waits until they are gone.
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

/// Starts the built-in ramp test from the library, with the trainer connected.
fn start_ramp_test(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend) {
    connect_trainer(ui, window, backend);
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

/// Presses the Back button of the ride page, which asks before it stops the ride.
fn press_back(window: &impl IsA<gtk::Widget>) {
    let back = find_buttons_by_tooltip(window, "Back")
        .into_iter()
        .next()
        .expect("the ride has a back button");
    click(&back);
}

/// The ride profile graph on the page, whether it is shown or hidden.
fn graph(window: &impl IsA<gtk::Widget>) -> Option<gtk::Widget> {
    descendants(window)
        .into_iter()
        .find(|widget| widget.widget_name().as_str() == GRAPH)
}

/// The ride profile graph, but only while the rider can see it.
fn shown_graph(window: &impl IsA<gtk::Widget>) -> Option<gtk::Widget> {
    graph(window).filter(|widget| widget.is_mapped())
}

/// The ride time the graph's now marker is at, in seconds, or None while no graph is shown.
fn now_secs(window: &impl IsA<gtk::Widget>) -> Option<f64> {
    shown_graph(window).map(|graph| graph.property::<f64>("now-secs"))
}

/// The stretch of the profile the graph shows, as (start, end) in seconds, or None while no graph is shown.
fn view(window: &impl IsA<gtk::Widget>) -> Option<(u64, u64)> {
    shown_graph(window).map(|graph| {
        (
            graph.property::<u64>("view-start"),
            graph.property::<u64>("view-end"),
        )
    })
}

/// The segments the graph draws, as its `segments` property reads them, or None while no graph is shown.
fn segments(window: &impl IsA<gtk::Widget>) -> Option<String> {
    shown_graph(window).map(|graph| graph.property::<String>("segments"))
}

/// Waits until the graph draws the segments `expected`.
fn wait_for_segments(ui: &Ui, window: &impl IsA<gtk::Widget>, expected: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || segments(window).as_deref()
            == Some(expected)),
        "the graph draws {:?}, not {expected:?}",
        segments(window)
    );
}

/// Presses the Intensity button with the given label, such as "Intensity +5%".
fn press_intensity(window: &impl IsA<gtk::Widget>, label: &str) {
    let button = find_button(window, label).expect("the intensity button is on the ride page");
    click(&button);
}

/// The segments of the built-in ramp test as written: its warm-up, then one block of a minute for each step from the first percent to the last.
fn ramp_test_segments() -> String {
    let mut parts = vec![format!("0-{RAMP_WARM_UP_SECS} {RAMP_WARM_UP_PERCENT}%")];
    let mut start = RAMP_WARM_UP_SECS;
    for percent in (RAMP_START_PERCENT..=RAMP_END_PERCENT).step_by(RAMP_STEP_PERCENT as usize) {
        let end = start + RAMP_STEP_SECS;
        parts.push(format!("{start}-{end} {percent}%"));
        start = end;
    }
    parts.join(";")
}

/// The top of the vertical axis in percent of FTP, or None while no graph is shown.
fn axis_percent(window: &impl IsA<gtk::Widget>) -> Option<u32> {
    shown_graph(window).map(|graph| graph.property::<u32>("axis-percent"))
}

/// The place among the children of `container` of the child that is `widget` or holds it, counted from the first child, or None when `widget` is not in `container`.
fn child_position(
    container: &impl IsA<gtk::Widget>,
    widget: &impl IsA<gtk::Widget>,
) -> Option<usize> {
    let mut child = container.as_ref().first_child();
    let mut position = 0;
    while let Some(current) = child {
        if current == *widget.as_ref() || widget.as_ref().is_ancestor(&current) {
            return Some(position);
        }
        position += 1;
        child = current.next_sibling();
    }
    None
}

/// Waits until the graph shows the ride at `now` seconds into its workout.
fn wait_for_now(ui: &Ui, window: &impl IsA<gtk::Widget>, now: f64) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || now_secs(window) == Some(now)),
        "the graph does not show the ride at {now} s; it shows {:?}",
        now_secs(window)
    );
}

#[test]
fn the_ride_graph_is_shown_from_the_countdown_of_an_ordinary_ride() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        wait_for_now(ui, &window, 0.0);
    });
}

#[test]
fn the_ride_graph_sits_below_the_readings_and_above_the_pause_button() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(15));
        wait_for_label(ui, &window, "Target 50% (100 W)");
        let graph = shown_graph(&window).expect("the ride graph is shown");
        let readings = find_label(&window, "Target 50% (100 W)").expect("the target reading");
        let pause = find_button(&window, "Pause").expect("the Pause button");
        let page = graph.parent().expect("the graph sits in the ride page");
        let readings_at =
            child_position(&page, &readings).expect("the readings are in the ride page");
        let graph_at = child_position(&page, &graph).expect("the graph is in the ride page");
        let controls_at =
            child_position(&page, &pause).expect("the Pause button is in the ride page");
        assert!(
            readings_at < graph_at,
            "the graph is child {graph_at} of the page, not below the readings in child {readings_at}"
        );
        assert!(
            graph_at < controls_at,
            "the graph is child {graph_at} of the page, not above the controls in child {controls_at}"
        );
    });
}

#[test]
fn the_ride_page_keeps_its_readings_and_buttons_beside_the_graph() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(15));
        wait_for_label(ui, &window, "Elapsed 0:10");
        wait_for_label(ui, &window, "Target 50% (100 W)");
        assert!(
            shown_graph(&window).is_some(),
            "the ride graph is not shown beside the readings"
        );
        assert!(
            find_button(&window, "Pause").is_some(),
            "the Pause button is gone"
        );
        assert!(
            find_button(&window, "Stop").is_some(),
            "the Stop button is gone"
        );
    });
}

#[test]
fn the_now_marker_is_zero_during_the_countdown_and_then_follows_the_riding_time() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        wait_for_now(ui, &window, 0.0);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Target 50% (100 W)");
        wait_for_now(ui, &window, 0.0);
        advance(ui, &clock, secs(10));
        wait_for_label(ui, &window, "Elapsed 0:10");
        wait_for_now(ui, &window, 10.0);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 15.0);
    });
}

#[test]
fn the_now_marker_holds_through_a_pause_and_resumes_from_the_same_place() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(15));
        wait_for_now(ui, &window, 10.0);

        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");
        advance(ui, &clock, secs(30));
        assert_eq!(
            now_secs(&window),
            Some(10.0),
            "the now marker moved while the ride was paused"
        );

        click(&find_button(&window, "Resume").expect("the Resume button"));
        wait_for_label(ui, &window, "Pause");
        wait_for_now(ui, &window, 10.0);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 15.0);
    });
}

#[test]
fn a_thirty_minute_workout_shows_its_start_then_follows_now_then_its_end() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "the first ten minutes are not shown at the start"
        );

        // Each row is the ride time reached after another 100 seconds, then the stretch the graph should show there.
        let checkpoints: [(f64, u64, u64); 17] = [
            (100.0, 0, 600),
            (200.0, 50, 650),
            (300.0, 150, 750),
            (400.0, 250, 850),
            (500.0, 350, 950),
            (600.0, 450, 1050),
            (700.0, 550, 1150),
            (800.0, 650, 1250),
            (900.0, 750, 1350),
            (1000.0, 850, 1450),
            (1100.0, 950, 1550),
            (1200.0, 1050, 1650),
            (1300.0, 1150, 1750),
            (1400.0, 1200, 1800),
            (1500.0, 1200, 1800),
            (1600.0, 1200, 1800),
            (1700.0, 1200, 1800),
        ];
        for (now, start, end) in checkpoints {
            advance(ui, &clock, secs(100));
            wait_for_now(ui, &window, now);
            assert_eq!(
                view(&window),
                Some((start, end)),
                "the stretch at {now} s of the ride is wrong"
            );
        }
    });
}

#[test]
fn the_vertical_axis_is_the_whole_workouts_peak_and_does_not_change_as_the_ride_progresses() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis at the start is not the 120% block rounded up to 125%"
        );

        advance(ui, &clock, secs(700));
        wait_for_label(ui, &window, "Target 120% (240 W)");
        wait_for_now(ui, &window, 700.0);
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis changed while the ride was in the 120% block"
        );

        advance(ui, &clock, secs(800));
        wait_for_now(ui, &window, 1500.0);
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis changed in the last block"
        );
    });
}

#[test]
fn a_workout_of_ten_minutes_is_shown_whole_from_start_to_finish() {
    run(|ui| {
        let folder = folder_with(&[(50, 300), (100, 300)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "the workout is not shown whole"
        );

        for now in [100.0, 200.0, 300.0, 400.0, 500.0] {
            advance(ui, &clock, secs(100));
            wait_for_now(ui, &window, now);
            assert_eq!(
                view(&window),
                Some((0, 600)),
                "the workout is not shown whole at {now} s"
            );
        }
    });
}

#[test]
fn a_workout_shorter_than_ten_minutes_is_shown_whole_from_start_to_finish() {
    run(|ui| {
        let folder = folder_with(&[(50, 120), (100, 120)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        assert_eq!(
            view(&window),
            Some((0, 240)),
            "the workout is not shown whole"
        );

        for now in [100.0, 200.0] {
            advance(ui, &clock, secs(100));
            wait_for_now(ui, &window, now);
            assert_eq!(
                view(&window),
                Some((0, 240)),
                "the workout is not shown whole at {now} s"
            );
        }
    });
}

#[test]
fn the_graph_reads_out_the_workout_as_the_summary_for_the_ftp_in_settings() {
    run(|ui| {
        let saved = workout(1, WORKOUT, &[(50, 60), (100, 60)]);
        let folder = folder_with_workout(&saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        wait_for_now(ui, &window, 0.0);
        let read_out = shown_graph(&window)
            .expect("the ride graph is shown")
            .property::<String>("summary");
        let ftp = Ftp::new(200).expect("a valid FTP");
        assert_eq!(
            read_out,
            summary(&saved, Some(ftp)),
            "the graph does not read out the workout with the FTP's watts"
        );
    });
}

#[test]
fn the_graph_is_hidden_on_the_complete_page() {
    run(|ui| {
        let folder = folder_with(&[(50, 60), (100, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Target 50% (100 W)");
        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Block 2 of 2");
        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Workout complete");
        assert!(
            shown_graph(&window).is_none(),
            "the ride graph is shown on the complete page"
        );
    });
}

#[test]
fn the_ride_graph_is_shown_during_an_ftp_test() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window, &backend);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 31");
        wait_for_now(ui, &window, 0.0);
        advance(ui, &clock, secs(60));
        wait_for_now(ui, &window, 60.0);
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "the FTP test is not shown from its start"
        );
    });
}

#[test]
fn the_ride_graph_is_hidden_once_an_ftp_test_is_stopped_from_the_back_button() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window, &backend);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 31");
        wait_for_now(ui, &window, 0.0);

        press_back(&window);
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, STOP_RIDE).expect("the Stop ride button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_ride_button(&window).is_some()),
            "the library does not show again"
        );
        assert!(
            shown_graph(&window).is_none(),
            "the ride graph is still shown after the FTP test is stopped"
        );
    });
}

#[test]
fn an_intensity_change_splits_the_profile_at_the_ride_place_and_keeps_the_parts_already_ridden() {
    run(|ui| {
        let folder = folder_with(&[(100, 1200), (100, 1200)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        wait_for_segments(ui, &window, "0-1200 100%;1200-2400 100%");
        assert_eq!(
            axis_percent(&window),
            Some(100),
            "the axis at 100% is not 100%"
        );

        advance(ui, &clock, secs(1200));
        wait_for_now(ui, &window, 1200.0);
        press_intensity(&window, "Intensity +5%");
        wait_for_label(ui, &window, "Intensity 105%");
        wait_for_segments(ui, &window, "0-1200 100%;1200-2400 105%");

        press_intensity(&window, "Intensity +5%");
        wait_for_label(ui, &window, "Intensity 110%");
        wait_for_segments(ui, &window, "0-1200 100%;1200-2400 110%");
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis does not fit the 110% part ahead"
        );

        advance(ui, &clock, secs(300));
        wait_for_now(ui, &window, 1500.0);
        press_intensity(&window, "Intensity −5%");
        wait_for_label(ui, &window, "Intensity 105%");
        wait_for_segments(ui, &window, "0-1200 100%;1200-1500 110%;1500-2400 105%");
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis dropped although the 110% part already ridden is still drawn"
        );

        advance(ui, &clock, secs(100));
        wait_for_now(ui, &window, 1600.0);
        assert_eq!(
            segments(&window).as_deref(),
            Some("0-1200 100%;1200-1500 110%;1500-2400 105%"),
            "the clock moved on without a press and the drawn parts changed"
        );
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis changed when the clock moved on"
        );
    });
}

#[test]
fn an_ftp_test_draws_its_plan_as_written_and_its_intensity_buttons_are_disabled() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window, &backend);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 31");
        wait_for_now(ui, &window, 0.0);
        wait_for_segments(ui, &window, &ramp_test_segments());
        for label in ["Intensity −5%", "Intensity +5%"] {
            let button =
                find_button(&window, label).expect("the intensity button is on the ride page");
            assert!(
                !button.is_sensitive(),
                "{label:?} is enabled during an FTP test"
            );
        }
    });
}
