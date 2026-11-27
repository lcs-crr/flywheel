// Runs the composer under Broadway: a new workout, renaming it, the steady and ramp blocks and their order, the limit messages, the target watts that follow the FTP, and the total time.

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use adw::prelude::*;
use common::app::{
    SHOWN_DEADLINE, choose_preferences, ftp_row, launch, only_workout_file, save, saved_block_list,
    saved_blocks, saved_ftp, saved_workouts, workout, workouts_path, write_valid_settings,
};
use common::ui::{Ui, run};
use common::widgets::{
    click, descendants, find_action_row, find_button, find_buttons_by_tooltip, find_combo_rows,
    find_entry_rows, find_label,
};
use flywheel_core::{Block, PatternPart, Purpose};
use relm4::ComponentController;
use tempfile::TempDir;

/// The message of a target that is not a whole percent from 1 to 300.
const TARGET_MESSAGE: &str = "Target must be a whole percent from 1 to 300.";
/// The message of a ramp's start target that is not a whole percent from 1 to 300.
const START_MESSAGE: &str = "Start target must be a whole percent from 1 to 300.";
/// The message of a ramp's end target that is not a whole percent from 1 to 300.
const END_MESSAGE: &str = "End target must be a whole percent from 1 to 300.";
/// The message of a duration that is not mm:ss from 0:01 to 360:00.
const DURATION_MESSAGE: &str = "Duration must be mm:ss, from 0:01 to 360:00.";
/// The message of a name longer than 100 characters.
const NAME_TOO_LONG_MESSAGE: &str = "A workout name can be at most 100 characters.";
/// The message of a name that is empty after trimming.
const NAME_EMPTY_MESSAGE: &str = "A workout needs a name.";
/// The message of a workout that would last longer than six hours.
const SIX_HOURS_MESSAGE: &str = "A workout can last at most 6 hours.";
/// The message of a repetitions value that is not a whole number from 1 to 99.
const REPETITIONS_MESSAGE: &str = "Repetitions must be a whole number from 1 to 99.";
/// The message of a work target that is not a whole percent from 1 to 300.
const WORK_TARGET_MESSAGE: &str = "Work target must be a whole percent from 1 to 300.";
/// The message of a rest target that is not a whole percent from 1 to 300.
const REST_TARGET_MESSAGE: &str = "Rest target must be a whole percent from 1 to 300.";
/// The message of a work duration that is not mm:ss from 0:01 to 360:00.
const WORK_DURATION_MESSAGE: &str = "Work duration must be mm:ss, from 0:01 to 360:00.";
/// The message of a rest duration that is not mm:ss from 0:00 to 360:00.
const REST_DURATION_MESSAGE: &str = "Rest duration must be mm:ss, from 0:00 to 360:00.";
/// The message of an intervals block longer than six hours.
const BLOCK_TOO_LONG_MESSAGE: &str = "A block can last at most 6 hours.";
/// The message of a steps value that is not a whole number from 2 to 99.
const STEPS_MESSAGE: &str = "Steps must be a whole number from 2 to 99.";

/// How long a typed value takes to reach the composer and its message to appear on the Broadway display.
const SETTLE: Duration = Duration::from_millis(300);

fn name_row(window: &adw::ApplicationWindow) -> adw::EntryRow {
    find_entry_rows(window, "Name")
        .into_iter()
        .next()
        .expect("the composer shows a Name row")
}

fn target_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Target")
}

fn duration_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Duration")
}

/// The Target shape rows the composer shows, one per warm-up block.
fn shape_rows(window: &adw::ApplicationWindow) -> Vec<adw::ComboRow> {
    find_combo_rows(window, "Target shape")
}

/// The entries of a Target shape row, in the order the row lists them.
fn shape_names(row: &adw::ComboRow) -> Vec<String> {
    let Some(model) = row.model() else {
        return Vec::new();
    };
    (0..model.n_items())
        .filter_map(|index| model.item(index))
        .filter_map(|item| item.downcast::<gtk::StringObject>().ok())
        .map(|item| item.string().to_string())
        .collect()
}

fn start_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Start target")
}

fn end_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "End target")
}

/// The first of `rows`, which the test expects the composer to show.
fn first_row(rows: Vec<adw::EntryRow>, title: &str) -> adw::EntryRow {
    rows.into_iter()
        .next()
        .unwrap_or_else(|| panic!("the composer shows no {title} row"))
}

fn steady(percent: u32, secs: u32) -> Block {
    Block::steady(percent, secs).expect("a valid steady block")
}

fn cool_down(percent: u32, secs: u32) -> Block {
    Block::labelled_steady(Purpose::CoolDown, percent, secs).expect("a valid cool-down block")
}

fn labelled(purpose: Purpose, percent: u32, secs: u32) -> Block {
    Block::labelled_steady(purpose, percent, secs).expect("a valid labelled steady block")
}

fn warm_up(percent: u32, secs: u32) -> Block {
    Block::labelled_steady(Purpose::WarmUp, percent, secs).expect("a valid warm-up block")
}

fn warm_up_ramp(start: u32, end: u32, secs: u32) -> Block {
    Block::labelled_ramp(Purpose::WarmUp, start, end, secs).expect("a valid warm-up ramp")
}

fn ramp(start: u32, end: u32, secs: u32) -> Block {
    Block::ramp(start, end, secs).expect("a valid ramp block")
}

fn intervals(
    repetitions: u32,
    work_percent: u32,
    work_secs: u32,
    rest_percent: u32,
    rest_secs: u32,
) -> Block {
    Block::intervals(
        repetitions,
        work_percent,
        work_secs,
        rest_percent,
        rest_secs,
    )
    .expect("a valid intervals block")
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

fn part_target_rows(window: &adw::ApplicationWindow, number: usize) -> Vec<adw::EntryRow> {
    find_entry_rows(window, &format!("Part {number} target"))
}

fn part_duration_rows(window: &adw::ApplicationWindow, number: usize) -> Vec<adw::EntryRow> {
    find_entry_rows(window, &format!("Part {number} duration"))
}

/// Whether part `number`, counted from 1, shows the target `percent`, its `watts` beside the target, and the duration `duration`.
fn part_shows(
    window: &adw::ApplicationWindow,
    number: usize,
    percent: &str,
    watts: &str,
    duration: &str,
) -> bool {
    let target = part_target_rows(window, number).into_iter().next();
    let length = part_duration_rows(window, number).into_iter().next();
    target.is_some_and(|row| row.text().as_str() == percent && find_label(&row, watts).is_some())
        && length.is_some_and(|row| row.text().as_str() == duration)
}

/// The Remove part buttons of every part shown in the window.
fn remove_part_buttons(window: &adw::ApplicationWindow) -> Vec<gtk::Button> {
    (1..=8)
        .flat_map(|number| find_buttons_by_tooltip(window, &format!("Remove part {number}")))
        .collect()
}

fn free_ride(secs: u32) -> Block {
    Block::free_ride(secs).expect("a valid free-ride block")
}

fn stepped(start: u32, end: u32, steps: u32, step_secs: u32) -> Block {
    Block::stepped_ramp(start, end, steps, step_secs).expect("a valid stepped ramp block")
}

fn steps_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Steps")
}

fn step_duration_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Step duration")
}

/// The Ramp shape rows the composer shows, one per continuous or stepped ramp block, in order.
fn ramp_shape_rows(window: &adw::ApplicationWindow) -> Vec<adw::ComboRow> {
    find_combo_rows(window, "Ramp shape")
}

/// Chooses Stepped (`stepped` true) or Continuous in the `nth` Ramp shape row that the composer shows.
fn choose_shape(window: &adw::ApplicationWindow, nth: usize, stepped: bool) {
    ramp_shape_rows(window)
        .get(nth)
        .expect("the composer shows that Ramp shape row")
        .set_selected(u32::from(stepped));
}

/// Waits until the saved workout has the blocks `expected`, stepped ramp blocks included. A stepped ramp has no Duration row, so a test that saves one checks its rows itself.
fn wait_for_saved(ui: &Ui, dir: &Path, expected: &[Block]) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || saved_block_list(dir).as_deref()
            == Some(expected)),
        "the saved blocks are {:?}, not {expected:?}",
        saved_block_list(dir)
    );
}

/// The watts labels the rider can see, such as "200 W" beside a target.
fn shown_watts(window: &adw::ApplicationWindow) -> Vec<String> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
        .filter(|label| label.is_mapped() && label.text().ends_with(" W"))
        .map(|label| label.text().to_string())
        .collect()
}

/// How many labels the rider can see with the text `text`.
fn shown_label_count(window: &adw::ApplicationWindow, text: &str) -> usize {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
        .filter(|label| label.is_mapped() && label.text() == text)
        .count()
}

fn repetitions_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Repetitions")
}

fn work_target_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Work target")
}

fn work_duration_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Work duration")
}

fn rest_target_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Rest target")
}

fn rest_duration_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Rest duration")
}

/// The name of the only saved workout, or None while no workout is saved.
fn saved_name(dir: &Path) -> Option<String> {
    let workouts = saved_workouts(dir);
    let [workout] = workouts.as_slice() else {
        return None;
    };
    Some(workout.name.clone())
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

/// Waits until the saved workout has the blocks `expected` and the composer shows one target row per block.
fn wait_for_blocks(ui: &Ui, window: &adw::ApplicationWindow, dir: &Path, expected: &[(u32, u32)]) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || saved_blocks(dir).as_deref()
            == Some(expected)
            && target_rows(window).len() == expected.len()),
        "the saved blocks are {:?}, not {expected:?}",
        saved_blocks(dir)
    );
}

/// Waits until the saved workout has the blocks `expected`, ramp blocks included, and the composer shows one duration row per block.
fn wait_for_block_list(ui: &Ui, window: &adw::ApplicationWindow, dir: &Path, expected: &[Block]) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || saved_block_list(dir).as_deref()
            == Some(expected)
            && duration_rows(window).len() == expected.len()),
        "the saved blocks are {:?}, not {expected:?}",
        saved_block_list(dir)
    );
}

/// Waits until the saved workout has the blocks `expected`, intervals blocks included, and the composer shows one block group, with its Delete block button, per block.
fn wait_for_block_rows(ui: &Ui, window: &adw::ApplicationWindow, dir: &Path, expected: &[Block]) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || saved_block_list(dir).as_deref()
            == Some(expected)
            && find_buttons_by_tooltip(window, "Delete block").len()
                == expected.len()),
        "the saved blocks are {:?}, not {expected:?}",
        saved_block_list(dir)
    );
}

/// Types `invalid` into `row`, which holds a valid value now, and checks that the rider sees `message` while the workout file keeps its bytes. Then types `valid`, which clears the message.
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
    ui.pump_for(SETTLE);
    assert!(
        find_label(window, message).is_some(),
        "{invalid:?} does not show {message:?}"
    );
    assert_eq!(
        fs::read(file).expect("the workout file is readable"),
        before,
        "{invalid:?} changed the workout file"
    );
    row.set_text(valid);
    ui.pump_for(SETTLE);
    assert!(
        find_label(window, message).is_none(),
        "{valid:?} does not clear {message:?}"
    );
}

#[test]
fn new_workout_opens_the_composer_on_untitled_workout_and_writes_its_file() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        assert_eq!(name_row(window).text().as_str(), "Untitled workout");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_name(&workouts).as_deref()
                == Some("Untitled workout")),
            "New workout does not write a workout named Untitled workout"
        );
    });
}

#[test]
fn renaming_saves_the_name_and_an_empty_name_shows_a_message_and_keeps_the_saved_name() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        name_row(window).set_text("Sweet spot");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_name(&workouts).as_deref()
                == Some("Sweet spot")),
            "the new name is not saved"
        );

        name_row(window).set_text("");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, NAME_EMPTY_MESSAGE)
                .is_some()),
            "an empty name shows no message"
        );
        assert_eq!(
            saved_name(&workouts).as_deref(),
            Some("Sweet spot"),
            "an empty name was saved"
        );

        let description = find_entry_rows(window, "Description")
            .into_iter()
            .next()
            .expect("the composer shows a Description row");
        description.set_text("Five by five");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_workouts(&workouts)
                .first()
                .is_some_and(|saved| saved.description == "Five by five")),
            "the new description is not saved"
        );
    });
}

#[test]
fn adding_editing_moving_duplicating_and_deleting_blocks_each_changes_the_file() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_blocks(ui, window, &workouts, &[(100, 300)]);

        target_rows(window)[0].set_text("90");
        duration_rows(window)[0].set_text("10:30");
        wait_for_blocks(ui, window, &workouts, &[(90, 630)]);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_blocks(ui, window, &workouts, &[(90, 630), (100, 300)]);

        target_rows(window)[1].set_text("70");
        wait_for_blocks(ui, window, &workouts, &[(90, 630), (70, 300)]);

        let up = find_buttons_by_tooltip(window, "Move block up");
        let down = find_buttons_by_tooltip(window, "Move block down");
        assert_eq!(up.len(), 2, "each block has a move up button");
        assert!(!up[0].is_sensitive(), "the first block can move up");
        assert!(up[1].is_sensitive(), "the second block cannot move up");
        assert!(down[0].is_sensitive(), "the first block cannot move down");
        assert!(!down[1].is_sensitive(), "the last block can move down");
        click(&down[0]);
        wait_for_blocks(ui, window, &workouts, &[(70, 300), (90, 630)]);

        click(&find_buttons_by_tooltip(window, "Duplicate block")[1]);
        wait_for_blocks(ui, window, &workouts, &[(70, 300), (90, 630), (90, 630)]);

        click(&find_buttons_by_tooltip(window, "Delete block")[1]);
        wait_for_blocks(ui, window, &workouts, &[(70, 300), (90, 630)]);
    });
}

#[test]
fn tapping_a_workout_in_the_library_opens_its_composer_with_its_blocks() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    save(&workouts, &workout(1, "Sweet spot", &[(88, 600)]));
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Sweet spot")
                .is_some()),
            "the library does not list the saved workout"
        );

        let row = find_action_row(window, "Sweet spot").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || name_row_text(window).as_deref()
                == Some("Sweet spot")),
            "tapping the workout does not open its composer"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || target_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "88")),
            "the composer does not show the block's target"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || duration_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "10:00")),
            "the composer does not show the block's duration"
        );
    });
}

/// The mapped back buttons of the header bars. libadwaita gives its back button an icon and no tooltip, so the icon is what identifies it.
fn back_buttons(window: &adw::ApplicationWindow) -> Vec<gtk::Button> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .filter(|button| {
            button.is_mapped() && button.icon_name().as_deref() == Some("go-previous-symbolic")
        })
        .collect()
}

/// The name in the composer's Name row, or None while no composer shows.
fn name_row_text(window: &adw::ApplicationWindow) -> Option<String> {
    find_entry_rows(window, "Name")
        .into_iter()
        .next()
        .map(|row| row.text().to_string())
}

#[test]
fn the_target_watts_follow_the_target_and_a_changed_ftp() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_blocks(ui, window, &workouts, &[(100, 300)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "200 W").is_some()),
            "100 percent of the FTP 200 is not shown as 200 W"
        );

        target_rows(window)[0].set_text("90");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "180 W").is_some()),
            "90 percent of the FTP 200 is not shown as 180 W"
        );

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_button(window, "New workout")
                .is_none()),
            "the library is still shown over the composer"
        );
        choose_preferences(window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ftp_row(window).is_some()),
            "Preferences does not show the FTP"
        );
        ftp_row(window)
            .expect("Preferences has an FTP entry")
            .set_text("250");

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "225 W").is_some()),
            "90 percent of the changed FTP 250 is not shown as 225 W"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_ftp(&folder) == Some(250)),
            "the changed FTP is not saved"
        );
        assert_eq!(
            saved_blocks(&workouts),
            Some(vec![(90, 300)]),
            "the FTP change edited the block"
        );
    });
}

#[test]
fn each_limit_shows_its_message_and_writes_nothing() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_blocks(ui, window, &workouts, &[(100, 300)]);
        let file = only_workout_file(&workouts);

        let target = target_rows(window)[0].clone();
        refused(ui, window, &target, &file, "0", "100", TARGET_MESSAGE);
        refused(ui, window, &target, &file, "301", "100", TARGET_MESSAGE);
        refused(ui, window, &target, &file, "abc", "100", TARGET_MESSAGE);

        let duration = duration_rows(window)[0].clone();
        refused(
            ui,
            window,
            &duration,
            &file,
            "00:00",
            "05:00",
            DURATION_MESSAGE,
        );
        refused(
            ui,
            window,
            &duration,
            &file,
            "361:00",
            "05:00",
            DURATION_MESSAGE,
        );

        let name = name_row(window);
        refused(
            ui,
            window,
            &name,
            &file,
            &"x".repeat(101),
            "Untitled workout",
            NAME_TOO_LONG_MESSAGE,
        );
        refused(
            ui,
            window,
            &name,
            &file,
            "",
            "Untitled workout",
            NAME_EMPTY_MESSAGE,
        );

        // A block of six hours is the whole workout, so a block added after it is refused.
        duration.set_text("360:00");
        wait_for_blocks(ui, window, &workouts, &[(100, 21600)]);
        let before = fs::read(&file).expect("the workout file is readable");
        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        ui.pump_for(SETTLE);
        assert!(
            find_label(window, SIX_HOURS_MESSAGE).is_some(),
            "adding a block past six hours shows no message"
        );
        assert_eq!(
            fs::read(&file).expect("the workout file is readable"),
            before,
            "adding a block past six hours changed the workout file"
        );
        assert_eq!(
            target_rows(window).len(),
            1,
            "adding a block past six hours added a block"
        );
    });
}

#[test]
fn going_back_lists_the_renamed_workout() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        name_row(window).set_text("Sweet spot");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || saved_name(&workouts).as_deref()
                == Some("Sweet spot")),
            "the new name is not saved"
        );

        let back = back_buttons(window);
        assert_eq!(back.len(), 1, "the composer has one Back button");
        click(&back[0]);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Sweet spot")
                .is_some()),
            "the library does not list the renamed workout after Back"
        );
    });
}

#[test]
fn adding_a_ramp_block_shows_its_start_and_end_targets_in_watts() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 600)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || start_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "50")
                && end_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "100")
                && duration_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "10:00")),
            "a new ramp block is not 50 to 100 percent over 10:00"
        );

        let start = first_row(start_rows(window), "Start target");
        let end = first_row(end_rows(window), "End target");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(&start, "100 W").is_some()),
            "50 percent of the FTP 200 is not shown as 100 W beside the start"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(&end, "200 W").is_some()),
            "100 percent of the FTP 200 is not shown as 200 W beside the end"
        );
        assert!(
            find_label(window, "Ramp").is_some(),
            "the ramp block is not labelled Ramp"
        );
    });
}

#[test]
fn editing_the_start_and_end_of_a_ramp_changes_its_watts_and_its_file() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 600)]);

        first_row(start_rows(window), "Start target").set_text("80");
        wait_for_block_list(ui, window, &workouts, &[ramp(80, 100, 600)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(start_rows(window), "Start target"),
                "160 W"
            )
            .is_some()),
            "80 percent of the FTP 200 is not shown as 160 W"
        );

        first_row(end_rows(window), "End target").set_text("120");
        wait_for_block_list(ui, window, &workouts, &[ramp(80, 120, 600)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(end_rows(window), "End target"),
                "240 W"
            )
            .is_some()),
            "120 percent of the FTP 200 is not shown as 240 W"
        );
        assert!(
            find_label(&first_row(start_rows(window), "Start target"), "160 W").is_some(),
            "editing the end changed the start watts"
        );
    });
}

#[test]
fn each_end_of_a_ramp_shows_its_own_limit_message_and_writes_nothing() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 600)]);
        let file = only_workout_file(&workouts);

        let start = first_row(start_rows(window), "Start target");
        refused(ui, window, &start, &file, "0", "80", START_MESSAGE);
        refused(ui, window, &start, &file, "301", "80", START_MESSAGE);
        refused(ui, window, &start, &file, "abc", "80", START_MESSAGE);
        wait_for_block_list(ui, window, &workouts, &[ramp(80, 100, 600)]);

        let end = first_row(end_rows(window), "End target");
        refused(ui, window, &end, &file, "0", "120", END_MESSAGE);
        refused(ui, window, &end, &file, "301", "120", END_MESSAGE);
        refused(ui, window, &end, &file, "abc", "120", END_MESSAGE);
        wait_for_block_list(ui, window, &workouts, &[ramp(80, 120, 600)]);
        assert!(
            find_label(window, START_MESSAGE).is_none(),
            "the end's refusals left the start message showing"
        );
    });
}

#[test]
fn editing_the_duration_of_a_ramp_changes_the_total_time() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 600)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 10:00")
                .is_some()),
            "the composer does not show the ramp's 10:00 as the total time"
        );

        first_row(duration_rows(window), "Duration").set_text("05:00");
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 300)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 5:00")
                .is_some()),
            "shortening the ramp does not shorten the total time"
        );

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[ramp(50, 100, 300), steady(100, 300)],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 10:00")
                .is_some()),
            "the total time does not count the ramp and the steady block together"
        );
    });
}

#[test]
fn a_ramp_among_steady_blocks_can_be_moved_duplicated_and_deleted() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[steady(100, 300)]);
        target_rows(window)[0].set_text("90");
        wait_for_block_list(ui, window, &workouts, &[steady(90, 300)]);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(90, 300), ramp(50, 100, 600)],
        );

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(90, 300), ramp(50, 100, 600), steady(100, 300)],
        );
        target_rows(window)[1].set_text("70");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(90, 300), ramp(50, 100, 600), steady(70, 300)],
        );

        click(&find_buttons_by_tooltip(window, "Move block up")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[ramp(50, 100, 600), steady(90, 300), steady(70, 300)],
        );
        assert_eq!(
            start_rows(window).len(),
            1,
            "the ramp did not move to the top"
        );

        click(&find_buttons_by_tooltip(window, "Duplicate block")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                ramp(50, 100, 600),
                ramp(50, 100, 600),
                steady(90, 300),
                steady(70, 300),
            ],
        );
        assert_eq!(start_rows(window).len(), 2, "the ramp was not duplicated");

        click(&find_buttons_by_tooltip(window, "Delete block")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[ramp(50, 100, 600), steady(90, 300), steady(70, 300)],
        );
        assert_eq!(start_rows(window).len(), 1, "the ramp was not deleted");
    });
}

#[test]
fn the_watts_of_both_ends_of_a_ramp_follow_a_changed_ftp() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 600)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(end_rows(window), "End target"),
                "200 W"
            )
            .is_some()),
            "the end is not shown as 200 W before the FTP changes"
        );

        choose_preferences(window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ftp_row(window).is_some()),
            "Preferences does not show the FTP"
        );
        ftp_row(window)
            .expect("Preferences has an FTP entry")
            .set_text("250");

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(start_rows(window), "Start target"),
                "125 W"
            )
            .is_some()),
            "50 percent of the changed FTP 250 is not shown as 125 W beside the start"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(end_rows(window), "End target"),
                "250 W"
            )
            .is_some()),
            "100 percent of the changed FTP 250 is not shown as 250 W beside the end"
        );
        assert_eq!(
            saved_block_list(&workouts),
            Some(vec![ramp(50, 100, 600)]),
            "the FTP change edited the ramp"
        );
    });
}

#[test]
fn a_restart_reloads_a_saved_ramp_with_its_targets_and_total_time() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 600)]);
        first_row(start_rows(window), "Start target").set_text("80");
        wait_for_block_list(ui, window, &workouts, &[ramp(80, 100, 600)]);
        window.destroy();
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(
                relaunched,
                "Untitled workout"
            )
            .is_some_and(|row| row.subtitle().as_deref() == Some("10:00"))),
            "the library does not list the saved ramp's 10:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || start_rows(relaunched)
                .first()
                .is_some_and(|row| row.text().as_str() == "80")
                && end_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "100")),
            "the reopened composer does not show the saved start 80 and end 100"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                relaunched,
                "Total time 10:00"
            )
            .is_some()),
            "the reopened composer does not show the saved ramp's total time"
        );
    });
}

#[test]
fn adding_an_intervals_block_shows_its_defaults_and_its_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add intervals block")
                .expect("the composer has an Add intervals block button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[intervals(4, 100, 180, 50, 180)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Intervals").is_some()),
            "the intervals block is not labelled Intervals"
        );

        let repetitions = first_row(repetitions_rows(window), "Repetitions");
        let work_target = first_row(work_target_rows(window), "Work target");
        let work_duration = first_row(work_duration_rows(window), "Work duration");
        let rest_target = first_row(rest_target_rows(window), "Rest target");
        let rest_duration = first_row(rest_duration_rows(window), "Rest duration");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || repetitions.text().as_str() == "4"
                && work_target.text().as_str() == "100"
                && work_duration.text().as_str() == "03:00"
                && rest_target.text().as_str() == "50"
                && rest_duration.text().as_str() == "03:00"),
            "a new intervals block is not 4 repetitions of 100 percent for 03:00, then 50 percent for 03:00"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(&work_target, "200 W")
                .is_some()),
            "100 percent of the FTP 200 is not shown as 200 W beside the work target"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(&rest_target, "100 W")
                .is_some()),
            "50 percent of the FTP 200 is not shown as 100 W beside the rest target"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 24:00")
                .is_some()),
            "the intervals block does not show its 24:00 length"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 24:00")
                .is_some()),
            "the composer does not total the intervals block as 24:00"
        );
    });
}

#[test]
fn editing_each_field_of_an_intervals_block_changes_its_file_its_watts_and_its_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add intervals block")
                .expect("the composer has an Add intervals block button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[intervals(4, 100, 180, 50, 180)]);

        first_row(repetitions_rows(window), "Repetitions").set_text("5");
        wait_for_block_rows(ui, window, &workouts, &[intervals(5, 100, 180, 50, 180)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 30:00")
                .is_some()),
            "five repetitions of 6:00 are not shown as a 30:00 block"
        );

        first_row(work_target_rows(window), "Work target").set_text("110");
        wait_for_block_rows(ui, window, &workouts, &[intervals(5, 110, 180, 50, 180)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(work_target_rows(window), "Work target"),
                "220 W"
            )
            .is_some()),
            "110 percent of the FTP 200 is not shown as 220 W"
        );

        first_row(work_duration_rows(window), "Work duration").set_text("02:30");
        wait_for_block_rows(ui, window, &workouts, &[intervals(5, 110, 150, 50, 180)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 27:30")
                .is_some()),
            "five repetitions of 2:30 work and 3:00 rest are not shown as a 27:30 block"
        );

        first_row(rest_target_rows(window), "Rest target").set_text("60");
        wait_for_block_rows(ui, window, &workouts, &[intervals(5, 110, 150, 60, 180)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(rest_target_rows(window), "Rest target"),
                "120 W"
            )
            .is_some()),
            "60 percent of the FTP 200 is not shown as 120 W"
        );

        first_row(rest_duration_rows(window), "Rest duration").set_text("00:00");
        wait_for_block_rows(ui, window, &workouts, &[intervals(5, 110, 150, 60, 0)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 12:30")
                .is_some()),
            "a zero rest does not leave five 2:30 work parts as a 12:30 block"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 12:30")
                .is_some()),
            "the total time does not follow the 12:30 block"
        );
    });
}

#[test]
fn each_limit_of_an_intervals_block_shows_its_message_and_writes_nothing() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add intervals block")
                .expect("the composer has an Add intervals block button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[intervals(4, 100, 180, 50, 180)]);
        let file = only_workout_file(&workouts);

        let repetitions = first_row(repetitions_rows(window), "Repetitions");
        refused(
            ui,
            window,
            &repetitions,
            &file,
            "0",
            "4",
            REPETITIONS_MESSAGE,
        );
        refused(
            ui,
            window,
            &repetitions,
            &file,
            "100",
            "4",
            REPETITIONS_MESSAGE,
        );
        refused(
            ui,
            window,
            &repetitions,
            &file,
            "abc",
            "4",
            REPETITIONS_MESSAGE,
        );

        let work_target = first_row(work_target_rows(window), "Work target");
        refused(
            ui,
            window,
            &work_target,
            &file,
            "0",
            "100",
            WORK_TARGET_MESSAGE,
        );
        refused(
            ui,
            window,
            &work_target,
            &file,
            "301",
            "100",
            WORK_TARGET_MESSAGE,
        );
        refused(
            ui,
            window,
            &work_target,
            &file,
            "abc",
            "100",
            WORK_TARGET_MESSAGE,
        );

        let work_duration = first_row(work_duration_rows(window), "Work duration");
        refused(
            ui,
            window,
            &work_duration,
            &file,
            "0:00",
            "03:00",
            WORK_DURATION_MESSAGE,
        );
        refused(
            ui,
            window,
            &work_duration,
            &file,
            "360:01",
            "03:00",
            WORK_DURATION_MESSAGE,
        );
        refused(
            ui,
            window,
            &work_duration,
            &file,
            "abc",
            "03:00",
            WORK_DURATION_MESSAGE,
        );

        let rest_target = first_row(rest_target_rows(window), "Rest target");
        refused(
            ui,
            window,
            &rest_target,
            &file,
            "0",
            "50",
            REST_TARGET_MESSAGE,
        );
        refused(
            ui,
            window,
            &rest_target,
            &file,
            "301",
            "50",
            REST_TARGET_MESSAGE,
        );
        refused(
            ui,
            window,
            &rest_target,
            &file,
            "abc",
            "50",
            REST_TARGET_MESSAGE,
        );

        let rest_duration = first_row(rest_duration_rows(window), "Rest duration");
        refused(
            ui,
            window,
            &rest_duration,
            &file,
            "361:00",
            "03:00",
            REST_DURATION_MESSAGE,
        );
        refused(
            ui,
            window,
            &rest_duration,
            &file,
            "abc",
            "03:00",
            REST_DURATION_MESSAGE,
        );

        wait_for_block_rows(ui, window, &workouts, &[intervals(4, 100, 180, 50, 180)]);
        assert!(
            find_label(window, WORK_TARGET_MESSAGE).is_none(),
            "the rest's refusals left the work target message showing"
        );
    });
}

#[test]
fn an_intervals_block_longer_than_its_limit_shows_the_block_length_message_and_writes_nothing() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add intervals block")
                .expect("the composer has an Add intervals block button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[intervals(4, 100, 180, 50, 180)]);
        let file = only_workout_file(&workouts);

        let repetitions = first_row(repetitions_rows(window), "Repetitions");
        refused(
            ui,
            window,
            &repetitions,
            &file,
            "99",
            "4",
            BLOCK_TOO_LONG_MESSAGE,
        );

        let work_duration = first_row(work_duration_rows(window), "Work duration");
        refused(
            ui,
            window,
            &work_duration,
            &file,
            "360:00",
            "03:00",
            BLOCK_TOO_LONG_MESSAGE,
        );

        wait_for_block_rows(ui, window, &workouts, &[intervals(4, 100, 180, 50, 180)]);
    });
}

#[test]
fn an_intervals_block_that_passes_six_hours_shows_the_message_and_writes_nothing() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[steady(100, 300)]);
        first_row(duration_rows(window), "Duration").set_text("330:00");
        wait_for_block_list(ui, window, &workouts, &[steady(100, 19800)]);

        click(
            &find_button(window, "Add intervals block")
                .expect("the composer has an Add intervals block button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[steady(100, 19800), intervals(4, 100, 180, 50, 180)],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 5:54:00")
                .is_some()),
            "the steady 5:30:00 and the intervals block are not totalled as 5:54:00"
        );

        let file = only_workout_file(&workouts);
        let repetitions = first_row(repetitions_rows(window), "Repetitions");
        refused(ui, window, &repetitions, &file, "6", "5", SIX_HOURS_MESSAGE);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 6:00:00")
                .is_some()),
            "five repetitions of 6:00 do not total 6:00:00 with the 5:30:00 block"
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[steady(100, 19800), intervals(5, 100, 180, 50, 180)],
        );
    });
}

#[test]
fn the_watts_of_an_intervals_block_follow_a_changed_ftp() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add intervals block")
                .expect("the composer has an Add intervals block button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[intervals(4, 100, 180, 50, 180)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(work_target_rows(window), "Work target"),
                "200 W"
            )
            .is_some()),
            "the work target is not shown as 200 W before the FTP changes"
        );

        choose_preferences(window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ftp_row(window).is_some()),
            "Preferences does not show the FTP"
        );
        ftp_row(window)
            .expect("Preferences has an FTP entry")
            .set_text("250");

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(work_target_rows(window), "Work target"),
                "250 W"
            )
            .is_some()),
            "100 percent of the changed FTP 250 is not shown as 250 W beside the work target"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(rest_target_rows(window), "Rest target"),
                "125 W"
            )
            .is_some()),
            "50 percent of the changed FTP 250 is not shown as 125 W beside the rest target"
        );
        assert_eq!(
            saved_block_list(&workouts),
            Some(vec![intervals(4, 100, 180, 50, 180)]),
            "the FTP change edited the intervals block"
        );
    });
}

#[test]
fn an_intervals_block_among_steady_and_ramp_blocks_can_be_moved_duplicated_and_deleted() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add intervals block")
                .expect("the composer has an Add intervals block button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[intervals(4, 100, 180, 50, 180)]);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[intervals(4, 100, 180, 50, 180), steady(100, 300)],
        );
        target_rows(window)[0].set_text("90");
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[intervals(4, 100, 180, 50, 180), steady(90, 300)],
        );

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                intervals(4, 100, 180, 50, 180),
                steady(90, 300),
                ramp(50, 100, 600),
            ],
        );

        click(&find_buttons_by_tooltip(window, "Move block up")[1]);
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                steady(90, 300),
                intervals(4, 100, 180, 50, 180),
                ramp(50, 100, 600),
            ],
        );
        assert_eq!(
            work_target_rows(window).len(),
            1,
            "the intervals block did not move below the steady block"
        );

        click(&find_buttons_by_tooltip(window, "Duplicate block")[1]);
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                steady(90, 300),
                intervals(4, 100, 180, 50, 180),
                intervals(4, 100, 180, 50, 180),
                ramp(50, 100, 600),
            ],
        );
        assert_eq!(
            work_target_rows(window).len(),
            2,
            "the intervals block was not duplicated"
        );

        click(&find_buttons_by_tooltip(window, "Delete block")[0]);
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                intervals(4, 100, 180, 50, 180),
                intervals(4, 100, 180, 50, 180),
                ramp(50, 100, 600),
            ],
        );

        click(&find_buttons_by_tooltip(window, "Delete block")[2]);
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                intervals(4, 100, 180, 50, 180),
                intervals(4, 100, 180, 50, 180),
            ],
        );
        assert_eq!(
            work_target_rows(window).len(),
            2,
            "deleting the ramp removed an intervals block"
        );
    });
}

#[test]
fn a_restart_reloads_a_saved_intervals_block_with_its_parts_and_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add intervals block")
                .expect("the composer has an Add intervals block button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[intervals(4, 100, 180, 50, 180)]);
        window.destroy();
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(
                relaunched,
                "Untitled workout"
            )
            .is_some_and(|row| row.subtitle().as_deref() == Some("24:00"))),
            "the library does not list the saved intervals block's 24:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || repetitions_rows(relaunched)
                .first()
                .is_some_and(|row| row.text().as_str() == "4")
                && work_target_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "100")),
            "the reopened composer does not show the saved 4 repetitions at 100 percent"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                relaunched,
                "Block length 24:00"
            )
            .is_some()),
            "the reopened composer does not show the saved block length"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                relaunched,
                "Total time 24:00"
            )
            .is_some()),
            "the reopened composer does not show the saved intervals block's total time"
        );
    });
}

#[test]
fn adding_a_free_ride_block_shows_its_duration_and_no_target_or_watts() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add free-ride block")
                .expect("the composer has an Add free-ride block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[free_ride(600)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || duration_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "10:00")),
            "a new free-ride block is not 10:00"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Free ride").is_some()),
            "the free-ride block is not titled Free ride"
        );
        assert!(
            find_label(window, "You choose the effort.").is_some(),
            "the free-ride block does not say that the rider chooses the effort"
        );
        assert!(
            target_rows(window).is_empty()
                && start_rows(window).is_empty()
                && end_rows(window).is_empty(),
            "a free-ride block shows a target field"
        );
        assert!(
            shown_watts(window).is_empty(),
            "a free-ride block shows watts: {:?}",
            shown_watts(window)
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 10:00")
                .is_some()),
            "the composer does not show the free-ride block's 10:00 as the total time"
        );
    });
}

#[test]
fn editing_the_duration_of_a_free_ride_changes_its_file_and_the_total_time() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add free-ride block")
                .expect("the composer has an Add free-ride block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[free_ride(600)]);

        first_row(duration_rows(window), "Duration").set_text("05:00");
        wait_for_block_list(ui, window, &workouts, &[free_ride(300)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 5:00")
                .is_some()),
            "shortening the free-ride block does not shorten the total time"
        );

        let file = only_workout_file(&workouts);
        let duration = first_row(duration_rows(window), "Duration");
        refused(
            ui,
            window,
            &duration,
            &file,
            "00:00",
            "05:00",
            DURATION_MESSAGE,
        );
        refused(
            ui,
            window,
            &duration,
            &file,
            "361:00",
            "05:00",
            DURATION_MESSAGE,
        );
        refused(
            ui,
            window,
            &duration,
            &file,
            "abc",
            "05:00",
            DURATION_MESSAGE,
        );
        wait_for_block_list(ui, window, &workouts, &[free_ride(300)]);

        // A free-ride block of six hours is the whole workout, so one more is refused.
        duration.set_text("360:00");
        wait_for_block_list(ui, window, &workouts, &[free_ride(21600)]);
        let before = fs::read(&file).expect("the workout file is readable");
        click(
            &find_button(window, "Add free-ride block")
                .expect("the composer has an Add free-ride block button"),
        );
        ui.pump_for(SETTLE);
        assert!(
            find_label(window, SIX_HOURS_MESSAGE).is_some(),
            "adding a free-ride block past six hours shows no message"
        );
        assert_eq!(
            fs::read(&file).expect("the workout file is readable"),
            before,
            "adding a free-ride block past six hours changed the workout file"
        );
        assert_eq!(
            duration_rows(window).len(),
            1,
            "adding a free-ride block past six hours added a block"
        );
    });
}

#[test]
fn a_free_ride_among_other_blocks_can_be_moved_duplicated_and_deleted() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[steady(100, 300)]);
        target_rows(window)[0].set_text("90");
        wait_for_block_list(ui, window, &workouts, &[steady(90, 300)]);

        click(
            &find_button(window, "Add free-ride block")
                .expect("the composer has an Add free-ride block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[steady(90, 300), free_ride(600)]);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(90, 300), free_ride(600), steady(100, 300)],
        );
        target_rows(window)[1].set_text("70");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(90, 300), free_ride(600), steady(70, 300)],
        );

        click(&find_buttons_by_tooltip(window, "Move block up")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[free_ride(600), steady(90, 300), steady(70, 300)],
        );
        assert_eq!(
            shown_label_count(window, "Free ride"),
            1,
            "the free-ride block did not move to the top"
        );

        click(&find_buttons_by_tooltip(window, "Duplicate block")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                free_ride(600),
                free_ride(600),
                steady(90, 300),
                steady(70, 300),
            ],
        );
        assert_eq!(
            shown_label_count(window, "Free ride"),
            2,
            "the free-ride block was not duplicated"
        );

        click(&find_buttons_by_tooltip(window, "Delete block")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[free_ride(600), steady(90, 300), steady(70, 300)],
        );
        assert_eq!(
            shown_label_count(window, "Free ride"),
            1,
            "the free-ride block was not deleted"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 20:00")
                .is_some()),
            "the total time does not count the free-ride block with the steady blocks"
        );
    });
}

#[test]
fn a_restart_reloads_a_saved_free_ride_block_with_its_duration_and_total_time() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add free-ride block")
                .expect("the composer has an Add free-ride block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[free_ride(600)]);
        first_row(duration_rows(window), "Duration").set_text("05:00");
        wait_for_block_list(ui, window, &workouts, &[free_ride(300)]);
        window.destroy();
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(
                relaunched,
                "Untitled workout"
            )
            .is_some_and(|row| row.subtitle().as_deref() == Some("5:00"))),
            "the library does not list the saved free-ride block's 5:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || duration_rows(relaunched)
                .first()
                .is_some_and(|row| row.text().as_str() == "05:00")),
            "the reopened composer does not show the saved duration 05:00"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(relaunched, "Free ride")
                .is_some()),
            "the reopened composer does not show the saved block as a free ride"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(relaunched, "Total time 5:00")
                .is_some()),
            "the reopened composer does not show the saved free-ride block's total time"
        );
        assert!(
            shown_watts(relaunched).is_empty(),
            "the reopened free-ride block shows watts"
        );
    });
}

#[test]
fn adding_a_cool_down_shows_its_45_percent_target_and_five_minutes_and_is_labelled_cool_down() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);
        assert_eq!(
            shown_label_count(window, "Cool-down"),
            0,
            "a new workout already shows a cool-down"
        );

        click(
            &find_button(window, "Add cool-down")
                .expect("the composer has an Add cool-down button"),
        );
        wait_for_block_list(ui, window, &workouts, &[cool_down(45, 300)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || target_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "45")
                && duration_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "05:00")),
            "a new cool-down is not 45 percent for 5:00"
        );
        assert_eq!(
            shown_label_count(window, "Cool-down"),
            1,
            "the new block is not labelled Cool-down"
        );
    });
}

#[test]
fn a_cool_down_can_be_edited_moved_duplicated_and_deleted_and_stays_a_cool_down() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add cool-down")
                .expect("the composer has an Add cool-down button"),
        );
        wait_for_block_list(ui, window, &workouts, &[cool_down(45, 300)]);

        target_rows(window)[0].set_text("300");
        wait_for_block_list(ui, window, &workouts, &[cool_down(300, 300)]);
        duration_rows(window)[0].set_text("10:00");
        wait_for_block_list(ui, window, &workouts, &[cool_down(300, 600)]);
        duration_rows(window)[0].set_text("5:00");
        wait_for_block_list(ui, window, &workouts, &[cool_down(300, 300)]);
        target_rows(window)[0].set_text("45");
        wait_for_block_list(ui, window, &workouts, &[cool_down(45, 300)]);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[cool_down(45, 300), steady(100, 300)],
        );

        click(&find_buttons_by_tooltip(window, "Move block down")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), cool_down(45, 300)],
        );
        assert_eq!(
            shown_label_count(window, "Cool-down"),
            1,
            "the cool-down did not keep its label after it moved"
        );

        click(&find_buttons_by_tooltip(window, "Duplicate block")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), cool_down(45, 300), cool_down(45, 300)],
        );
        assert_eq!(
            shown_label_count(window, "Cool-down"),
            2,
            "the duplicated cool-down is not labelled Cool-down"
        );

        click(&find_buttons_by_tooltip(window, "Delete block")[2]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), cool_down(45, 300)],
        );
        assert_eq!(
            shown_label_count(window, "Cool-down"),
            1,
            "the deleted cool-down is still shown"
        );
    });
}

#[test]
fn a_restart_reloads_a_saved_cool_down_with_its_label_and_target() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add cool-down")
                .expect("the composer has an Add cool-down button"),
        );
        wait_for_block_list(ui, window, &workouts, &[cool_down(45, 300)]);
        window.destroy();
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(
                relaunched,
                "Untitled workout"
            )
            .is_some_and(|row| row.subtitle().as_deref() == Some("5:00"))),
            "the library does not list the saved cool-down's 5:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shown_label_count(
                relaunched,
                "Cool-down"
            ) == 1
                && target_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "45")
                && duration_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "05:00")),
            "the reopened composer does not show the saved cool-down as Cool-down at 45 percent for 5:00"
        );
    });
}

#[test]
fn adding_an_active_block_shows_its_75_percent_target_and_five_minutes_and_is_labelled_active() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);
        assert_eq!(
            shown_label_count(window, "Active"),
            0,
            "a new workout already shows an active block"
        );

        click(
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[labelled(Purpose::Active, 75, 300)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || target_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "75")
                && duration_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "05:00")),
            "a new active block is not 75 percent for 5:00"
        );
        assert_eq!(
            shown_label_count(window, "Active"),
            1,
            "the new block is not labelled Active"
        );
    });
}

#[test]
fn adding_a_recovery_block_shows_its_55_percent_target_and_three_minutes_and_is_labelled_recovery()
{
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);
        assert_eq!(
            shown_label_count(window, "Recovery"),
            0,
            "a new workout already shows a recovery block"
        );

        click(
            &find_button(window, "Add recovery block")
                .expect("the composer has an Add recovery block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Recovery, 55, 180)],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || target_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "55")
                && duration_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "03:00")),
            "a new recovery block is not 55 percent for 3:00"
        );
        assert_eq!(
            shown_label_count(window, "Recovery"),
            1,
            "the new block is not labelled Recovery"
        );
    });
}

#[test]
fn an_active_block_can_be_edited_moved_duplicated_and_deleted_and_stays_active() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[labelled(Purpose::Active, 75, 300)]);

        target_rows(window)[0].set_text("300");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 300, 300)],
        );
        duration_rows(window)[0].set_text("10:00");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 300, 600)],
        );
        duration_rows(window)[0].set_text("5:00");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 300, 300)],
        );
        target_rows(window)[0].set_text("75");
        wait_for_block_list(ui, window, &workouts, &[labelled(Purpose::Active, 75, 300)]);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 75, 300), steady(100, 300)],
        );

        click(&find_buttons_by_tooltip(window, "Move block down")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), labelled(Purpose::Active, 75, 300)],
        );
        assert_eq!(
            shown_label_count(window, "Active"),
            1,
            "the active block did not keep its label after it moved"
        );

        click(&find_buttons_by_tooltip(window, "Duplicate block")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                steady(100, 300),
                labelled(Purpose::Active, 75, 300),
                labelled(Purpose::Active, 75, 300),
            ],
        );
        assert_eq!(
            shown_label_count(window, "Active"),
            2,
            "the duplicated active block is not labelled Active"
        );

        click(&find_buttons_by_tooltip(window, "Delete block")[2]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), labelled(Purpose::Active, 75, 300)],
        );
        assert_eq!(
            shown_label_count(window, "Active"),
            1,
            "the deleted active block is still shown"
        );
    });
}

#[test]
fn a_recovery_block_can_be_edited_moved_duplicated_and_deleted_and_stays_recovery() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add recovery block")
                .expect("the composer has an Add recovery block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Recovery, 55, 180)],
        );

        target_rows(window)[0].set_text("300");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Recovery, 300, 180)],
        );
        duration_rows(window)[0].set_text("10:00");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Recovery, 300, 600)],
        );
        duration_rows(window)[0].set_text("3:00");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Recovery, 300, 180)],
        );
        target_rows(window)[0].set_text("55");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Recovery, 55, 180)],
        );

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Recovery, 55, 180), steady(100, 300)],
        );

        click(&find_buttons_by_tooltip(window, "Move block down")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), labelled(Purpose::Recovery, 55, 180)],
        );
        assert_eq!(
            shown_label_count(window, "Recovery"),
            1,
            "the recovery block did not keep its label after it moved"
        );

        click(&find_buttons_by_tooltip(window, "Duplicate block")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                steady(100, 300),
                labelled(Purpose::Recovery, 55, 180),
                labelled(Purpose::Recovery, 55, 180),
            ],
        );
        assert_eq!(
            shown_label_count(window, "Recovery"),
            2,
            "the duplicated recovery block is not labelled Recovery"
        );

        click(&find_buttons_by_tooltip(window, "Delete block")[2]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), labelled(Purpose::Recovery, 55, 180)],
        );
        assert_eq!(
            shown_label_count(window, "Recovery"),
            1,
            "the deleted recovery block is still shown"
        );
    });
}

#[test]
fn a_restart_reloads_a_saved_active_and_recovery_block_with_their_labels_and_targets() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[labelled(Purpose::Active, 75, 300)]);
        click(
            &find_button(window, "Add recovery block")
                .expect("the composer has an Add recovery block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 75, 300),
                labelled(Purpose::Recovery, 55, 180),
            ],
        );
        window.destroy();
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(
                relaunched,
                "Untitled workout"
            )
            .is_some_and(|row| row.subtitle().as_deref() == Some("8:00"))),
            "the library does not list the saved blocks' 8:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shown_label_count(relaunched, "Active")
                == 1
                && shown_label_count(relaunched, "Recovery") == 1
                && target_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "75")
                && target_rows(relaunched)
                    .get(1)
                    .is_some_and(|row| row.text().as_str() == "55")
                && duration_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "05:00")
                && duration_rows(relaunched)
                    .get(1)
                    .is_some_and(|row| row.text().as_str() == "03:00")),
            "the reopened composer does not show the saved active block at 75 percent for 5:00 and the recovery block at 55 percent for 3:00, labelled Active and Recovery"
        );
    });
}

#[test]
fn adding_a_warm_up_shows_its_45_percent_target_and_five_minutes_and_is_labelled_warm_up() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);
        assert_eq!(
            shown_label_count(window, "Warm-up"),
            0,
            "a new workout already shows a warm-up"
        );

        click(&find_button(window, "Add warm-up").expect("the composer has an Add warm-up button"));
        wait_for_block_list(ui, window, &workouts, &[warm_up(45, 300)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || target_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "45")
                && duration_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "05:00")),
            "a new warm-up is not 45 percent for 5:00"
        );
        assert_eq!(
            shown_label_count(window, "Warm-up"),
            1,
            "the new block is not described Warm-up"
        );
    });
}

#[test]
fn a_warm_up_shows_a_target_shape_row_that_starts_steady_and_choosing_rising_makes_it_a_ramp() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(&find_button(window, "Add warm-up").expect("the composer has an Add warm-up button"));
        wait_for_block_list(ui, window, &workouts, &[warm_up(45, 300)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shape_rows(window).len() == 1),
            "the warm-up shows no Target shape row"
        );
        let row = shape_rows(window).remove(0);
        assert_eq!(shape_names(&row), vec!["Steady", "Rising"]);
        assert_eq!(row.selected(), 0, "a steady warm-up does not select Steady");

        row.set_selected(1);
        wait_for_block_list(ui, window, &workouts, &[warm_up_ramp(45, 75, 300)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || {
                start_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "45")
                    && end_rows(window)
                        .first()
                        .is_some_and(|row| row.text().as_str() == "75")
                    && target_rows(window).is_empty()
                    && duration_rows(window)
                        .first()
                        .is_some_and(|row| row.text().as_str() == "05:00")
                    && shape_rows(window)
                        .first()
                        .is_some_and(|row| row.selected() == 1)
            }),
            "a rising warm-up does not show Start target 45, End target 75 and Duration 05:00 with Rising selected"
        );
        assert_eq!(
            shown_label_count(window, "Warm-up"),
            1,
            "the rising warm-up is not described Warm-up"
        );
    });
}

#[test]
fn editing_a_rising_warm_up_changes_its_start_end_and_duration_and_choosing_steady_keeps_the_start()
{
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(&find_button(window, "Add warm-up").expect("the composer has an Add warm-up button"));
        wait_for_block_list(ui, window, &workouts, &[warm_up(45, 300)]);
        shape_rows(window)[0].set_selected(1);
        wait_for_block_list(ui, window, &workouts, &[warm_up_ramp(45, 75, 300)]);

        first_row(start_rows(window), "Start target").set_text("50");
        wait_for_block_list(ui, window, &workouts, &[warm_up_ramp(50, 75, 300)]);
        first_row(end_rows(window), "End target").set_text("90");
        wait_for_block_list(ui, window, &workouts, &[warm_up_ramp(50, 90, 300)]);
        first_row(duration_rows(window), "Duration").set_text("10:00");
        wait_for_block_list(ui, window, &workouts, &[warm_up_ramp(50, 90, 600)]);

        shape_rows(window)[0].set_selected(0);
        wait_for_block_list(ui, window, &workouts, &[warm_up(50, 600)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || target_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "50")
                && start_rows(window).is_empty()
                && duration_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "10:00")),
            "choosing Steady does not show Target 50 for 10:00"
        );
        assert_eq!(
            shown_label_count(window, "Warm-up"),
            1,
            "the steady warm-up is not described Warm-up"
        );
    });
}

#[test]
fn a_rising_warm_up_can_be_moved_duplicated_and_deleted_and_stays_a_rising_warm_up() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(&find_button(window, "Add warm-up").expect("the composer has an Add warm-up button"));
        wait_for_block_list(ui, window, &workouts, &[warm_up(45, 300)]);
        shape_rows(window)[0].set_selected(1);
        wait_for_block_list(ui, window, &workouts, &[warm_up_ramp(45, 75, 300)]);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[warm_up_ramp(45, 75, 300), steady(100, 300)],
        );

        click(&find_buttons_by_tooltip(window, "Move block down")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), warm_up_ramp(45, 75, 300)],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shape_rows(window).len() == 1
                && shape_rows(window)
                    .first()
                    .is_some_and(|row| row.selected() == 1)),
            "the moved warm-up does not keep its Rising shape"
        );

        click(&find_buttons_by_tooltip(window, "Duplicate block")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                steady(100, 300),
                warm_up_ramp(45, 75, 300),
                warm_up_ramp(45, 75, 300),
            ],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shape_rows(window).len() == 2
                && shape_rows(window).iter().all(|row| row.selected() == 1)),
            "the duplicated warm-up is not a rising warm-up"
        );
        assert_eq!(
            shown_label_count(window, "Warm-up"),
            2,
            "the duplicated warm-up is not described Warm-up"
        );

        click(&find_buttons_by_tooltip(window, "Delete block")[2]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), warm_up_ramp(45, 75, 300)],
        );
        assert_eq!(
            shown_label_count(window, "Warm-up"),
            1,
            "the deleted warm-up is still shown"
        );
    });
}

#[test]
fn a_restart_reloads_a_saved_rising_warm_up_as_a_rising_warm_up() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        new_workout(ui, window);

        click(&find_button(window, "Add warm-up").expect("the composer has an Add warm-up button"));
        wait_for_block_list(ui, window, &workouts, &[warm_up(45, 300)]);
        shape_rows(window)[0].set_selected(1);
        wait_for_block_list(ui, window, &workouts, &[warm_up_ramp(45, 75, 300)]);
        window.destroy();
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(
                relaunched,
                "Untitled workout"
            )
            .is_some_and(|row| row.subtitle().as_deref() == Some("5:00"))),
            "the library does not list the saved warm-up's 5:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shown_label_count(relaunched, "Warm-up")
                == 1
                && shape_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.selected() == 1)
                && start_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "45")
                && end_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "75")),
            "the reopened composer does not show the saved warm-up as a Rising warm-up from 45 to 75 percent"
        );
    });
}

#[test]
fn add_ramp_up_and_add_ramp_down_add_ramps_with_their_targets_and_durations() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        click(
            &find_button(window, "Add ramp down")
                .expect("the composer has an Add ramp down button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[ramp(60, 90, 240), ramp(90, 60, 240)],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || start_rows(window)
                .get(1)
                .is_some_and(|row| row.text().as_str() == "90")
                && end_rows(window)
                    .get(1)
                    .is_some_and(|row| row.text().as_str() == "60")
                && duration_rows(window)
                    .get(1)
                    .is_some_and(|row| row.text().as_str() == "04:00")),
            "the ramp down is not 90 to 60 percent over 04:00"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 8:00")
                .is_some()),
            "the two ramps do not make a total time of 8:00"
        );
    });
}

#[test]
fn a_continuous_ramp_block_shows_a_ramp_shape_row_set_to_continuous() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 600)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_shape_rows(window).len() == 1
                && ramp_shape_rows(window)[0].selected() == 0),
            "the new ramp block does not show a Ramp shape row set to Continuous"
        );
        assert!(
            find_label(window, "Continuous").is_some(),
            "the Ramp shape row does not show Continuous"
        );
        assert!(
            find_label(window, "Ramp").is_some(),
            "the continuous ramp block is not labelled Ramp"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 10:00")
                .is_some()),
            "the continuous ramp does not keep its 10:00 total"
        );
    });
}

#[test]
fn choosing_stepped_turns_a_ramp_into_four_steps_that_share_its_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 600)]);
        choose_shape(window, 0, true);
        wait_for_saved(ui, &workouts, &[stepped(50, 100, 4, 150)]);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || steps_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "4")
                && step_duration_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "02:30")
                && start_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "50")
                && end_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "100")
                && duration_rows(window).is_empty()),
            "the stepped ramp does not show 4 steps of 02:30 from 50 to 100 and no Duration row"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Stepped ramp up")
                .is_some()),
            "the stepped ramp is not described as Stepped ramp up"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 10:00")
                .is_some()),
            "the stepped ramp does not show its length of 10:00"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 10:00")
                .is_some()),
            "the stepped ramp does not keep the 10:00 total"
        );
        assert!(
            shown_watts(window).contains(&"100 W".to_string()),
            "50 percent of the FTP 200 is not shown as 100 W beside the stepped start"
        );
    });
}

#[test]
fn the_steps_and_step_duration_of_a_stepped_ramp_are_edited_and_bad_values_are_refused() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 600)]);
        choose_shape(window, 0, true);
        wait_for_saved(ui, &workouts, &[stepped(50, 100, 4, 150)]);

        let file = only_workout_file(&workouts);
        let steps = first_row(steps_rows(window), "Steps");
        refused(ui, window, &steps, &file, "1", "6", STEPS_MESSAGE);
        refused(ui, window, &steps, &file, "100", "6", STEPS_MESSAGE);
        wait_for_saved(ui, &workouts, &[stepped(50, 100, 6, 150)]);

        let step_duration = first_row(step_duration_rows(window), "Step duration");
        refused(
            ui,
            window,
            &step_duration,
            &file,
            "00:00",
            "01:00",
            DURATION_MESSAGE,
        );
        wait_for_saved(ui, &workouts, &[stepped(50, 100, 6, 60)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 6:00")
                .is_some()),
            "the steps and the step duration do not make a total time of 6:00"
        );
    });
}

#[test]
fn a_stepped_ramp_is_described_as_up_down_or_plain_as_its_targets_change() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(50, 100, 600)]);
        choose_shape(window, 0, true);
        wait_for_saved(ui, &workouts, &[stepped(50, 100, 4, 150)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Stepped ramp up")
                .is_some()),
            "a rising stepped ramp is not described as Stepped ramp up"
        );

        first_row(end_rows(window), "End target").set_text("50");
        wait_for_saved(ui, &workouts, &[stepped(50, 50, 4, 150)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Stepped ramp")
                .is_some()),
            "a level stepped ramp is not described as Stepped ramp"
        );

        first_row(start_rows(window), "Start target").set_text("80");
        wait_for_saved(ui, &workouts, &[stepped(80, 50, 4, 150)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Stepped ramp down")
                .is_some()),
            "a falling stepped ramp is not described as Stepped ramp down"
        );
    });
}

#[test]
fn a_stepped_ramp_down_saves_its_steps_and_shows_its_watts_at_the_ftp() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add ramp down")
                .expect("the composer has an Add ramp down button"),
        );
        wait_for_block_list(ui, window, &workouts, &[ramp(90, 60, 240)]);
        choose_shape(window, 0, true);
        wait_for_saved(ui, &workouts, &[stepped(90, 60, 4, 60)]);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || steps_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "4")
                && step_duration_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "01:00")
                && find_label(window, "Stepped ramp down").is_some()),
            "the stepped ramp down does not show 4 steps of 01:00 described as Stepped ramp down"
        );
        assert!(
            shown_watts(window).contains(&"180 W".to_string())
                && shown_watts(window).contains(&"120 W".to_string()),
            "90 and 60 percent of the FTP 200 are not shown as 180 W and 120 W"
        );
    });
}

#[test]
fn choosing_continuous_turns_a_stepped_ramp_back_into_a_ramp_of_the_same_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        choose_shape(window, 0, true);
        wait_for_saved(ui, &workouts, &[stepped(60, 90, 4, 60)]);

        choose_shape(window, 0, false);
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || duration_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "04:00")),
            "the continuous ramp does not show its 04:00 duration again"
        );
    });
}

#[test]
fn a_stepped_ramp_among_steady_blocks_can_be_moved_duplicated_and_deleted() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[steady(100, 300)]);
        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), ramp(50, 100, 600)],
        );
        choose_shape(window, 0, true);
        wait_for_saved(ui, &workouts, &[steady(100, 300), stepped(50, 100, 4, 150)]);

        click(&find_buttons_by_tooltip(window, "Move block up")[1]);
        wait_for_saved(ui, &workouts, &[stepped(50, 100, 4, 150), steady(100, 300)]);
        click(&find_buttons_by_tooltip(window, "Duplicate block")[0]);
        wait_for_saved(
            ui,
            &workouts,
            &[
                stepped(50, 100, 4, 150),
                stepped(50, 100, 4, 150),
                steady(100, 300),
            ],
        );
        click(&find_buttons_by_tooltip(window, "Delete block")[1]);
        wait_for_saved(ui, &workouts, &[stepped(50, 100, 4, 150), steady(100, 300)]);
    });
}

#[test]
fn a_stepped_shape_that_would_pass_six_hours_is_refused_and_the_ramp_stays_continuous() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add steady block")
                .expect("the composer has an Add steady block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[steady(100, 300)]);
        click(
            &find_button(window, "Add ramp block")
                .expect("the composer has an Add ramp block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 300), ramp(50, 100, 600)],
        );
        duration_rows(window)[1].set_text("00:01");
        wait_for_block_list(ui, window, &workouts, &[steady(100, 300), ramp(50, 100, 1)]);
        duration_rows(window)[0].set_text("359:59");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[steady(100, 21599), ramp(50, 100, 1)],
        );

        choose_shape(window, 0, true);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, SIX_HOURS_MESSAGE)
                .is_some()),
            "a stepped shape that passes six hours does not show the six-hour message"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_shape_rows(window)
                .first()
                .is_some_and(|row| row.selected() == 0)),
            "the refused stepped shape does not snap back to Continuous"
        );
        assert_eq!(
            saved_block_list(&workouts),
            Some(vec![steady(100, 21599), ramp(50, 100, 1)]),
            "the refused stepped shape changed the saved workout"
        );
    });
}

#[test]
fn a_ramp_with_a_purpose_shows_no_ramp_shape_row() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    let mut saved = workout(1, "Warm-up ride", &[]);
    saved
        .add_block(
            Block::labelled_ramp(Purpose::WarmUp, 50, 100, 300)
                .expect("a valid labelled ramp block"),
        )
        .expect("room for the block");
    save(&workouts, &saved);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Warm-up ride")
                .is_some()),
            "the library does not list the saved workout"
        );
        let row = find_action_row(window, "Warm-up ride").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                Purpose::WarmUp.label()
            )
            .is_some()),
            "the labelled ramp is not described by its purpose"
        );
        assert!(
            ramp_shape_rows(window).is_empty(),
            "a ramp with a purpose shows a Ramp shape row"
        );
    });
}

#[test]
fn a_restart_reloads_each_ramp_shape_with_its_steps_and_total_time() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        new_workout(ui, window);

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        click(
            &find_button(window, "Add ramp down")
                .expect("the composer has an Add ramp down button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[ramp(60, 90, 240), ramp(90, 60, 240)],
        );
        choose_shape(window, 1, true);
        wait_for_saved(ui, &workouts, &[ramp(60, 90, 240), stepped(90, 60, 4, 60)]);
        window.destroy();
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(
                relaunched,
                "Untitled workout"
            )
            .is_some_and(|row| row.subtitle().as_deref() == Some("8:00"))),
            "the library does not list the saved 8:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_shape_rows(relaunched)
                .iter()
                .map(|row| row.selected())
                .collect::<Vec<_>>()
                == vec![0, 1]),
            "the reopened composer does not show Continuous then Stepped"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || steps_rows(relaunched)
                .first()
                .is_some_and(|row| row.text().as_str() == "4")
                && step_duration_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "01:00")),
            "the reopened composer does not show the stepped ramp's 4 steps of 01:00"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(relaunched, "Total time 8:00")
                .is_some()),
            "the reopened composer does not show the saved total time of 8:00"
        );
    });
}

#[test]
fn adding_a_two_part_pattern_shows_its_defaults_and_its_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-part pattern")
                .expect("the composer has an Add two-part pattern button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(4, &[(90, 180), (55, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Pattern").is_some()),
            "the pattern block is not labelled Pattern"
        );

        let repetitions = first_row(repetitions_rows(window), "Repetitions");
        let first_target = first_row(part_target_rows(window, 1), "Part 1 target");
        let first_duration = first_row(part_duration_rows(window, 1), "Part 1 duration");
        let second_target = first_row(part_target_rows(window, 2), "Part 2 target");
        let second_duration = first_row(part_duration_rows(window, 2), "Part 2 duration");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || repetitions.text().as_str() == "4"
                && first_target.text().as_str() == "90"
                && first_duration.text().as_str() == "03:00"
                && second_target.text().as_str() == "55"
                && second_duration.text().as_str() == "03:00"),
            "a new two-part pattern is not 4 repetitions of 90 percent for 03:00, then 55 percent for 03:00"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(&first_target, "180 W")
                .is_some()),
            "90 percent of the FTP 200 is not shown as 180 W beside Part 1 target"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(&second_target, "110 W")
                .is_some()),
            "55 percent of the FTP 200 is not shown as 110 W beside Part 2 target"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 24:00")
                .is_some()),
            "the pattern block does not show its 24:00 length"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 24:00")
                .is_some()),
            "the composer does not total the pattern block as 24:00"
        );
    });
}

#[test]
fn adding_a_three_part_pattern_shows_its_defaults_and_its_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add three-part pattern")
                .expect("the composer has an Add three-part pattern button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(4, &[(80, 180), (95, 180), (55, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || repetitions_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "4")
                && part_shows(window, 1, "80", "160 W", "03:00")
                && part_shows(window, 2, "95", "190 W", "03:00")
                && part_shows(window, 3, "55", "110 W", "03:00")),
            "a new three-part pattern is not 4 repetitions of 80, 95 and 55 percent for 03:00 each, with watts beside them"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 36:00")
                .is_some()),
            "four repetitions of three 3:00 parts are not shown as a 36:00 block"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 36:00")
                .is_some()),
            "the composer does not total the three-part pattern as 36:00"
        );
    });
}

#[test]
fn editing_each_part_and_the_repetitions_of_a_pattern_changes_its_file_its_watts_and_its_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-part pattern")
                .expect("the composer has an Add two-part pattern button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(4, &[(90, 180), (55, 180)])],
        );

        first_row(part_target_rows(window, 2), "Part 2 target").set_text("70");
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(4, &[(90, 180), (70, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || part_shows(
                window, 2, "70", "140 W", "03:00"
            )),
            "70 percent of the FTP 200 is not shown as 140 W beside Part 2 target"
        );

        first_row(part_duration_rows(window, 1), "Part 1 duration").set_text("02:00");
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(4, &[(90, 120), (70, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 20:00")
                .is_some()),
            "four repetitions of 2:00 and 3:00 parts are not shown as a 20:00 block"
        );

        first_row(repetitions_rows(window), "Repetitions").set_text("2");
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(2, &[(90, 120), (70, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 10:00")
                .is_some()),
            "two repetitions of 5:00 are not shown as a 10:00 block"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 10:00")
                .is_some()),
            "the total time does not follow the 10:00 pattern"
        );
    });
}

#[test]
fn each_limit_of_a_pattern_shows_its_message_and_writes_nothing() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-part pattern")
                .expect("the composer has an Add two-part pattern button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(4, &[(90, 180), (55, 180)])],
        );
        let file = only_workout_file(&workouts);

        refused(
            ui,
            window,
            &first_row(part_target_rows(window, 1), "Part 1 target"),
            &file,
            "0",
            "90",
            "Target must be a whole percent from 1 to 300.",
        );
        refused(
            ui,
            window,
            &first_row(part_duration_rows(window, 2), "Part 2 duration"),
            &file,
            "00:00",
            "03:00",
            "Duration must be mm:ss, from 0:01 to 360:00.",
        );
        refused(
            ui,
            window,
            &first_row(repetitions_rows(window), "Repetitions"),
            &file,
            "0",
            "4",
            "Repetitions must be a whole number from 1 to 99.",
        );
    });
}

#[test]
fn adding_and_removing_parts_keeps_each_watts_with_its_target_and_limits_the_count() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add three-part pattern")
                .expect("the composer has an Add three-part pattern button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(4, &[(80, 180), (95, 180), (55, 180)])],
        );

        click(
            &find_buttons_by_tooltip(window, "Remove part 1")
                .into_iter()
                .next()
                .expect("Part 1 has a Remove part 1 button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(4, &[(95, 180), (55, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || part_shows(
                window, 1, "95", "190 W", "03:00"
            ) && part_shows(
                window, 2, "55", "110 W", "03:00"
            )),
            "after removing part 1 the watts do not stay beside their targets"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !remove_part_buttons(window).is_empty()
                && remove_part_buttons(window)
                    .iter()
                    .all(|button| !button.is_sensitive())),
            "the remove part buttons stay sensitive at 2 parts"
        );

        click(&find_button(window, "Add part").expect("the composer has an Add part button"));
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(4, &[(95, 180), (55, 180), (55, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || part_shows(
                window, 3, "55", "110 W", "03:00"
            )),
            "the added part is not a copy of the last part"
        );

        let mut expected = vec![(95, 180), (55, 180), (55, 180)];
        for _ in 4..=8 {
            click(&find_button(window, "Add part").expect("the composer has an Add part button"));
            let last = *expected.last().expect("a part to copy");
            expected.push(last);
            wait_for_block_rows(ui, window, &workouts, &[pattern(4, &expected)]);
        }
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                "Block length 1:36:00"
            )
            .is_some()),
            "four repetitions of eight 3:00 parts are not shown as a 1:36:00 block"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_button(window, "Add part")
                .is_some_and(|button| !button.is_sensitive())),
            "the Add part button stays sensitive at 8 parts"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || remove_part_buttons(window)
                .iter()
                .all(|button| button.is_sensitive())),
            "the remove part buttons are not sensitive at 8 parts"
        );
    });
}

#[test]
fn a_restart_reloads_a_saved_pattern_with_its_edits_and_total_time() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-part pattern")
                .expect("the composer has an Add two-part pattern button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(4, &[(90, 180), (55, 180)])],
        );
        first_row(part_target_rows(window, 2), "Part 2 target").set_text("70");
        first_row(repetitions_rows(window), "Repetitions").set_text("2");
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[pattern(2, &[(90, 180), (70, 180)])],
        );
        window.destroy();
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(
                relaunched,
                "Untitled workout"
            )
            .is_some_and(|row| row.subtitle().as_deref() == Some("12:00"))),
            "the library does not list the saved pattern's 12:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || repetitions_rows(relaunched)
                .first()
                .is_some_and(|row| row.text().as_str() == "2")
                && part_shows(relaunched, 2, "70", "140 W", "03:00")),
            "the reopened composer does not show the saved 2 repetitions and Part 2 at 70 percent"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                relaunched,
                "Total time 12:00"
            )
            .is_some()),
            "the reopened composer does not show the saved pattern's total time"
        );
    });
}
