//! Keeps an editable field in view when a scroll viewport gets shorter.

use adw::prelude::*;

/// Scrolls the focused editable field into view when the viewport's usable height changes.
pub(crate) fn keep_focused_entry_visible(scrolled: &gtk::ScrolledWindow) {
    let weak_scrolled = scrolled.downgrade();
    scrolled.vadjustment().connect_page_size_notify(move |_| {
        let Some(scrolled) = weak_scrolled.upgrade() else {
            return;
        };
        let Some(window) = scrolled.root().and_downcast::<gtk::Window>() else {
            return;
        };
        let Some(focus) = gtk::prelude::GtkWindowExt::focus(&window) else {
            return;
        };
        if !(focus.is::<gtk::Text>() || focus.is::<gtk::Entry>()) || !focus.is_ancestor(&scrolled) {
            return;
        }
        let Some(viewport) = widgets_under(&scrolled)
            .into_iter()
            .find_map(|widget| widget.downcast::<gtk::Viewport>().ok())
        else {
            return;
        };
        viewport.scroll_to(&focus, None);
    });
}

/// The widgets beneath `root`, including `root`, in child order.
pub(crate) fn widgets_under(root: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    let mut widgets = vec![root.as_ref().clone()];
    let mut child = root.as_ref().first_child();
    while let Some(widget) = child {
        widgets.extend(widgets_under(&widget));
        child = widget.next_sibling();
    }
    widgets
}
