//! The Flywheel interface: the relm4 components, and the entry point that the binary starts.

mod preferences;
mod prompt;

use std::path::PathBuf;

use adw::prelude::*;
use flywheel_core::{Ftp, LoadOutcome, Settings, SettingsError, SettingsStore};
use gtk::{gdk, gio, glib};
use relm4::component::ComponentBuilder;
use relm4::prelude::*;

use preferences::{Preferences, PreferencesOutput};
use prompt::FtpPrompt;

/// The application ID, used wherever Flywheel needs one. It is a placeholder until the project settles on its reverse-DNS ID. The desktop entry, the metainfo and the icon file names carry the same ID, and `crates/flywheel/tests/app_data.rs` fails if they disagree.
pub const APP_ID: &str = "io.github.OWNER.Flywheel";

/// What the main window starts from.
pub struct MainWindowInit {
    /// The settings file that holds the FTP. The app puts it in the user's config folder.
    pub settings_path: PathBuf,
}

/// The main window. It holds the rider's FTP, asks for one on the first launch, and edits it from Preferences.
pub struct MainWindow {
    window: adw::ApplicationWindow,
    store: SettingsStore,
    /// Whether the settings file may be written. A file of a newer version is never overwritten.
    may_write: bool,
    ftp: Option<Ftp>,
    prompt: Option<Controller<FtpPrompt>>,
    /// The open Preferences dialog. It is None while the dialog is closed.
    preferences: Option<Controller<Preferences>>,
}

/// What the main window reacts to.
#[derive(Debug)]
pub enum MainInput {
    /// The rider pressed Continue in the first-launch prompt.
    FtpEntered(Ftp),
    /// The rider chose Preferences from the menu, or pressed Ctrl+,.
    OpenPreferences,
    /// The rider changed the FTP in Preferences to a valid value.
    FtpChanged(Ftp),
    /// The rider closed Preferences.
    PreferencesClosed,
}

#[relm4::component(pub)]
impl SimpleComponent for MainWindow {
    type Init = MainWindowInit;
    type Input = MainInput;
    type Output = ();

    view! {
        adw::ApplicationWindow {
            set_title: Some("Flywheel"),
            #[wrap(Some)]
            set_content = &adw::ToolbarView {
                add_top_bar = &adw::HeaderBar {
                    pack_end = &gtk::MenuButton {
                        set_icon_name: "open-menu-symbolic",
                        set_tooltip_text: Some("Main menu"),
                        set_menu_model: Some(&primary_menu),
                    },
                },
            },
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let store = SettingsStore::new(init.settings_path);
        let (ftp, may_write, needs_ftp) = match store.load() {
            LoadOutcome::Valid(settings) => (Some(settings.ftp), true, false),
            LoadOutcome::NoValidSettings(cause) => {
                eprintln!("flywheel: no valid settings, so the FTP is asked for: {cause}");
                let newer = matches!(cause, SettingsError::NewerVersion { .. });
                (None, !newer, true)
            }
        };

        let primary_menu = gio::Menu::new();
        primary_menu.append(Some("Preferences"), Some("win.preferences"));

        let window = root.clone();
        let mut model = MainWindow {
            window: window.clone(),
            store,
            may_write,
            ftp,
            prompt: None,
            preferences: None,
        };
        let widgets = view_output!();

        let preferences = gio::SimpleAction::new("preferences", None);
        let action_sender = sender.clone();
        preferences.connect_activate(move |_, _| action_sender.input(MainInput::OpenPreferences));
        window.add_action(&preferences);

        if needs_ftp {
            let prompt = FtpPrompt::builder()
                .launch(())
                .forward(sender.input_sender(), MainInput::FtpEntered);
            prompt.widget().present(Some(&window));
            model.prompt = Some(prompt);
        }
        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            MainInput::FtpEntered(ftp) => {
                self.ftp = Some(ftp);
                self.save(ftp);
                if let Some(prompt) = self.prompt.take() {
                    prompt.widget().force_close();
                }
            }
            MainInput::OpenPreferences => {
                if self.prompt.is_some() {
                    return;
                }
                let Some(ftp) = self.ftp else { return };
                if self.preferences.is_some() {
                    return;
                }
                let preferences =
                    Preferences::builder()
                        .launch(ftp)
                        .forward(sender.input_sender(), |output| match output {
                            PreferencesOutput::FtpChanged(ftp) => MainInput::FtpChanged(ftp),
                            PreferencesOutput::Closed => MainInput::PreferencesClosed,
                        });
                preferences.widget().present(Some(&self.window));
                self.preferences = Some(preferences);
            }
            MainInput::FtpChanged(ftp) => {
                self.ftp = Some(ftp);
                self.save(ftp);
            }
            MainInput::PreferencesClosed => self.preferences = None,
        }
    }
}

impl MainWindow {
    /// The rider's FTP, or None while the first-launch prompt is still waiting for one.
    pub fn ftp(&self) -> Option<Ftp> {
        self.ftp
    }

    /// Writes the FTP to the settings file, unless the file belongs to a newer version. A failed write is reported and the FTP stays in memory for this run.
    fn save(&self, ftp: Ftp) {
        if !self.may_write {
            eprintln!(
                "flywheel: the settings file is from a newer version, so it is not overwritten"
            );
            return;
        }
        if let Err(error) = self.store.save(&Settings::new(ftp)) {
            eprintln!("flywheel: the FTP could not be saved: {error}");
        }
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

/// The application, with the ID [`APP_ID`]. GApplication makes an ID unique on the session bus, so a second launch becomes an `activate` on the running instance rather than a second process. relm4 only shows its window on `activate`, which leaves a window that is already open behind other windows, so this presents it. Ctrl+, opens Preferences.
pub fn application() -> adw::Application {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.set_accels_for_action("win.preferences", &["<Ctrl>comma"]);
    app.connect_activate(|app| {
        for window in app.windows() {
            window.present();
        }
    });
    app
}

/// Starts the application, which opens the main window on the settings file in the user's config folder. A second launch hands its activation to the running instance and returns.
pub fn run() {
    register_resources();
    let app = application();
    let settings_path = glib::user_config_dir()
        .join("flywheel")
        .join("settings.json");
    // The window is launched here instead of by relm4's `run`, which would block on an empty main loop after a remote launch. GLib's `run` forwards the activation to a running instance and returns.
    app.connect_startup(move |app| {
        add_icon_theme_path();
        let mut window = ComponentBuilder::<MainWindow>::default()
            .launch(MainWindowInit {
                settings_path: settings_path.clone(),
            })
            .detach();
        app.add_window(window.widget().upcast_ref::<gtk::Window>());
        window.detach_runtime();
    });
    app.run();
}
