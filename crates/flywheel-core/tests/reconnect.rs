//! The wait before each reconnect attempt after the trainer drops during a ride: 1 s, 2 s, 4 s, 8 s, then every 10 s.

use std::time::Duration;

use flywheel_core::retry_delay;

#[test]
fn the_first_retry_waits_one_second() {
    assert_eq!(retry_delay(0), Duration::from_secs(1));
}

#[test]
fn the_waits_double_for_the_first_four_retries() {
    assert_eq!(retry_delay(1), Duration::from_secs(2));
    assert_eq!(retry_delay(2), Duration::from_secs(4));
    assert_eq!(retry_delay(3), Duration::from_secs(8));
}

#[test]
fn from_the_fifth_retry_the_wait_is_ten_seconds() {
    assert_eq!(retry_delay(4), Duration::from_secs(10));
    assert_eq!(retry_delay(5), Duration::from_secs(10));
    assert_eq!(retry_delay(6), Duration::from_secs(10));
}

#[test]
fn the_wait_stays_at_ten_seconds_however_many_retries_there_are() {
    for attempt in [7, 100, 10_000, u32::MAX] {
        assert_eq!(
            retry_delay(attempt),
            Duration::from_secs(10),
            "attempt {attempt}"
        );
    }
}
