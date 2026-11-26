//! The viewport: the stretch of a workout's time that the ride screen shows at one time. It follows the ride, with the now marker a quarter of the way in, and it is held inside the workout.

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
        if total_secs <= Self::WIDTH_SECS {
            return Self {
                start_secs: 0,
                end_secs: total_secs,
            };
        }
        let start_secs = now_secs
            .saturating_sub(Self::BEHIND_SECS)
            .min(total_secs - Self::WIDTH_SECS);
        Self {
            start_secs,
            end_secs: start_secs + Self::WIDTH_SECS,
        }
    }

    /// The start of the viewport on the workout's clock, in seconds.
    pub fn start_secs(&self) -> u64 {
        self.start_secs
    }

    /// The end of the viewport on the workout's clock, in seconds.
    pub fn end_secs(&self) -> u64 {
        self.end_secs
    }
}
