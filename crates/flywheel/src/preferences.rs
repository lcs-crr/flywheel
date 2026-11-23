//! The Preferences dialog, which edits the FTP and reports each valid change as the rider types it.

use adw::prelude::*;
use flywheel_core::Ftp;
use relm4::prelude::*;

use crate::prompt::hint;

/// The Preferences dialog. It starts with the FTP the window holds, and it keeps the last valid FTP it saw.
pub struct Preferences {
    /// The FTP in the entry, or None while the entry holds something that is not a valid FTP.
    ftp: Option<Ftp>,
}

/// What the dialog's entry sends it.
#[derive(Debug)]
pub enum PreferencesInput {
    /// The rider changed the text of the entry.
    Edited(String),
}

/// What the dialog reports to the window.
#[derive(Debug)]
pub enum PreferencesOutput {
    /// The entry now holds a valid FTP, which the window should save.
    FtpChanged(Ftp),
    /// The rider closed the dialog.
    Closed,
}

impl Preferences {
    /// The line under the group: the hint while the entry is invalid, and nothing while it is valid.
    fn description(&self) -> Option<String> {
        self.ftp.is_none().then(hint)
    }
}

#[relm4::component(pub)]
impl SimpleComponent for Preferences {
    type Init = Ftp;
    type Input = PreferencesInput;
    type Output = PreferencesOutput;

    view! {
        adw::PreferencesDialog {
            set_title: "Preferences",
            add = &adw::PreferencesPage {
                add = &adw::PreferencesGroup {
                    #[watch]
                    set_description: model.description().as_deref(),
                    add = &adw::EntryRow {
                        set_title: "FTP",
                        set_text: &ftp_text,
                        add_suffix = &gtk::Label {
                            set_label: "W",
                            add_css_class: "dim-label",
                        },
                        connect_changed[sender] => move |row| {
                            sender.input(PreferencesInput::Edited(row.text().to_string()));
                        },
                    },
                },
            },
            connect_closed[sender] => move |_| {
                let _ = sender.output(PreferencesOutput::Closed);
            },
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let ftp_text = init.watts().to_string();
        let model = Preferences { ftp: Some(init) };
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            PreferencesInput::Edited(text) => match text.parse::<Ftp>() {
                Ok(ftp) => {
                    self.ftp = Some(ftp);
                    let _ = sender.output(PreferencesOutput::FtpChanged(ftp));
                }
                Err(_) => self.ftp = None,
            },
        }
    }
}
