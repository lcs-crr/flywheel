//! The viewport: the stretch of a workout's time that the ride screen shows at one time. It follows the ride, with the now marker a quarter of the way in, and it is held inside the workout. The rider can scroll it away from the ride, and it returns to following the ride by itself ten seconds after the last scroll.

use std::time::Duration;

/// The stretch of a workout's time that the ride screen shows, from `start_secs` to `end_secs` on the workout's clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    start_secs: u64,
    end_secs: u64,
}

impl Viewport {
    /// How wide the viewport is, in seconds: ten minutes.
    pub const WIDTH_SECS: u64 = 600;

    /// How far the now marker sits after the start of a viewport that follows the ride, in seconds: two and a half minutes, a quarter of the width.
    pub const BEHIND_SECS: u64 = 150;

    /// The viewport that follows the ride at `now_secs` in a workout of `total_secs`. It is `WIDTH_SECS` wide with now `BEHIND_SECS` after its start, moved so that it never starts before the workout or ends after it. A workout of `WIDTH_SECS` or less shows whole.
    pub fn following(now_secs: u64, total_secs: u64) -> Self {
        Self::scrolled_to(
            now_secs.saturating_sub(Self::BEHIND_SECS) as f64,
            total_secs,
        )
    }

    /// The start of the viewport on the workout's clock, in seconds.
    pub fn start_secs(&self) -> u64 {
        self.start_secs
    }

    /// The end of the viewport on the workout's clock, in seconds.
    pub fn end_secs(&self) -> u64 {
        self.end_secs
    }

    /// The viewport that starts at `start_secs`, rounded to the nearest whole second and held inside the workout, so that it is `WIDTH_SECS` wide and never starts before the workout or ends after it. A workout of `WIDTH_SECS` or less shows whole, as `following` does.
    pub fn scrolled_to(start_secs: f64, total_secs: u64) -> Self {
        if total_secs <= Self::WIDTH_SECS {
            return Self {
                start_secs: 0,
                end_secs: total_secs,
            };
        }
        let start_secs = held_start(start_secs, total_secs).round() as u64;
        Self {
            start_secs,
            end_secs: start_secs + Self::WIDTH_SECS,
        }
    }

    /// How many seconds of a workout `pixels` of a plot `plot_width_px` wide stand for, so that the whole plot is `WIDTH_SECS` long. A plot with no width stands for no time, so the answer is zero rather than a division by zero.
    pub fn seconds_for_pixels(pixels: f64, plot_width_px: f64) -> f64 {
        if plot_width_px <= 0.0 {
            return 0.0;
        }
        pixels * Self::WIDTH_SECS as f64 / plot_width_px
    }
}

/// How long without a scroll before the view returns to following the ride by itself: ten seconds.
pub const RETURN_AFTER: Duration = Duration::from_secs(10);

/// The rider's control of the viewport. The view follows the ride until the rider scrolls it away, and it returns to following `RETURN_AFTER` after the last scroll. The times are passed in, because the ride clock keeps counting while the ride is paused, and the return keeps counting through a pause.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct ViewControl {
    away: Option<Away>,
}

/// Where the view is held while the rider has it away from the ride: its start in workout seconds, kept with its fraction so that small steps add up, and the clock time of the last scroll.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Away {
    start_secs: f64,
    last_scroll: Duration,
}

impl ViewControl {
    /// The viewport to show at `now_secs` in a workout of `total_secs`: the following viewport while the view follows the ride, and otherwise the viewport at the held start.
    pub fn viewport(&self, now_secs: u64, total_secs: u64) -> Viewport {
        match self.away {
            None => Viewport::following(now_secs, total_secs),
            Some(away) => Viewport::scrolled_to(away.start_secs, total_secs),
        }
    }

    /// Whether the rider has scrolled the view away from the ride, so that it no longer follows it.
    pub fn is_away(&self) -> bool {
        self.away.is_some()
    }

    /// The start of the viewport in workout seconds, with its fraction: the held start while away, and otherwise the start of the following viewport.
    pub fn start_secs(&self, now_secs: u64, total_secs: u64) -> f64 {
        match self.away {
            None => Viewport::following(now_secs, total_secs).start_secs() as f64,
            Some(away) => away.start_secs,
        }
    }

    /// Moves the view by `seconds` from its current start: later in the workout for a positive step and earlier for a negative one. The step is taken as `scroll_to` takes an absolute start.
    pub fn scroll_by(&mut self, seconds: f64, now_secs: u64, total_secs: u64, at: Duration) {
        let from = self.start_secs(now_secs, total_secs);
        self.scroll_to(from + seconds, now_secs, total_secs, at);
    }

    /// Moves the view to `start_secs` in the workout, held inside it, and records `at` as the time of the last scroll. While following, a scroll that leaves the view where it was does nothing, so the view keeps following. A view that is away stays away, and every scroll restarts the wait before it returns.
    pub fn scroll_to(&mut self, start_secs: f64, now_secs: u64, total_secs: u64, at: Duration) {
        let to = held_start(start_secs, total_secs);
        if self.away.is_none() && to == self.start_secs(now_secs, total_secs) {
            return;
        }
        self.away = Some(Away {
            start_secs: to,
            last_scroll: at,
        });
    }

    /// Returns the view to following the ride at once.
    pub fn back_to_now(&mut self) {
        self.away = None;
    }

    /// Restarts the wait before the view returns to following the ride, as if the rider had scrolled at `at`. While away it records `at` as the time of the last scroll, and while following it does nothing.
    pub fn restart_wait(&mut self, at: Duration) {
        if let Some(away) = self.away.as_mut() {
            away.last_scroll = at;
        }
    }

    /// Returns the view to following the ride once `RETURN_AFTER` has passed since the last scroll. It does nothing while the view follows the ride, and an `at` before the last scroll keeps the view away.
    pub fn tick(&mut self, at: Duration) {
        if self
            .away
            .is_some_and(|away| at.saturating_sub(away.last_scroll) >= RETURN_AFTER)
        {
            self.away = None;
        }
    }
}

/// The start that a scroll to `start_secs` holds in a workout of `total_secs`: as close as the workout allows, and not rounded, so that fractions of a second add up between scrolls. A NaN start is taken as the start of the workout.
fn held_start(start_secs: f64, total_secs: u64) -> f64 {
    if start_secs.is_nan() {
        return 0.0;
    }
    let last_start = total_secs.saturating_sub(Viewport::WIDTH_SECS);
    start_secs.clamp(0.0, last_start as f64)
}
