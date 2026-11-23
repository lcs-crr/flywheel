//! Keeps the screen awake while a ride is on. The ride page takes a hold on the first countdown tick and drops it when the page closes, so the screen does not dim or lock during the ride.

use gtk::prelude::GtkApplicationExt;

/// Keeps the screen awake. The screen may sleep again once the hold that `keep_awake` returns is dropped.
pub trait ScreenKeeper {
    /// Takes a hold on the screen.
    fn keep_awake(&self) -> Box<dyn ScreenHold>;
}

/// A hold on the screen. The screen is kept awake for as long as the hold is alive.
pub trait ScreenHold {}

/// Keeps the screen awake through the desktop's idle inhibit, which the application asks for and releases again.
pub struct IdleInhibit {
    app: gtk::Application,
}

impl IdleInhibit {
    /// Keeps the screen awake through `app`, which must be running.
    pub fn new(app: gtk::Application) -> Self {
        Self { app }
    }
}

/// The idle inhibit that a hold asked for. Dropping the hold releases it. `cookie` is None when the desktop did not grant the inhibit, so there is nothing to release.
struct Inhibited {
    app: gtk::Application,
    cookie: Option<u32>,
}

impl ScreenHold for Inhibited {}

impl Drop for Inhibited {
    fn drop(&mut self) {
        if let Some(cookie) = self.cookie {
            self.app.uninhibit(cookie);
        }
    }
}

impl ScreenKeeper for IdleInhibit {
    fn keep_awake(&self) -> Box<dyn ScreenHold> {
        let cookie = self.app.inhibit(
            None::<&gtk::Window>,
            gtk::ApplicationInhibitFlags::IDLE,
            Some("A ride is in progress"),
        );
        // GTK answers 0 when it did not grant the inhibit.
        Box::new(Inhibited {
            app: self.app.clone(),
            cookie: (cookie != 0).then_some(cookie),
        })
    }
}
