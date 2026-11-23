//! Finders and presses for the widgets a test reads. They look only at what the rider can see: a label counts when it is shown, and a button can be pressed only when it is shown and sensitive.

use gtk::prelude::*;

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
