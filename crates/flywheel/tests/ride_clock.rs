//! The clock that times a ride in the app: it starts near zero and never runs backwards.

use std::time::Duration;

use flywheel::{MonotonicClock, RideClock};

#[test]
fn the_clock_starts_near_zero_and_never_runs_backwards() {
    let clock = MonotonicClock::default();

    let first = clock.now();
    let second = clock.now();

    assert!(first < Duration::from_secs(60));
    assert!(second >= first);
}
