//! The Flywheel interface: the relm4 components, and the entry point that the binary starts.

mod chart;
mod composer;
pub mod diagnostics;
mod focus_scroll;
mod library;
mod preferences;
mod prompt;
mod ride;
mod ride_screen;
mod screen_keeper;
mod trainer_dialog;
mod trainer_status;
mod transfer;
mod workspace;

pub use ride::{MonotonicClock, RideClock};
pub use screen_keeper::{IdleInhibit, ScreenHold, ScreenKeeper};

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use flywheel_core::{
    Format, Ftp, LoadOutcome, PowerZone, RememberedTrainer, RememberedWindow, Settings,
    SettingsError, SettingsStore,
};
use flywheel_trainer::TrainerBackend;
use flywheel_trainer::bluez::BluezBackend;
use gtk::{gdk, gio, glib};
use relm4::component::ComponentBuilder;
use relm4::prelude::*;
use uuid::Uuid;

use preferences::{Preferences, PreferencesInit, PreferencesOutput};
use prompt::FtpPrompt;
use trainer_status::{
    ConnectedTrainer, TrainerStatus, TrainerStatusInit, TrainerStatusInput, TrainerStatusOutput,
};
use workspace::{Workspace, WorkspaceInit, WorkspaceInput, WorkspaceOutput};

/// The application ID, used wherever Flywheel needs one. It is the project's reverse-DNS ID, `io.github.lcs_crr.Flywheel`. The desktop entry, the metainfo, the GResource and the icon file names carry the same ID, and `crates/flywheel/tests/app_data.rs` fails if they disagree.
pub const APP_ID: &str = "io.github.lcs_crr.Flywheel";

/// The width of the main window in logical pixels, which a fresh launch opens at instead of the width that its content asks for.
const DEFAULT_WINDOW_WIDTH: i32 = 1000;

/// The height of the main window in logical pixels, which a fresh launch opens at instead of the height that its content asks for.
const DEFAULT_WINDOW_HEIGHT: i32 = 700;

/// What the main window starts from.
pub struct MainWindowInit {
    /// The settings file that holds the FTP, the remembered trainer and the remembered window size. The app puts it in the user's config folder.
    pub settings_path: PathBuf,
    /// The folder of the workout files. The app puts it in the user's data folder.
    pub workouts_dir: PathBuf,
    /// The backend that finds system-connected trainers and obtains FTMS control. The app passes the BlueZ backend, and tests pass a fake.
    pub trainer_backend: Arc<dyn TrainerBackend>,
    /// The clock that a ride reads its time from. The app passes the system's clock, and tests pass a clock that they move by hand.
    pub ride_clock: Arc<dyn RideClock>,
    /// The keeper that holds the screen awake during a ride. The app passes the desktop's idle inhibit, and tests pass a fake that counts the holds.
    pub screen_keeper: Rc<dyn ScreenKeeper>,
}

/// The main window. It holds the rider's settings, asks for the FTP on the first launch, edits the FTP from Preferences, and keeps the trainer button in the library's header bar.
pub struct MainWindow {
    window: adw::ApplicationWindow,
    store: SettingsStore,
    /// Whether the settings file may be written. A file of a newer version is never overwritten.
    may_write: bool,
    /// Whether the window may close. It is set once a running ride has stopped the trainer, so the close that the window requests after that goes through.
    closed: Rc<Cell<bool>>,
    /// The settings as they are in memory. They are written whole, so every field that is changed here keeps the others.
    settings: Option<Settings>,
    /// The trainer status behind the header button, which follows the system link during a ride.
    trainer_status: Controller<TrainerStatus>,
    /// The workspace that holds the library and the composer. It is the window's content.
    workspace: Controller<Workspace>,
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
    /// The rider changed the configured FTP-relative power zones.
    PowerZonesChanged(Vec<PowerZone>),
    /// The rider closed Preferences.
    PreferencesClosed,
    /// The rider’s saved selection and trainers that Flywheel has used.
    TrainerChoices {
        remembered: Option<RememberedTrainer>,
        history: Vec<RememberedTrainer>,
    },
    /// A trainer is connected, so the workspace can start a ride on it.
    TrainerConnected(ConnectedTrainer),
    /// The rider stopped using a trainer between rides.
    TrainerDisconnected,
    /// The rider chose workout files in the import dialog, which the workspace reads and saves. The tests send this in place of the dialog, which they cannot open.
    ImportFiles(Vec<PathBuf>),
    /// The rider chose where to save a workout, which the workspace writes there. The tests send this in place of the dialog, which they cannot open.
    ExportWorkout {
        id: Uuid,
        format: Format,
        path: PathBuf,
    },
    /// The trainer dropped the Bluetooth link, so a running ride pauses.
    TrainerLost,
    /// The workspace started or finished a ride.
    RideActive(bool),
    /// The window asked to close. A running ride stops the trainer first, and then the window closes.
    CloseRequested,
    /// The window is ready to close, because a running ride has stopped the trainer or there was no ride. It remembers its size and then closes.
    Closing,
}

#[relm4::component(pub)]
impl SimpleComponent for MainWindow {
    type Init = MainWindowInit;
    type Input = MainInput;
    type Output = ();

    view! {
        adw::ApplicationWindow {
            set_title: Some("Flywheel"),
            set_default_size: (width, height),
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let store = SettingsStore::new(init.settings_path);
        let (settings, may_write, needs_ftp) = match store.load() {
            LoadOutcome::Valid(settings) => (Some(settings), true, false),
            LoadOutcome::NoValidSettings(cause) => {
                log::warn!("no valid settings, so the FTP is asked for: {cause}");
                let newer = matches!(cause, SettingsError::NewerVersion { .. });
                (None, !newer, true)
            }
        };

        // The window opens at the size it had when it last closed, when that size is valid, and at the default size otherwise. It opens maximized when it was maximized when it last closed.
        let saved_window = settings.as_ref().and_then(|settings| settings.window);
        let (width, height) = saved_window
            .and_then(|window| window.size())
            .unwrap_or((DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT));
        let maximized = saved_window.is_some_and(|window| window.maximized);

        let remembered = settings
            .as_ref()
            .and_then(|settings| settings.trainer.clone());
        let trainer_status = TrainerStatus::builder()
            .launch(TrainerStatusInit {
                backend: init.trainer_backend,
                remembered,
                history: settings
                    .as_ref()
                    .map_or_else(Vec::new, |settings| settings.trainer_history.clone()),
            })
            .forward(sender.input_sender(), |output| match output {
                TrainerStatusOutput::SaveChoices {
                    remembered,
                    history,
                } => MainInput::TrainerChoices {
                    remembered,
                    history,
                },
                TrainerStatusOutput::Connected(trainer) => MainInput::TrainerConnected(trainer),
                TrainerStatusOutput::Disconnected => MainInput::TrainerDisconnected,
                TrainerStatusOutput::Lost => MainInput::TrainerLost,
            });

        let workspace = Workspace::builder()
            .launch(WorkspaceInit {
                workouts_dir: init.workouts_dir,
                ftp: settings.as_ref().map(|settings| settings.ftp),
                power_zones: settings
                    .as_ref()
                    .map_or_else(Vec::new, |settings| settings.power_zones.clone()),
                trainer_button: trainer_status.widget().clone().upcast(),
                ride_clock: init.ride_clock,
                screen_keeper: init.screen_keeper,
            })
            .forward(sender.input_sender(), |output| match output {
                WorkspaceOutput::RideActive(active) => MainInput::RideActive(active),
                WorkspaceOutput::FtpChanged(ftp) => MainInput::FtpChanged(ftp),
            });

        let window = root.clone();
        let mut model = MainWindow {
            window: window.clone(),
            store,
            may_write,
            closed: Rc::new(Cell::new(false)),
            settings,
            trainer_status,
            workspace,
            prompt: None,
            preferences: None,
        };
        let widgets = view_output!();
        window.set_content(Some(model.workspace.widget()));
        if maximized {
            window.maximize();
        }

        let close_sender = sender.clone();
        let closed = model.closed.clone();
        window.connect_close_request(move |_| {
            if closed.get() {
                return glib::Propagation::Proceed;
            }
            close_sender.input(MainInput::CloseRequested);
            glib::Propagation::Stop
        });

        let preferences = gio::SimpleAction::new("preferences", None);
        let action_sender = sender.clone();
        preferences.connect_activate(move |_, _| action_sender.input(MainInput::OpenPreferences));
        window.add_action(&preferences);

        window.add_action_entries([gio::ActionEntry::builder("about")
            .activate(|window, _, _| {
                adw::AboutDialog::builder()
                    .application_name("Flywheel")
                    .application_icon(APP_ID)
                    .version(env!("CARGO_PKG_VERSION"))
                    .license_type(gtk::License::Gpl30)
                    .issue_url("https://github.com/lcs-crr/flywheel/issues")
                    .build()
                    .present(Some(window));
            })
            .build()]);

        let import = gio::SimpleAction::new("import", None);
        let import_sender = sender.clone();
        let import_window = window.clone();
        import.connect_activate(move |_, _| choose_import_files(&import_window, &import_sender));
        window.add_action(&import);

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
                self.set_ftp(ftp);
                if let Some(prompt) = self.prompt.take() {
                    prompt.widget().force_close();
                }
            }
            MainInput::OpenPreferences => {
                if self.prompt.is_some() {
                    return;
                }
                let Some(ftp) = self.ftp() else { return };
                if self.preferences.is_some() {
                    return;
                }
                let preferences = Preferences::builder()
                    .launch(PreferencesInit {
                        ftp,
                        power_zones: self
                            .settings
                            .as_ref()
                            .map_or_else(Vec::new, |settings| settings.power_zones.clone()),
                    })
                    .forward(sender.input_sender(), |output| match output {
                        PreferencesOutput::FtpChanged(ftp) => MainInput::FtpChanged(ftp),
                        PreferencesOutput::PowerZonesChanged(zones) => {
                            MainInput::PowerZonesChanged(zones)
                        }
                        PreferencesOutput::Closed => MainInput::PreferencesClosed,
                    });
                preferences.widget().present(Some(&self.window));
                self.preferences = Some(preferences);
            }
            MainInput::FtpChanged(ftp) => self.set_ftp(ftp),
            MainInput::PowerZonesChanged(zones) => self.set_power_zones(zones),
            MainInput::PreferencesClosed => self.preferences = None,
            MainInput::TrainerChoices {
                remembered,
                history,
            } => {
                self.save_trainer_choices(remembered, history);
            }
            MainInput::TrainerConnected(trainer) => {
                self.workspace
                    .emit(WorkspaceInput::TrainerConnected(trainer));
            }
            MainInput::TrainerDisconnected => {
                self.workspace.emit(WorkspaceInput::TrainerDisconnected);
            }
            MainInput::ImportFiles(paths) => self.workspace.emit(WorkspaceInput::Import(paths)),
            MainInput::ExportWorkout { id, format, path } => {
                self.workspace
                    .emit(WorkspaceInput::ExportTo { id, format, path });
            }
            MainInput::TrainerLost => {
                self.workspace.emit(WorkspaceInput::TrainerLost);
            }
            MainInput::RideActive(active) => {
                self.trainer_status
                    .emit(TrainerStatusInput::RideActive(active));
            }
            MainInput::CloseRequested => {
                let (done, stopped) = relm4::tokio::sync::oneshot::channel();
                self.workspace.emit(WorkspaceInput::Close(done));
                glib::spawn_future_local(async move {
                    // The sender is dropped when the rider keeps riding, so the window stays open.
                    if stopped.await.is_ok() {
                        sender.input(MainInput::Closing);
                    }
                });
            }
            MainInput::Closing => {
                self.remember_window_size();
                self.closed.set(true);
                self.window.close();
            }
        }
    }
}

impl MainWindow {
    /// The rider's FTP, or None while the first-launch prompt is still waiting for one.
    pub fn ftp(&self) -> Option<Ftp> {
        self.settings.as_ref().map(|settings| settings.ftp)
    }

    /// Sets the FTP and writes the settings, then tells the workspace so the composer shows the targets in the new watts. The first FTP creates the settings, and after that only the FTP changes, so the remembered trainer is kept.
    fn set_ftp(&mut self, ftp: Ftp) {
        let settings = self.settings.get_or_insert_with(|| Settings::new(ftp));
        settings.ftp = ftp;
        self.save();
        self.workspace.emit(WorkspaceInput::SetFtp(ftp));
    }

    /// Sets the configured FTP-relative power zones, writes the settings and updates an open composer.
    fn set_power_zones(&mut self, zones: Vec<PowerZone>) {
        let Some(settings) = self.settings.as_mut() else {
            log::warn!("power zones are not saved because there are no settings yet");
            return;
        };
        settings.power_zones = zones.clone();
        self.save();
        self.workspace.emit(WorkspaceInput::SetPowerZones(zones));
    }

    /// Saves the remembered trainer and the history together.
    fn save_trainer_choices(
        &mut self,
        remembered: Option<RememberedTrainer>,
        history: Vec<RememberedTrainer>,
    ) {
        let Some(settings) = self.settings.as_mut() else {
            log::warn!("the trainer is not remembered, because there are no settings yet");
            return;
        };
        if settings.trainer != remembered || settings.trainer_history != history {
            settings.trainer = remembered;
            settings.trainer_history = history;
            self.save();
        }
    }

    /// Remembers the size of the main window and whether it is maximized, which the next launch opens at, and writes the settings. The size is the default size, which stays at the size the window had while it was not maximized. A size too small to count is not remembered, and nothing is written while there are no settings yet, which is only while the first-launch prompt is open. A saved size larger than the monitor is kept while the rider has not changed it, because the window system clamps it, see [`RememberedWindow::at_close`]. Nothing is written either when the settings already hold what the window has, so closing a window that was not resized leaves the file as it was.
    fn remember_window_size(&mut self) {
        let (width, height) = self.window.default_size();
        let live = RememberedWindow {
            maximized: self.window.is_maximized(),
            ..RememberedWindow::new(width, height)
        };
        if live.size().is_none() {
            return;
        }
        let monitor = self.monitor_size();
        let Some(settings) = self.settings.as_mut() else {
            log::warn!("the window size is not remembered, because there are no settings yet");
            return;
        };
        let current = RememberedWindow::at_close(live, settings.window, monitor);
        if settings.window == Some(current) {
            return;
        }
        settings.window = Some(current);
        self.save();
    }

    /// The size in logical pixels of the monitor that the main window is on, or None while the window has no surface or the display cannot say which monitor it is on.
    fn monitor_size(&self) -> Option<(i32, i32)> {
        let surface = self.window.surface()?;
        let monitor = surface.display().monitor_at_surface(&surface)?;
        let geometry = monitor.geometry();
        Some((geometry.width(), geometry.height()))
    }

    /// Writes the settings to the file, unless the file belongs to a newer version. A failed write is reported, and the settings stay in memory for this run.
    fn save(&self) {
        let Some(settings) = &self.settings else {
            return;
        };
        if !self.may_write {
            log::warn!("the settings file is from a newer version, so it is not overwritten");
            return;
        }
        if let Err(error) = self.store.save(settings) {
            log::warn!("the settings could not be saved: {error}");
        }
    }
}

/// The shared menu with Preferences first and About Flywheel last.
pub(crate) fn primary_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("Preferences"), Some("win.preferences"));
    menu.append(Some("About Flywheel"), Some("win.about"));
    menu
}

/// Asks the rider which workout files to import, and sends the ones they choose to the window. The workout formats are offered first, then every file, because a file with another extension is reported rather than hidden.
fn choose_import_files(window: &adw::ApplicationWindow, sender: &ComponentSender<MainWindow>) {
    let workouts = gtk::FileFilter::new();
    workouts.set_name(Some("Workout files"));
    for format in [Format::Zwo, Format::Mrc, Format::Erg] {
        workouts.add_suffix(format.extension());
    }
    let everything = gtk::FileFilter::new();
    everything.set_name(Some("All files"));
    everything.add_pattern("*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&workouts);
    filters.append(&everything);
    let dialog = gtk::FileDialog::builder()
        .title("Import workouts")
        .filters(&filters)
        .build();
    let sender = sender.clone();
    dialog.open_multiple(Some(window), gio::Cancellable::NONE, move |chosen| {
        let Ok(files) = chosen else { return };
        let paths: Vec<PathBuf> = files
            .iter::<gio::File>()
            .flatten()
            .filter_map(|file| file.path())
            .collect();
        sender.input(MainInput::ImportFiles(paths));
    });
}

/// The menu of the library's header bar, with Import between Preferences and About Flywheel.
pub(crate) fn library_menu() -> gio::Menu {
    let menu = primary_menu();
    menu.insert(1, Some("Import…"), Some("win.import"));
    menu
}

/// The menu button that opens `menu`, for the end of a page's header bar.
fn menu_button(menu: &gio::Menu) -> gtk::MenuButton {
    let button = gtk::MenuButton::new();
    button.set_icon_name("open-menu-symbolic");
    button.set_tooltip_text(Some("Main menu"));
    button.set_menu_model(Some(menu));
    button
}

/// The menu button that opens the primary menu, for the end of a page's header bar.
pub(crate) fn primary_menu_button() -> gtk::MenuButton {
    menu_button(&primary_menu())
}

/// The menu button that opens the library's menu, for the end of the library's header bar.
pub(crate) fn library_menu_button() -> gtk::MenuButton {
    menu_button(&library_menu())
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
    application_with_id(APP_ID)
}

/// The application with the ID `app_id`, set up as [`application`] is. The replay example uses it to run beside an installed Flywheel without handing its launch to that one.
pub fn application_with_id(app_id: &str) -> adw::Application {
    let app = adw::Application::builder().application_id(app_id).build();
    app.set_accels_for_action("win.preferences", &["<Ctrl>comma"]);
    app.connect_activate(|app| {
        for window in app.windows() {
            window.present();
        }
    });
    app
}

/// What a launch of the app starts from. [`run`] fills it in for the real app, and the replay example fills it in for a preview.
pub struct RunOptions {
    /// The application ID. GApplication makes it unique on the session bus.
    pub app_id: String,
    /// The settings file that holds the FTP and the remembered trainer.
    pub settings_path: PathBuf,
    /// The folder of the workout files.
    pub workouts_dir: PathBuf,
    /// Finds and connects to trainers.
    pub trainer_backend: Arc<dyn TrainerBackend>,
    /// The clock that a ride reads its time from.
    pub ride_clock: Arc<dyn RideClock>,
}

/// The app with its main window set up to open when it starts, which does not run it yet.
fn app_for(options: RunOptions) -> adw::Application {
    register_resources();
    let app = application_with_id(&options.app_id);
    // The window is launched here instead of by relm4's `run`, which would block on an empty main loop after a remote launch. GLib's `run` forwards the activation to a running instance and returns.
    app.connect_startup(move |app| {
        add_icon_theme_path();
        let mut window = ComponentBuilder::<MainWindow>::default()
            .launch(MainWindowInit {
                settings_path: options.settings_path.clone(),
                workouts_dir: options.workouts_dir.clone(),
                trainer_backend: Arc::clone(&options.trainer_backend),
                ride_clock: Arc::clone(&options.ride_clock),
                screen_keeper: Rc::new(IdleInhibit::new(app.clone().upcast())),
            })
            .detach();
        app.add_window(window.widget().upcast_ref::<gtk::Window>());
        window.detach_runtime();
    });
    app
}

/// Starts the application, which opens the main window on the settings file in the user's config folder. A second launch hands its activation to the running instance and returns.
pub fn run() {
    diagnostics::install_stderr();
    app_for(RunOptions {
        app_id: APP_ID.to_owned(),
        settings_path: glib::user_config_dir()
            .join("flywheel")
            .join("settings.json"),
        workouts_dir: glib::user_data_dir().join("flywheel").join("workouts"),
        trainer_backend: Arc::new(BluezBackend::new()),
        ride_clock: Arc::new(MonotonicClock::new()),
    })
    .run();
}

/// Starts the application as [`run`] does, on the given options. GLib is handed only the program name, never the rest of the command line, so a program that parses its own flags can call this without GLib refusing them.
pub fn run_with(options: RunOptions) {
    diagnostics::install_stderr();
    app_for(options).run_with_args(&["flywheel"]);
}
