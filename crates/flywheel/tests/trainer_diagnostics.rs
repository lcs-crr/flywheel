// Drives the trainer's lifecycle and commands under Broadway, against the fake trainer, and checks the diagnostics they write: a line for each connection attempt, drop, reconnect, command sent and command refused, no line for the power readings, and no Bluetooth address, device name or address-shaped text anywhere in the output. One test runs every scenario in order, because the logger is global to this test binary and the scenarios share its output.

mod common;

use std::fs;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use adw::prelude::*;
use common::app::{CountingKeeper, SHOWN_DEADLINE, save, settings_path, workout, workouts_path};
use common::ui::{Ui, run};
use common::widgets::{click, descendants, find_action_row, find_button, find_label};
use flywheel::{MainWindow, MainWindowInit, RideClock};
use flywheel_trainer::fake::FakeBackend;
use flywheel_trainer::{Feature, Features, Reading};
use relm4::{ComponentController, Controller};
use tempfile::TempDir;

/// The trainer that the scenarios connect. Its ID is shaped like a Bluetooth address, from the IANA documentation range, and its name is distinctive, so the output must contain neither.
const TRAINER_ID: &str = "00:00:5E:00:53:01";
const TRAINER_NAME: &str = "Zephyr Trainer 9000";

/// The workout that the scenarios ride: one block at 50 percent for a minute, which is 100 watts at the FTP of 200.
const WORKOUT: &str = "Steady ride";

/// How many power readings the readings scenario injects. None of them may reach the diagnostics.
const READINGS: usize = 200;

/// The header of the ride page's resume message after a reconnect that worked.
const RECONNECTED: &str = "Trainer reconnected. Press Resume to continue.";

/// The output that the logger writes to in this test binary. Clones share the bytes, so the test keeps one and gives the other to the logger.
#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Capture {
    /// How many bytes the output holds now.
    fn written(&self) -> usize {
        self.bytes().len()
    }

    /// The text that the output received after its first `mark` bytes.
    fn since(&self, mark: usize) -> String {
        String::from_utf8_lossy(&self.bytes()[mark..]).into_owned()
    }

    /// All of the text that the output has received.
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes()).into_owned()
    }

    fn bytes(&self) -> MutexGuard<'_, Vec<u8>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.bytes().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A ride clock that the test moves by hand.
#[derive(Default)]
struct ManualClock(Mutex<Duration>);

impl ManualClock {
    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) += by;
    }
}

impl RideClock for ManualClock {
    fn now(&self) -> Duration {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn secs(count: u64) -> Duration {
    Duration::from_secs(count)
}

/// The line that the logger writes for `message`, which is the message with the `flywheel: ` prefix and a newline.
fn line(message: &str) -> String {
    format!("flywheel: {message}\n")
}

/// The lines that the logger writes for `messages`, in order.
fn lines(messages: &[&str]) -> String {
    messages.iter().map(|message| line(message)).collect()
}

/// Waits until the output has received exactly `expected` since its first `mark` bytes, then lets the UI run a little longer and checks that nothing more arrived. The text is compared as a whole, so a missing line, an extra line or a duplicate fails the scenario.
fn expect_output(ui: &Ui, output: &Capture, mark: usize, expected: &str) {
    let matched = ui.wait_until(SHOWN_DEADLINE, || output.since(mark) == expected);
    assert!(
        matched,
        "the output received {:?}, not {expected:?}",
        output.since(mark)
    );
    ui.pump_for(Duration::from_millis(250));
    assert_eq!(
        output.since(mark),
        expected,
        "the output changed after the expected lines"
    );
}

/// Whether `text` holds six pairs of hex digits joined by one `:` or one `-`, which is how a Bluetooth address is written. It is written by hand, so the test needs no regex crate.
fn holds_address(text: &str) -> bool {
    text.as_bytes().windows(17).any(|window| {
        let separator = window[2];
        (separator == b':' || separator == b'-')
            && (0..6).all(|pair| {
                window[3 * pair].is_ascii_hexdigit() && window[3 * pair + 1].is_ascii_hexdigit()
            })
            && (0..5).all(|gap| window[3 * gap + 2] == separator)
    })
}

/// The address check must flag an address and let a command through, or a clean output would pass for the wrong reason.
fn check_the_address_check() {
    assert!(
        holds_address(&format!("x {TRAINER_ID} y")),
        "the address check misses a colon-separated address"
    );
    assert!(
        holds_address("x 00-00-5E-00-53-01 y"),
        "the address check misses a dash-separated address"
    );
    assert!(
        !holds_address("sending SetTargetWatts(210) to the trainer"),
        "the address check flags a command"
    );
}

/// Writes `text` as the settings file of `folder`, creating its folder first.
fn write_settings(folder: &TempDir, text: &str) {
    let path = settings_path(folder);
    fs::create_dir_all(path.parent().expect("a settings file has a folder"))
        .expect("the settings folder can be created");
    fs::write(&path, text).expect("the settings file can be written");
}

/// A folder with an FTP of 200, the one-block workout, and the test trainer remembered when `remembered` is set, so that the app connects to it at launch.
fn settings_folder(remembered: bool) -> TempDir {
    let folder = TempDir::new().expect("a temporary folder");
    let settings = if remembered {
        format!(
            r#"{{"version": 1, "ftp": 200, "trainer": {{"id": "{TRAINER_ID}", "name": "{TRAINER_NAME}"}}}}"#
        )
    } else {
        r#"{"version": 1, "ftp": 200}"#.to_owned()
    };
    write_settings(&folder, &settings);
    save(&workouts_path(&folder), &workout(1, WORKOUT, &[(50, 60)]));
    folder
}

/// A backend with the test trainer, which can ride.
fn backend() -> Arc<FakeBackend> {
    let backend = Arc::new(FakeBackend::new());
    backend.add_trainer(
        TRAINER_ID,
        TRAINER_NAME,
        Features {
            cadence: true,
            power_measurement: true,
            power_target_setting: true,
            ..Features::default()
        },
    );
    backend
}

/// Launches the main window on the folder's settings and workouts, with `backend` as the trainers and `clock` as the ride's clock. The controller keeps the window and its model alive.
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

/// Whether the trainer button shows exactly `tooltip`.
fn shows_tooltip(window: &impl IsA<gtk::Widget>, tooltip: &str) -> bool {
    status_button(window).is_some_and(|button| button.tooltip_text().as_deref() == Some(tooltip))
}

/// The row of the test trainer in the open trainer dialog.
fn trainer_row(window: &impl IsA<gtk::Widget>) -> Option<adw::ActionRow> {
    let dialog = descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::Dialog>().ok())
        .find(|dialog| dialog.is_mapped() && dialog.title().as_str() == "Trainer")?;
    descendants(&dialog)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .find(|row| row.is_mapped() && row.title().as_str() == TRAINER_NAME)
}

/// Opens the trainer dialog, scans, and picks the test trainer from it, as the rider does. The caller waits for the connection.
fn pick_from_dialog(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend) {
    click(&status_button(window).expect("the header bar shows the trainer button"));
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || backend.active_scans() == 1),
        "the dialog does not start a scan"
    );
    backend.show(TRAINER_ID);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || trainer_row(window).is_some()),
        "the trainer dialog does not list the trainer"
    );
    adw::prelude::ActionRowExt::activate(&trainer_row(window).expect("the trainer's row"));
}

/// Closes the dialogs that are open over the window, so that a label or button the test waits for cannot come from a dialog.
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

/// The Ride button of the library row of the workout.
fn library_ride_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    let row = find_action_row(window, WORKOUT)?;
    find_button(&row, "Ride")
}

/// Presses the Ride button once the trainer allows it, and waits for the countdown to show.
fn start_ride(ui: &Ui, window: &adw::ApplicationWindow) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || library_ride_button(window)
            .is_some_and(|button| button.is_sensitive())),
        "Ride is not enabled"
    );
    click(&library_ride_button(window).expect("the Ride button"));
    wait_for_label(ui, window, "Starting in 5");
}

fn wait_for_label(ui: &Ui, window: &impl IsA<gtk::Widget>, text: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_label(window, text).is_some()),
        "{text:?} is not shown"
    );
}

/// Moves the clock on by `by`, then lets the ride's timer see it.
fn advance(ui: &Ui, clock: &ManualClock, by: Duration) {
    clock.advance(by);
    ui.pump_for(Duration::from_millis(250));
}

/// Stops the window's component, as closing the window does, and checks that the ride's Stop is written inside the scenario. Left to the harness, the Stop would be written during the next scenario, when the harness closes the windows.
fn end_ride(ui: &Ui, output: &Capture, controller: Controller<MainWindow>) {
    let mark = output.written();
    drop(controller);
    expect_output(ui, output, mark, &lines(&["sending Stop to the trainer"]));
}

/// A trainer picked from the trainer dialog, which connects and is not remembered beforehand. Then 200 power readings reach the trainer, which must write nothing, and a ride starts, whose Start and first target are written as they are sent.
fn connect_readings_and_commands_scenario(ui: &Ui, output: &Capture) {
    let folder = settings_folder(false);
    let backend = backend();
    let clock = Arc::new(ManualClock::default());

    let mark = output.written();
    let controller = launch(ui, &folder, &backend, &clock);
    let window = controller.widget();
    pick_from_dialog(ui, window, &backend);
    expect_output(
        ui,
        output,
        mark,
        &lines(&["connecting to the trainer", "the trainer connected"]),
    );
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || shows_tooltip(
            window,
            "Trainer: connected"
        )),
        "the trainer button does not show the connection"
    );

    let fake = backend.last_connected().expect("the pick made a link");
    let mark = output.written();
    for index in 0..READINGS {
        fake.inject_reading(Reading {
            power_watts: Some(200 + (index % 100) as i16),
            cadence_rpm: Some(90.0),
            ..Reading::default()
        });
    }
    // The last reading is shown, so the readings have been through the status before the output is checked.
    wait_for_label(ui, window, "299 W");
    ui.pump_for(Duration::from_millis(300));
    assert_eq!(
        output.since(mark),
        "",
        "the power readings wrote diagnostics"
    );

    close_open_dialogs(ui, window);
    let mark = output.written();
    start_ride(ui, window);
    expect_output(ui, output, mark, &lines(&["sending Start to the trainer"]));

    let mark = output.written();
    advance(ui, &clock, secs(5));
    wait_for_label(ui, window, "Block 1 of 1");
    expect_output(
        ui,
        output,
        mark,
        &lines(&["sending SetTargetWatts(100) to the trainer"]),
    );
    end_ride(ui, output, controller);
}

/// A remembered trainer that is out of range at launch: the connection fails, and the app does not retry it on its own.
fn failed_connection_at_launch_scenario(ui: &Ui, output: &Capture) {
    let folder = settings_folder(true);
    let backend = backend();
    backend.fail_next_connects(1);
    let clock = Arc::new(ManualClock::default());

    let mark = output.written();
    let controller = launch(ui, &folder, &backend, &clock);
    let window = controller.widget();
    expect_output(
        ui,
        output,
        mark,
        &lines(&[
            "connecting to the trainer",
            "could not connect to the trainer: the connection to the trainer failed",
        ]),
    );
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || shows_tooltip(
            window,
            "Trainer: disconnected"
        )),
        "a failed connection does not leave the trainer disconnected"
    );
}

/// A remembered trainer that connects at launch and carries a ride. The trainer then drops the link, the first reconnect fails and the second works. The drop writes the Pause that the ride sends the lost trainer, which it refuses, and the Resume that starts the ride on the new link is written as it is sent.
fn drop_and_reconnect_scenario(ui: &Ui, output: &Capture) {
    let folder = settings_folder(true);
    let backend = backend();
    let clock = Arc::new(ManualClock::default());

    let mark = output.written();
    let controller = launch(ui, &folder, &backend, &clock);
    let window = controller.widget();
    expect_output(
        ui,
        output,
        mark,
        &lines(&["connecting to the trainer", "the trainer connected"]),
    );

    let mark = output.written();
    start_ride(ui, window);
    expect_output(ui, output, mark, &lines(&["sending Start to the trainer"]));

    let mark = output.written();
    advance(ui, &clock, secs(5));
    wait_for_label(ui, window, "Block 1 of 1");
    expect_output(
        ui,
        output,
        mark,
        &lines(&["sending SetTargetWatts(100) to the trainer"]),
    );

    let mark = output.written();
    backend.fail_next_connects(1);
    backend
        .last_connected()
        .expect("the trainer is connected")
        .drop_connection();
    expect_output(
        ui,
        output,
        mark,
        &lines(&[
            "the trainer dropped the connection",
            "sending Pause to the trainer",
            "the trainer did not take Pause: no trainer is connected",
        ]),
    );

    let mark = output.written();
    advance(ui, &clock, secs(1));
    expect_output(
        ui,
        output,
        mark,
        &lines(&[
            "reconnecting to the trainer",
            "could not reconnect to the trainer: the connection to the trainer failed",
        ]),
    );

    let mark = output.written();
    advance(ui, &clock, secs(2));
    expect_output(
        ui,
        output,
        mark,
        &lines(&["reconnecting to the trainer", "the trainer reconnected"]),
    );

    wait_for_label(ui, window, RECONNECTED);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_button(window, "Resume")
            .is_some_and(|button| button.is_sensitive())),
        "Resume is not enabled after the reconnect"
    );
    let mark = output.written();
    click(&find_button(window, "Resume").expect("the Resume button"));
    expect_output(
        ui,
        output,
        mark,
        &lines(&[
            "sending Resume to the trainer",
            "sending SetTargetWatts(100) to the trainer",
        ]),
    );
    end_ride(ui, output, controller);
}

/// A remembered trainer that loses target power control after it connects, so the block's target is refused, and the refusal is written while the ride goes on.
fn refused_command_scenario(ui: &Ui, output: &Capture) {
    let folder = settings_folder(true);
    let backend = backend();
    let clock = Arc::new(ManualClock::default());

    let mark = output.written();
    let controller = launch(ui, &folder, &backend, &clock);
    let window = controller.widget();
    expect_output(
        ui,
        output,
        mark,
        &lines(&["connecting to the trainer", "the trainer connected"]),
    );
    backend
        .last_connected()
        .expect("the trainer is connected")
        .without_feature(Feature::PowerTargetSetting);

    let mark = output.written();
    start_ride(ui, window);
    expect_output(ui, output, mark, &lines(&["sending Start to the trainer"]));

    let mark = output.written();
    advance(ui, &clock, secs(5));
    wait_for_label(ui, window, "Block 1 of 1");
    expect_output(
        ui,
        output,
        mark,
        &lines(&[
            "sending SetTargetWatts(100) to the trainer",
            "the trainer did not take SetTargetWatts(100): the trainer does not support target power control",
        ]),
    );
    end_ride(ui, output, controller);
}

#[test]
fn the_trainer_diagnostics_cover_its_lifecycle_and_commands_without_readings_or_addresses() {
    check_the_address_check();
    let output = Capture::default();
    flywheel::diagnostics::install(output.clone())
        .expect("no logger is set yet in this test binary");

    let captured = output.clone();
    run(move |ui| connect_readings_and_commands_scenario(ui, &captured));
    let captured = output.clone();
    run(move |ui| failed_connection_at_launch_scenario(ui, &captured));
    let captured = output.clone();
    run(move |ui| drop_and_reconnect_scenario(ui, &captured));
    let captured = output.clone();
    run(move |ui| refused_command_scenario(ui, &captured));

    // The messages are not repeated here, so a failure does not print the address that it found.
    let text = output.text();
    assert!(
        !text.contains(TRAINER_ID),
        "the diagnostics contain the trainer's ID"
    );
    assert!(
        !text.contains(TRAINER_NAME),
        "the diagnostics contain the trainer's name"
    );
    assert!(
        !holds_address(&text),
        "the diagnostics contain an address-shaped text"
    );
}
