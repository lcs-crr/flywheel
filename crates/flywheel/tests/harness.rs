// Checks the harness's widget helpers on a small relm4 component with a button: the test finds the button the rider sees, presses it, and reads the label that the press changed.

mod common;

use std::time::Duration;

use common::ui::run;
use common::widgets::{click, find_button, find_label};
use gtk::prelude::*;
use relm4::prelude::*;

const DEADLINE: Duration = Duration::from_secs(10);

#[derive(Debug)]
enum Input {
    Press,
}

struct Counter {
    presses: u32,
}

#[relm4::component]
impl SimpleComponent for Counter {
    type Init = ();
    type Input = Input;
    type Output = ();

    view! {
        gtk::Window {
            #[wrap(Some)]
            set_child = &gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                gtk::Label {
                    #[watch]
                    set_label: &format!("Presses: {}", model.presses),
                },
                gtk::Button {
                    set_label: "Press",
                    connect_clicked => Input::Press,
                },
            },
        }
    }

    fn init(
        _init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let model = Counter { presses: 0 };
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, _sender: ComponentSender<Self>) {
        match message {
            Input::Press => self.presses += 1,
        }
    }
}

#[test]
fn pressing_a_button_changes_the_label_the_rider_sees() {
    run(|ui| {
        let connector = ui.launch::<Counter>(());
        let window = connector.widget();
        window.present();

        assert!(
            ui.wait_until(DEADLINE, || find_label(window, "Presses: 0").is_some()),
            "the window does not show Presses: 0 before any press"
        );

        let button = find_button(window, "Press").expect("the window has a Press button");
        click(&button);

        assert!(
            ui.wait_until(DEADLINE, || find_label(window, "Presses: 1").is_some()),
            "pressing Press does not change the label to Presses: 1"
        );
    });
}
