//! The Preferences dialog, which edits the FTP and the rider's FTP-relative power zones.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use flywheel_core::{Ftp, PowerZone, PowerZoneError, StandardZoneCount};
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

    /// The title of this zone's card: its name, and a plain label while the name is empty.
    fn card_title(&self) -> String {
        let name = self.name.trim();
        if name.is_empty() {
            "Power zone".to_owned()
        } else {
            name.to_owned()
        }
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

/// One power-zone card: the draft the rider edits and the card that shows its title.
struct ZoneCard {
    draft: ZoneDraft,
    group: Option<adw::PreferencesGroup>,
}

impl From<PowerZone> for ZoneCard {
    fn from(zone: PowerZone) -> Self {
        Self {
            draft: ZoneDraft::from(zone),
            group: None,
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
    zones: Vec<ZoneCard>,
    zones_box: gtk::Box,
    zone_message: gtk::Label,
    /// The standard choice that the rider chose, which Apply replaces the zones with.
    standard_count: StandardZoneCount,
    /// The dialog itself, which the replacement confirmation is presented over.
    dialog: adw::PreferencesDialog,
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
    /// The rider chose one of the standard zones.
    StandardZonesChosen(StandardZoneCount),
    /// The rider pressed the button that applies the chosen standard zones.
    ApplyStandardZones,
    /// The rider confirmed replacing the current zones with the chosen standard zones.
    StandardZonesConfirmed,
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
        for (index, card) in self.zones.iter_mut().enumerate() {
            let group = adw::PreferencesGroup::builder()
                .title(card.draft.card_title())
                .build();
            let remove = gtk::Button::from_icon_name("user-trash-symbolic");
            remove.set_tooltip_text(Some("Remove power zone"));
            remove.add_css_class("flat");
            let remove_sender = sender.clone();
            remove.connect_clicked(move |_| {
                remove_sender.input(PreferencesInput::RemoveZone(index));
            });
            group.set_header_suffix(Some(&remove));

            add_zone_entry(
                &group,
                index,
                "Name",
                &card.draft.name,
                ZoneField::Name,
                sender,
            );
            add_zone_entry(
                &group,
                index,
                "Lower FTP target",
                &card.draft.lower_percent,
                ZoneField::Lower,
                sender,
            );
            add_zone_entry(
                &group,
                index,
                "Upper FTP target",
                &card.draft.upper_percent,
                ZoneField::Upper,
                sender,
            );
            card.group = Some(group.clone());
            self.zones_box.append(&group);
        }
    }

    /// Replaces the zones with the chosen standard zones, as ordinary zones that the rider can edit and save.
    fn apply_standard_zones(&mut self, sender: &ComponentSender<Self>) {
        self.zones = self
            .standard_count
            .zones()
            .into_iter()
            .map(ZoneCard::from)
            .collect();
        self.rebuild_zones(sender);
        self.save_valid_zones(sender);
    }

    /// Asks the rider before replacing a non-empty zone list with the chosen standard zones.
    fn confirm_standard_zones(&self, sender: &ComponentSender<Self>) {
        let dialog = adw::AlertDialog::new(
            Some("Replace power zones?"),
            Some("Applying the selected standard zones replaces your current power zones."),
        );
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("replace", "Replace");
        dialog.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let answers = sender.clone();
        dialog.connect_response(None, move |_, response| {
            if response == "replace" {
                answers.input(PreferencesInput::StandardZonesConfirmed);
            }
        });
        dialog.present(Some(&self.dialog));
    }

    /// Sends the zones to the main window, and shows why an edit cannot be saved yet. Each zone whose fields are valid is saved as typed. A zone being corrected stays as it was last valid, and a zone added and not yet valid is left out, so the saved zones always match the zones that were added and removed.
    fn save_valid_zones(&mut self, sender: &ComponentSender<Self>) {
        let mut first_error = None;
        for card in &mut self.zones {
            match card.draft.parse() {
                Ok(zone) => card.draft.saved = Some(zone),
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
            .filter_map(|card| card.draft.saved.clone())
            .collect();
        let _ = sender.output(PreferencesOutput::PowerZonesChanged(zones));
    }
}

/// Adds an editable field for one power zone.
fn add_zone_entry(
    group: &adw::PreferencesGroup,
    index: usize,
    title: &str,
    text: &str,
    field: ZoneField,
    sender: &ComponentSender<Preferences>,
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
                    set_title: "Standard zones",
                    set_description: Some("Apply a standard set of FTP-relative zones. It replaces the power zones below."),
                    add = &adw::ComboRow {
                        set_title: "Standard zones",
                        set_model: Some(&gtk::StringList::new(&standard_labels)),
                        set_selected: model.standard_count.index(),
                        connect_selected_notify[sender] => move |row| {
                            if let Some(count) = StandardZoneCount::from_index(row.selected()) {
                                sender.input(PreferencesInput::StandardZonesChosen(count));
                            }
                        },
                    },
                    add = &gtk::Button {
                        set_label: "Apply standard zones",
                        set_halign: gtk::Align::Start,
                        set_margin_top: 12,
                        connect_clicked[sender] => move |_| {
                            sender.input(PreferencesInput::ApplyStandardZones);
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
                        set_margin_top: 12,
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
        let standard_labels = StandardZoneCount::ALL.map(|count| count.label());
        let dialog = root.clone();
        let mut model = Preferences {
            ftp: Some(init.ftp),
            zones: init.power_zones.into_iter().map(ZoneCard::from).collect(),
            zones_box: gtk::Box::new(gtk::Orientation::Vertical, 12),
            zone_message: gtk::Label::new(None),
            standard_count: StandardZoneCount::Six,
            dialog,
        };
        model.zone_message.add_css_class("error");
        model.zone_message.set_wrap(true);
        model.zone_message.set_xalign(0.0);
        model.zone_message.set_visible(false);
        model.rebuild_zones(&sender);
        let widgets = view_output!();
        let wired = Rc::new(Cell::new(false));
        let wired_once = wired.clone();
        let weak_root = root.downgrade();
        root.connect_map(move |_| {
            if wired_once.replace(true) {
                return;
            }
            if let Some(root) = weak_root.upgrade() {
                for widget in crate::focus_scroll::widgets_under(&root) {
                    if let Ok(scrolled) = widget.downcast::<gtk::ScrolledWindow>() {
                        crate::focus_scroll::keep_focused_entry_visible(&scrolled);
                    }
                }
            }
        });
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
                let Some(card) = self.zones.get_mut(index) else {
                    return;
                };
                match field {
                    ZoneField::Name => card.draft.name = text,
                    ZoneField::Lower => card.draft.lower_percent = text,
                    ZoneField::Upper => card.draft.upper_percent = text,
                }
                if matches!(field, ZoneField::Name)
                    && let Some(group) = &card.group
                {
                    group.set_title(&card.draft.card_title());
                }
                self.save_valid_zones(&sender);
            }
            PreferencesInput::AddZone => {
                self.zones.push(ZoneCard {
                    draft: ZoneDraft {
                        name: String::new(),
                        lower_percent: String::new(),
                        upper_percent: String::new(),
                        saved: None,
                    },
                    group: None,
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
            PreferencesInput::StandardZonesChosen(count) => self.standard_count = count,
            PreferencesInput::ApplyStandardZones => {
                if self.zones.is_empty() {
                    self.apply_standard_zones(&sender);
                } else {
                    self.confirm_standard_zones(&sender);
                }
            }
            PreferencesInput::StandardZonesConfirmed => self.apply_standard_zones(&sender),
        }
    }
}
