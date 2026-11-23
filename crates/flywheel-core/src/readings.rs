//! The live readings that a ride shows: power as the average of the samples in the last 3 s, and cadence and heart rate as their latest values, each of which goes stale after 5 s. Every time is a ride-clock time, so the logic runs on a fake clock in tests.

use std::collections::VecDeque;
use std::time::Duration;

/// How far back the power average looks. A sample is in the window while it is at most this old.
const POWER_WINDOW: Duration = Duration::from_secs(3);

/// How old a cadence or heart rate reading may be before it is no longer shown.
const STALE_AFTER: Duration = Duration::from_secs(5);

/// The readings of one ride so far. The screen feeds it each reading from the trainer with the ride-clock time it arrived at, and asks it what to show at a given time.
#[derive(Debug, Default, Clone)]
pub struct LiveReadings {
    power: VecDeque<(Duration, i16)>,
    cadence: Option<(Duration, u16)>,
    heart_rate: Option<(Duration, u8)>,
}

impl LiveReadings {
    /// Records a power sample, and forgets the samples too old to be in any window from now on.
    pub fn record_power(&mut self, at: Duration, watts: i16) {
        self.power.push_back((at, watts));
        while let Some(&(oldest, _)) = self.power.front() {
            if at.saturating_sub(oldest) > POWER_WINDOW {
                self.power.pop_front();
            } else {
                break;
            }
        }
    }

    /// Records the latest cadence, in whole revolutions a minute.
    pub fn record_cadence(&mut self, at: Duration, rpm: u16) {
        self.cadence = Some((at, rpm));
    }

    /// Records the latest heart rate, in beats a minute.
    pub fn record_heart_rate(&mut self, at: Duration, bpm: u8) {
        self.heart_rate = Some((at, bpm));
    }

    /// The mean of the power samples in the last 3 s, rounded half up to whole watts. None when no sample is in the window.
    pub fn power_average(&self, now: Duration) -> Option<i16> {
        let (sum, count) = self
            .power
            .iter()
            .filter(|(at, _)| now.saturating_sub(*at) <= POWER_WINDOW)
            .fold((0_i64, 0_i64), |(sum, count), &(_, watts)| {
                (sum + i64::from(watts), count + 1)
            });
        if count == 0 {
            return None;
        }
        // The mean is sum / count, and this is floor(mean + 1/2) without floats.
        let rounded = (2 * sum + count).div_euclid(2 * count);
        i16::try_from(rounded).ok()
    }

    /// The latest cadence, while it is at most 5 s old.
    pub fn cadence(&self, now: Duration) -> Option<u16> {
        self.cadence
            .filter(|(at, _)| now.saturating_sub(*at) <= STALE_AFTER)
            .map(|(_, rpm)| rpm)
    }

    /// The latest heart rate, while it is at most 5 s old.
    pub fn heart_rate(&self, now: Duration) -> Option<u8> {
        self.heart_rate
            .filter(|(at, _)| now.saturating_sub(*at) <= STALE_AFTER)
            .map(|(_, bpm)| bpm)
    }

    /// Whether the trainer has ever reported a heart rate in this ride. A heart rate is shown only after this, even when it has gone stale.
    pub fn heart_rate_reported(&self) -> bool {
        self.heart_rate.is_some()
    }

    /// How many power samples are held. The ride keeps only those inside the window, so this stays bounded however long the ride is.
    pub fn retained_power_samples(&self) -> usize {
        self.power.len()
    }
}
