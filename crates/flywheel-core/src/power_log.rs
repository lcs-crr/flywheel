//! The power log of an FTP test: the raw power samples of a ride, kept in memory, and the best minute among them.
//!
//! A minute is a window of 60 seconds that starts at a sample and holds every sample from its start up to, but not including, 60 seconds later. The window counts as a minute only when its first and last samples are at least 58 seconds apart, so a sensor that stalls cannot turn a short burst into a minute. The minute's power is the mean of the samples in it, rounded half up to whole watts, and the best minute is the highest of those means.
//!
//! No window spans a pause. The ride calls `break_window` at each pause and resume, which ends the samples before it, so a minute is always one stretch of riding.

use std::time::Duration;

/// The length of a minute window.
const MINUTE: Duration = Duration::from_secs(60);
/// How far apart the first and last samples of a minute must be, at least.
const MINUTE_SPAN: Duration = Duration::from_secs(58);

/// One sample: the ride time it was taken at, and its power in watts.
type Sample = (Duration, u32);

/// The raw power samples of one FTP test, in ride time. Samples are only added while the ride is running, and a pause splits them so that no minute spans it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PowerLog {
    /// The stretches of riding that a pause has ended, oldest first.
    ended: Vec<Vec<Sample>>,
    /// The stretch of riding in progress.
    current: Vec<Sample>,
}

impl PowerLog {
    /// An empty log.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a sample of `watts` taken at `elapsed` on the ride clock.
    pub fn record(&mut self, elapsed: Duration, watts: u32) {
        self.current.push((elapsed, watts));
    }

    /// Ends the stretch of riding in progress, so that no minute spans what comes after this call. The ride calls it at each pause and at each resume.
    pub fn break_window(&mut self) {
        if !self.current.is_empty() {
            self.ended.push(std::mem::take(&mut self.current));
        }
    }

    /// The highest mean power of any minute in the log, in whole watts, or None when no stretch of riding holds a full minute.
    pub fn best_minute(&self) -> Option<u32> {
        self.ended
            .iter()
            .chain(std::iter::once(&self.current))
            .filter_map(|stretch| best_minute_in(stretch))
            .max()
    }
}

/// The best minute within one stretch of riding, with the samples in time order.
fn best_minute_in(samples: &[Sample]) -> Option<u32> {
    let mut best: Option<u32> = None;
    for (index, &(first, _)) in samples.iter().enumerate() {
        let window: Vec<Sample> = samples[index..]
            .iter()
            .copied()
            .take_while(|&(at, _)| at < first + MINUTE)
            .collect();
        let Some(&(last, _)) = window.last() else {
            continue;
        };
        if last.saturating_sub(first) < MINUTE_SPAN {
            continue;
        }
        let total: u64 = window.iter().map(|&(_, watts)| u64::from(watts)).sum();
        let count = window.len() as u64;
        let mean = (2 * total + count) / (2 * count);
        if let Ok(mean) = u32::try_from(mean) {
            best = Some(best.map_or(mean, |so_far| so_far.max(mean)));
        }
    }
    best
}
