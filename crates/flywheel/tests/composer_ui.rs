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
    click, descendants, find_action_row, find_button, find_buttons_by_tooltip, find_entry_rows,
    find_label,
};
use flywheel_core::Block;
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

fn ramp(start: u32, end: u32, secs: u32) -> Block {
    Block::ramp(start, end, secs).expect("a valid ramp block")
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
