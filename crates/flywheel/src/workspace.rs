//! The workspace: the library and the composer on one navigation stack, the toasts, and the workout files that both show. It loads the files, saves and deletes them, and keeps the library up to date.

use std::path::PathBuf;

use flywheel_core::{Ftp, Workout, WorkoutStore, sort_workouts};
use relm4::prelude::*;
use uuid::Uuid;

use crate::composer::{Composer, ComposerInit, ComposerInput};
use crate::library::{Library, LibraryInput, LibraryOutput};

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
}

/// What the workspace reacts to: the library's requests, the composer's pages, and the FTP.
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
    /// The composer was popped off the navigation stack, so the library shows again.
    Popped,
    /// The FTP changed, so the composer shows the targets in new watts.
    SetFtp(Ftp),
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

    /// Pushes a composer for `workout` onto the navigation stack.
    fn open(&mut self, workout: Workout) {
        let composer = Composer::builder()
            .launch(ComposerInit {
                store: self.store.clone(),
                workout,
                ftp: self.ftp,
            })
            .detach();
        let page = composer.widget().clone();
        self.navigation.push(&page);
        self.composer = Some(composer);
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
            },
        );

        let navigation = adw::NavigationView::new();
        navigation.push(library.widget());
        let popped = sender.clone();
        navigation.connect_popped(move |_, _| popped.input(WorkspaceInput::Popped));
        root.set_child(Some(&navigation));

        let mut model = Workspace {
            toasts: root.clone(),
            navigation,
            library,
            composer: None,
            store: WorkoutStore::new(init.workouts_dir),
            workouts: Vec::new(),
            ftp: init.ftp,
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
                        self.open(workout);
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
                    self.open(workout);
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
            WorkspaceInput::Popped => {
                self.composer = None;
                self.reload();
            }
            WorkspaceInput::SetFtp(ftp) => {
                self.ftp = Some(ftp);
                if let Some(composer) = &self.composer {
                    composer.emit(ComposerInput::SetFtp(ftp));
                }
            }
        }
    }
}
