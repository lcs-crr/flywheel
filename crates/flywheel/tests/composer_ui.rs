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
use flywheel_core::{Block, PowerTarget, Purpose, StepTarget, WorkoutStep};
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
/// The message of a rest target that is not a whole percent from 1 to 300.
/// The message of a work duration that is not mm:ss from 0:01 to 360:00.
/// The message of a rest duration that is not mm:ss from 0:00 to 360:00.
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

/// The choice each Target shape row shows, in the order of the steps: 0 for Steady and 1 for Rising. Every step with a power target or a ramp has one.
fn shapes_chosen(window: &adw::ApplicationWindow) -> Vec<u32> {
    shape_rows(window)
        .iter()
        .map(adw::ComboRow::selected)
        .collect()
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

// The helpers below build a block as the composer keeps it. Adding a block makes a custom step, and a saved legacy block becomes one when the workout opens, so both give the step the legacy block converts to.

fn cool_down(percent: u32, secs: u32) -> Block {
    Block::labelled_steady(Purpose::CoolDown, percent, secs)
        .expect("a valid cool-down block")
        .into_custom_steps()
}

fn labelled(purpose: Purpose, percent: u32, secs: u32) -> Block {
    Block::labelled_steady(purpose, percent, secs)
        .expect("a valid labelled steady block")
        .into_custom_steps()
}

fn warm_up(percent: u32, secs: u32) -> Block {
    Block::labelled_steady(Purpose::WarmUp, percent, secs)
        .expect("a valid warm-up block")
        .into_custom_steps()
}

fn warm_up_ramp(start: u32, end: u32, secs: u32) -> Block {
    Block::labelled_ramp(Purpose::WarmUp, start, end, secs)
        .expect("a valid warm-up ramp")
        .into_custom_steps()
}

fn ramp(start: u32, end: u32, secs: u32) -> Block {
    Block::ramp(start, end, secs)
        .expect("a valid ramp block")
        .into_custom_steps()
}

fn repeat(repetitions: u32, steps: &[(u32, u32)]) -> Block {
    let steps: Vec<WorkoutStep> = steps
        .iter()
        .enumerate()
        .map(|(index, &(percent, secs))| {
            let target = PowerTarget::percent(percent).expect("a valid target percent");
            WorkoutStep::new(
                format!("Step {}", index + 1),
                StepTarget::Power { target },
                secs,
            )
            .expect("a valid step")
        })
        .collect();
    Block::repeat(repetitions, &steps).expect("a valid repeat block")
}

/// The saved repeat block as its repetitions and each step's percentage target and duration, leaving out step names.
fn saved_repeat_steps(dir: &Path) -> Option<(u32, Vec<(u32, u32)>)> {
    let blocks = saved_block_list(dir)?;
    let [Block::Repeat { repetitions, steps }] = blocks.as_slice() else {
        return None;
    };
    let steps = steps
        .iter()
        .map(|step| match step.target {
            StepTarget::Power {
                target: PowerTarget::Percent { percent },
            } => (percent, step.duration_secs),
            _ => panic!("the repeat block has a step without a single percentage target"),
        })
        .collect();
    Some((*repetitions, steps))
}

/// Waits until the saved file holds one repeat block with these repetitions and steps, and the composer shows one target row per step.
fn wait_for_repeat_steps(
    ui: &Ui,
    window: &adw::ApplicationWindow,
    dir: &Path,
    repetitions: u32,
    steps: &[(u32, u32)],
) {
    let expected = (repetitions, steps.to_vec());
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || saved_repeat_steps(dir)
            == Some(expected.clone())
            && target_rows(window).len() == steps.len()),
        "the saved blocks are {:?}, not one repeat of {repetitions} repetitions with steps {steps:?}",
        saved_block_list(dir)
    );
}

/// The row at `index`, counted from 0, of the rows titled `title`.
fn nth_row(rows: Vec<adw::EntryRow>, index: usize, title: &str) -> adw::EntryRow {
    rows.into_iter()
        .nth(index)
        .unwrap_or_else(|| panic!("the {title} row {} is missing", index + 1))
}

/// Whether step `index`, counted from 0, shows the target `percent`, its `watts` beside the target, and the duration `duration`.
fn step_shows(
    window: &adw::ApplicationWindow,
    index: usize,
    percent: &str,
    watts: &str,
    duration: &str,
) -> bool {
    let target = target_rows(window).into_iter().nth(index);
    let length = duration_rows(window).into_iter().nth(index);
    target.is_some_and(|row| row.text().as_str() == percent && find_label(&row, watts).is_some())
        && length.is_some_and(|row| row.text().as_str() == duration)
}

/// The Remove step buttons of every step shown in the window.
fn remove_step_buttons(window: &adw::ApplicationWindow) -> Vec<gtk::Button> {
    (1..=8)
        .flat_map(|number| find_buttons_by_tooltip(window, &format!("Remove step {number}")))
        .collect()
}

fn free_ride(secs: u32) -> Block {
    Block::free_ride(secs).expect("a valid free-ride block")
}

/// A free-ride block as the composer keeps it: a saved free-ride block opens as a named step with no power target.
fn free_ride_step(secs: u32) -> Block {
    let step =
        WorkoutStep::new("Free ride", StepTarget::FreeRide, secs).expect("a valid free-ride step");
    Block::step(step).expect("a valid step block")
}

/// Taps the library row titled `name`, which opens that workout's composer.
fn open_saved_workout(ui: &Ui, window: &adw::ApplicationWindow, name: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, name).is_some()),
        "the library does not list {name}"
    );
    let row = find_action_row(window, name).expect("the row is listed");
    adw::prelude::ActionRowExt::activate(&row);
}

fn stepped(start: u32, end: u32, steps: u32, step_secs: u32) -> Block {
    Block::stepped_ramp(start, end, steps, step_secs)
        .expect("a valid stepped ramp block")
        .into_custom_steps()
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
fn a_complex_workout_keeps_its_focused_draft_and_touch_actions_after_reflow() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    let mut saved = workout(1, "Adaptive ride", &[]);
    saved.add_block(ramp(90, 60, 300)).expect("the ramp fits");
    saved
        .add_block(repeat(4, &[(110, 30), (55, 60)]))
        .expect("the repeat fits");
    saved.add_block(free_ride(600)).expect("the free ride fits");
    save(&workouts, &saved);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.set_default_size(420, 520);
        window.present();
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.width() == 420
            && window.height() == 520
            && find_action_row(window, "Adaptive ride").is_some()));
        open_saved_workout(ui, window, "Adaptive ride");

        let expected = [
            ramp(90, 60, 300),
            repeat(4, &[(110, 30), (55, 60)]),
            free_ride_step(600),
        ];
        wait_for_block_rows(ui, window, &workouts, &expected);
        let move_up = find_buttons_by_tooltip(window, "Move block up");
        let move_down = find_buttons_by_tooltip(window, "Move block down");
        assert_eq!(move_up.len(), 3, "each block has a Move up button");
        assert_eq!(move_down.len(), 3, "each block has a Move down button");
        let scrolled = move_down[0]
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
            .expect("the composer is in a scrollable viewport");
        assert!(ui.wait_until(SHOWN_DEADLINE, || scrolled.height() > 0));
        let viewport = descendants(&scrolled)
            .into_iter()
            .find_map(|widget| widget.downcast::<gtk::Viewport>().ok())
            .expect("the composer scroller has a viewport");
        let adjustment = scrolled.vadjustment();
        assert!(adjustment.upper() > adjustment.page_size());
        viewport.scroll_to(&move_down[0], None);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || move_down[0]
                .compute_bounds(&scrolled)
                .is_some_and(|bounds| {
                    bounds.y() >= 0.0 && bounds.y() + bounds.height() <= scrolled.height() as f32
                })),
            "the first Move down control cannot be brought into view: {:?}",
            move_down[0].compute_bounds(&scrolled),
        );
        assert!(
            move_up[0]
                .compute_bounds(&scrolled)
                .is_some_and(|bounds| bounds.y() >= 0.0
                    && bounds.y() + bounds.height() <= scrolled.height() as f32),
            "the first block's Move up control is not visible with Move down"
        );
        click(&move_down[0]);
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                repeat(4, &[(110, 30), (55, 60)]),
                ramp(90, 60, 300),
                free_ride_step(600),
            ],
        );
        let move_up = find_buttons_by_tooltip(window, "Move block up");
        assert!(
            move_up[1].is_sensitive(),
            "the reordered block cannot move up"
        );

        let draft = duration_rows(window)[0].clone();
        draft.set_text("00:00");
        let input = descendants(&draft)
            .into_iter()
            .find_map(|widget| widget.downcast::<gtk::Text>().ok())
            .expect("the duration row has an editable text control");
        input.grab_focus();
        assert!(
            input.has_focus(),
            "the duration draft did not receive focus"
        );
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            find_label(window, DURATION_MESSAGE).is_some()
        }));

        window.set_default_size(360, 294);
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.width() == 360
            && window.height() == 294));
        let visible = ui.wait_until(SHOWN_DEADLINE, || {
            input.compute_bounds(&scrolled).is_some_and(|bounds| {
                bounds.y() >= 0.0 && bounds.y() + bounds.height() <= scrolled.height() as f32
            })
        });
        assert!(
            visible,
            "the focused duration field is hidden after shrinking"
        );
        assert!(input.has_focus(), "shrinking the composer moves focus away");

        window.set_default_size(420, 520);
        assert!(ui.wait_until(SHOWN_DEADLINE, || window.width() == 420
            && window.height() == 520));
        assert_eq!(draft.text(), "00:00", "reflow discards the duration draft");
        assert!(ui.wait_until(SHOWN_DEADLINE, || {
            find_label(window, DURATION_MESSAGE).is_some()
        }));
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
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_blocks(ui, window, &workouts, &[(75, 300)]);

        target_rows(window)[0].set_text("90");
        duration_rows(window)[0].set_text("10:30");
        wait_for_blocks(ui, window, &workouts, &[(90, 630)]);

        click(
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_blocks(ui, window, &workouts, &[(90, 630), (75, 300)]);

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
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_blocks(ui, window, &workouts, &[(75, 300)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "150 W").is_some()),
            "75 percent of the FTP 200 is not shown as 150 W"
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
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_blocks(ui, window, &workouts, &[(75, 300)]);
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
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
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

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || start_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "60")
                && end_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "90")
                && duration_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "04:00")),
            "a new ramp block is not 60 to 90 percent over 04:00"
        );

        let start = first_row(start_rows(window), "Start target");
        let end = first_row(end_rows(window), "End target");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(&start, "120 W").is_some()),
            "60 percent of the FTP 200 is not shown as 120 W beside the start"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(&end, "180 W").is_some()),
            "90 percent of the FTP 200 is not shown as 180 W beside the end"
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

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);

        first_row(start_rows(window), "Start target").set_text("80");
        wait_for_block_list(ui, window, &workouts, &[ramp(80, 90, 240)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(start_rows(window), "Start target"),
                "160 W"
            )
            .is_some()),
            "80 percent of the FTP 200 is not shown as 160 W"
        );

        first_row(end_rows(window), "End target").set_text("120");
        wait_for_block_list(ui, window, &workouts, &[ramp(80, 120, 240)]);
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

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        let file = only_workout_file(&workouts);

        let start = first_row(start_rows(window), "Start target");
        refused(ui, window, &start, &file, "0", "80", START_MESSAGE);
        refused(ui, window, &start, &file, "301", "80", START_MESSAGE);
        refused(ui, window, &start, &file, "abc", "80", START_MESSAGE);
        wait_for_block_list(ui, window, &workouts, &[ramp(80, 90, 240)]);

        let end = first_row(end_rows(window), "End target");
        refused(ui, window, &end, &file, "0", "120", END_MESSAGE);
        refused(ui, window, &end, &file, "301", "120", END_MESSAGE);
        refused(ui, window, &end, &file, "abc", "120", END_MESSAGE);
        wait_for_block_list(ui, window, &workouts, &[ramp(80, 120, 240)]);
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

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 4:00")
                .is_some()),
            "the composer does not show the ramp's 4:00 as the total time"
        );

        first_row(duration_rows(window), "Duration").set_text("05:00");
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 300)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 5:00")
                .is_some()),
            "shortening the ramp does not shorten the total time"
        );

        click(
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[ramp(60, 90, 300), labelled(Purpose::Active, 75, 300)],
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
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[labelled(Purpose::Active, 75, 300)]);
        target_rows(window)[0].set_text("90");
        wait_for_block_list(ui, window, &workouts, &[labelled(Purpose::Active, 90, 300)]);

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 90, 300), ramp(60, 90, 240)],
        );

        click(
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 90, 300),
                ramp(60, 90, 240),
                labelled(Purpose::Active, 75, 300),
            ],
        );
        target_rows(window)[1].set_text("70");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 90, 300),
                ramp(60, 90, 240),
                labelled(Purpose::Active, 70, 300),
            ],
        );

        click(&find_buttons_by_tooltip(window, "Move block up")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                ramp(60, 90, 240),
                labelled(Purpose::Active, 90, 300),
                labelled(Purpose::Active, 70, 300),
            ],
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
                ramp(60, 90, 240),
                ramp(60, 90, 240),
                labelled(Purpose::Active, 90, 300),
                labelled(Purpose::Active, 70, 300),
            ],
        );
        assert_eq!(start_rows(window).len(), 2, "the ramp was not duplicated");

        click(&find_buttons_by_tooltip(window, "Delete block")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                ramp(60, 90, 240),
                labelled(Purpose::Active, 90, 300),
                labelled(Purpose::Active, 70, 300),
            ],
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

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(end_rows(window), "End target"),
                "180 W"
            )
            .is_some()),
            "the end is not shown as 180 W before the FTP changes"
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
                "150 W"
            )
            .is_some()),
            "60 percent of the changed FTP 250 is not shown as 150 W beside the start"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                &first_row(end_rows(window), "End target"),
                "225 W"
            )
            .is_some()),
            "90 percent of the changed FTP 250 is not shown as 225 W beside the end"
        );
        assert_eq!(
            saved_block_list(&workouts),
            Some(vec![ramp(60, 90, 240)]),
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

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        first_row(start_rows(window), "Start target").set_text("80");
        wait_for_block_list(ui, window, &workouts, &[ramp(80, 90, 240)]);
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
            .is_some_and(|row| row.subtitle().as_deref() == Some("4:00"))),
            "the library does not list the saved ramp's 4:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || start_rows(relaunched)
                .first()
                .is_some_and(|row| row.text().as_str() == "80")
                && end_rows(relaunched)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "90")),
            "the reopened composer does not show the saved start 80 and end 90"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(relaunched, "Total time 4:00")
                .is_some()),
            "the reopened composer does not show the saved ramp's total time"
        );
    });
}

#[test]
fn adding_a_two_step_repeat_shows_its_defaults_and_its_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Repeated steps")
                .is_some()),
            "the repeat block is not described as Repeated steps"
        );

        let repetitions = first_row(repetitions_rows(window), "Repetitions");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || repetitions.text().as_str() == "4"
                && step_shows(window, 0, "90", "180 W", "03:00")
                && step_shows(window, 1, "55", "110 W", "03:00")),
            "a new two-step repeat is not 4 repetitions of 90 percent for 03:00, then 55 percent for 03:00, with watts beside them"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 24:00")
                .is_some()),
            "the repeat block does not show its 24:00 length"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 24:00")
                .is_some()),
            "the composer does not total the repeat block as 24:00"
        );
    });
}

#[test]
fn editing_each_field_of_a_two_step_repeat_changes_its_file_its_watts_and_its_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);

        target_rows(window)[0].set_text("110");
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[repeat(4, &[(110, 180), (55, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || step_shows(
                window, 0, "110", "220 W", "03:00"
            )),
            "110 percent of the FTP 200 is not shown as 220 W beside the Step 1 target"
        );

        duration_rows(window)[0].set_text("02:30");
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[repeat(4, &[(110, 150), (55, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 22:00")
                .is_some()),
            "four repetitions of 2:30 and 3:00 are not shown as a 22:00 block"
        );

        target_rows(window)[1].set_text("60");
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[repeat(4, &[(110, 150), (60, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || step_shows(
                window, 1, "60", "120 W", "03:00"
            )),
            "60 percent of the FTP 200 is not shown as 120 W beside the Step 2 target"
        );

        duration_rows(window)[1].set_text("01:00");
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(110, 150), (60, 60)])]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 14:00")
                .is_some()),
            "four repetitions of 2:30 and 1:00 are not totalled as 14:00"
        );

        // The Repetitions edit goes last: the composer does not apply it to a repeat block, so this step fails.
        first_row(repetitions_rows(window), "Repetitions").set_text("5");
        wait_for_block_rows(ui, window, &workouts, &[repeat(5, &[(110, 150), (60, 60)])]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 17:30")
                .is_some()),
            "five repetitions of 3.5 minutes are not shown as a 17:30 block"
        );
    });
}

#[test]
fn each_limit_of_a_two_step_repeat_shows_its_message_and_writes_nothing() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);
        let file = only_workout_file(&workouts);

        let first_target = first_row(target_rows(window), "Target");
        refused(ui, window, &first_target, &file, "0", "90", TARGET_MESSAGE);
        refused(
            ui,
            window,
            &first_target,
            &file,
            "301",
            "90",
            TARGET_MESSAGE,
        );
        refused(
            ui,
            window,
            &first_target,
            &file,
            "abc",
            "90",
            TARGET_MESSAGE,
        );

        let second_duration = nth_row(duration_rows(window), 1, "Duration");
        refused(
            ui,
            window,
            &second_duration,
            &file,
            "00:00",
            "03:00",
            DURATION_MESSAGE,
        );
        refused(
            ui,
            window,
            &second_duration,
            &file,
            "360:01",
            "03:00",
            DURATION_MESSAGE,
        );
        refused(
            ui,
            window,
            &second_duration,
            &file,
            "abc",
            "03:00",
            DURATION_MESSAGE,
        );

        // The Repetitions edit goes last: the composer does not apply it to a repeat block, so this step fails.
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

        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);
        assert!(
            find_label(window, TARGET_MESSAGE).is_none(),
            "the duration refusals left the target message showing"
        );
    });
}

#[test]
fn a_two_step_repeat_longer_than_its_limit_shows_the_block_length_message_and_writes_nothing() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);
        let file = only_workout_file(&workouts);

        let first_duration = first_row(duration_rows(window), "Duration");
        refused(
            ui,
            window,
            &first_duration,
            &file,
            "360:00",
            "03:00",
            BLOCK_TOO_LONG_MESSAGE,
        );

        // The Repetitions edit goes last: the composer does not apply it to a repeat block, so this step fails.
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

        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);
    });
}

#[test]
fn a_two_step_repeat_that_passes_six_hours_shows_the_message_and_writes_nothing() {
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
        first_row(duration_rows(window), "Duration").set_text("330:00");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 75, 19800)],
        );

        click(
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 75, 19800),
                repeat(4, &[(90, 180), (55, 180)]),
            ],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 5:54:00")
                .is_some()),
            "the 5:30:00 block and the repeat block are not totalled as 5:54:00"
        );

        let file = only_workout_file(&workouts);
        // Step 1 lasting 5:00 takes the workout past six hours.
        let first_step_duration = nth_row(duration_rows(window), 1, "Duration");
        refused(
            ui,
            window,
            &first_step_duration,
            &file,
            "05:00",
            "03:00",
            SIX_HOURS_MESSAGE,
        );

        // The Repetitions edit goes last: the composer does not apply it to a repeat block, so this step fails.
        let repetitions = first_row(repetitions_rows(window), "Repetitions");
        refused(ui, window, &repetitions, &file, "6", "5", SIX_HOURS_MESSAGE);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 6:00:00")
                .is_some()),
            "five repetitions of a 6:00 cycle do not total 6:00:00 with the 5:30:00 block"
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 75, 19800),
                repeat(5, &[(90, 180), (55, 180)]),
            ],
        );
    });
}

#[test]
fn the_watts_of_a_two_step_repeat_follow_a_changed_ftp() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || step_shows(
                window, 0, "90", "180 W", "03:00"
            )),
            "the Step 1 target is not shown as 180 W before the FTP changes"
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
            ui.wait_until(SHOWN_DEADLINE, || step_shows(
                window, 0, "90", "225 W", "03:00"
            )),
            "90 percent of the changed FTP 250 is not shown as 225 W beside the Step 1 target"
        );
        assert_eq!(
            saved_block_list(&workouts),
            Some(vec![repeat(4, &[(90, 180), (55, 180)])]),
            "the FTP change edited the repeat block"
        );
    });
}

#[test]
fn a_two_step_repeat_among_active_and_ramp_blocks_can_be_moved_duplicated_and_deleted() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);

        click(
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                repeat(4, &[(90, 180), (55, 180)]),
                labelled(Purpose::Active, 75, 300),
            ],
        );
        target_rows(window)[2].set_text("90");
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                repeat(4, &[(90, 180), (55, 180)]),
                labelled(Purpose::Active, 90, 300),
            ],
        );

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                repeat(4, &[(90, 180), (55, 180)]),
                labelled(Purpose::Active, 90, 300),
                ramp(60, 90, 240),
            ],
        );

        click(&find_buttons_by_tooltip(window, "Move block up")[1]);
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 90, 300),
                repeat(4, &[(90, 180), (55, 180)]),
                ramp(60, 90, 240),
            ],
        );
        assert_eq!(
            shown_label_count(window, "Repeated steps"),
            1,
            "the repeat block did not move below the active block"
        );

        click(&find_buttons_by_tooltip(window, "Duplicate block")[1]);
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 90, 300),
                repeat(4, &[(90, 180), (55, 180)]),
                repeat(4, &[(90, 180), (55, 180)]),
                ramp(60, 90, 240),
            ],
        );
        assert_eq!(
            shown_label_count(window, "Repeated steps"),
            2,
            "the repeat block was not duplicated"
        );

        click(&find_buttons_by_tooltip(window, "Delete block")[0]);
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                repeat(4, &[(90, 180), (55, 180)]),
                repeat(4, &[(90, 180), (55, 180)]),
                ramp(60, 90, 240),
            ],
        );

        click(&find_buttons_by_tooltip(window, "Delete block")[2]);
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[
                repeat(4, &[(90, 180), (55, 180)]),
                repeat(4, &[(90, 180), (55, 180)]),
            ],
        );
        assert_eq!(
            shown_label_count(window, "Repeated steps"),
            2,
            "deleting the ramp removed a repeat block"
        );
    });
}

#[test]
fn a_restart_reloads_a_saved_two_step_repeat_with_its_steps_and_length() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        new_workout(ui, window);

        click(
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);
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
            "the library does not list the saved repeat block's 24:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || repetitions_rows(relaunched)
                .first()
                .is_some_and(|row| row.text().as_str() == "4")
                && step_shows(relaunched, 0, "90", "180 W", "03:00")
                && step_shows(relaunched, 1, "55", "110 W", "03:00")),
            "the reopened composer does not show the saved 4 repetitions of 90 and 55 percent"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                relaunched,
                "Total time 24:00"
            )
            .is_some()),
            "the reopened composer does not show the saved repeat block's total time"
        );
    });
}

#[test]
fn a_saved_free_ride_block_shows_its_duration_and_no_target_or_watts() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    let mut saved = workout(1, "Free ride workout", &[]);
    saved.add_block(free_ride(600)).expect("room for the block");
    save(&workouts, &saved);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        open_saved_workout(ui, window, "Free ride workout");
        wait_for_block_list(ui, window, &workouts, &[free_ride_step(600)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || duration_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "10:00")),
            "the saved free-ride block is not 10:00"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Free ride").is_some()),
            "the free-ride block is not labelled Free ride"
        );
        assert!(
            find_button(window, "Add free-ride block").is_none(),
            "the composer still has an Add free-ride block button"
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
    let mut saved = workout(1, "Free ride workout", &[]);
    saved.add_block(free_ride(600)).expect("room for the block");
    save(&workouts, &saved);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        open_saved_workout(ui, window, "Free ride workout");
        wait_for_block_list(ui, window, &workouts, &[free_ride_step(600)]);

        first_row(duration_rows(window), "Duration").set_text("05:00");
        wait_for_block_list(ui, window, &workouts, &[free_ride_step(300)]);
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
        wait_for_block_list(ui, window, &workouts, &[free_ride_step(300)]);

        // A free-ride block of six hours is the whole workout, so one more block is refused.
        duration.set_text("360:00");
        wait_for_block_list(ui, window, &workouts, &[free_ride_step(21600)]);
        let before = fs::read(&file).expect("the workout file is readable");
        click(
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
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
            duration_rows(window).len(),
            1,
            "adding a block past six hours added a block"
        );
    });
}

#[test]
fn a_free_ride_among_other_blocks_can_be_moved_duplicated_and_deleted() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    let mut saved = workout(1, "Free ride workout", &[]);
    saved.add_block(free_ride(600)).expect("room for the block");
    save(&workouts, &saved);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        open_saved_workout(ui, window, "Free ride workout");
        wait_for_block_list(ui, window, &workouts, &[free_ride_step(600)]);

        click(
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[free_ride_step(600), labelled(Purpose::Active, 75, 300)],
        );
        target_rows(window)[0].set_text("90");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[free_ride_step(600), labelled(Purpose::Active, 90, 300)],
        );

        click(
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                free_ride_step(600),
                labelled(Purpose::Active, 90, 300),
                labelled(Purpose::Active, 75, 300),
            ],
        );
        target_rows(window)[1].set_text("70");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                free_ride_step(600),
                labelled(Purpose::Active, 90, 300),
                labelled(Purpose::Active, 70, 300),
            ],
        );

        click(&find_buttons_by_tooltip(window, "Move block down")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 90, 300),
                free_ride_step(600),
                labelled(Purpose::Active, 70, 300),
            ],
        );
        click(&find_buttons_by_tooltip(window, "Move block up")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                free_ride_step(600),
                labelled(Purpose::Active, 90, 300),
                labelled(Purpose::Active, 70, 300),
            ],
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
                free_ride_step(600),
                free_ride_step(600),
                labelled(Purpose::Active, 90, 300),
                labelled(Purpose::Active, 70, 300),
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
            &[
                free_ride_step(600),
                labelled(Purpose::Active, 90, 300),
                labelled(Purpose::Active, 70, 300),
            ],
        );
        assert_eq!(
            shown_label_count(window, "Free ride"),
            1,
            "the free-ride block was not deleted"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 20:00")
                .is_some()),
            "the total time does not count the free-ride block with the other blocks"
        );
    });
}

#[test]
fn a_restart_reloads_a_saved_free_ride_block_with_its_duration_and_total_time() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    let mut saved = workout(1, "Free ride workout", &[]);
    saved.add_block(free_ride(300)).expect("room for the block");
    save(&workouts, &saved);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        open_saved_workout(ui, window, "Free ride workout");
        wait_for_block_list(ui, window, &workouts, &[free_ride_step(300)]);
        window.destroy();
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(
                relaunched,
                "Free ride workout"
            )
            .is_some_and(|row| row.subtitle().as_deref() == Some("5:00"))),
            "the library does not list the saved free-ride block's 5:00 total"
        );
        open_saved_workout(ui, relaunched, "Free ride workout");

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
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[cool_down(45, 300), labelled(Purpose::Active, 75, 300)],
        );

        click(&find_buttons_by_tooltip(window, "Move block down")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 75, 300), cool_down(45, 300)],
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
            &[
                labelled(Purpose::Active, 75, 300),
                cool_down(45, 300),
                cool_down(45, 300),
            ],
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
            &[labelled(Purpose::Active, 75, 300), cool_down(45, 300)],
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
            &find_button(window, "Add recovery").expect("the composer has an Add recovery button"),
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
            &find_button(window, "Add cool-down")
                .expect("the composer has an Add cool-down button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 75, 300), cool_down(45, 300)],
        );

        click(&find_buttons_by_tooltip(window, "Move block down")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[cool_down(45, 300), labelled(Purpose::Active, 75, 300)],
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
                cool_down(45, 300),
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
            &[cool_down(45, 300), labelled(Purpose::Active, 75, 300)],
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
            &find_button(window, "Add recovery").expect("the composer has an Add recovery button"),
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
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Recovery, 55, 180),
                labelled(Purpose::Active, 75, 300),
            ],
        );

        click(&find_buttons_by_tooltip(window, "Move block down")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 75, 300),
                labelled(Purpose::Recovery, 55, 180),
            ],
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
                labelled(Purpose::Active, 75, 300),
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
            &[
                labelled(Purpose::Active, 75, 300),
                labelled(Purpose::Recovery, 55, 180),
            ],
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
            &find_button(window, "Add recovery").expect("the composer has an Add recovery button"),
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
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                warm_up_ramp(45, 75, 300),
                labelled(Purpose::Active, 75, 300),
            ],
        );

        click(&find_buttons_by_tooltip(window, "Move block down")[0]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 75, 300),
                warm_up_ramp(45, 75, 300),
            ],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shapes_chosen(window) == [0, 1]),
            "the moved warm-up does not keep its Rising shape beside the Steady active block"
        );

        click(&find_buttons_by_tooltip(window, "Duplicate block")[1]);
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[
                labelled(Purpose::Active, 75, 300),
                warm_up_ramp(45, 75, 300),
                warm_up_ramp(45, 75, 300),
            ],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shapes_chosen(window) == [0, 1, 1]),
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
            &[
                labelled(Purpose::Active, 75, 300),
                warm_up_ramp(45, 75, 300),
            ],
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

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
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
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 4:00")
                .is_some()),
            "the continuous ramp does not keep its 4:00 total"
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

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        choose_shape(window, 0, true);
        wait_for_saved(ui, &workouts, &[stepped(60, 90, 4, 60)]);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || steps_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "4")
                && step_duration_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "01:00")
                && start_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "60")
                && end_rows(window)
                    .first()
                    .is_some_and(|row| row.text().as_str() == "90")
                && duration_rows(window).is_empty()),
            "the stepped ramp does not show 4 steps of 01:00 from 60 to 90 and no Duration row"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Ramp").is_some()),
            "the stepped ramp is not headed by its step name Ramp"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 4:00")
                .is_some()),
            "the stepped ramp does not keep the 4:00 total"
        );
        assert!(
            shown_watts(window).contains(&"120 W".to_string()),
            "60 percent of the FTP 200 is not shown as 120 W beside the stepped start"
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

        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 240)]);
        choose_shape(window, 0, true);
        wait_for_saved(ui, &workouts, &[stepped(60, 90, 4, 60)]);

        let file = only_workout_file(&workouts);
        let steps = first_row(steps_rows(window), "Steps");
        refused(ui, window, &steps, &file, "1", "6", STEPS_MESSAGE);
        refused(ui, window, &steps, &file, "100", "6", STEPS_MESSAGE);
        wait_for_saved(ui, &workouts, &[stepped(60, 90, 6, 60)]);

        let step_duration = first_row(step_duration_rows(window), "Step duration");
        refused(
            ui,
            window,
            &step_duration,
            &file,
            "00:00",
            "00:30",
            DURATION_MESSAGE,
        );
        wait_for_saved(ui, &workouts, &[stepped(60, 90, 6, 30)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 3:00")
                .is_some()),
            "the steps and the step duration do not make a total time of 3:00"
        );
    });
}

#[test]
fn choosing_stepped_on_a_ramp_that_four_stages_do_not_divide_rounds_each_stage_down() {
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
        duration_rows(window)[0].set_text("04:10");
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 250)]);
        choose_shape(window, 0, true);
        wait_for_saved(ui, &workouts, &[stepped(60, 90, 4, 62)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 4:08")
                .is_some()),
            "four stages of 1:02 do not total 4:08"
        );

        // A ramp of five seconds gets stages of two, so the step still lasts five seconds at least.
        choose_shape(window, 0, false);
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 248)]);
        duration_rows(window)[0].set_text("00:05");
        wait_for_block_list(ui, window, &workouts, &[ramp(60, 90, 5)]);
        choose_shape(window, 0, true);
        wait_for_saved(ui, &workouts, &[stepped(60, 90, 4, 2)]);
    });
}

#[test]
fn a_stepped_ramp_keeps_the_name_of_its_step_as_its_targets_change() {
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
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Ramp").is_some()),
            "a rising stepped ramp is not headed by its step name"
        );

        first_row(end_rows(window), "End target").set_text("60");
        wait_for_saved(ui, &workouts, &[stepped(60, 60, 4, 60)]);
        first_row(start_rows(window), "Start target").set_text("80");
        wait_for_saved(ui, &workouts, &[stepped(80, 60, 4, 60)]);
        // The heading is the step's name, which the targets do not change.
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Ramp").is_some()),
            "a falling stepped ramp is not headed by its step name"
        );
        for described in ["Stepped ramp up", "Stepped ramp down", "Stepped ramp"] {
            assert!(
                find_label(window, described).is_none(),
                "a stepped ramp step is headed {described:?}, not by its own name"
            );
        }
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
                && find_label(window, "Ramp").is_some()),
            "the stepped ramp down does not show 4 steps of 01:00 headed by its step name Ramp"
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
            &find_button(window, "Add active block")
                .expect("the composer has an Add active block button"),
        );
        wait_for_block_list(ui, window, &workouts, &[labelled(Purpose::Active, 75, 300)]);
        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 75, 300), ramp(60, 90, 240)],
        );
        choose_shape(window, 0, true);
        wait_for_saved(
            ui,
            &workouts,
            &[labelled(Purpose::Active, 75, 300), stepped(60, 90, 4, 60)],
        );

        click(&find_buttons_by_tooltip(window, "Move block up")[1]);
        wait_for_saved(
            ui,
            &workouts,
            &[stepped(60, 90, 4, 60), labelled(Purpose::Active, 75, 300)],
        );
        click(&find_buttons_by_tooltip(window, "Duplicate block")[0]);
        wait_for_saved(
            ui,
            &workouts,
            &[
                stepped(60, 90, 4, 60),
                stepped(60, 90, 4, 60),
                labelled(Purpose::Active, 75, 300),
            ],
        );
        click(&find_buttons_by_tooltip(window, "Delete block")[1]);
        wait_for_saved(
            ui,
            &workouts,
            &[stepped(60, 90, 4, 60), labelled(Purpose::Active, 75, 300)],
        );
    });
}

#[test]
fn a_stepped_ramp_that_would_pass_six_hours_is_refused_and_the_file_keeps_its_bytes() {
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
        click(&find_button(window, "Add ramp up").expect("the composer has an Add ramp up button"));
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 75, 300), ramp(60, 90, 240)],
        );
        duration_rows(window)[1].set_text("00:08");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 75, 300), ramp(60, 90, 8)],
        );
        duration_rows(window)[0].set_text("359:52");
        wait_for_block_list(
            ui,
            window,
            &workouts,
            &[labelled(Purpose::Active, 75, 21592), ramp(60, 90, 8)],
        );

        // Choosing Stepped keeps the ramp's length, so a workout that fills six hours exactly stays valid.
        choose_shape(window, 0, true);
        wait_for_saved(
            ui,
            &workouts,
            &[labelled(Purpose::Active, 75, 21592), stepped(60, 90, 4, 2)],
        );
        assert!(
            find_label(window, SIX_HOURS_MESSAGE).is_none(),
            "the stepped shape shows the six-hour message although it keeps the ramp's length"
        );

        // A fifth stage of the same length takes the workout past six hours.
        let file = only_workout_file(&workouts);
        let steps = first_row(steps_rows(window), "Steps");
        refused(ui, window, &steps, &file, "5", "4", SIX_HOURS_MESSAGE);
        assert_eq!(
            saved_block_list(&workouts),
            Some(vec![
                labelled(Purpose::Active, 75, 21592),
                stepped(60, 90, 4, 2)
            ]),
            "the refused stage count changed the saved workout"
        );
    });
}

#[test]
fn a_warm_up_ramp_shows_the_ramp_shape_row_like_any_other_ramp() {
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
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Warm-up").is_some()),
            "the warm-up ramp is not headed by its name"
        );
        // The rows follow what the step targets, not what it is called.
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || shapes_chosen(window) == [1]
                && ramp_shape_rows(window)
                    .iter()
                    .map(adw::ComboRow::selected)
                    .collect::<Vec<_>>()
                    == [0]),
            "a warm-up ramp does not show a Rising target shape and a Continuous ramp shape"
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
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Repeated steps")
                .is_some()),
            "the repeat block is not described as Repeated steps"
        );

        let repetitions = first_row(repetitions_rows(window), "Repetitions");
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || repetitions.text().as_str() == "4"
                && step_shows(window, 0, "90", "180 W", "03:00")
                && step_shows(window, 1, "55", "110 W", "03:00")),
            "a new two-step repeat is not 4 repetitions of 90 percent for 03:00, then 55 percent for 03:00, with watts beside them"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 24:00")
                .is_some()),
            "the repeat block does not show its 24:00 length"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 24:00")
                .is_some()),
            "the composer does not total the repeat block as 24:00"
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
            &find_button(window, "Add three-step repeat")
                .expect("the composer has an Add three-step repeat button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[repeat(4, &[(80, 180), (95, 180), (55, 180)])],
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || repetitions_rows(window)
                .first()
                .is_some_and(|row| row.text().as_str() == "4")
                && step_shows(window, 0, "80", "160 W", "03:00")
                && step_shows(window, 1, "95", "190 W", "03:00")
                && step_shows(window, 2, "55", "110 W", "03:00")),
            "a new three-step repeat is not 4 repetitions of 80, 95 and 55 percent for 03:00 each, with watts beside them"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 36:00")
                .is_some()),
            "four repetitions of three 3:00 steps are not shown as a 36:00 block"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 36:00")
                .is_some()),
            "the composer does not total the three-step repeat as 36:00"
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
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);

        target_rows(window)[1].set_text("70");
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (70, 180)])]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || step_shows(
                window, 1, "70", "140 W", "03:00"
            )),
            "70 percent of the FTP 200 is not shown as 140 W beside the Step 2 target"
        );

        duration_rows(window)[0].set_text("02:00");
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 120), (70, 180)])]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 20:00")
                .is_some()),
            "four repetitions of 2:00 and 3:00 steps are not shown as a 20:00 block"
        );

        // The Repetitions edit goes last: the composer does not apply it to a repeat block, so this step fails.
        first_row(repetitions_rows(window), "Repetitions").set_text("2");
        wait_for_block_rows(ui, window, &workouts, &[repeat(2, &[(90, 120), (70, 180)])]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Block length 10:00")
                .is_some()),
            "two repetitions of 5:00 are not shown as a 10:00 block"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, "Total time 10:00")
                .is_some()),
            "the total time does not follow the 10:00 repeat block"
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
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);
        let file = only_workout_file(&workouts);

        refused(
            ui,
            window,
            &first_row(target_rows(window), "Target"),
            &file,
            "0",
            "90",
            TARGET_MESSAGE,
        );
        refused(
            ui,
            window,
            &nth_row(duration_rows(window), 1, "Duration"),
            &file,
            "00:00",
            "03:00",
            DURATION_MESSAGE,
        );

        // The Repetitions edit goes last: the composer does not apply it to a repeat block, so this step fails.
        refused(
            ui,
            window,
            &first_row(repetitions_rows(window), "Repetitions"),
            &file,
            "0",
            "4",
            REPETITIONS_MESSAGE,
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
            &find_button(window, "Add three-step repeat")
                .expect("the composer has an Add three-step repeat button"),
        );
        wait_for_block_rows(
            ui,
            window,
            &workouts,
            &[repeat(4, &[(80, 180), (95, 180), (55, 180)])],
        );

        click(
            &find_buttons_by_tooltip(window, "Remove step 1")
                .into_iter()
                .next()
                .expect("Step 1 has a Remove step 1 button"),
        );
        wait_for_repeat_steps(ui, window, &workouts, 4, &[(95, 180), (55, 180)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || step_shows(
                window, 0, "95", "190 W", "03:00"
            ) && step_shows(
                window, 1, "55", "110 W", "03:00"
            )),
            "after removing step 1 the watts do not stay beside their targets"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !remove_step_buttons(window).is_empty()
                && remove_step_buttons(window)
                    .iter()
                    .all(|button| !button.is_sensitive())),
            "the remove step buttons are still sensitive at 2 steps"
        );

        click(&find_button(window, "Add step").expect("the composer has an Add step button"));
        wait_for_repeat_steps(ui, window, &workouts, 4, &[(95, 180), (55, 180), (55, 180)]);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || step_shows(
                window, 2, "55", "110 W", "03:00"
            )),
            "the added step is not a copy of the last step"
        );

        let mut expected = vec![(95, 180), (55, 180), (55, 180)];
        for _ in 4..=8 {
            click(&find_button(window, "Add step").expect("the composer has an Add step button"));
            let last = *expected.last().expect("a step to copy");
            expected.push(last);
            wait_for_repeat_steps(ui, window, &workouts, 4, &expected);
        }
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                window,
                "Block length 1:36:00"
            )
            .is_some()),
            "four repetitions of eight 3:00 steps are not shown as a 1:36:00 block"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_button(window, "Add step")
                .is_some_and(|button| !button.is_sensitive())),
            "the Add step button stays sensitive at 8 steps"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || remove_step_buttons(window)
                .iter()
                .all(|button| button.is_sensitive())),
            "the remove step buttons are not sensitive at 8 steps"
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
            &find_button(window, "Add two-step repeat")
                .expect("the composer has an Add two-step repeat button"),
        );
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 180), (55, 180)])]);
        target_rows(window)[1].set_text("70");
        duration_rows(window)[0].set_text("02:00");
        wait_for_block_rows(ui, window, &workouts, &[repeat(4, &[(90, 120), (70, 180)])]);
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
            .is_some_and(|row| row.subtitle().as_deref() == Some("20:00"))),
            "the library does not list the saved pattern's 20:00 total"
        );
        let row = find_action_row(relaunched, "Untitled workout").expect("the row is listed");
        adw::prelude::ActionRowExt::activate(&row);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || repetitions_rows(relaunched)
                .first()
                .is_some_and(|row| row.text().as_str() == "4")
                && step_shows(relaunched, 0, "90", "180 W", "02:00")
                && step_shows(relaunched, 1, "70", "140 W", "03:00")),
            "the reopened composer does not show the saved 4 repetitions, the edited 02:00 Step 1 and Step 2 at 70 percent"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(
                relaunched,
                "Total time 20:00"
            )
            .is_some()),
            "the reopened composer does not show the saved pattern's total time"
        );
    });
}
