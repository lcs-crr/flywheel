//! Finders and presses for the widgets a test reads. They look only at what the rider can see: a label counts when it is shown, and a button can be pressed only when it is shown and sensitive.

use adw::prelude::*;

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
