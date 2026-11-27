// Runs the diagnostics of the app under Broadway: the records of Flywheel's own crates at Info and above reach the output as `flywheel: <message>`, the other records are dropped, and each of the six messages that the app logs reaches the output with its original text. One test runs every scenario in order, because the logger is global to this test binary and the scenarios share its output.

mod common;

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use adw::prelude::*;
use common::app::{
    CountingKeeper, SHOWN_DEADLINE, save, settings_path, workout, workouts_path,
    write_valid_settings,
};
use common::ui::{Ui, run};
use common::widgets::{click, descendants, find_action_row, find_button, find_label};
use flywheel::{MainInput, MainWindow, MainWindowInit, RideClock};
use flywheel_core::{Format, Ftp, LoadOutcome, Settings, SettingsStore};
use flywheel_trainer::fake::FakeBackend;
use flywheel_trainer::{Feature, Features};
use relm4::{ComponentController, Controller};
use tempfile::TempDir;
use uuid::Uuid;

/// The hint that the first-launch prompt shows, which marks the prompt as open.
const HINT: &str = "Enter a whole number of watts from 50 to 600.";

/// A settings file from a newer version than this build knows. The app asks for the FTP, and never overwrites the file.
const NEWER: &str = r#"{"version": 2, "ftp": 250, "units": "metric"}"#;

/// A settings file whose trainer is a bare string where a trainer has an ID and a name. The string is a synthetic address, and the text that serde writes for such a mistake repeats the value it met, so the diagnostics must not use that text. The value ends at column 57.
const WRONGLY_TYPED_TRAINER: &str = r#"{"version": 1, "ftp": 250, "trainer": "00:00:5E:00:53:01"}"#;

/// The trainer that the scenarios connect, which can ride.
const TRAINER_ID: &str = "fake-trainer-1";
const TRAINER_NAME: &str = "Test Trainer A";

/// The workout that the ride scenario rides: one block at 50 percent for a minute, which is 100 watts at the FTP of 200.
const WORKOUT: &str = "Steady ride";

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

/// The line that the logger writes for `message`, which is the message with the `flywheel: ` prefix and a newline.
fn line(message: &str) -> String {
    format!("flywheel: {message}\n")
}

/// Waits until the output has received exactly `expected` since its first `mark` bytes. The text is compared as a whole, so a line that is missing or an extra line fails the scenario.
fn expect_output(ui: &Ui, output: &Capture, mark: usize, expected: &str) {
    let matched = ui.wait_until(SHOWN_DEADLINE, || output.since(mark) == expected);
    assert!(
        matched,
        "the output received {:?}, not {expected:?}",
        output.since(mark)
    );
}

/// Writes `text` as the settings file at `path`, creating its folder first.
fn write_settings(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a settings file has a folder"))
        .expect("the settings folder can be created");
    fs::write(path, text).expect("the settings file can be written");
}

/// The cause that the app logs when the settings file at `path` gives no valid settings. It is what loading that file says.
fn load_cause(path: &Path) -> String {
    match SettingsStore::new(path).load() {
        LoadOutcome::NoValidSettings(cause) => cause.to_string(),
        LoadOutcome::Valid(_) => panic!("the settings file at {} is valid", path.display()),
    }
}

/// Launches the main window on the settings file and workouts folder given, with `backend` as the trainers and `clock` as the ride's clock. The controller keeps the window and its model alive.
fn launch(
    ui: &Ui,
    settings: &Path,
    workouts: &Path,
    backend: &Arc<FakeBackend>,
    clock: Arc<dyn RideClock>,
) -> Controller<MainWindow> {
    let controller = ui
        .launch::<MainWindow>(MainWindowInit {
            settings_path: settings.to_path_buf(),
            workouts_dir: workouts.to_path_buf(),
            trainer_backend: backend.clone(),
            ride_clock: clock,
            screen_keeper: Rc::new(CountingKeeper::default()),
        })
        .detach();
    controller.widget().present();
    controller
}

fn trainer_features() -> Features {
    Features {
        cadence: true,
        power_measurement: true,
        power_target_setting: true,
        ..Features::default()
    }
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

/// The row of the test trainer in the trainer dialog, which the rider picks to connect.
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

/// Connects the test trainer from the trainer dialog, as the rider does.
fn connect_trainer(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend) {
    let button = status_button(window).expect("the header bar shows the trainer button");
    click(&button);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || backend.active_scans() == 1),
        "the trainer dialog does not start a scan"
    );
    backend.show(TRAINER_ID);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || trainer_row(window).is_some()),
        "the trainer dialog does not list the trainer"
    );
    adw::prelude::ActionRowExt::activate(&trainer_row(window).expect("the trainer's row"));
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

/// Moves the clock on by `by`, then lets the ride's timer see it.
fn advance(ui: &Ui, clock: &ManualClock, by: Duration) {
    clock.advance(by);
    ui.pump_for(Duration::from_millis(250));
}

/// The records that the logger writes: Flywheel's own at Info and above, as `flywheel: <message>`. The other records are dropped, whatever their level.
fn filter_scenario(output: &Capture) {
    let mark = output.written();
    log::warn!(target: "flywheel::x", "a warning from Flywheel");
    log::info!(target: "flywheel_trainer::bluez", "an information from the trainer crate");
    log::error!(target: "flywheel_core::store", "an error from the core crate");
    log::warn!(target: "bluer::session", "a warning from bluer");
    log::warn!(target: "flywheelish", "a warning from a crate with a similar name");
    log::warn!(target: "flywheel_extra::x", "a warning from a crate with a longer name");
    log::debug!(target: "flywheel", "a debug record, which the level filter stops");
    log::trace!(target: "flywheel", "a trace record, which the level filter stops");
    // The macros stop a record above the maximum level before the logger sees it, so the logger's own check is tested with a debug record that is built by hand.
    log::logger().log(
        &log::Record::builder()
            .args(format_args!("a debug record that reaches the logger"))
            .level(log::Level::Debug)
            .target("flywheel")
            .build(),
    );
    assert_eq!(
        output.since(mark),
        format!(
            "{}{}{}",
            line("a warning from Flywheel"),
            line("an information from the trainer crate"),
            line("an error from the core crate"),
        ),
        "the filter let through the wrong records"
    );
}

/// A settings file from a newer version. The app asks for the FTP, which logs why the file gives no settings, and Continue then keeps the file as it is and logs that it was not overwritten.
fn newer_settings_scenario(ui: &Ui, output: &Capture) {
    let folder = TempDir::new().expect("a temporary folder");
    let settings = settings_path(&folder);
    write_settings(&settings, NEWER);
    let cause = load_cause(&settings);
    let backend = Arc::new(FakeBackend::new());

    let mark = output.written();
    let controller = launch(
        ui,
        &settings,
        &workouts_path(&folder),
        &backend,
        Arc::new(flywheel::MonotonicClock::new()),
    );
    let window = controller.widget();
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
        "a newer settings file does not ask for the FTP"
    );
    expect_output(
        ui,
        output,
        mark,
        &line(&format!(
            "no valid settings, so the FTP is asked for: {cause}"
        )),
    );

    let mark = output.written();
    click(&find_button(window, "Continue").expect("the prompt has a Continue button"));
    expect_output(
        ui,
        output,
        mark,
        &line("the settings file is from a newer version, so it is not overwritten"),
    );
    assert_eq!(
        fs::read_to_string(&settings).expect("the settings file is readable"),
        NEWER,
        "a newer settings file was overwritten"
    );
}

/// A settings file with a wrongly typed trainer. The app asks for the FTP and logs where the file went wrong, and not what it held there, which would be the trainer's address.
fn wrongly_typed_trainer_scenario(ui: &Ui, output: &Capture) {
    let folder = TempDir::new().expect("a temporary folder");
    let settings = settings_path(&folder);
    write_settings(&settings, WRONGLY_TYPED_TRAINER);
    let backend = Arc::new(FakeBackend::new());

    let mark = output.written();
    let controller = launch(
        ui,
        &settings,
        &workouts_path(&folder),
        &backend,
        Arc::new(flywheel::MonotonicClock::new()),
    );
    let window = controller.widget();
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
        "a settings file with a wrongly typed trainer does not ask for the FTP"
    );
    expect_output(
        ui,
        output,
        mark,
        &line(
            "no valid settings, so the FTP is asked for: the settings file is not valid settings, at line 1, column 57",
        ),
    );
}

/// No settings file yet, so the first-launch prompt is open. The rider picks a trainer in the trainer dialog, which connects it and asks to remember it. The app has no settings to keep it in, so it logs that and keeps nothing.
fn remember_without_settings_scenario(ui: &Ui, output: &Capture) {
    let folder = TempDir::new().expect("a temporary folder");
    let settings = settings_path(&folder);
    let cause = load_cause(&settings);
    let backend = Arc::new(FakeBackend::new());
    backend.add_trainer(TRAINER_ID, TRAINER_NAME, trainer_features());

    let mark = output.written();
    let controller = launch(
        ui,
        &settings,
        &workouts_path(&folder),
        &backend,
        Arc::new(flywheel::MonotonicClock::new()),
    );
    let window = controller.widget();
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
        "a missing settings file does not ask for the FTP"
    );

    connect_trainer(ui, window, &backend);
    expect_output(
        ui,
        output,
        mark,
        &format!(
            "{}{}{}{}",
            line(&format!(
                "no valid settings, so the FTP is asked for: {cause}"
            )),
            line("connecting to the trainer"),
            line("the trainer connected"),
            line("the trainer is not remembered, because there are no settings yet"),
        ),
    );
    assert!(
        !settings.exists(),
        "a trainer was remembered without settings"
    );
}

/// A settings folder that is a regular file, so the settings cannot be written there. The prompt is valid with its prefilled 200, so Continue tries to save, fails, and logs the error while the settings stay in memory.
fn unwritable_settings_scenario(ui: &Ui, output: &Capture) {
    let folder = TempDir::new().expect("a temporary folder");
    fs::write(folder.path().join("flywheel"), "not a folder")
        .expect("the blocking file can be written");
    let settings = settings_path(&folder);
    let cause = load_cause(&settings);
    let error = SettingsStore::new(&settings)
        .save(&Settings::new(Ftp::new(200).expect("200 is a valid FTP")))
        .expect_err("the settings folder is a file, so the save fails")
        .to_string();
    let backend = Arc::new(FakeBackend::new());

    let mark = output.written();
    let controller = launch(
        ui,
        &settings,
        &folder.path().join("workouts"),
        &backend,
        Arc::new(flywheel::MonotonicClock::new()),
    );
    let window = controller.widget();
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
        "a settings file that cannot be read does not ask for the FTP"
    );
    expect_output(
        ui,
        output,
        mark,
        &line(&format!(
            "no valid settings, so the FTP is asked for: {cause}"
        )),
    );

    let mark = output.written();
    click(&find_button(window, "Continue").expect("the prompt has a Continue button"));
    expect_output(
        ui,
        output,
        mark,
        &line(&format!("the settings could not be saved: {error}")),
    );
}

/// A workout that is exported to a folder which does not exist. The app logs why the file was not written and says so in a toast.
fn export_to_missing_folder_scenario(ui: &Ui, output: &Capture) {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(
        &workouts_path(&folder),
        &workout(1, "Test Workout A", &[(55, 300)]),
    );
    let target = folder.path().join("missing").join("steady.zwo");
    let error = fs::write(&target, "")
        .expect_err("the folder does not exist")
        .to_string();
    let backend = Arc::new(FakeBackend::new());

    let mark = output.written();
    let controller = launch(
        ui,
        &settings_path(&folder),
        &workouts_path(&folder),
        &backend,
        Arc::new(flywheel::MonotonicClock::new()),
    );
    let window = controller.widget();
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Test Workout A")
            .is_some()),
        "the library does not list the workout"
    );
    controller.emit(MainInput::ExportWorkout {
        id: Uuid::from_u128(1),
        format: Format::Zwo,
        path: target,
    });
    expect_output(
        ui,
        output,
        mark,
        &line(&format!("the export could not be written: {error}")),
    );
}

/// A ride whose trainer loses the power target setting after it connects. The block's target is refused, and the app logs the refusal while the ride goes on.
fn refused_target_scenario(ui: &Ui, output: &Capture) {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(&workouts_path(&folder), &workout(1, WORKOUT, &[(50, 60)]));
    let backend = Arc::new(FakeBackend::new());
    backend.add_trainer(TRAINER_ID, TRAINER_NAME, trainer_features());
    let clock = Arc::new(ManualClock::default());

    let controller = launch(
        ui,
        &settings_path(&folder),
        &workouts_path(&folder),
        &backend,
        clock.clone(),
    );
    let window = controller.widget();
    connect_trainer(ui, window, &backend);
    backend
        .last_connected()
        .expect("the trainer is connected")
        .without_feature(Feature::PowerTargetSetting);

    assert!(
        ui.wait_until(SHOWN_DEADLINE, || library_ride_button(window, WORKOUT)
            .is_some_and(|button| button.is_sensitive())),
        "Ride is not enabled"
    );
    let mark = output.written();
    click(&library_ride_button(window, WORKOUT).expect("the Ride button"));
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Starting in 5")
            .is_some()),
        "the countdown does not start"
    );
    advance(ui, &clock, Duration::from_secs(5));
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block 1 of 1")
            .is_some()),
        "the block does not start"
    );

    let expected = format!(
        "{}{}{}",
        line("sending Start to the trainer"),
        line("sending SetTargetWatts(100) to the trainer"),
        line(
            "the trainer did not take SetTargetWatts(100): the trainer does not support target power control",
        ),
    );
    expect_output(ui, output, mark, &expected);
    // The refusal is logged on the relm4 runtime, so the output is checked again after the ride has had time to log another line.
    ui.pump_for(Duration::from_millis(500));
    assert_eq!(
        output.since(mark),
        expected,
        "the refusal was logged more than once"
    );
}

#[test]
fn the_diagnostics_keep_flywheels_records_and_each_message_reaches_the_output() {
    let output = Capture::default();
    flywheel::diagnostics::install(output.clone())
        .expect("no logger is set yet in this test binary");
    filter_scenario(&output);

    let captured = output.clone();
    run(move |ui| newer_settings_scenario(ui, &captured));
    let captured = output.clone();
    run(move |ui| wrongly_typed_trainer_scenario(ui, &captured));
    let captured = output.clone();
    run(move |ui| remember_without_settings_scenario(ui, &captured));
    let captured = output.clone();
    run(move |ui| unwritable_settings_scenario(ui, &captured));
    let captured = output.clone();
    run(move |ui| export_to_missing_folder_scenario(ui, &captured));
    let captured = output.clone();
    run(move |ui| refused_target_scenario(ui, &captured));
}
