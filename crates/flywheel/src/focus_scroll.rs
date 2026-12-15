//! Keeps an editable field in view when a scroll viewport gets shorter.

use adw::prelude::*;

/// Scrolls the focused editable field into view when the viewport containing `content` changes height.
pub(crate) fn keep_focused_entry_visible(content: &impl IsA<gtk::Widget>) {
    let Some(scrolled) = content
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_downcast::<gtk::ScrolledWindow>()
    else {
        return;
    };
    let weak_scrolled = scrolled.downgrade();
    scrolled.vadjustment().connect_page_size_notify(move |_| {
        let Some(scrolled) = weak_scrolled.upgrade() else {
            return;
        };
        let Some(focus) = scrolled.root().and_then(|root| root.focus()) else {
            return;
        };
        if !focus.is::<gtk::Editable>() || !focus.is_ancestor(&scrolled) {
            return;
        }
        if let Some(viewport) = focus
            .ancestor(gtk::Viewport::static_type())
            .and_downcast::<gtk::Viewport>()
        {
            viewport.scroll_to(&focus, None);
        }
    });
}
