//! Finders and presses for the widgets a test reads. They look only at what the rider can see: a label counts when it is shown, and a button can be pressed only when it is shown and sensitive.

use adw::prelude::*;
use gtk::glib::translate::IntoGlib;

/// Every widget under `root`, `root` included, in tree order.
pub fn descendants(root: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    let mut found = vec![root.as_ref().clone()];
    let mut child = root.as_ref().first_child();
    while let Some(current) = child {
        found.extend(descendants(&current));
        child = current.next_sibling();
    }
    found
}

/// The controllers of `widget` that are of type `T`, in the order the widget holds them.
pub fn controllers_of<T: IsA<gtk::EventController> + IsA<gtk::glib::Object>>(
    widget: &gtk::Widget,
) -> Vec<T> {
    let controllers = widget.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|index| controllers.item(index)?.downcast::<T>().ok())
        .collect()
}

/// The first label under `root` that is shown and whose text is `text`.
pub fn find_label(root: &impl IsA<gtk::Widget>, text: &str) -> Option<gtk::Label> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
        .find(|label| label.is_mapped() && label.text() == text)
}

/// The first button under `root` that is shown and labelled `text`. A button whose content is a box of widgets has no label of its own, so its child labels count too.
pub fn find_button(root: &impl IsA<gtk::Widget>, text: &str) -> Option<gtk::Button> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .find(|button| {
            button.is_mapped()
                && (button.label().as_deref() == Some(text)
                    || button.tooltip_text().as_deref() == Some(text)
                    || descendants(button).iter().any(|widget| {
                        widget
                            .downcast_ref::<gtk::Label>()
                            .is_some_and(|label| label.text() == text)
                    }))
        })
}

/// Every button under `root` that is shown and has the tooltip `tooltip`, in tree order.
pub fn find_buttons_by_tooltip(root: &impl IsA<gtk::Widget>, tooltip: &str) -> Vec<gtk::Button> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .filter(|button| button.is_mapped() && button.tooltip_text().as_deref() == Some(tooltip))
        .collect()
}

/// Every menu button under `root` that is shown and has the tooltip `tooltip`, in tree order.
pub fn find_menu_buttons_by_tooltip(
    root: &impl IsA<gtk::Widget>,
    tooltip: &str,
) -> Vec<gtk::MenuButton> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::MenuButton>().ok())
        .filter(|button| button.is_mapped() && button.tooltip_text().as_deref() == Some(tooltip))
        .collect()
}

/// Every entry row under `root` that is shown and titled `title`, in tree order.
pub fn find_entry_rows(root: &impl IsA<gtk::Widget>, title: &str) -> Vec<adw::EntryRow> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::EntryRow>().ok())
        .filter(|row| row.is_mapped() && row.title().as_str() == title)
        .collect()
}

/// Every combo row under `root` that is shown and titled `title`, in tree order.
pub fn find_combo_rows(root: &impl IsA<gtk::Widget>, title: &str) -> Vec<adw::ComboRow> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ComboRow>().ok())
        .filter(|row| row.is_mapped() && row.title().as_str() == title)
        .collect()
}

/// The first action row under `root` that is shown and titled `title`.
pub fn find_action_row(root: &impl IsA<gtk::Widget>, title: &str) -> Option<adw::ActionRow> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .find(|row| row.is_mapped() && row.title().as_str() == title)
}

/// Presses `button` as the rider would. A button that is hidden or insensitive cannot be pressed, so the test fails here rather than pressing it anyway.
pub fn click(button: &gtk::Button) {
    assert!(
        button.is_mapped(),
        "the button is not shown, so the rider cannot press it"
    );
    assert!(
        button.is_sensitive(),
        "the button is insensitive, so the rider cannot press it"
    );
    button.emit_clicked();
}

/// Presses `key` with `state` held through `controller`, the key controller that GTK delivers a press to. It returns whether the controller stops the press, and a press that it does not stop goes on to the rest of the page.
pub fn press_key(
    controller: &gtk::EventControllerKey,
    key: gtk::gdk::Key,
    state: gtk::gdk::ModifierType,
) -> bool {
    controller.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0u32, &state])
}

/// The ride page with the title `title`, which is the ride's workout or the ramp test. It is the navigation page that holds the Escape-to-leave handler, and it is None while the page is not shown.
pub fn ride_page(window: &impl IsA<gtk::Widget>, title: &str) -> Option<adw::NavigationPage> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::NavigationPage>().ok())
        .find(|page| page.is_mapped() && page.title().as_str() == title)
}

/// Presses Escape on the ride page with the title `title`, through the page's own key controller, and checks that the page takes the key. The press does not pass through the ride graph, so a test that has the graph focused checks separately that the graph does not take Escape.
pub fn press_escape(window: &impl IsA<gtk::Widget>, title: &str) {
    let page = ride_page(window, title).expect("the ride page is shown");
    let controller = controllers_of::<gtk::EventControllerKey>(page.upcast_ref())
        .into_iter()
        .next()
        .expect("the ride page has a key controller");
    assert!(
        press_key(
            &controller,
            gtk::gdk::Key::Escape,
            gtk::gdk::ModifierType::empty()
        ),
        "the ride page does not take Escape"
    );
}
