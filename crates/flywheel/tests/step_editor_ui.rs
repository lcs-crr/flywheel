// Runs the step editor under Broadway: the eight add choices, the five-second minimum of a custom step, power ranges, configured power zones as step targets, a step's name, notes and cadence target, and open-ended steps. Each is checked on the composer, in the saved workout file across a restart, and on the ride.
mod common;

use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use adw::prelude::*;
use common::app::{
    CountingKeeper, SHOWN_DEADLINE, only_workout_file, save, saved_block_list, settings_path,
    workouts_path,
};
use common::ui::{Ui, run};
use common::widgets::{
    click, descendants, find_action_row, find_button, find_combo_rows, find_entry_rows, find_label,
};
use flywheel::{MainWindow, MainWindowInit, RideClock};
use flywheel_core::{Block, LimitError, PowerTarget, Purpose, StepTarget, Workout, WorkoutStep};
use flywheel_trainer::fake::FakeBackend;
use flywheel_trainer::{Features, Reading};
use relm4::{ComponentController, Controller};
use tempfile::TempDir;

const TRAINER_ID: &str = "fake-trainer-1";
const TRAINER: &str = "Test Trainer A";
const FTP_200_SETTINGS: &str = r#"{"version": 1, "ftp": 200}"#;
const FTP_250_ZONE_SETTINGS: &str = r#"{"version": 1, "ftp": 250, "power_zones": [{"name": "Endurance", "lower_percent": 56, "upper_percent": 75}]}"#;
const UNTITLED: &str = "Untitled workout";
const ENDURANCE_CHOICE: &str = "Endurance (56–75%)";
const DURATION_MESSAGE: &str = "A custom step must last at least 5 seconds and at most 6 hours.";
const RANGE_MESSAGE: &str =
    "A power range must have its lower target at or below its upper target.";
const CADENCE_MESSAGE: &str =
    "Cadence must be a whole number of revolutions per minute above zero, or empty.";
const TWO_STEP_TOTAL: &str = "Total time 24:00";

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
    backend.add_trainer(TRAINER_ID, TRAINER, ride_features());
    backend
}

fn write_settings(folder: &TempDir, json: &str) {
    let path = settings_path(folder);
    fs::create_dir_all(path.parent().expect("a settings file has a folder"))
        .expect("the settings folder can be created");
    fs::write(&path, json).expect("the settings file can be written");
}

/// A settings folder with the given settings and the given workouts saved in its workouts folder.
fn folder_with(settings: &str, saved: &[Workout]) -> TempDir {
    let folder = TempDir::new().expect("a temporary folder");
    write_settings(&folder, settings);
    for workout in saved {
        save(&workouts_path(&folder), workout);
    }
    folder
}

/// A workout called `name` with one block.
fn workout_with(name: &str, block: Block) -> Workout {
    let mut saved = Workout::new(name).expect("a valid name");
    saved.add_block(block).expect("room for the block");
    saved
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

/// Closes the window and opens it again on the same folders, as a rider does when they quit and start the app.
fn restart(
    ui: &Ui,
    folder: &TempDir,
    backend: &Arc<FakeBackend>,
    clock: &Arc<ManualClock>,
    first: Controller<MainWindow>,
) -> Controller<MainWindow> {
    let window = first.widget().clone();
    window.destroy();
    drop(first);
    launch(ui, folder, backend, clock)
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

/// Opens a new workout from the empty library and waits until its composer shows.
fn new_workout(ui: &Ui, window: &adw::ApplicationWindow) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_button(window, "New workout")
            .is_some()),
        "the library has no New workout button"
    );
    click(&find_button(window, "New workout").expect("the button was just found"));
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || !find_entry_rows(window, "Name")
            .is_empty()),
        "New workout does not open the composer"
    );
}

/// Opens the library row called `name`, and waits until its composer shows.
fn open_from_library(ui: &Ui, window: &adw::ApplicationWindow, name: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, name).is_some()),
        "the library has no row called {name:?}"
    );
    adw::prelude::ActionRowExt::activate(
        &find_action_row(window, name).expect("the row was just found"),
    );
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || !find_entry_rows(window, "Name")
            .is_empty()),
        "{name:?} does not open its composer"
    );
}

/// The steps of the only saved workout, when that workout is one repeat block, or None.
fn saved_steps(dir: &Path) -> Option<Vec<WorkoutStep>> {
    let blocks = saved_block_list(dir)?;
    match blocks.as_slice() {
        [Block::Repeat { steps, .. }] => Some(steps.clone()),
        _ => None,
    }
}

/// Waits until the saved workout is one repeat block with the steps `expected`.
fn wait_for_steps(ui: &Ui, dir: &Path, expected: &[WorkoutStep]) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || saved_steps(dir).as_deref()
            == Some(expected)),
        "the saved steps are {:?}, not {expected:?}",
        saved_steps(dir)
    );
}

/// Waits until the saved workout has the blocks `expected`.
fn wait_for_blocks(ui: &Ui, dir: &Path, expected: &[Block]) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || saved_block_list(dir).as_deref()
            == Some(expected)),
        "the saved blocks are {:?}, not {expected:?}",
        saved_block_list(dir)
    );
}

fn percent_step(name: &str, percent: u32, secs: u32) -> WorkoutStep {
    power_step(
        name,
        PowerTarget::percent(percent).expect("a valid target"),
        secs,
    )
}

fn power_step(name: &str, target: PowerTarget, secs: u32) -> WorkoutStep {
    WorkoutStep::new(name, StepTarget::Power { target }, secs).expect("a valid step")
}

/// The steps that the composer's two-step repeat adds: 90% then 55%, three minutes each.
fn two_step_steps() -> Vec<WorkoutStep> {
    vec![
        percent_step("Step 1", 90, 180),
        percent_step("Step 2", 55, 180),
    ]
}

/// The one-step ramp that the duration tests edit, called Climb.
fn climb_ramp(secs: u32) -> WorkoutStep {
    WorkoutStep::new(
        "Climb",
        StepTarget::Ramp {
            start_percent: 60,
            end_percent: 90,
        },
        secs,
    )
    .expect("a valid step")
}

/// The Power target type row of the step `nth`, in the composer.
fn power_type_row(window: &impl IsA<gtk::Widget>, nth: usize) -> Option<adw::ComboRow> {
    find_combo_rows(window, "Power target type")
        .into_iter()
        .nth(nth)
}

/// The label of the choice that the Power target type row of step `nth` shows.
fn selected_power_type(window: &impl IsA<gtk::Widget>, nth: usize) -> Option<String> {
    power_type_row(window, nth)?
        .selected_item()
        .and_then(|item| item.downcast::<gtk::StringObject>().ok())
        .map(|item| item.string().to_string())
}

/// The text of the `nth` mapped entry row called `title`, or None while the composer does not show it.
fn entry_text(window: &impl IsA<gtk::Widget>, title: &str, nth: usize) -> Option<String> {
    find_entry_rows(window, title)
        .get(nth)
        .map(|row| row.text().to_string())
}

/// The `nth` mapped entry row called `title`, which the composer must show.
fn entry(window: &impl IsA<gtk::Widget>, title: &str, nth: usize) -> adw::EntryRow {
    find_entry_rows(window, title)
        .into_iter()
        .nth(nth)
        .unwrap_or_else(|| panic!("the composer shows a {title:?} row"))
}

/// The open-ended switches that the composer shows.
fn open_ended_rows(window: &impl IsA<gtk::Widget>) -> Vec<adw::SwitchRow> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::SwitchRow>().ok())
        .filter(|row| row.is_mapped() && row.title().as_str() == "Open-ended")
        .collect()
}

/// Types `invalid` into `row` and waits until the rider sees `message`, then checks that the workout file keeps its bytes. Then types `valid` and waits until the message is gone.
fn refused(
    ui: &Ui,
    window: &adw::ApplicationWindow,
    row: &adw::EntryRow,
    file: &Path,
    invalid: &str,
    valid: &str,
    message: &str,
) {
    let before = fs::read(file).expect("the workout file is readable");
    row.set_text(invalid);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || shows(window, message)),
        "{invalid:?} does not show {message:?}"
    );
    assert_eq!(
        fs::read(file).expect("the workout file is readable"),
        before,
        "{invalid:?} changed the workout file"
    );
    row.set_text(valid);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || !shows(window, message)),
        "{valid:?} does not clear {message:?}"
    );
}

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
        .find(|row| row.is_mapped() && row.title().as_str() == TRAINER)
}

/// Connects trainer A from the trainer dialog, as the rider does.
fn connect_trainer(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend) {
    let button = status_button(window).expect("the header bar shows the trainer button");
    click(&button);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || backend.active_scans() == 1),
        "the dialog does not start a scan"
    );
    backend.show(TRAINER_ID);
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

/// Closes the dialogs that are open, so that a label the test waits for cannot come from a dialog.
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

/// The Ride button of the library row called `title`.
fn library_ride_button(window: &impl IsA<gtk::Widget>, title: &str) -> Option<gtk::Button> {
    let row = find_action_row(window, title)?;
    find_button(&row, "Ride")
}

/// Starts the ride of the library workout called `name`, with the trainer connected, and waits for the countdown.
fn start_ride(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend, name: &str) {
    connect_trainer(ui, window, backend);
    // The trainer dialog stays shown after connecting, so it is closed here. Otherwise a label that the test waits for could come from the dialog instead of the ride page.
    close_open_dialogs(ui, window);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || library_ride_button(window, name)
            .is_some_and(|button| button.is_sensitive())),
        "Ride is not enabled"
    );
    click(&library_ride_button(window, name).expect("the Ride button"));
    wait_for_label(ui, window, "Starting in 5");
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

/// The cadence target of a custom step, or of the first step of a repeat.
fn first_cadence(block: &Block) -> Option<u32> {
    match block {
        Block::Step { step } => step.cadence_target,
        Block::Repeat { steps, .. } => steps.first().and_then(|step| step.cadence_target),
        _ => None,
    }
}

/// `block` with `cadence` as the cadence target of its step, or of the first step of a repeat.
fn with_first_cadence(block: Block, cadence: u32) -> Block {
    match block {
        Block::Step { mut step } => {
            step.cadence_target = Some(cadence);
            Block::step(step).expect("a valid step")
        }
        Block::Repeat {
            repetitions,
            mut steps,
        } => {
            steps[0].cadence_target = Some(cadence);
            Block::repeat(repetitions, &steps).expect("a valid repeat")
        }
        other => other,
    }
}

#[test]
fn each_of_the_eight_add_choices_appends_its_block_to_the_saved_workout() {
    run(|ui| {
        let folder = folder_with(FTP_200_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);

        let choices = [
            (
                "Add warm-up",
                Block::labelled_steady(Purpose::WarmUp, 45, 300).expect("a valid block"),
            ),
            (
                "Add active block",
                Block::labelled_steady(Purpose::Active, 75, 300).expect("a valid block"),
            ),
            (
                "Add recovery",
                Block::labelled_steady(Purpose::Recovery, 55, 180).expect("a valid block"),
            ),
            (
                "Add cool-down",
                Block::labelled_steady(Purpose::CoolDown, 45, 300).expect("a valid block"),
            ),
            (
                "Add two-step repeat",
                Block::repeat(4, &two_step_steps()).expect("a valid repeat"),
            ),
            (
                "Add three-step repeat",
                Block::repeat(
                    4,
                    &[
                        percent_step("Step 1", 80, 180),
                        percent_step("Step 2", 95, 180),
                        percent_step("Step 3", 55, 180),
                    ],
                )
                .expect("a valid repeat"),
            ),
            (
                "Add ramp up",
                Block::ramp(60, 90, 240).expect("a valid ramp"),
            ),
            (
                "Add ramp down",
                Block::ramp(90, 60, 240).expect("a valid ramp"),
            ),
        ];

        for (number, (label, _)) in choices.iter().enumerate() {
            let cadence_rows = find_entry_rows(&window, "Cadence target (rpm)").len();
            click(
                &find_button(&window, label)
                    .unwrap_or_else(|| panic!("the composer has {label:?}")),
            );
            assert!(
                ui.wait_until(SHOWN_DEADLINE, || saved_block_list(&dir)
                    .is_some_and(|blocks| blocks.len() == number + 1)),
                "{label:?} does not add its block"
            );
            // The block is editable at once, without leaving the workout: a field that only a custom step has takes an edit and saves it.
            assert!(
                ui.wait_until(SHOWN_DEADLINE, || {
                    find_entry_rows(&window, "Cadence target (rpm)").len() > cadence_rows
                }),
                "{label:?} does not show the custom step fields"
            );
            entry(&window, "Cadence target (rpm)", cadence_rows).set_text("90");
            assert!(
                ui.wait_until(SHOWN_DEADLINE, || saved_block_list(&dir).is_some_and(
                    |blocks| blocks.get(number).and_then(first_cadence) == Some(90)
                )),
                "an edit to a just-added {label:?} is not saved"
            );
        }
        // Each block is added as the custom step or repeat that reopening it would give, so nothing waits on a reopen to be editable.
        let expected: Vec<Block> = choices
            .into_iter()
            .map(|(_, block)| with_first_cadence(block.into_custom_steps(), 90))
            .collect();
        assert!(
            expected
                .iter()
                .all(|block| matches!(block, Block::Step { .. } | Block::Repeat { .. })),
            "a choice was added as a legacy block: {expected:?}"
        );
        wait_for_blocks(ui, &dir, &expected);
    });
}

#[test]
fn a_block_just_added_is_editable_as_a_custom_step_without_reopening() {
    run(|ui| {
        let folder = folder_with(FTP_200_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);

        click(&find_button(&window, "Add warm-up").expect("the composer has the button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !find_entry_rows(&window, "Step name")
                .is_empty()),
            "a just-added warm-up does not show the custom step fields"
        );
        entry(&window, "Step name", 0).set_text("Spin up");
        entry(&window, "Cadence target (rpm)", 0).set_text("95");
        wait_for_blocks(
            ui,
            &dir,
            &[Block::step(WorkoutStep {
                cadence_target: Some(95),
                ..percent_step("Spin up", 45, 300)
            })
            .expect("a valid step")],
        );
    });
}

#[test]
fn a_custom_step_refuses_four_seconds_and_accepts_five() {
    run(|ui| {
        let saved = workout_with(
            "Ramp steps",
            Block::step(climb_ramp(180)).expect("a valid step"),
        );
        let folder = folder_with(FTP_200_SETTINGS, &[saved]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        open_from_library(ui, &window, "Ramp steps");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_entry_rows(&window, "Duration")
                .len()
                == 1),
            "the ramp step does not show one Duration row"
        );
        let dir = workouts_path(&folder);
        let file = only_workout_file(&dir);

        refused(
            ui,
            &window,
            &entry(&window, "Duration", 0),
            &file,
            "0:04",
            "0:05",
            DURATION_MESSAGE,
        );
        wait_for_blocks(
            ui,
            &dir,
            &[Block::step(climb_ramp(5)).expect("a valid step")],
        );
    });
}

#[test]
fn a_power_range_step_saves_its_bounds_and_reopens_with_them() {
    run(|ui| {
        let folder = folder_with(FTP_200_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);
        click(&find_button(&window, "Add two-step repeat").expect("the composer has the button"));
        wait_for_steps(ui, &dir, &two_step_steps());

        power_type_row(&window, 0)
            .expect("the composer shows the Power target type row")
            .set_selected(1);
        wait_for_steps(
            ui,
            &dir,
            &[
                power_step(
                    "Step 1",
                    PowerTarget::range(90, 90).expect("a valid range"),
                    180,
                ),
                percent_step("Step 2", 55, 180),
            ],
        );
        entry(&window, "Upper target", 0).set_text("105");
        wait_for_steps(
            ui,
            &dir,
            &[
                power_step(
                    "Step 1",
                    PowerTarget::range(90, 105).expect("a valid range"),
                    180,
                ),
                percent_step("Step 2", 55, 180),
            ],
        );

        let controller = restart(ui, &folder, &backend, &clock, controller);
        let window = controller.widget().clone();
        open_from_library(ui, &window, UNTITLED);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || selected_power_type(&window, 0)
                .as_deref()
                == Some("Power range")),
            "the reopened step does not show Power range"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || entry_text(&window, "Lower target", 0)
                .as_deref()
                == Some("90")
                && entry_text(&window, "Upper target", 0).as_deref() == Some("105")),
            "the reopened range does not show 90 and 105"
        );
    });
}

#[test]
fn an_inverted_power_range_shows_its_message_and_keeps_the_file() {
    run(|ui| {
        let folder = folder_with(FTP_200_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);
        click(&find_button(&window, "Add two-step repeat").expect("the composer has the button"));
        wait_for_steps(ui, &dir, &two_step_steps());
        power_type_row(&window, 0)
            .expect("the composer shows the Power target type row")
            .set_selected(1);
        wait_for_steps(
            ui,
            &dir,
            &[
                power_step(
                    "Step 1",
                    PowerTarget::range(90, 90).expect("a valid range"),
                    180,
                ),
                percent_step("Step 2", 55, 180),
            ],
        );

        let file = only_workout_file(&dir);
        refused(
            ui,
            &window,
            &entry(&window, "Lower target", 0),
            &file,
            "110",
            "90",
            RANGE_MESSAGE,
        );
        wait_for_steps(
            ui,
            &dir,
            &[
                power_step(
                    "Step 1",
                    PowerTarget::range(90, 90).expect("a valid range"),
                    180,
                ),
                percent_step("Step 2", 55, 180),
            ],
        );
    });
}

#[test]
fn a_power_range_step_rides_at_the_midpoint_of_its_bounds() {
    run(|ui| {
        let step = power_step(
            "Range step",
            PowerTarget::range(90, 105).expect("a valid range"),
            30,
        );
        let saved = workout_with("Range ride", Block::step(step).expect("a valid step"));
        let folder = folder_with(FTP_200_SETTINGS, &[saved]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Range ride");
        clock.advance(secs(5));
        // At FTP 200 the range 90 to 105 has its midpoint at 97.5% of FTP, which is 195 W.
        wait_for_targets(ui, &backend, &[195]);
        wait_for_label(ui, &window, "Target 90–105% (195 W)");
    });
}

#[test]
fn a_configured_zone_is_offered_as_a_power_target_and_saved_with_its_bounds() {
    run(|ui| {
        let folder = folder_with(FTP_250_ZONE_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);
        click(&find_button(&window, "Add two-step repeat").expect("the composer has the button"));
        wait_for_steps(ui, &dir, &two_step_steps());

        // The choices are Single target, Power range, then the configured zones.
        power_type_row(&window, 0)
            .expect("the composer shows the Power target type row")
            .set_selected(2);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || selected_power_type(&window, 0)
                .as_deref()
                == Some(ENDURANCE_CHOICE)),
            "the zone is not offered as a power target"
        );
        wait_for_steps(
            ui,
            &dir,
            &[
                power_step(
                    "Step 1",
                    PowerTarget::zone("Endurance", 56, 75).expect("a valid zone"),
                    180,
                ),
                percent_step("Step 2", 55, 180),
            ],
        );

        let controller = restart(ui, &folder, &backend, &clock, controller);
        let window = controller.widget().clone();
        open_from_library(ui, &window, UNTITLED);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || selected_power_type(&window, 0)
                .as_deref()
                == Some(ENDURANCE_CHOICE)
                && entry_text(&window, "Lower target", 0).as_deref() == Some("56")
                && entry_text(&window, "Upper target", 0).as_deref() == Some("75")),
            "the reopened zone does not show {ENDURANCE_CHOICE} with 56 and 75"
        );
    });
}

#[test]
fn a_zone_step_rides_at_the_midpoint_of_its_bounds_at_the_ftp() {
    run(|ui| {
        let step = power_step(
            "Endurance step",
            PowerTarget::zone("Endurance", 56, 75).expect("a valid zone"),
            30,
        );
        let saved = workout_with("Zone ride", Block::step(step).expect("a valid step"));
        let folder = folder_with(FTP_250_ZONE_SETTINGS, &[saved]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Zone ride");
        clock.advance(secs(5));
        // At FTP 250 the zone 56 to 75 has its midpoint at 65.5% of FTP, which is 164 W.
        wait_for_targets(ui, &backend, &[164]);
        wait_for_label(ui, &window, "Target 56–75% (164 W)");
    });
}

#[test]
fn a_step_name_notes_and_cadence_target_save_and_reopen_with_the_step() {
    run(|ui| {
        let folder = folder_with(FTP_200_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);
        click(&find_button(&window, "Add two-step repeat").expect("the composer has the button"));
        wait_for_steps(ui, &dir, &two_step_steps());

        entry(&window, "Step name", 0).set_text("Climb");
        wait_for_steps(
            ui,
            &dir,
            &[
                WorkoutStep {
                    name: "Climb".to_owned(),
                    ..percent_step("Step 1", 90, 180)
                },
                percent_step("Step 2", 55, 180),
            ],
        );
        entry(&window, "Notes", 0).set_text("Stay seated.");
        entry(&window, "Cadence target (rpm)", 0).set_text("90");
        let climb = WorkoutStep {
            name: "Climb".to_owned(),
            notes: "Stay seated.".to_owned(),
            cadence_target: Some(90),
            ..percent_step("Step 1", 90, 180)
        };
        wait_for_steps(ui, &dir, &[climb.clone(), percent_step("Step 2", 55, 180)]);

        let controller = restart(ui, &folder, &backend, &clock, controller);
        let window = controller.widget().clone();
        open_from_library(ui, &window, UNTITLED);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || entry_text(&window, "Step name", 0)
                .as_deref()
                == Some("Climb")
                && entry_text(&window, "Notes", 0).as_deref() == Some("Stay seated.")
                && entry_text(&window, "Cadence target (rpm)", 0).as_deref()
                    == Some("90")
                && entry_text(&window, "Step name", 1).as_deref() == Some("Step 2")),
            "the reopened step does not show its name, notes and cadence"
        );
    });
}

#[test]
fn an_invalid_cadence_target_shows_its_message_and_keeps_the_file() {
    run(|ui| {
        let folder = folder_with(FTP_200_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);
        click(&find_button(&window, "Add two-step repeat").expect("the composer has the button"));
        wait_for_steps(ui, &dir, &two_step_steps());

        let file = only_workout_file(&dir);
        refused(
            ui,
            &window,
            &entry(&window, "Cadence target (rpm)", 0),
            &file,
            "9x",
            "90",
            CADENCE_MESSAGE,
        );
        wait_for_steps(
            ui,
            &dir,
            &[
                WorkoutStep {
                    cadence_target: Some(90),
                    ..percent_step("Step 1", 90, 180)
                },
                percent_step("Step 2", 55, 180),
            ],
        );
        // Zero is a whole number, but a cadence target of 0 rpm asks for no pedalling, so it is refused too. The field is emptied first, because replacing 90 passes through an empty field, which is a valid edit that saves.
        entry(&window, "Cadence target (rpm)", 0).set_text("");
        wait_for_steps(ui, &dir, &two_step_steps());
        refused(
            ui,
            &window,
            &entry(&window, "Cadence target (rpm)", 0),
            &file,
            "0",
            "90",
            CADENCE_MESSAGE,
        );
    });
}

#[test]
fn the_ride_shows_the_step_name_notes_and_cadence_target_and_keeps_its_watts() {
    run(|ui| {
        let climb = WorkoutStep {
            notes: "Stay seated.".to_owned(),
            cadence_target: Some(90),
            ..percent_step("Climb", 100, 30)
        };
        let saved = workout_with("Climb ride", Block::step(climb).expect("a valid step"));
        let folder = folder_with(FTP_200_SETTINGS, &[saved]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Climb ride");
        clock.advance(secs(5));
        wait_for_targets(ui, &backend, &[200]);
        wait_for_label(ui, &window, "Block 1 of 1 · Climb");
        wait_for_label(ui, &window, "Stay seated.");
        wait_for_label(ui, &window, "Cadence target 90 rpm · — rpm");

        backend
            .last_connected()
            .expect("the trainer")
            .inject_reading(Reading {
                cadence_rpm: Some(88.0),
                ..Reading::default()
            });
        wait_for_label(ui, &window, "Cadence target 90 rpm · 88 rpm");
        assert_eq!(
            backend
                .last_connected()
                .expect("the trainer")
                .target_history(),
            vec![200],
            "the cadence target changed the power target"
        );
    });
}

#[test]
fn an_open_ended_step_saves_and_reopens_with_its_switch_on_and_its_time_in_the_total() {
    run(|ui| {
        let folder = folder_with(FTP_200_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);
        click(&find_button(&window, "Add two-step repeat").expect("the composer has the button"));
        wait_for_steps(ui, &dir, &two_step_steps());

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_ended_rows(&window).len() == 2),
            "the composer does not show an Open-ended switch for each step"
        );
        open_ended_rows(&window)[0].set_active(true);
        wait_for_steps(
            ui,
            &dir,
            &[
                WorkoutStep {
                    open_ended: true,
                    ..percent_step("Step 1", 90, 180)
                },
                percent_step("Step 2", 55, 180),
            ],
        );
        wait_for_label(ui, &window, TWO_STEP_TOTAL);

        let controller = restart(ui, &folder, &backend, &clock, controller);
        let window = controller.widget().clone();
        open_from_library(ui, &window, UNTITLED);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_ended_rows(&window)
                .first()
                .is_some_and(|row| row.is_active())
                && open_ended_rows(&window)
                    .get(1)
                    .is_some_and(|row| !row.is_active())),
            "the reopened open-ended switches are not on for step 1 only"
        );
        wait_for_label(ui, &window, TWO_STEP_TOTAL);
    });
}

#[test]
fn an_open_ended_step_from_the_composer_waits_for_the_rider_to_advance_it() {
    run(|ui| {
        let folder = folder_with(FTP_200_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);
        click(&find_button(&window, "Add two-step repeat").expect("the composer has the button"));
        wait_for_steps(ui, &dir, &two_step_steps());
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || open_ended_rows(&window).len() == 2),
            "the composer does not show an Open-ended switch for each step"
        );
        open_ended_rows(&window)[0].set_active(true);
        wait_for_steps(
            ui,
            &dir,
            &[
                WorkoutStep {
                    open_ended: true,
                    ..percent_step("Step 1", 90, 180)
                },
                percent_step("Step 2", 55, 180),
            ],
        );

        let controller = restart(ui, &folder, &backend, &clock, controller);
        let window = controller.widget().clone();
        start_ride(ui, &window, &backend, UNTITLED);
        clock.advance(secs(5));
        wait_for_targets(ui, &backend, &[180]);
        wait_for_label(ui, &window, "Block 1 of 1 · Step 1");

        // The estimate of the open-ended step is 180 seconds, so the rider is offered Advance step after it.
        clock.advance(secs(190));
        wait_for_label(ui, &window, "Advance step");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_button(&window, "Advance step")
                .is_some_and(|button| button.is_sensitive())),
            "Advance step is not enabled"
        );
        click(&find_button(&window, "Advance step").expect("the Advance step button"));
        wait_for_targets(ui, &backend, &[180, 110]);
        wait_for_label(ui, &window, "Block 1 of 1 · Step 2");
    });
}

#[test]
fn a_power_step_refuses_four_seconds_and_accepts_five() {
    run(|ui| {
        let folder = folder_with(FTP_200_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);
        click(&find_button(&window, "Add two-step repeat").expect("the composer has the button"));
        wait_for_steps(ui, &dir, &two_step_steps());
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_entry_rows(&window, "Duration")
                .len()
                == 2),
            "the two power steps do not each show a Duration row"
        );
        let file = only_workout_file(&dir);

        refused(
            ui,
            &window,
            &entry(&window, "Duration", 0),
            &file,
            "0:04",
            "0:05",
            DURATION_MESSAGE,
        );
        wait_for_steps(
            ui,
            &dir,
            &[
                percent_step("Step 1", 90, 5),
                percent_step("Step 2", 55, 180),
            ],
        );
    });
}

/// A saved workout holding the one standalone `step`, opened in the composer, with the folder it lives in.
fn open_standalone_step(
    ui: &Ui,
    step: WorkoutStep,
) -> (TempDir, Controller<MainWindow>, adw::ApplicationWindow) {
    let saved = workout_with("Standalone", Block::step(step).expect("a valid step"));
    let folder = folder_with(FTP_200_SETTINGS, &[saved]);
    let backend = backend();
    let clock = Arc::new(ManualClock::default());
    let controller = launch(ui, &folder, &backend, &clock);
    let window = controller.widget().clone();
    open_from_library(ui, &window, "Standalone");
    (folder, controller, window)
}

#[test]
fn a_range_edit_saves_both_bounds_as_the_pair_the_fields_show() {
    run(|ui| {
        let step = power_step(
            "Climb",
            PowerTarget::range(60, 90).expect("a valid range"),
            180,
        );
        let (folder, _controller, window) = open_standalone_step(ui, step);
        let dir = workouts_path(&folder);

        // An upper bound under the lower one is refused and not saved.
        entry(&window, "Upper target", 0).set_text("50");
        wait_for_label(ui, &window, RANGE_MESSAGE);
        wait_for_blocks(
            ui,
            &dir,
            &[Block::step(power_step(
                "Climb",
                PowerTarget::range(60, 90).expect("a valid range"),
                180,
            ))
            .expect("a valid step")],
        );

        // The lower bound that follows is saved with the upper bound the field shows, not the one that was saved before.
        entry(&window, "Lower target", 0).set_text("40");
        wait_for_blocks(
            ui,
            &dir,
            &[Block::step(power_step(
                "Climb",
                PowerTarget::range(40, 50).expect("a valid range"),
                180,
            ))
            .expect("a valid step")],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !shows(&window, RANGE_MESSAGE)),
            "the accepted pair leaves the refusal on screen"
        );
    });
}

#[test]
fn a_zone_shows_its_bounds_read_only_and_a_range_starts_from_them() {
    run(|ui| {
        let folder = folder_with(FTP_250_ZONE_SETTINGS, &[]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        new_workout(ui, &window);
        let dir = workouts_path(&folder);
        click(&find_button(&window, "Add two-step repeat").expect("the composer has the button"));
        wait_for_steps(ui, &dir, &two_step_steps());

        power_type_row(&window, 0)
            .expect("the composer shows the Power target type row")
            .set_selected(2);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || selected_power_type(&window, 0)
                .as_deref()
                == Some(ENDURANCE_CHOICE)
                && entry_text(&window, "Lower target", 0).as_deref() == Some("56")),
            "the zone does not show its bounds"
        );
        assert!(
            !entry(&window, "Lower target", 0).is_editable()
                && !entry(&window, "Upper target", 0).is_editable(),
            "a zone's bounds can be edited, which leaves a zone name on another range"
        );

        // Power range starts from the zone's bounds and can be edited.
        power_type_row(&window, 0)
            .expect("the composer shows the Power target type row")
            .set_selected(1);
        wait_for_steps(
            ui,
            &dir,
            &[
                power_step(
                    "Step 1",
                    PowerTarget::range(56, 75).expect("a valid range"),
                    180,
                ),
                percent_step("Step 2", 55, 180),
            ],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || entry(&window, "Lower target", 0)
                .is_editable()),
            "a range's bounds cannot be edited"
        );
    });
}

#[test]
fn changing_the_stage_count_keeps_the_stage_duration_the_field_shows() {
    run(|ui| {
        let step = WorkoutStep::new(
            "Stairs",
            StepTarget::SteppedRamp {
                start_percent: 60,
                end_percent: 90,
                steps: 3,
            },
            180,
        )
        .expect("a valid step");
        let (folder, _controller, window) = open_standalone_step(ui, step);
        let dir = workouts_path(&folder);
        assert_eq!(
            entry_text(&window, "Step duration", 0).as_deref(),
            Some("01:00")
        );

        entry(&window, "Steps", 0).set_text("4");
        wait_for_blocks(
            ui,
            &dir,
            &[Block::step(
                WorkoutStep::new(
                    "Stairs",
                    StepTarget::SteppedRamp {
                        start_percent: 60,
                        end_percent: 90,
                        steps: 4,
                    },
                    240,
                )
                .expect("a valid step"),
            )
            .expect("a valid step")],
        );
        assert_eq!(
            entry_text(&window, "Step duration", 0).as_deref(),
            Some("01:00"),
            "the stage duration field disagrees with the saved step"
        );
    });
}

#[test]
fn a_refused_stage_count_never_lets_a_later_stage_duration_save_what_the_fields_do_not_show() {
    run(|ui| {
        let stairs = |steps: u32, secs: u32| {
            WorkoutStep::new(
                "Stairs",
                StepTarget::SteppedRamp {
                    start_percent: 60,
                    end_percent: 90,
                    steps,
                },
                secs,
            )
            .expect("a valid step")
        };
        let (folder, _controller, window) = open_standalone_step(ui, stairs(3, 180));
        let dir = workouts_path(&folder);
        let message = LimitError::InvalidSteps.to_string();

        // A refused count stays in its field, and the file keeps the step.
        entry(&window, "Steps", 0).set_text("0");
        wait_for_label(ui, &window, &message);
        let before = fs::read(only_workout_file(&dir)).expect("the workout file is readable");

        // The stage duration is read together with the count the field shows, so it is refused too. Before, it was multiplied by the saved count and saved a step that the fields did not show.
        entry(&window, "Step duration", 0).set_text("00:50");
        ui.pump_for(secs(1));
        assert_eq!(
            fs::read(only_workout_file(&dir)).expect("the workout file is readable"),
            before,
            "a stage duration saved a step beside a refused count"
        );
        assert!(shows(&window, &message), "the refusal went away");

        // A count that is accepted is saved with the stage duration the field shows.
        entry(&window, "Steps", 0).set_text("5");
        wait_for_blocks(
            ui,
            &dir,
            &[Block::step(stairs(5, 250)).expect("a valid step")],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !shows(&window, &message)),
            "the accepted pair leaves the refusal on screen"
        );
    });
}

#[test]
fn a_step_heading_follows_its_name_as_the_rider_types() {
    run(|ui| {
        let step = percent_step("Active", 75, 300);
        let (_folder, _controller, window) = open_standalone_step(ui, step);
        wait_for_label(ui, &window, "Active");

        entry(&window, "Step name", 0).set_text("Tempo");
        wait_for_label(ui, &window, "Tempo");
        assert!(
            !shows(&window, "Active"),
            "the heading kept the old name after a rename"
        );

        // Markup characters show as typed, as they do when the workout opens.
        entry(&window, "Step name", 0).set_text("Fast & <b>hard</b>");
        wait_for_label(ui, &window, "Fast & <b>hard</b>");
    });
}

#[test]
fn a_step_name_with_markup_characters_shows_as_typed() {
    run(|ui| {
        let step = power_step(
            "Fast & <b>hard</b>",
            PowerTarget::percent(90).expect("a valid target"),
            180,
        );
        let (_folder, _controller, window) = open_standalone_step(ui, step);
        wait_for_label(ui, &window, "Fast & <b>hard</b>");
    });
}

#[test]
fn the_shape_rows_follow_what_a_step_targets_and_not_its_name() {
    run(|ui| {
        let (_folder, _controller, window) = open_standalone_step(
            ui,
            power_step(
                "Hill",
                PowerTarget::percent(90).expect("a valid target"),
                180,
            ),
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_combo_rows(&window, "Target shape")
                .len()
                == 1),
            "a power step not named Warm-up has no Target shape row"
        );
        assert!(
            find_combo_rows(&window, "Ramp shape").is_empty(),
            "a power step shows a Ramp shape row"
        );
    });
}

#[test]
fn a_ramp_step_has_both_shape_rows_whatever_it_is_called() {
    run(|ui| {
        let (_folder, _controller, window) = open_standalone_step(ui, climb_ramp(180));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_combo_rows(&window, "Target shape")
                .len()
                == 1
                && find_combo_rows(&window, "Ramp shape").len() == 1),
            "a ramp step does not show Target shape and Ramp shape"
        );
    });
}
