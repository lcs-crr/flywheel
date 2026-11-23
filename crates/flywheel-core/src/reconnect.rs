//! The wait before each reconnect attempt after the trainer drops during a ride.

use std::time::Duration;

/// The longest wait between two reconnect attempts.
const CAP: Duration = Duration::from_secs(10);

/// The wait before reconnect attempt `retry`, counting from 0: 1 s, 2 s, 4 s and 8 s, then 10 s for every later attempt.
pub fn retry_delay(retry: u32) -> Duration {
    let doubled = 1u64.checked_shl(retry).unwrap_or(u64::MAX);
    Duration::from_secs(doubled).min(CAP)
}
