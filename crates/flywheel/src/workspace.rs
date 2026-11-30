//! The workspace: the library, the composer and the ride page on one navigation stack, the toasts, and the workout files that the library and the composer show. It loads the files, saves and deletes them, keeps the library up to date, and pushes and drops the ride page.

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use flywheel_core::{
    ExportError, Format, Ftp, FtpTest, PowerZone, Ride, Workout, WorkoutStore, built_in_workouts,
    export_workout, import_workout, plan, sort_workouts, unique_name,
};
use flywheel_trainer::DiscoveredTrainer;
use flywheel_trainer::Features;
use gtk::gio;
use relm4::prelude::*;
use relm4::tokio::sync::oneshot;
use uuid::Uuid;

use crate::composer::{Composer, ComposerInit, ComposerInput, ComposerOutput};
use crate::library::{Library, LibraryInput, LibraryOutput};
use crate::ride::{RideClock, blocked_reason};
use crate::ride_screen::{RideOutput, RideScreen, RideScreenInit, RideScreenInput};
use crate::screen_keeper::ScreenKeeper;
use crate::trainer_status::ConnectedTrainer;
use crate::transfer::{self, FileResult, Imported};

/// The name that a new workout starts with.
const UNTITLED_WORKOUT: &str = "Untitled workout";

/// What the workspace starts from.
pub struct WorkspaceInit {
    /// The folder of the workout files.
    pub workouts_dir: PathBuf,
    /// The FTP that the composer shows the targets in watts of, or None while the FTP is unknown.
    pub ftp: Option<Ftp>,
    /// The power zones the composer offers as FTP-relative target choices.
    pub power_zones: Vec<PowerZone>,
    /// The trainer button, which the library's header bar shows.
    pub trainer_button: gtk::Widget,
    /// The clock that a ride reads its time from.
    pub ride_clock: Arc<dyn RideClock>,
    /// The keeper that holds the screen awake during a ride.
    pub screen_keeper: Rc<dyn ScreenKeeper>,
}

/// What the workspace reacts to: the library's requests, the composer's pages, the ride, the trainer, and the FTP.
#[derive(Debug)]
pub enum WorkspaceInput {
    /// The rider pressed New workout.
    New,
    /// The rider opened a workout from the library.
    Open(Uuid),
    /// The rider deleted a workout from the library.
    Delete(Uuid),
    /// The rider pressed Undo on the toast of a deleted workout, so the workout comes back.
    Restore(Workout),
    /// The rider pressed Ride on a workout in the library.
    RideFromLibrary(Uuid),
    /// The rider pressed Ride in the composer, with the workout as it is now.
    RideFromComposer(Workout),
    /// The rider restarted a voided FTP test, so its ride starts again with this workout and test.
    RestartRide(Workout, FtpTest),
    /// The rider pressed Ride on a built-in FTP test in the library, by its stable id.
    RideBuiltIn(&'static str),
    /// The rider pressed Duplicate on a built-in FTP test in the library, by its stable id. A plain, editable copy is saved, and nothing opens.
    DuplicateBuiltIn(&'static str),
    /// The rider chose to set the FTP to the score of a finished FTP test.
    FtpChosen(Ftp),
    /// The rider pressed Stop on the ride page, or Back to library on its complete page.
    LeaveRide,
    /// A page was popped off the navigation stack. The ride or the composer that the page belongs to is dropped.
    Popped(adw::NavigationPage),
    /// The FTP changed, so the composer shows the targets in new watts.
    SetFtp(Ftp),
    /// The configured FTP-relative power zones changed.
    SetPowerZones(Vec<PowerZone>),
    /// A trainer is connected, so the Ride buttons can be enabled.
    TrainerConnected(ConnectedTrainer),
    /// The rider ended the trainer link, so a running ride pauses and says so, without trying to reconnect.
    TrainerDisconnected,
    /// The trainer dropped the link on its own, so a running ride pauses and reconnects to the same trainer.
    TrainerLost(DiscoveredTrainer),
    /// A reconnect that the ride asked for failed, so the ride tries again later.
    ReconnectFailed,
    /// The ride asked to reconnect to the trainer that was lost. The workspace passes the request on to the trainer status.
    RideReconnect(DiscoveredTrainer),
    /// The window is closing. `done` is sent once the trainer has been told to stop, which is at once when no ride is running.
    Close(oneshot::Sender<()>),
    /// The rider chose workout files to import. Each one is read and saved, and a summary says what became of it.
    Import(Vec<PathBuf>),
    /// The rider chose Export in a workout's row in the library, so they are asked where to save it.
    Export(Uuid, Format),
    /// The rider chose the file to export a workout to, so the workout is written there.
    ExportTo {
        id: Uuid,
        format: Format,
        path: PathBuf,
    },
}

/// What the workspace asks of the rest of the window.
#[derive(Debug)]
pub enum WorkspaceOutput {
    /// A running ride lost its trainer and asks for a reconnect to the same trainer.
    Reconnect(DiscoveredTrainer),
    /// The rider chose to set the FTP to the score of a finished FTP test, so the main window saves it and tells the rest of the app.
    FtpChanged(Ftp),
}

/// The workspace. It holds the navigation stack, the composer while one is open, and the workouts the library shows.
pub struct Workspace {
    toasts: adw::ToastOverlay,
    navigation: adw::NavigationView,
    library: Controller<Library>,
    composer: Option<Controller<Composer>>,
    store: WorkoutStore,
    workouts: Vec<Workout>,
    ftp: Option<Ftp>,
    power_zones: Vec<PowerZone>,
    /// The ride page while a ride is open. Dropping it stops the ride.
    ride: Option<Controller<RideScreen>>,
    /// The trainer that is connected, which a ride sends its commands to.
    trainer: Option<ConnectedTrainer>,
    /// The clock that a ride reads its time from.
    clock: Arc<dyn RideClock>,
    /// The keeper that holds the screen awake during a ride.
    screen_keeper: Rc<dyn ScreenKeeper>,
    /// The library's page, which Stop returns to.
    library_page: adw::NavigationPage,
}

/// A toast that shows `text` as it is, without reading markup in it.
fn plain_toast(text: &str) -> adw::Toast {
    let toast = adw::Toast::new(text);
    toast.set_use_markup(false);
    toast
}

impl Workspace {
    /// Shows `text` in a toast over the window.
    fn toast(&self, text: &str) {
        self.toasts.add_toast(plain_toast(text));
    }

    /// Reads the workout files, keeps them for the composer, and shows them in the library with the count of files that could not be read.
    fn reload(&mut self) {
        match self.store.load_all() {
            Ok(loaded) => {
                let unreadable = loaded.skipped.len();
                let mut workouts = loaded.workouts;
                sort_workouts(&mut workouts);
                self.workouts = workouts;
                self.library.emit(LibraryInput::Show {
                    workouts: self.workouts.clone(),
                    unreadable,
                });
            }
            Err(error) => self.toast(&format!("The workouts could not be read: {error}")),
        }
    }

    /// Pushes a composer for `workout` onto the navigation stack, and tells it whether a trainer is connected.
    fn open(&mut self, workout: Workout, sender: &ComponentSender<Self>) {
        let composer = Composer::builder()
            .launch(ComposerInit {
                store: self.store.clone(),
                workout,
                ftp: self.ftp,
                power_zones: self.power_zones.clone(),
            })
            .forward(sender.input_sender(), |output| match output {
                ComposerOutput::Ride(workout) => WorkspaceInput::RideFromComposer(workout),
            });
        composer.emit(ComposerInput::TrainerConnected(self.trainer_features()));
        let page = composer.widget().clone();
        self.navigation.push(&page);
        self.composer = Some(composer);
    }

    /// Pushes the ride page for `workout` onto the navigation stack, which starts its countdown. A workout that cannot be ridden now says why in a toast instead. A workout that is an FTP test is ridden as that test, with its intensity and skipping refused.
    fn start_ride(
        &mut self,
        workout: &Workout,
        test: Option<FtpTest>,
        sender: &ComponentSender<Self>,
    ) {
        if self.ride.is_some() {
            return;
        }
        if let Some(reason) = blocked_reason(workout, self.trainer_features(), self.ftp) {
            self.toast(&reason);
            return;
        }
        let (Some(trainer), Some(ftp), Ok(steps)) =
            (self.trainer.as_ref(), self.ftp, plan(workout))
        else {
            return;
        };
        let ride = match test {
            Some(_) => Ride::test(steps, ftp),
            None => Ride::new(steps, ftp),
        };
        let controller = RideScreen::builder()
            .launch(RideScreenInit {
                workout: workout.clone(),
                ride,
                trainer: trainer.trainer(),
                clock: self.clock.clone(),
                screen_keeper: self.screen_keeper.clone(),
                test,
            })
            .forward(sender.input_sender(), |output| match output {
                RideOutput::Leave => WorkspaceInput::LeaveRide,
                RideOutput::Reconnect(device) => WorkspaceInput::RideReconnect(device),
                RideOutput::FtpChosen(ftp) => WorkspaceInput::FtpChosen(ftp),
                RideOutput::Restart(workout, test) => WorkspaceInput::RestartRide(workout, test),
            });
        self.navigation.push(controller.widget());
        self.ride = Some(controller);
    }

    /// Saves an editable copy of the built-in FTP test with `id`, named like the test and numbered if a saved workout already has that name. The copy is not opened, and the library lists it.
    fn duplicate_built_in(&mut self, id: &str) {
        let Some(built_in) = built_in_workouts()
            .into_iter()
            .find(|built_in| built_in.id == id)
        else {
            return;
        };
        let taken: Vec<&str> = self
            .workouts
            .iter()
            .map(|workout| workout.name.as_str())
            .collect();
        let name = unique_name(built_in.name, taken);
        match built_in.copy(&name) {
            Ok(workout) => match self.store.save(&workout) {
                Ok(()) => self.reload(),
                Err(error) => self.toast(&format!("The workout could not be saved: {error}")),
            },
            Err(error) => self.toast(&error.to_string()),
        }
    }

    /// The features of the connected trainer, or None when none is connected.
    fn trainer_features(&self) -> Option<Features> {
        self.trainer
            .as_ref()
            .map(|connected| connected.trainer().features())
    }

    /// Tells the library and the open composer whether a trainer is connected and what it can do, so their Ride buttons follow it.
    fn set_trainer_connected(&self, features: Option<Features>) {
        self.library.emit(LibraryInput::TrainerConnected(features));
        if let Some(composer) = &self.composer {
            composer.emit(ComposerInput::TrainerConnected(features));
        }
    }

    /// Shows a toast that says the workout was deleted, with an Undo button that brings it back.
    fn show_deleted(&self, workout: Workout, sender: &ComponentSender<Self>) {
        let toast = plain_toast(&format!("Deleted \"{}\"", workout.name));
        toast.set_button_label(Some("Undo"));
        let undo = sender.clone();
        toast.connect_button_clicked(move |_| {
            undo.input(WorkspaceInput::Restore(workout.clone()));
        });
        self.toasts.add_toast(toast);
    }

    /// Reads and saves each file in `paths`, then shows the summary of what became of each one. A workout whose name is taken gets a number after it, and the names that the files before it were saved under count as taken too.
    fn import(&mut self, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }
        let mut taken: Vec<String> = self
            .workouts
            .iter()
            .map(|workout| workout.name.clone())
            .collect();
        let mut results = Vec::new();
        for path in paths {
            let file = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let outcome = self.import_file(path, &mut taken);
            results.push(FileResult { file, outcome });
        }
        self.reload();
        transfer::summary_dialog(&results).present(Some(&self.toasts));
    }

    /// Reads one workout file, gives its workout a name that no other workout has, and saves it. The file's extension, without case, says which format it is, and an extension that no format has is refused. The file name without its extension names the workout when the file gives none.
    fn import_file(&self, path: &Path, taken: &mut Vec<String>) -> Result<Imported, String> {
        let format = path
            .extension()
            .and_then(|extension| extension.to_str())
            .and_then(Format::from_extension)
            .ok_or_else(|| "Unknown file type.".to_owned())?;
        let text = transfer::read_workout_file(path, format)?;
        let fallback = path.file_stem().unwrap_or_default().to_string_lossy();
        let imported = import_workout(format, &text, &fallback, self.ftp)
            .map_err(|error| error.to_string())?;
        let mut workout = imported.workout;
        let name = unique_name(&workout.name, taken.iter().map(String::as_str));
        workout.set_name(&name).map_err(|error| error.to_string())?;
        self.store
            .save(&workout)
            .map_err(|error| format!("The workout could not be saved: {error}"))?;
        taken.push(name.clone());
        Ok(Imported {
            name,
            notes: imported.notes,
        })
    }

    /// Asks where to save a workout, with its name as the file name, and sends the path the rider chooses back to the workspace. A workout that the format cannot hold is refused before the rider is asked for a file.
    fn choose_export(&self, id: Uuid, format: Format, sender: &ComponentSender<Self>) {
        let Some(workout) = self.workouts.iter().find(|workout| workout.id == id) else {
            return;
        };
        if let Err(error) = export_workout(format, workout, self.ftp) {
            self.refuse_export(error);
            return;
        }
        let dialog = gtk::FileDialog::builder().title("Export workout").build();
        let file_name = format!("{}.{}", workout.name.replace('/', "-"), format.extension());
        dialog.set_initial_name(Some(&file_name));
        let parent = self
            .toasts
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok());
        let sender = sender.clone();
        dialog.save(parent.as_ref(), gio::Cancellable::NONE, move |chosen| {
            if let Some(path) = chosen.ok().and_then(|file| file.path()) {
                sender.input(WorkspaceInput::ExportTo { id, format, path });
            }
        });
    }

    /// Says why a workout cannot be exported in a format. A missing FTP gets a toast; lost workout behavior gets a dialog before export is cancelled.
    fn refuse_export(&self, error: ExportError) {
        match error {
            ExportError::FreeRideBlock
            | ExportError::SteppedRamp
            | ExportError::Repeat
            | ExportError::WorkoutDescription
            | ExportError::OpenEnded
            | ExportError::PowerRange
            | ExportError::Cadence
            | ExportError::InvalidCadence
            | ExportError::DurationPrecision
            | ExportError::BlockBoundary
            | ExportError::FlatRamp => {
                let dialog = adw::AlertDialog::new(
                    Some("This workout cannot be exported"),
                    Some(&error.to_string()),
                );
                dialog.add_response("close", "Close");
                dialog.set_close_response("close");
                dialog.set_default_response(Some("close"));
                dialog.present(Some(&self.toasts));
            }
            ExportError::FtpNeeded => self.toast(&error.to_string()),
        }
    }

    /// Writes the workout as a file of `format` at `path`, and says so in a toast, with a line for each kind of thing the file leaves out. A workout that the format cannot hold is refused without a file being written. A file that cannot be written says so in a toast too, and no folder is made for it, and it is not said to have left anything out.
    fn export(&self, id: Uuid, format: Format, path: &Path) {
        let Some(workout) = self.workouts.iter().find(|workout| workout.id == id) else {
            return;
        };
        let exported = match export_workout(format, workout, self.ftp) {
            Ok(exported) => exported,
            Err(error) => {
                self.refuse_export(error);
                return;
            }
        };
        match fs::write(path, &exported.text) {
            Ok(()) => {
                let mut message = format!("Exported \"{}\".", workout.name);
                for note in &exported.left_out {
                    message.push(' ');
                    message.push_str(&note.to_string());
                }
                self.toast(&message);
            }
            Err(error) => {
                log::warn!("the export could not be written: {error}");
                self.toast("Could not write the file.");
            }
        }
    }
}

impl SimpleComponent for Workspace {
    type Init = WorkspaceInit;
    type Input = WorkspaceInput;
    type Output = WorkspaceOutput;
    type Root = adw::ToastOverlay;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::ToastOverlay::new()
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let library = Library::builder().launch(init.trainer_button).forward(
            sender.input_sender(),
            |output| match output {
                LibraryOutput::New => WorkspaceInput::New,
                LibraryOutput::Open(id) => WorkspaceInput::Open(id),
                LibraryOutput::Delete(id) => WorkspaceInput::Delete(id),
                LibraryOutput::Ride(id) => WorkspaceInput::RideFromLibrary(id),
                LibraryOutput::Export(id, format) => WorkspaceInput::Export(id, format),
                LibraryOutput::RideBuiltIn(id) => WorkspaceInput::RideBuiltIn(id),
                LibraryOutput::DuplicateBuiltIn(id) => WorkspaceInput::DuplicateBuiltIn(id),
            },
        );
        library.emit(LibraryInput::SetFtp(init.ftp));

        let library_page = library.widget().clone();
        let navigation = adw::NavigationView::new();
        navigation.push(library.widget());
        let popped = sender.clone();
        navigation.connect_popped(move |_, page| {
            popped.input(WorkspaceInput::Popped(page.clone()));
        });
        root.set_child(Some(&navigation));

        let mut model = Workspace {
            toasts: root.clone(),
            navigation,
            library,
            composer: None,
            store: WorkoutStore::new(init.workouts_dir),
            workouts: Vec::new(),
            ftp: init.ftp,
            power_zones: init.power_zones,
            ride: None,
            trainer: None,
            clock: init.ride_clock,
            screen_keeper: init.screen_keeper,
            library_page,
        };
        model.reload();
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            WorkspaceInput::New => match Workout::new(UNTITLED_WORKOUT) {
                Ok(workout) => match self.store.save(&workout) {
                    Ok(()) => {
                        self.reload();
                        self.open(workout, &sender);
                    }
                    Err(error) => {
                        self.toast(&format!("The workout could not be saved: {error}"));
                    }
                },
                Err(error) => self.toast(&error.to_string()),
            },
            WorkspaceInput::Open(id) => {
                if let Some(workout) = self.workouts.iter().find(|workout| workout.id == id) {
                    let workout = workout.clone();
                    self.open(workout, &sender);
                }
            }
            WorkspaceInput::Delete(id) => {
                let Some(workout) = self.workouts.iter().find(|workout| workout.id == id) else {
                    return;
                };
                let workout = workout.clone();
                match self.store.delete(id) {
                    Ok(()) => {
                        self.reload();
                        self.show_deleted(workout, &sender);
                    }
                    Err(error) => {
                        self.toast(&format!("The workout could not be deleted: {error}"));
                    }
                }
            }
            WorkspaceInput::Restore(workout) => match self.store.save(&workout) {
                Ok(()) => self.reload(),
                Err(error) => self.toast(&format!("The workout could not be restored: {error}")),
            },
            WorkspaceInput::RideFromLibrary(id) => {
                let found = self
                    .workouts
                    .iter()
                    .find(|workout| workout.id == id)
                    .cloned();
                if let Some(workout) = found {
                    self.start_ride(&workout, None, &sender);
                }
            }
            WorkspaceInput::RideFromComposer(workout) => {
                self.start_ride(&workout, None, &sender);
            }
            WorkspaceInput::RideBuiltIn(id) => {
                let found = built_in_workouts()
                    .into_iter()
                    .find(|built_in| built_in.id == id);
                if let Some(built_in) = found {
                    self.start_ride(&built_in.workout, built_in.test, &sender);
                }
            }
            WorkspaceInput::DuplicateBuiltIn(id) => self.duplicate_built_in(id),
            WorkspaceInput::FtpChosen(ftp) => {
                let _ = sender.output(WorkspaceOutput::FtpChanged(ftp));
            }
            WorkspaceInput::LeaveRide => {
                self.navigation.pop_to_page(&self.library_page);
            }
            WorkspaceInput::Popped(page) => {
                if self
                    .ride
                    .as_ref()
                    .is_some_and(|ride| ride.widget() == &page)
                {
                    self.ride = None;
                }
                if self
                    .composer
                    .as_ref()
                    .is_some_and(|composer| composer.widget() == &page)
                {
                    self.composer = None;
                }
                self.reload();
            }
            WorkspaceInput::SetFtp(ftp) => {
                self.ftp = Some(ftp);
                self.library.emit(LibraryInput::SetFtp(Some(ftp)));
                if let Some(composer) = &self.composer {
                    composer.emit(ComposerInput::SetFtp(ftp));
                }
            }
            WorkspaceInput::SetPowerZones(zones) => {
                self.power_zones = zones.clone();
                if let Some(composer) = &self.composer {
                    composer.emit(ComposerInput::SetPowerZones(zones));
                }
            }
            WorkspaceInput::TrainerConnected(trainer) => {
                if let Some(ride) = &self.ride {
                    ride.emit(RideScreenInput::TrainerConnected(trainer.clone()));
                }
                self.trainer = Some(trainer);
                self.set_trainer_connected(self.trainer_features());
            }
            WorkspaceInput::TrainerDisconnected => {
                self.trainer = None;
                if let Some(ride) = &self.ride {
                    ride.emit(RideScreenInput::TrainerLost(None));
                }
                self.set_trainer_connected(None);
            }
            WorkspaceInput::TrainerLost(device) => {
                self.trainer = None;
                if let Some(ride) = &self.ride {
                    ride.emit(RideScreenInput::TrainerLost(Some(device)));
                }
                self.set_trainer_connected(None);
            }
            WorkspaceInput::ReconnectFailed => {
                if let Some(ride) = &self.ride {
                    ride.emit(RideScreenInput::ReconnectFailed);
                }
            }
            WorkspaceInput::RideReconnect(device) => {
                let _ = sender.output(WorkspaceOutput::Reconnect(device));
            }
            WorkspaceInput::RestartRide(workout, test) => {
                // The old ride has taken its stop, so its page leaves the stack and the test starts again on a fresh ride.
                self.ride = None;
                self.navigation.pop_to_page(&self.library_page);
                self.start_ride(&workout, Some(test), &sender);
            }
            WorkspaceInput::Close(done) => match &self.ride {
                Some(ride) => ride.emit(RideScreenInput::Close(done)),
                None => {
                    let _ = done.send(());
                }
            },
            WorkspaceInput::Import(paths) => self.import(&paths),
            WorkspaceInput::Export(id, format) => self.choose_export(id, format, &sender),
            WorkspaceInput::ExportTo { id, format, path } => self.export(id, format, &path),
        }
    }
}
