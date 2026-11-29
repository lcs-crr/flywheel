// Runs the workout profile chart in the composer under Broadway: it is there, it reads its summary as the blocks and the FTP change, and it opens the extreme workouts.

mod common;

use adw::prelude::*;
use common::app::{
    SHOWN_DEADLINE, choose_preferences, ftp_row, launch, save, workouts_path, write_valid_settings,
};
use common::ui::{Ui, run};
use common::widgets::{
    click, descendants, find_action_row, find_button, find_buttons_by_tooltip, find_entry_rows,
};
use flywheel_core::{Block, Workout};
use relm4::ComponentController;
use tempfile::TempDir;
use uuid::Uuid;

/// What the profile chart reads out for a workout without blocks.
const EMPTY: &str = "Empty workout. Add a block to see its profile.";

/// The profile chart: the widget on screen that carries a summary property.
fn chart(window: &adw::ApplicationWindow) -> Option<gtk::Widget> {
    descendants(window)
        .into_iter()
        .find(|widget| widget.has_property("summary") && widget.is_mapped())
}

/// The sentence the profile chart reads out, or None while no chart is on screen.
fn summary(window: &adw::ApplicationWindow) -> Option<String> {
    chart(window).map(|chart| chart.property::<String>("summary"))
}

fn target_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Target")
}

fn duration_rows(window: &adw::ApplicationWindow) -> Vec<adw::EntryRow> {
    find_entry_rows(window, "Duration")
}

/// Waits until the profile chart reads `expected`.
fn wait_for_summary(ui: &Ui, window: &adw::ApplicationWindow, expected: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || summary(window).as_deref()
            == Some(expected)),
        "the profile reads {:?}, not {expected:?}",
        summary(window)
    );
}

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

fn add_block(window: &adw::ApplicationWindow, label: &str) {
    click(
        &find_button(window, label).unwrap_or_else(|| panic!("the composer has no {label} button")),
    );
}

#[test]
fn the_composer_shows_a_profile_chart_that_reads_empty_for_a_new_workout() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || summary(window).is_some()),
            "the composer shows no workout profile"
        );
        wait_for_summary(ui, window, EMPTY);
        let chart = chart(window).expect("the profile is shown");
        assert!(!chart.is_focusable(), "the profile can take keyboard focus");
        assert_eq!(
            chart.accessible_role(),
            gtk::AccessibleRole::Img,
            "the profile is not an image to screen readers"
        );
    });
}

#[test]
fn each_kind_of_block_changes_the_summary_the_composer_shows() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    // The composer has no free-ride choice any more, so the free ride is seeded in a saved file and the other kinds are added to it.
    let mut kinds = Workout::with_id(Uuid::from_u128(3), "Kinds").expect("the name is valid");
    kinds
        .add_block(Block::free_ride(600).expect("the block is valid"))
        .expect("the block fits");
    save(&workouts, &kinds);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Kinds")
                .is_some()),
            "the library does not list the workout"
        );
        adw::prelude::ActionRowExt::activate(
            &find_action_row(window, "Kinds").expect("the row is listed"),
        );
        wait_for_summary(
            ui,
            window,
            "Workout of 10:00 in 1 block. Block 1: Free ride, 10:00 at no target.",
        );

        add_block(window, "Add active block");
        wait_for_summary(
            ui,
            window,
            "Workout of 15:00 in 2 blocks. Block 1: Free ride, 10:00 at no target. Block 2: active, 5:00 at 75% (150 W).",
        );

        add_block(window, "Add ramp up");
        wait_for_summary(
            ui,
            window,
            "Workout of 19:00 in 3 blocks. Block 1: Free ride, 10:00 at no target. Block 2: active, 5:00 at 75% (150 W). Block 3: ramp, 4:00 from 60% (120 W) to 90% (180 W).",
        );

        add_block(window, "Add two-step repeat");
        wait_for_summary(
            ui,
            window,
            "Workout of 43:00 in 4 blocks. Block 1: Free ride, 10:00 at no target. Block 2: active, 5:00 at 75% (150 W). Block 3: ramp, 4:00 from 60% (120 W) to 90% (180 W). Block 4: 4 times, Step 1, 3:00 at 90% (180 W) then Step 2, 3:00 at 55% (110 W).",
        );
    });
}

#[test]
fn editing_the_target_and_the_duration_of_a_block_changes_the_summary() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        add_block(window, "Add active block");
        wait_for_summary(
            ui,
            window,
            "Workout of 5:00 in 1 block. Block 1: active, 5:00 at 75% (150 W).",
        );

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !target_rows(window).is_empty()),
            "the composer shows no target row"
        );
        target_rows(window)[0].set_text("90");
        wait_for_summary(
            ui,
            window,
            "Workout of 5:00 in 1 block. Block 1: active, 5:00 at 90% (180 W).",
        );

        duration_rows(window)[0].set_text("10:30");
        wait_for_summary(
            ui,
            window,
            "Workout of 10:30 in 1 block. Block 1: active, 10:30 at 90% (180 W).",
        );
    });
}

#[test]
fn a_changed_ftp_changes_the_watts_in_the_summary() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        add_block(window, "Add active block");
        wait_for_summary(
            ui,
            window,
            "Workout of 5:00 in 1 block. Block 1: active, 5:00 at 75% (150 W).",
        );

        choose_preferences(window);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ftp_row(window).is_some()),
            "Preferences does not show the FTP"
        );
        ftp_row(window)
            .expect("the FTP row was just found")
            .set_text("250");
        wait_for_summary(
            ui,
            window,
            "Workout of 5:00 in 1 block. Block 1: active, 5:00 at 75% (188 W).",
        );
    });
}

#[test]
fn moving_duplicating_and_deleting_blocks_changes_the_summary() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        new_workout(ui, window);

        add_block(window, "Add active block");
        add_block(window, "Add ramp up");
        wait_for_summary(
            ui,
            window,
            "Workout of 9:00 in 2 blocks. Block 1: active, 5:00 at 75% (150 W). Block 2: ramp, 4:00 from 60% (120 W) to 90% (180 W).",
        );

        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_buttons_by_tooltip(
                window,
                "Move block up"
            )
            .get(1)
            .is_some_and(|button| button.is_sensitive())),
            "the second block cannot move up"
        );
        click(&find_buttons_by_tooltip(window, "Move block up")[1]);
        wait_for_summary(
            ui,
            window,
            "Workout of 9:00 in 2 blocks. Block 1: ramp, 4:00 from 60% (120 W) to 90% (180 W). Block 2: active, 5:00 at 75% (150 W).",
        );

        click(&find_buttons_by_tooltip(window, "Duplicate block")[0]);
        wait_for_summary(
            ui,
            window,
            "Workout of 13:00 in 3 blocks. Block 1: ramp, 4:00 from 60% (120 W) to 90% (180 W). Block 2: ramp, 4:00 from 60% (120 W) to 90% (180 W). Block 3: active, 5:00 at 75% (150 W).",
        );

        click(&find_buttons_by_tooltip(window, "Delete block")[0]);
        wait_for_summary(
            ui,
            window,
            "Workout of 9:00 in 2 blocks. Block 1: ramp, 4:00 from 60% (120 W) to 90% (180 W). Block 2: active, 5:00 at 75% (150 W).",
        );
    });
}

#[test]
fn a_six_hour_workout_with_a_300_percent_block_and_a_one_second_block_is_profiled() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    let mut peak = Workout::with_id(Uuid::from_u128(1), "Peak").expect("the name is valid");
    peak.add_block(Block::steady(300, 21_599).expect("the block is valid"))
        .expect("the block fits");
    peak.add_block(Block::free_ride(1).expect("the block is valid"))
        .expect("the block fits");
    save(&workouts, &peak);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Peak").is_some()),
            "the library does not list the workout"
        );
        adw::prelude::ActionRowExt::activate(
            &find_action_row(window, "Peak").expect("the row is listed"),
        );
        wait_for_summary(
            ui,
            window,
            "Workout of 6:00:00 in 2 blocks. Block 1: Step, 5:59:59 at 300% (600 W). Block 2: free ride, 0:01, no target.",
        );
    });
}

#[test]
fn an_intervals_block_of_99_one_second_repetitions_is_profiled() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    let workouts = workouts_path(&folder);
    let mut quick = Workout::with_id(Uuid::from_u128(2), "Quick").expect("the name is valid");
    quick
        .add_block(Block::intervals(99, 300, 1, 50, 0).expect("the block is valid"))
        .expect("the block fits");
    save(&workouts, &quick);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_action_row(window, "Quick")
                .is_some()),
            "the library does not list the workout"
        );
        adw::prelude::ActionRowExt::activate(
            &find_action_row(window, "Quick").expect("the row is listed"),
        );
        wait_for_summary(
            ui,
            window,
            "Workout of 1:39 in 1 block. Block 1: intervals, 99 times 0:01 at 300% (600 W).",
        );
    });
}
