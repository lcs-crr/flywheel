//! The workspace: the library, the composer and the ride page on one navigation stack, the toasts, and the workout files that the library and the composer show. It loads the files, saves and deletes them, keeps the library up to date, and pushes and drops the ride page.

use std::path::PathBuf;
use std::sync::Arc;

use flywheel_core::{Ftp, Ride, Workout, WorkoutStore, plan, sort_workouts};
use relm4::prelude::*;
use relm4::tokio::sync::oneshot;
use uuid::Uuid;

use crate::composer::{Composer, ComposerInit, ComposerInput, ComposerOutput};
use crate::library::{Library, LibraryInput, LibraryOutput};
use crate::ride::{RideClock, blocked_reason};
use crate::ride_screen::{RideOutput, RideScreen, RideScreenInit, RideScreenInput};
use crate::trainer_status::ConnectedTrainer;

/// The name that a new workout starts with.
const UNTITLED_WORKOUT: &str = "Untitled workout";

/// What the workspace starts from.
pub struct WorkspaceInit {
    /// The folder of the workout files.
    pub workouts_dir: PathBuf,
    /// The FTP that the composer shows the targets in watts of, or None while the FTP is unknown.
    pub ftp: Option<Ftp>,
    /// The trainer button, which the library's header bar shows.
    pub trainer_button: gtk::Widget,
    /// The clock that a ride reads its time from.
    pub ride_clock: Arc<dyn RideClock>,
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
    /// The rider pressed Stop on the ride page, or Back to library on its complete page.
    LeaveRide,
    /// A page was popped off the navigation stack. The ride or the composer that the page belongs to is dropped.
    Popped(adw::NavigationPage),
    /// The FTP changed, so the composer shows the targets in new watts.
    SetFtp(Ftp),
    /// A trainer is connected, so the Ride buttons can be enabled.
    TrainerConnected(ConnectedTrainer),
    /// The trainer link ended, so a running ride pauses and says so.
    TrainerDisconnected,
    /// The window is closing. `done` is sent once the trainer has been told to stop, which is at once when no ride is running.
    Close(oneshot::Sender<()>),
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
    /// The ride page while a ride is open. Dropping it stops the ride.
    ride: Option<Controller<RideScreen>>,
    /// The trainer that is connected, which a ride sends its commands to.
    trainer: Option<ConnectedTrainer>,
    /// The clock that a ride reads its time from.
    clock: Arc<dyn RideClock>,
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
            })
            .forward(sender.input_sender(), |output| match output {
                ComposerOutput::Ride(workout) => WorkspaceInput::RideFromComposer(workout),
            });
        composer.emit(ComposerInput::TrainerConnected(self.trainer.is_some()));
        let page = composer.widget().clone();
        self.navigation.push(&page);
        self.composer = Some(composer);
    }

    /// Pushes the ride page for `workout` onto the navigation stack, which starts its countdown. A workout that cannot be ridden now says why in a toast instead.
    fn start_ride(&mut self, workout: &Workout, sender: &ComponentSender<Self>) {
        if self.ride.is_some() {
            return;
        }
        if let Some(reason) = blocked_reason(workout, self.trainer.is_some(), self.ftp) {
            self.toast(&reason);
            return;
        }
        let (Some(trainer), Some(ftp), Ok(steps)) =
            (self.trainer.as_ref(), self.ftp, plan(workout))
        else {
            return;
        };
        let controller = RideScreen::builder()
            .launch(RideScreenInit {
                workout_name: workout.name.clone(),
                ride: Ride::new(steps, ftp),
                trainer: trainer.trainer(),
                clock: self.clock.clone(),
            })
            .forward(sender.input_sender(), |output| match output {
                RideOutput::Leave => WorkspaceInput::LeaveRide,
            });
        self.navigation.push(controller.widget());
        self.ride = Some(controller);
    }

    /// Tells the library and the open composer whether a trainer is connected, so their Ride buttons follow it.
    fn set_trainer_connected(&self, connected: bool) {
        self.library.emit(LibraryInput::TrainerConnected(connected));
        if let Some(composer) = &self.composer {
            composer.emit(ComposerInput::TrainerConnected(connected));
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
}

impl SimpleComponent for Workspace {
    type Init = WorkspaceInit;
    type Input = WorkspaceInput;
    type Output = ();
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
            ride: None,
            trainer: None,
            clock: init.ride_clock,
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
                    self.start_ride(&workout, &sender);
                }
            }
            WorkspaceInput::RideFromComposer(workout) => self.start_ride(&workout, &sender),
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
            WorkspaceInput::TrainerConnected(trainer) => {
                self.trainer = Some(trainer);
                self.set_trainer_connected(true);
            }
            WorkspaceInput::TrainerDisconnected => {
                self.trainer = None;
                if let Some(ride) = &self.ride {
                    ride.emit(RideScreenInput::TrainerLost);
                }
                self.set_trainer_connected(false);
            }
            WorkspaceInput::Close(done) => match &self.ride {
                Some(ride) => ride.emit(RideScreenInput::Flush(done)),
                None => {
                    let _ = done.send(());
                }
            },
        }
    }
}
