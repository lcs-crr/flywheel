// Runs the composer under Broadway: a new workout, renaming it, the steady blocks and their order, the limit messages, and the target watts that follow the FTP.

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use adw::prelude::*;
use common::app::{
    SHOWN_DEADLINE, choose_preferences, ftp_row, launch, only_workout_file, save, saved_blocks,
    saved_ftp, saved_workouts, workout, workouts_path, write_valid_settings,
};
use common::ui::{Ui, run};
use common::widgets::{
    click, descendants, find_action_row, find_button, find_buttons_by_tooltip, find_entry_rows,
    find_label,
};
use relm4::ComponentController;
use tempfile::TempDir;

/// The message of a target that is not a whole percent from 1 to 300.
const TARGET_MESSAGE: &str = "Target must be a whole percent from 1 to 300.";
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

        click(&find_button(window, "Add block").expect("the composer has an Add block button"));
        wait_for_blocks(ui, window, &workouts, &[(100, 300)]);

        target_rows(window)[0].set_text("90");
        duration_rows(window)[0].set_text("10:30");
        wait_for_blocks(ui, window, &workouts, &[(90, 630)]);

        click(&find_button(window, "Add block").expect("the composer has an Add block button"));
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

        click(&find_button(window, "Add block").expect("the composer has an Add block button"));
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

        click(&find_button(window, "Add block").expect("the composer has an Add block button"));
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
        click(&find_button(window, "Add block").expect("the composer has an Add block button"));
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
