//! The Preferences dialog, which edits the FTP and the rider's FTP-relative power zones.

use adw::prelude::*;
use flywheel_core::{Ftp, PowerZone, PowerZoneError};
use relm4::prelude::*;

use crate::prompt::hint;

/// What the Preferences dialog starts from.
pub struct PreferencesInit {
    pub ftp: Ftp,
    pub power_zones: Vec<PowerZone>,
}

/// One zone while the rider is editing its text fields.
#[derive(Clone)]
struct ZoneDraft {
    name: String,
    lower_percent: String,
    upper_percent: String,
    /// The zone this draft last held while its fields were valid, or None for a zone added and not yet valid. It is what stays saved while the fields are being corrected, so removing a zone takes effect at once even when another zone is half edited.
    saved: Option<PowerZone>,
}

impl ZoneDraft {
    /// Reads the fields as a zone, refusing a partial or invalid edit.
    fn parse(&self) -> Result<PowerZone, PowerZoneError> {
        let lower = self
            .lower_percent
            .trim()
            .parse::<u32>()
            .map_err(|_| PowerZoneError::InvalidRange)?;
        let upper = self
            .upper_percent
            .trim()
            .parse::<u32>()
            .map_err(|_| PowerZoneError::InvalidRange)?;
        PowerZone::new(&self.name, lower, upper)
    }
}

impl From<PowerZone> for ZoneDraft {
    fn from(zone: PowerZone) -> Self {
        Self {
            name: zone.name().to_owned(),
            lower_percent: zone.lower_percent().to_string(),
            upper_percent: zone.upper_percent().to_string(),
            saved: Some(zone),
        }
    }
}

/// Which text field of a zone changed.
#[derive(Debug, Clone, Copy)]
pub enum ZoneField {
    Name,
    Lower,
    Upper,
}

/// The Preferences dialog. It keeps the last valid FTP and edits power zones as FTP-relative ranges.
pub struct Preferences {
    /// The FTP in the entry, or None while the entry holds something that is not a valid FTP.
    ftp: Option<Ftp>,
    zones: Vec<ZoneDraft>,
    zones_box: gtk::Box,
    zone_message: gtk::Label,
}

/// What the dialog's controls send it.
#[derive(Debug)]
pub enum PreferencesInput {
    /// The rider changed the FTP text.
    FtpEdited(String),
    /// The rider changed one text field in a power zone.
    ZoneEdited {
        index: usize,
        field: ZoneField,
        text: String,
    },
    /// The rider added a power zone.
    AddZone,
    /// The rider removed this power zone.
    RemoveZone(usize),
}

/// What the dialog reports to the window.
#[derive(Debug)]
pub enum PreferencesOutput {
    /// The entry now holds a valid FTP, which the window should save.
    FtpChanged(Ftp),
    /// The rider's valid configured zones, which the window should save.
    PowerZonesChanged(Vec<PowerZone>),
    /// The rider closed the dialog.
    Closed,
}

impl Preferences {
    /// The hint below FTP while its entry is invalid, and nothing while it is valid.
    fn description(&self) -> Option<String> {
        self.ftp.is_none().then(hint)
    }

    /// Rebuilds the zone fields after the rider adds or removes one.
    fn rebuild_zones(&mut self, sender: &ComponentSender<Self>) {
        while let Some(child) = self.zones_box.first_child() {
            self.zones_box.remove(&child);
        }
        for (index, draft) in self.zones.iter().enumerate() {
            let group = adw::PreferencesGroup::builder()
                .title(format!("Zone {}", index + 1))
                .build();
            let remove = gtk::Button::from_icon_name("user-trash-symbolic");
            remove.set_tooltip_text(Some("Remove power zone"));
            remove.add_css_class("flat");
            let remove_sender = sender.clone();
            remove.connect_clicked(move |_| {
                remove_sender.input(PreferencesInput::RemoveZone(index));
            });
            group.set_header_suffix(Some(&remove));

            self.add_zone_entry(&group, index, "Name", &draft.name, ZoneField::Name, sender);
            self.add_zone_entry(
                &group,
                index,
                "Lower FTP target",
                &draft.lower_percent,
                ZoneField::Lower,
                sender,
            );
            self.add_zone_entry(
                &group,
                index,
                "Upper FTP target",
                &draft.upper_percent,
                ZoneField::Upper,
                sender,
            );
            self.zones_box.append(&group);
        }
    }

    /// Adds an editable field for one power zone.
    fn add_zone_entry(
        &self,
        group: &adw::PreferencesGroup,
        index: usize,
        title: &str,
        text: &str,
        field: ZoneField,
        sender: &ComponentSender<Self>,
    ) {
        let row = adw::EntryRow::builder().title(title).build();
        row.set_text(text);
        if matches!(field, ZoneField::Lower | ZoneField::Upper) {
            row.set_input_purpose(gtk::InputPurpose::Digits);
            row.add_suffix(&gtk::Label::new(Some("%")));
        }
        let edits = sender.clone();
        row.connect_changed(move |row| {
            edits.input(PreferencesInput::ZoneEdited {
                index,
                field,
                text: row.text().to_string(),
            });
        });
        group.add(&row);
    }

    /// Sends the zones to the main window, and shows why an edit cannot be saved yet. Each zone whose fields are valid is saved as typed. A zone being corrected stays as it was last valid, and a zone added and not yet valid is left out, so the saved zones always match the zones that were added and removed.
    fn save_valid_zones(&mut self, sender: &ComponentSender<Self>) {
        let mut first_error = None;
        for draft in &mut self.zones {
            match draft.parse() {
                Ok(zone) => draft.saved = Some(zone),
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        match first_error {
            None => self.zone_message.set_visible(false),
            Some(error) => {
                self.zone_message.set_label(&zone_error_text(error));
                self.zone_message.set_visible(true);
            }
        }
        let zones = self
            .zones
            .iter()
            .filter_map(|draft| draft.saved.clone())
            .collect();
        let _ = sender.output(PreferencesOutput::PowerZonesChanged(zones));
    }
}

/// The message below the zone fields for an invalid power-zone edit.
fn zone_error_text(error: PowerZoneError) -> String {
    match error {
        PowerZoneError::NameEmpty => "Enter a name for every power zone.".to_owned(),
        PowerZoneError::NameTooLong => "Power zone names can be at most 100 characters.".to_owned(),
        PowerZoneError::InvalidRange => {
            "Use whole FTP percentages from 1 to 300, with the lower target at or below the upper target.".to_owned()
        }
    }
}

#[relm4::component(pub)]
impl SimpleComponent for Preferences {
    type Init = PreferencesInit;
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
                            sender.input(PreferencesInput::FtpEdited(row.text().to_string()));
                        },
                    },
                },
                add = &adw::PreferencesGroup {
                    set_title: "Power zones",
                    set_description: Some("Configure named ranges as whole percentages of FTP."),
                    add = &model.zones_box.clone(),
                    add = &model.zone_message.clone(),
                    add = &gtk::Button {
                        set_label: "Add power zone",
                        set_halign: gtk::Align::Start,
                        connect_clicked[sender] => move |_| {
                            sender.input(PreferencesInput::AddZone);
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
        let ftp_text = init.ftp.watts().to_string();
        let mut model = Preferences {
            ftp: Some(init.ftp),
            zones: init.power_zones.into_iter().map(ZoneDraft::from).collect(),
            zones_box: gtk::Box::new(gtk::Orientation::Vertical, 12),
            zone_message: gtk::Label::new(None),
        };
        model.zone_message.add_css_class("error");
        model.zone_message.set_wrap(true);
        model.zone_message.set_xalign(0.0);
        model.zone_message.set_visible(false);
        model.rebuild_zones(&sender);
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            PreferencesInput::FtpEdited(text) => match text.parse::<Ftp>() {
                Ok(ftp) => {
                    self.ftp = Some(ftp);
                    let _ = sender.output(PreferencesOutput::FtpChanged(ftp));
                }
                Err(_) => self.ftp = None,
            },
            PreferencesInput::ZoneEdited { index, field, text } => {
                let Some(zone) = self.zones.get_mut(index) else {
                    return;
                };
                match field {
                    ZoneField::Name => zone.name = text,
                    ZoneField::Lower => zone.lower_percent = text,
                    ZoneField::Upper => zone.upper_percent = text,
                }
                self.save_valid_zones(&sender);
            }
            PreferencesInput::AddZone => {
                self.zones.push(ZoneDraft {
                    name: String::new(),
                    lower_percent: String::new(),
                    upper_percent: String::new(),
                    saved: None,
                });
                self.rebuild_zones(&sender);
                self.save_valid_zones(&sender);
            }
            PreferencesInput::RemoveZone(index) => {
                if index < self.zones.len() {
                    self.zones.remove(index);
                    self.rebuild_zones(&sender);
                    self.save_valid_zones(&sender);
                }
            }
        }
    }
}
