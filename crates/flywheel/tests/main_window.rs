// Builds the real main window under Broadway and reads what the rider sees: the title in the header bar and the window's title.

mod common;

use std::time::Duration;

use common::ui::run;
use common::widgets::find_label;
use flywheel::MainWindow;
use gtk::prelude::*;
use relm4::ComponentController;

/// How long the window may take to appear on the Broadway display.
const SHOWN_DEADLINE: Duration = Duration::from_secs(10);

#[test]
fn main_window_shows_flywheel_in_its_header_bar() {
    run(|ui| {
        let connector = ui.launch::<MainWindow>(());
        let window = connector.widget();
        window.present();

        let shown = ui.wait_until(SHOWN_DEADLINE, || {
            window.is_mapped() && find_label(window, "Flywheel").is_some()
        });

        assert!(
            shown,
            "the window does not show the label Flywheel in its header bar"
        );
        assert_eq!(window.title().as_deref(), Some("Flywheel"));
    });
}
