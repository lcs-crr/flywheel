//! The Flywheel interface: the relm4 components, and the entry point that the binary starts.

use adw::prelude::*;
use gtk::{gdk, gio};
use relm4::component::ComponentBuilder;
use relm4::prelude::*;

/// The application ID, used wherever Flywheel needs one. It is a placeholder until the project settles on its reverse-DNS ID. The desktop entry, the metainfo and the icon file names carry the same ID, and `crates/flywheel/tests/app_data.rs` fails if they disagree.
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

/// Where the icons compiled into the binary are, as a GResource path. It follows the application ID, as the prefix in `data/flywheel.gresource.xml` does.
pub fn icon_resource_path() -> String {
    format!("/{}/icons", APP_ID.replace('.', "/"))
}

/// Registers the GResource that `build.rs` compiles from the icons, so that the icon theme can find them by name. It needs no display.
pub fn register_resources() {
    gio::resources_register_include!("flywheel.gresource")
        .expect("the icons are compiled into the binary");
}

/// Adds the registered icons to the icon theme of the default display. Call it once GTK has a display.
pub fn add_icon_theme_path() {
    if let Some(display) = gdk::Display::default() {
        gtk::IconTheme::for_display(&display).add_resource_path(&icon_resource_path());
    }
}

/// The application, with the ID [`APP_ID`]. GApplication makes an ID unique on the session bus, so a second launch becomes an `activate` on the running instance rather than a second process. relm4 only shows its window on `activate`, which leaves a window that is already open behind other windows, so this presents it.
pub fn application() -> adw::Application {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(|app| {
        for window in app.windows() {
            window.present();
        }
    });
    app
}

/// Starts the application, which opens the main window. A second launch hands its activation to the running instance and returns.
pub fn run() {
    register_resources();
    let app = application();
    // The window is launched here instead of by relm4's `run`, which would block on an empty main loop after a remote launch. GLib's `run` forwards the activation to a running instance and returns.
    app.connect_startup(|app| {
        add_icon_theme_path();
        let mut window = ComponentBuilder::<MainWindow>::default()
            .launch(())
            .detach();
        app.add_window(window.widget().upcast_ref::<gtk::Window>());
        window.detach_runtime();
    });
    app.run();
}
