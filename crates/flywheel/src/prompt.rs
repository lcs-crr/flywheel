//! The first-launch prompt, which asks for the rider's FTP and cannot be dismissed until the FTP is valid.

use adw::prelude::*;
use flywheel_core::Ftp;
use relm4::prelude::*;

/// The FTP the prompt starts with, in watts. It is valid, so the rider can press Continue at once.
pub const PREFILLED_FTP: i64 = 200;

/// What the FTP may be, in words. Preferences shows the same line while its value is invalid.
pub fn hint() -> String {
    format!(
        "Enter a whole number of watts from {} to {}.",
        Ftp::MIN,
        Ftp::MAX
    )
}

/// The first-launch prompt. It reports the FTP the rider confirms with Continue.
pub struct FtpPrompt {
    /// The FTP in the entry, or None while the entry holds something that is not a valid FTP.
    ftp: Option<Ftp>,
}

/// What the prompt's widgets send it.
#[derive(Debug)]
pub enum PromptInput {
    /// The rider changed the text of the entry.
    Edited(String),
    /// The rider pressed Continue.
    Continue,
}

#[relm4::component(pub)]
impl SimpleComponent for FtpPrompt {
    type Init = ();
    type Input = PromptInput;
    type Output = Ftp;

    view! {
        adw::Dialog {
            set_title: "Set your FTP",
            set_can_close: false,
            set_content_width: 360,
            #[wrap(Some)]
            set_child = &adw::ToolbarView {
                add_top_bar = &adw::HeaderBar {
                    set_show_start_title_buttons: false,
                    set_show_end_title_buttons: false,
                },
                #[wrap(Some)]
                set_content = &adw::PreferencesPage {
                    add = &adw::PreferencesGroup {
                        set_description: Some(&hint()),
                        #[name = "ftp_entry"]
                        add = &adw::EntryRow {
                            set_title: "FTP",
                            set_text: &PREFILLED_FTP.to_string(),
                            add_suffix = &gtk::Label {
                                set_label: "W",
                                add_css_class: "dim-label",
                            },
                            connect_changed[sender] => move |row| {
                                sender.input(PromptInput::Edited(row.text().to_string()));
                            },
                        },
                    },
                },
                add_bottom_bar = &gtk::Box {
                    set_halign: gtk::Align::End,
                    set_margin_top: 12,
                    set_margin_bottom: 12,
                    set_margin_start: 12,
                    set_margin_end: 12,
                    gtk::Button {
                        set_label: "Continue",
                        add_css_class: "suggested-action",
                        #[watch]
                        set_sensitive: model.ftp.is_some(),
                        connect_clicked => PromptInput::Continue,
                    },
                },
            },
        }
    }

    fn init(
        _init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let model = FtpPrompt {
            ftp: Ftp::new(PREFILLED_FTP).ok(),
        };
        let widgets = view_output!();
        crate::focus_scroll::keep_focused_entry_visible(&widgets.ftp_entry);
        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            PromptInput::Edited(text) => self.ftp = text.parse().ok(),
            PromptInput::Continue => {
                if let Some(ftp) = self.ftp {
                    let _ = sender.output(ftp);
                }
            }
        }
    }
}
