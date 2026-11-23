// Builds the real main window on the display the tests run on. With no display, which is the case in CI's container, the test says so and passes without checking anything.

use adw::prelude::*;
use flywheel::MainWindow;
use relm4::{Component, ComponentController};

#[test]
fn main_window_is_titled_flywheel() {
    if let Err(error) = adw::init() {
        eprintln!(
            "skipping main_window_is_titled_flywheel: there is no display to build the window on ({error})"
        );
        return;
    }

    let window = MainWindow::builder().launch(()).detach();

    assert_eq!(window.widget().title().as_deref(), Some("Flywheel"));
}
