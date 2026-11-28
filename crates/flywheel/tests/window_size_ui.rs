// Runs the main window under Broadway to check that it remembers its size between sessions: the size is written when the window really closes, a relaunch opens at it, a saved size that cannot be used is ignored, and a saved size larger than the monitor is kept until the rider changes it.

mod common;

use std::fs;
use std::time::Duration;

use common::app::{SHOWN_DEADLINE, launch, settings_path, write_valid_settings};
use common::ui::{Ui, run};
use common::widgets::{click, find_button, find_label};
use flywheel_core::Ftp;
use gtk::prelude::*;
use relm4::ComponentController;
use serde_json::json;
use tempfile::TempDir;

/// The size that a test resizes the window to. The Broadway display's monitor is 1024 by 768, and GTK clamps a default size to the monitor, so a size that fits inside it reads back as it was set.
const RESIZED: (i32, i32) = (800, 600);

/// The default size of the main window, which it opens at when the settings hold no usable size.
const DEFAULT: (i32, i32) = (1000, 700);

/// The hint that the first-launch prompt shows while it asks for the FTP.
const HINT: &str = "Enter a whole number of watts from 50 to 600.";

/// Writes `text` as the settings file of a test, creating its folder first.
fn write_settings(folder: &TempDir, text: &str) {
    let path = settings_path(folder);
    fs::create_dir_all(path.parent().expect("a settings file has a folder"))
        .expect("the settings folder can be created");
    fs::write(&path, text).expect("the settings file can be written");
}

/// The settings file of a test, read as JSON, or None when the file is missing or is not JSON.
fn read_settings(folder: &TempDir) -> Option<serde_json::Value> {
    let text = fs::read_to_string(settings_path(folder)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The window size that the settings file of a test holds, or None when it holds none.
fn saved_window(folder: &TempDir) -> Option<serde_json::Value> {
    read_settings(folder)?.get("window").cloned()
}

#[test]
fn a_resized_window_reopens_at_the_resized_size() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || window.is_mapped()),
            "the main window is not mapped"
        );

        window.set_default_size(RESIZED.0, RESIZED.1);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || window.default_size() == RESIZED),
            "the resized window does not keep its new default size"
        );
        ui.pump_for(Duration::from_millis(300));
        assert_eq!(
            window.default_size(),
            RESIZED,
            "the resized window does not keep its new default size after the main loop has run"
        );
        assert!(
            saved_window(&folder).is_none(),
            "the settings file holds a window size before the window closed"
        );

        window.close();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !window.is_mapped()),
            "the window does not close"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || {
                read_settings(&folder)
                    == Some(json!({
                        "version": 1,
                        "ftp": 200,
                        "window": {"width": RESIZED.0, "height": RESIZED.1},
                    }))
            }),
            "the settings file does not hold the window size after the window closed"
        );
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || relaunched.is_mapped()),
            "the relaunched main window is not mapped"
        );
        assert_eq!(
            relaunched.default_size(),
            RESIZED,
            "the relaunched window does not open at the size it was closed at"
        );
    });
}

#[test]
fn a_saved_size_that_is_too_small_is_ignored() {
    let folder = TempDir::new().expect("a temporary folder");
    run(move |ui| {
        // Each size has a side below the minimum, or is zero or negative. The settings still load, so the window shows and the prompt does not.
        for (width, height) in [(100, 100), (0, 0), (-5, 700), (1000, 299), (399, 700)] {
            let text = json!({
                "version": 1,
                "ftp": 200,
                "window": {"width": width, "height": height},
            })
            .to_string();
            write_settings(&folder, &text);
            let controller = launch(ui, &folder);
            let window = controller.widget();
            window.present();
            assert!(
                ui.wait_until(SHOWN_DEADLINE, || window.is_mapped()
                    && find_label(window, "Flywheel").is_some()),
                "the main window is not shown for a saved size of {width} by {height}"
            );
            assert!(
                find_label(window, HINT).is_none(),
                "a saved size of {width} by {height} made the valid settings ask for the FTP again"
            );
            assert_eq!(
                controller.model().ftp(),
                Some(Ftp::new(200).expect("200 is in range")),
                "a saved size of {width} by {height} did not load the valid settings"
            );
            assert_eq!(
                window.default_size(),
                DEFAULT,
                "a saved size of {width} by {height} is not ignored"
            );
            window.destroy();
            drop(controller);
        }
    });
}

#[test]
fn a_valid_saved_size_is_honoured_on_launch() {
    let folder = TempDir::new().expect("a temporary folder");
    run(move |ui| {
        // 900 by 650 fits the Broadway monitor and differs from the default on both sides. A width of 1100 is wider than the 1024-pixel monitor, and GTK clamps a default size to the monitor, so it would not show the saved width.
        let (width, height) = (900, 650);
        let text = json!({
            "version": 1,
            "ftp": 200,
            "window": {"width": width, "height": height},
        })
        .to_string();
        write_settings(&folder, &text);
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || window.is_mapped()
                && find_label(window, "Flywheel").is_some()),
            "the main window is not shown for a saved size of {width} by {height}"
        );
        assert!(
            find_label(window, HINT).is_none(),
            "a valid saved size made the valid settings ask for the FTP again"
        );
        assert_eq!(
            window.default_size(),
            (width, height),
            "a valid saved size of {width} by {height} is not honoured on launch"
        );
    });
}

#[test]
fn a_newer_settings_file_is_left_untouched_when_the_window_closes() {
    let folder = TempDir::new().expect("a temporary folder");
    let newer = r#"{"version": 2, "ftp": 200}"#;
    write_settings(&folder, newer);
    run(move |ui| {
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_some()),
            "a newer settings file does not ask for the FTP"
        );
        // Continue keeps the FTP in memory for this run, so the close below reaches the write that the newer file must refuse.
        click(&find_button(window, "Continue").expect("the prompt has a Continue button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || find_label(window, HINT).is_none()),
            "the prompt stays open after Continue"
        );
        assert_eq!(
            controller.model().ftp(),
            Some(Ftp::new(200).expect("200 is in range")),
            "the FTP entered at the prompt is not kept for this run"
        );

        window.set_default_size(RESIZED.0, RESIZED.1);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || window.default_size() == RESIZED),
            "the resized window does not keep its new default size"
        );
        window.close();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !window.is_mapped()),
            "the window does not close"
        );
        ui.pump_for(Duration::from_millis(300));
        assert_eq!(
            fs::read_to_string(settings_path(&folder)).expect("the settings file is readable"),
            newer,
            "a newer settings file was overwritten when the window closed"
        );
    });
}

#[test]
fn a_window_closed_at_its_saved_size_leaves_the_settings_file_as_it_was() {
    let folder = TempDir::new().expect("a temporary folder");
    run(move |ui| {
        // The file holds a field from a later release, which a rewrite by this release would drop.
        let text = r#"{"version":1,"ftp":200,"window":{"width":800,"height":600},"a_field_from_a_later_release":true}"#;
        write_settings(&folder, text);
        let controller = launch(ui, &folder);
        let window = controller.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || window.is_mapped()
                && find_label(window, "Flywheel").is_some()),
            "the main window is not shown"
        );
        assert_eq!(
            window.default_size(),
            RESIZED,
            "the window does not open at its saved size"
        );

        window.close();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !window.is_mapped()),
            "the window does not close"
        );
        ui.pump_for(Duration::from_millis(300));
        assert_eq!(
            fs::read_to_string(settings_path(&folder)).expect("the settings file is readable"),
            text,
            "closing a window that was not resized rewrote the settings file"
        );
    });
}

#[test]
fn a_maximized_window_reopens_maximized_and_restores_to_its_last_size() {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    run(move |ui| {
        let first = launch(ui, &folder);
        let window = first.widget();
        window.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || window.is_mapped()),
            "the main window is not mapped"
        );

        window.set_default_size(RESIZED.0, RESIZED.1);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || window.default_size() == RESIZED),
            "the resized window does not keep its new default size"
        );

        window.maximize();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || window.is_maximized()),
            "the window does not become maximized"
        );
        ui.pump_for(Duration::from_millis(300));
        // The size that the settings remember is the default size, so it has to stay at the unmaximized size while the window is maximized.
        assert_eq!(
            window.default_size(),
            RESIZED,
            "the default size changes while the window is maximized"
        );

        window.close();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !window.is_mapped()),
            "the window does not close"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || {
                read_settings(&folder)
                    == Some(json!({
                        "version": 1,
                        "ftp": 200,
                        "window": {"width": RESIZED.0, "height": RESIZED.1, "maximized": true},
                    }))
            }),
            "the settings file does not hold the maximized window after the window closed"
        );
        drop(first);

        let second = launch(ui, &folder);
        let relaunched = second.widget();
        relaunched.present();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || relaunched.is_mapped()
                && relaunched.is_maximized()),
            "the relaunched window does not open maximized"
        );
        assert_eq!(
            relaunched.default_size(),
            RESIZED,
            "the relaunched maximized window does not remember its unmaximized size"
        );

        // The maximized window really fills the monitor, so restoring it below changes its actual size and not only a stored number.
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || (relaunched.width(), relaunched.height())
                != RESIZED),
            "the relaunched maximized window is still the size of its saved unmaximized size"
        );

        relaunched.unmaximize();
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !relaunched.is_maximized()),
            "the relaunched window does not restore from maximized"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || (relaunched.width(), relaunched.height())
                == RESIZED),
            "restoring the relaunched window does not give its last unmaximized size, but {:?}",
            (relaunched.width(), relaunched.height())
        );
        assert_ne!(
            (relaunched.width(), relaunched.height()),
            DEFAULT,
            "restoring the relaunched window gives the 1000 by 700 default"
        );
    });
}

/// A saved size wider than the 1024-pixel Broadway monitor, which GTK clamps to the monitor when the window opens.
const WIDER_THAN_MONITOR: (i32, i32) = (1100, 700);

/// Writes the saved size `WIDER_THAN_MONITOR`, opens the main window and waits until it is shown, and checks that GTK clamped the width, which is what these tests rest on.
fn open_wider_than_the_monitor(
    ui: &Ui,
    folder: &TempDir,
) -> relm4::Controller<flywheel::MainWindow> {
    let (width, height) = WIDER_THAN_MONITOR;
    let text = json!({"version": 1, "ftp": 200, "window": {"width": width, "height": height}});
    write_settings(folder, &text.to_string());
    let controller = launch(ui, folder);
    let window = controller.widget();
    window.present();
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || window.is_mapped()
            && find_label(window, "Flywheel").is_some()),
        "the main window is not shown"
    );
    assert!(
        window.default_size().0 < width,
        "GTK did not clamp the saved width of {width} to the monitor, so this test shows nothing"
    );
    controller
}

/// Closes `window` and waits until it is gone and the main loop has had time to write the settings.
fn close_and_settle(ui: &Ui, window: &impl IsA<gtk::Window>) {
    let window = window.upcast_ref::<gtk::Window>();
    window.close();
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || !window.is_mapped()),
        "the window does not close"
    );
    ui.pump_for(Duration::from_millis(300));
}

#[test]
fn a_saved_size_larger_than_the_monitor_survives_a_window_that_was_not_resized() {
    let folder = TempDir::new().expect("a temporary folder");
    run(move |ui| {
        let controller = open_wider_than_the_monitor(ui, &folder);
        let before =
            fs::read_to_string(settings_path(&folder)).expect("the settings file is readable");

        close_and_settle(ui, controller.widget());
        assert_eq!(
            fs::read_to_string(settings_path(&folder)).expect("the settings file is readable"),
            before,
            "closing a window that was not resized shrank the saved size to the monitor"
        );
    });
}

#[test]
fn a_window_that_was_made_smaller_than_the_monitor_is_remembered_at_that_size() {
    let folder = TempDir::new().expect("a temporary folder");
    run(move |ui| {
        let controller = open_wider_than_the_monitor(ui, &folder);
        let window = controller.widget();
        window.set_default_size(RESIZED.0, RESIZED.1);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || window.default_size() == RESIZED),
            "the resized window does not keep its new default size"
        );

        close_and_settle(ui, window);
        assert_eq!(
            saved_window(&folder),
            Some(json!({"width": RESIZED.0, "height": RESIZED.1})),
            "a window the rider made smaller than the monitor is not remembered at that size"
        );
    });
}

#[test]
fn a_saved_width_larger_than_the_monitor_survives_a_change_to_the_height() {
    let folder = TempDir::new().expect("a temporary folder");
    run(move |ui| {
        let controller = open_wider_than_the_monitor(ui, &folder);
        let window = controller.widget();
        let (width, height) = (WIDER_THAN_MONITOR.0, 600);
        window.set_default_size(width, height);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || window.default_size().1 == height),
            "the window does not keep its new default height"
        );

        close_and_settle(ui, window);
        assert_eq!(
            saved_window(&folder),
            Some(json!({"width": width, "height": height})),
            "changing the height shrank the saved width to the monitor"
        );
    });
}
