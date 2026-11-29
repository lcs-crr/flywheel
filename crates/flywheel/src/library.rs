//! The library: the workouts as a list, each with its name, its total time and a Ride button, or the empty state when there are none. It reports what the rider taps and presses, and the workspace does the work.

use adw::prelude::*;
use flywheel_core::{BuiltIn, Format, Ftp, FtpTest, Workout, built_in_workouts, format_total};
use flywheel_trainer::Features;
use gtk::gio;
use relm4::prelude::*;
use uuid::Uuid;

use crate::library_menu_button;
use crate::ride::blocked_reason;

/// The stack page that shows the empty state.
const EMPTY_PAGE: &str = "empty";
/// The stack page that shows the list of workouts.
const LIST_PAGE: &str = "list";

/// The library page. It shows the built-in FTP tests above the workouts it is given, and the count of workout files that could not be read.
pub struct Library {
    list: gtk::ListBox,
    /// The rows of the FTP tests section, which are built again when the trainer or the FTP changes.
    ftp_list: gtk::ListBox,
    stack: gtk::Stack,
    unreadable: gtk::Label,
    /// The workouts that the list shows, kept so that the rows can be built again when the trainer or the FTP changes.
    workouts: Vec<Workout>,
    /// The features of the connected trainer, or None when none is connected.
    trainer: Option<Features>,
    /// The FTP, or None while it is unknown.
    ftp: Option<Ftp>,
}

/// What the workspace tells the library to show.
#[derive(Debug)]
pub enum LibraryInput {
    /// The workouts to list, and how many workout files could not be read.
    Show {
        workouts: Vec<Workout>,
        unreadable: usize,
    },
    /// The features of the connected trainer, or None when none is connected, so each Ride button is enabled or says why it is not.
    TrainerConnected(Option<Features>),
    /// The FTP, or None while it is unknown, so each Ride button is enabled or says why it is not.
    SetFtp(Option<Ftp>),
}

/// What the library reports to the workspace.
#[derive(Debug)]
pub enum LibraryOutput {
    /// The rider pressed New workout.
    New,
    /// The rider tapped a workout to open it.
    Open(Uuid),
    /// The rider pressed the delete button of a workout.
    Delete(Uuid),
    /// The rider pressed the Ride button of a workout.
    Ride(Uuid),
    /// The rider chose a format in the export menu of a workout's row.
    Export(Uuid, Format),
    /// The rider pressed the Ride button of a built-in FTP test, by its stable id.
    RideBuiltIn(&'static str),
    /// The rider pressed Duplicate on a built-in FTP test, by its stable id, which saves an editable copy.
    DuplicateBuiltIn(&'static str),
}

/// The line that says how many workout files could not be read.
pub fn unreadable_text(count: usize) -> String {
    match count {
        1 => "1 workout file could not be read.".to_owned(),
        _ => format!("{count} workout files could not be read."),
    }
}

/// The row of one workout: its name, its total time, a Ride button, and a button that deletes it. The Ride button is disabled when `reason` says why the workout cannot be ridden, and the reason is its tooltip.
fn workout_row(
    workout: &Workout,
    reason: Option<&str>,
    sender: &ComponentSender<Library>,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(workout.name.as_str())
        .subtitle(format_total(workout.total_secs()))
        .activatable(true)
        .build();
    row.set_use_markup(false);

    let id = workout.id;
    let open = sender.clone();
    row.connect_activated(move |_| {
        let _ = open.output(LibraryOutput::Open(id));
    });

    let ride = gtk::Button::with_label("Ride");
    ride.set_valign(gtk::Align::Center);
    ride.set_sensitive(reason.is_none());
    ride.set_tooltip_text(reason);
    let ride_sender = sender.clone();
    ride.connect_clicked(move |_| {
        let _ = ride_sender.output(LibraryOutput::Ride(id));
    });
    row.add_suffix(&ride);

    let export_formats = gio::SimpleActionGroup::new();
    let export_menu = gio::Menu::new();
    for format in [Format::Zwo, Format::Mrc, Format::Erg] {
        let action = gio::SimpleAction::new(&format!("export-{}", format.extension()), None);
        let export_sender = sender.clone();
        action.connect_activate(move |_, _| {
            let _ = export_sender.output(LibraryOutput::Export(id, format));
        });
        export_formats.add_action(&action);
        export_menu.append(
            Some(format.label()),
            Some(&format!("row.export-{}", format.extension())),
        );
    }
    row.insert_action_group("row", Some(&export_formats));
    let export = gtk::MenuButton::new();
    export.set_icon_name("document-save-symbolic");
    export.set_tooltip_text(Some("Export workout"));
    export.set_valign(gtk::Align::Center);
    export.add_css_class("flat");
    export.set_menu_model(Some(&export_menu));
    row.add_suffix(&export);

    let delete = gtk::Button::from_icon_name("user-trash-symbolic");
    delete.set_tooltip_text(Some("Delete workout"));
    delete.set_valign(gtk::Align::Center);
    delete.add_css_class("flat");
    let remove = sender.clone();
    delete.connect_clicked(move |_| {
        let _ = remove.output(LibraryOutput::Delete(id));
    });
    row.add_suffix(&delete);
    row
}

/// The row of a built-in FTP test. It is read-only and has a Ride button. Only the ramp test can be duplicated; the self-paced 8- and 20-minute tests remain rideable as tests, without creating editable copies.
fn built_in_row(
    built_in: &BuiltIn,
    reason: Option<&str>,
    sender: &ComponentSender<Library>,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(built_in.name)
        .subtitle(format_total(built_in.workout.total_secs()))
        .activatable(false)
        .build();
    row.set_use_markup(false);

    let id = built_in.id;
    let ride = gtk::Button::with_label("Ride");
    ride.set_valign(gtk::Align::Center);
    ride.set_sensitive(reason.is_none());
    ride.set_tooltip_text(reason);
    let ride_sender = sender.clone();
    ride.connect_clicked(move |_| {
        let _ = ride_sender.output(LibraryOutput::RideBuiltIn(id));
    });
    row.add_suffix(&ride);

    if built_in.test == Some(FtpTest::Ramp) {
        let duplicate = gtk::Button::with_label("Duplicate");
        duplicate.set_valign(gtk::Align::Center);
        let duplicate_sender = sender.clone();
        duplicate.connect_clicked(move |_| {
            let _ = duplicate_sender.output(LibraryOutput::DuplicateBuiltIn(id));
        });
        row.add_suffix(&duplicate);
    }
    row
}

impl Library {
    /// Rebuilds the rows from the workouts, each with its Ride button as the trainer and the FTP allow.
    fn rebuild(&self, sender: &ComponentSender<Self>) {
        while let Some(row) = self.list.first_child() {
            self.list.remove(&row);
        }
        for workout in &self.workouts {
            let reason = blocked_reason(workout, self.trainer, self.ftp);
            self.list
                .append(&workout_row(workout, reason.as_deref(), sender));
        }
    }

    /// Rebuilds the FTP tests section, so each Ride button is enabled or says why it is not, as the trainer and the FTP allow.
    fn rebuild_built_ins(&self, sender: &ComponentSender<Self>) {
        while let Some(row) = self.ftp_list.first_child() {
            self.ftp_list.remove(&row);
        }
        for built_in in built_in_workouts() {
            let reason = blocked_reason(&built_in.workout, self.trainer, self.ftp);
            self.ftp_list
                .append(&built_in_row(&built_in, reason.as_deref(), sender));
        }
    }
}

impl SimpleComponent for Library {
    /// The trainer button, which the header bar shows at its end, left of the primary menu.
    type Init = gtk::Widget;
    type Input = LibraryInput;
    type Output = LibraryOutput;
    type Root = adw::NavigationPage;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::NavigationPage::builder().title("Flywheel").build()
    }

    fn init(
        trainer_button: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let new_button = gtk::Button::with_label("New workout");
        new_button.add_css_class("suggested-action");
        let new_sender = sender.clone();
        new_button.connect_clicked(move |_| {
            let _ = new_sender.output(LibraryOutput::New);
        });

        let header = adw::HeaderBar::new();
        header.pack_start(&new_button);
        header.pack_end(&library_menu_button());
        header.pack_end(&trainer_button);

        let status = adw::StatusPage::builder()
            .title("No workouts yet")
            .description("Press New workout to compose your first workout.")
            .icon_name("view-list-symbolic")
            .build();

        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        let clamp = adw::Clamp::builder()
            .maximum_size(600)
            .child(&list)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .build();
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&clamp)
            .build();

        let stack = gtk::Stack::new();
        stack.add_named(&status, Some(EMPTY_PAGE));
        stack.add_named(&scrolled, Some(LIST_PAGE));
        stack.set_visible_child_name(EMPTY_PAGE);

        let unreadable = gtk::Label::new(None);
        unreadable.add_css_class("warning");
        unreadable.set_wrap(true);
        unreadable.set_xalign(0.0);
        unreadable.set_margin_top(12);
        unreadable.set_margin_start(12);
        unreadable.set_margin_end(12);
        unreadable.set_visible(false);

        let ftp_title = gtk::Label::new(Some("FTP tests"));
        ftp_title.add_css_class("heading");
        ftp_title.set_xalign(0.0);
        let ftp_list = gtk::ListBox::new();
        ftp_list.add_css_class("boxed-list");
        ftp_list.set_selection_mode(gtk::SelectionMode::None);
        let ftp_section = gtk::Box::new(gtk::Orientation::Vertical, 6);
        ftp_section.append(&ftp_title);
        ftp_section.append(&ftp_list);
        let ftp_clamp = adw::Clamp::builder()
            .maximum_size(600)
            .child(&ftp_section)
            .margin_top(12)
            .margin_start(12)
            .margin_end(12)
            .build();

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&unreadable);
        content.append(&ftp_clamp);
        content.append(&stack);

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&content));
        root.set_child(Some(&toolbar));

        let model = Library {
            list,
            ftp_list,
            stack,
            unreadable,
            workouts: Vec::new(),
            trainer: None,
            ftp: None,
        };
        model.rebuild_built_ins(&sender);
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            LibraryInput::Show {
                workouts,
                unreadable,
            } => {
                let page = if workouts.is_empty() {
                    EMPTY_PAGE
                } else {
                    LIST_PAGE
                };
                self.workouts = workouts;
                self.rebuild(&sender);
                self.stack.set_visible_child_name(page);
                self.unreadable.set_label(&unreadable_text(unreadable));
                self.unreadable.set_visible(unreadable > 0);
            }
            LibraryInput::TrainerConnected(features) => {
                self.trainer = features;
                self.rebuild(&sender);
                self.rebuild_built_ins(&sender);
            }
            LibraryInput::SetFtp(ftp) => {
                self.ftp = ftp;
                self.rebuild(&sender);
                self.rebuild_built_ins(&sender);
            }
        }
    }
}
