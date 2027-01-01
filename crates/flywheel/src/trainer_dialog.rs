//! The trainer dialog. It shows system-connected trainers, a connection in progress, or the connected trainer with its live power and cadence. Its buttons pass the rider's choice back to the status, which holds the link, so closing the dialog leaves the selection in place.

use adw::prelude::*;
use flywheel_core::RememberedTrainer;
use flywheel_trainer::{Reading, SystemTrainer, TrainerError};
use relm4::prelude::*;

use crate::trainer_status::Status;

/// The text for Bluetooth being off, or no adapter being found.
const BLUETOOTH_OFF: &str = "Bluetooth is off, or no Bluetooth adapter was found. Turn Bluetooth on in your system settings, or plug in an adapter, then try again.";
/// The text for a trainer that another app is already controlling.
const HELD_BY_ANOTHER_APP: &str =
    "Another app is already controlling this trainer. Close it, then try again.";
/// The text for a connection that failed for any other reason.
const CONNECTION_FAILED: &str =
    "Flywheel could not connect to the trainer. Make sure it is on and nearby, then try again.";

/// What the dialog shows. The trainer status builds a new one whenever something changes.
#[derive(Debug, Clone)]
pub struct View {
    pub status: Status,
    /// The error of the last try, shown inline until the rider picks a trainer again.
    pub error: Option<TrainerError>,
    pub reading: Option<Reading>,
    /// Trainers currently reported by the system Bluetooth service.
    pub available: Vec<SystemTrainer>,
    /// Previously used trainers that are not currently available.
    pub unavailable: Vec<RememberedTrainer>,
    /// Whether Stop using trainer and Forget trainer are allowed. They are not while a ride is active.
    pub can_stop_using: bool,
    /// Whether the initial system trainer query is still running.
    pub checking: bool,
}

/// What the dialog reacts to.
#[derive(Debug)]
pub enum TrainerDialogInput {
    /// The trainer status sent a new view.
    Show(View),
    /// The rider chose a trainer with an active Bluetooth link.
    Pick(SystemTrainer),
    /// The rider pressed Stop using trainer.
    Disconnect,
    /// The rider pressed Forget trainer.
    Forget,
    /// The rider closed the dialog.
    Closed,
}

/// What the dialog tells the trainer status.
#[derive(Debug)]
pub enum TrainerDialogOutput {
    Pick(SystemTrainer),
    Disconnect,
    Forget,
    Closed,
}

/// The trainer dialog. It holds only the last view that it was sent.
pub struct TrainerDialog {
    view: View,
    /// Whether the last message changed trainer choices. The rows are rebuilt only then, because the status sends a view on every reading and a rebuild can swallow a click that is in progress.
    choices_changed: bool,
}

#[relm4::component(pub)]
impl SimpleComponent for TrainerDialog {
    type Init = View;
    type Input = TrainerDialogInput;
    type Output = TrainerDialogOutput;

    view! {
        adw::Dialog {
            set_title: "Trainer",
            set_content_width: 360,
            set_follows_content_size: true,
            connect_closed => TrainerDialogInput::Closed,
            #[wrap(Some)]
            set_child = &adw::ToolbarView {
                add_top_bar = &adw::HeaderBar {},
                #[wrap(Some)]
                set_content = &gtk::ScrolledWindow {
                    set_hscrollbar_policy: gtk::PolicyType::Never,
                    set_vscrollbar_policy: gtk::PolicyType::Automatic,
                    set_min_content_height: 120,
                    set_max_content_height: 600,
                    set_propagate_natural_height: true,
                    #[wrap(Some)]
                    set_child = &gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 12,
                        set_margin_top: 12,
                        set_margin_bottom: 12,
                        set_margin_start: 12,
                        set_margin_end: 12,
                    gtk::Label {
                        set_wrap: true,
                        set_xalign: 0.0,
                        #[watch]
                        set_visible: model.view.error.is_some(),
                        #[watch]
                        set_label: &model.error_message(),
                    },
                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 12,
                        #[watch]
                        set_visible: model.choosing(),
                        gtk::Box {
                            set_spacing: 8,
                            gtk::Spinner {
                                #[watch]
                                set_spinning: model.view.checking,
                                #[watch]
                                set_visible: model.view.checking,
                            },
                            gtk::Label {
                                #[watch]
                                set_label: if model.view.checking { "Checking for trainers" } else { "Available trainers" },
                                set_xalign: 0.0,
                            },
                        },
                        #[name = "rows"]
                        gtk::ListBox {
                            add_css_class: "boxed-list",
                            set_selection_mode: gtk::SelectionMode::None,
                        },
                        gtk::Label {
                            set_wrap: true,
                            set_xalign: 0.0,
                            set_label: "Connect your trainer in Bluetooth Settings to use it in Flywheel.",
                        },
                        gtk::LinkButton::with_label("https://github.com/lcs-crr/flywheel/blob/main/docs/trainer-connection-troubleshooting.md", "Troubleshoot trainer connection"),
                    },
                    gtk::Box {
                        set_spacing: 8,
                        #[watch]
                        set_visible: model.connecting(),
                        gtk::Spinner {
                            set_spinning: true,
                        },
                        gtk::Label {
                            set_xalign: 0.0,
                            #[watch]
                            set_label: &model.connecting_text(),
                        },
                    },
                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 12,
                        #[watch]
                        set_visible: model.connected(),
                        gtk::Label {
                            add_css_class: "title-2",
                            set_xalign: 0.0,
                            #[watch]
                            set_label: &model.connected_name(),
                        },
                        gtk::Label {
                            set_xalign: 0.0,
                            #[watch]
                            set_label: &power_text(model.view.reading),
                        },
                        gtk::Label {
                            set_xalign: 0.0,
                            #[watch]
                            set_label: &cadence_text(model.view.reading),
                        },
                        gtk::Box {
                            set_spacing: 8,
                            set_halign: gtk::Align::End,
                            gtk::Button {
                                set_label: "Stop using trainer",
                                #[watch]
                                set_sensitive: model.view.can_stop_using,
                                connect_clicked => TrainerDialogInput::Disconnect,
                            },
                            gtk::Button {
                                set_label: "Forget trainer",
                                #[watch]
                                set_sensitive: model.view.can_stop_using,
                                connect_clicked => TrainerDialogInput::Forget,
                            },
                        },
                    },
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
        let model = TrainerDialog {
            view: init,
            choices_changed: false,
        };
        let widgets = view_output!();
        model.rebuild_rows(&widgets.rows, sender.input_sender());
        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        self.choices_changed = false;
        match message {
            TrainerDialogInput::Show(view) => {
                self.choices_changed = self.view.available != view.available
                    || self.view.unavailable != view.unavailable;
                self.view = view;
            }
            TrainerDialogInput::Pick(trainer) => {
                let _ = sender.output(TrainerDialogOutput::Pick(trainer));
            }
            TrainerDialogInput::Disconnect => {
                let _ = sender.output(TrainerDialogOutput::Disconnect);
            }
            TrainerDialogInput::Forget => {
                let _ = sender.output(TrainerDialogOutput::Forget);
            }
            TrainerDialogInput::Closed => {
                let _ = sender.output(TrainerDialogOutput::Closed);
            }
        }
    }

    fn post_view() {
        if model.choices_changed {
            model.rebuild_rows(rows, sender.input_sender());
        }
    }
}

impl TrainerDialog {
    fn rebuild_rows(&self, rows: &gtk::ListBox, input: &relm4::Sender<TrainerDialogInput>) {
        while let Some(child) = rows.first_child() {
            rows.remove(&child);
        }
        for trainer in &self.view.available {
            let row = adw::ActionRow::builder()
                .title(trainer.name.as_str())
                .activatable(true)
                .build();
            let input = input.clone();
            let trainer = trainer.clone();
            row.connect_activated(move |_| {
                let _ = input.send(TrainerDialogInput::Pick(trainer.clone()));
            });
            rows.append(&row);
        }
        for trainer in &self.view.unavailable {
            let row = adw::ActionRow::builder()
                .title(trainer.name.as_str())
                .subtitle("Disconnected")
                .sensitive(false)
                .build();
            rows.append(&row);
        }
    }

    fn choosing(&self) -> bool {
        matches!(self.view.status, Status::Disconnected)
    }

    fn connecting(&self) -> bool {
        matches!(self.view.status, Status::Connecting(_))
    }

    fn connected(&self) -> bool {
        matches!(self.view.status, Status::Connected(_))
    }

    fn connecting_text(&self) -> String {
        match &self.view.status {
            Status::Connecting(trainer) => format!("Connecting to {}", trainer.name),
            _ => String::new(),
        }
    }

    fn connected_name(&self) -> String {
        match &self.view.status {
            Status::Connected(trainer) => trainer.name.clone(),
            _ => String::new(),
        }
    }

    fn error_message(&self) -> String {
        self.view.error.as_ref().map(error_text).unwrap_or_default()
    }
}

/// The power in watts, or a dash while no reading has arrived.
fn power_text(reading: Option<Reading>) -> String {
    match reading.and_then(|reading| reading.power_watts) {
        Some(watts) => format!("{watts} W"),
        None => "-- W".to_owned(),
    }
}

/// The cadence in revolutions per minute, or a dash while no reading has arrived.
fn cadence_text(reading: Option<Reading>) -> String {
    match reading.and_then(|reading| reading.cadence_rpm) {
        Some(rpm) => format!("{rpm:.0} rpm"),
        None => "-- rpm".to_owned(),
    }
}

/// The inline text for an error from the trainer, in words a rider can act on.
pub fn error_text(error: &TrainerError) -> String {
    match error {
        TrainerError::BluetoothUnavailable => BLUETOOTH_OFF.to_owned(),
        TrainerError::FeatureNotSupported(feature) => {
            format!("This trainer does not support {feature}, which Flywheel needs.")
        }
        TrainerError::ControlHeldByAnotherApp => HELD_BY_ANOTHER_APP.to_owned(),
        _ => CONNECTION_FAILED.to_owned(),
    }
}
