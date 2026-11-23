//! The Flywheel interface: the relm4 components, and the entry point that the binary starts.

use adw::prelude::*;
use relm4::RelmApp;
use relm4::prelude::*;

/// The application ID, used wherever Flywheel needs one. It is a placeholder until the project settles on its reverse-DNS ID.
pub const APP_ID: &str = "io.github.OWNER.Flywheel";

/// The main window. For now it is an empty libadwaita window titled Flywheel.
pub struct MainWindow;

#[relm4::component(pub)]
impl SimpleComponent for MainWindow {
    type Init = ();
    type Input = ();
    type Output = ();

    view! {
        adw::ApplicationWindow {
            set_title: Some("Flywheel"),
            #[wrap(Some)]
            set_content = &adw::ToolbarView {
                add_top_bar = &adw::HeaderBar {},
            },
        }
    }

    fn init(
        _init: Self::Init,
        root: Self::Root,
        _sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let model = MainWindow;
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }
}

/// Starts the application, which opens the main window.
pub fn run() {
    RelmApp::new(APP_ID).run::<MainWindow>(());
}
