//! The power trace: the rider's power over the ridden part of a ride, kept in runs that break wherever the trace does not join, and recorded on a fake ride clock.

use std::time::Duration;

use flywheel_core::{
    Block, Ftp, LiveReadings, MAX_JOIN_GAP, Plan, PowerTrace, Ride, RideState, TracePoint, Workout,
    plan,
};

fn s(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// The plan of steady blocks, given as (target percent, duration in seconds).
fn plan_of(blocks: &[(u32, u32)]) -> Plan {
    let mut workout = Workout::new("Test workout").expect("a valid name");
    for &(percent, secs) in blocks {
        workout
            .add_block(Block::steady(percent, secs).expect("a valid block"))
            .expect("room for the block");
    }
    plan(&workout).expect("a rideable workout")
}

/// A ride that has not started yet, for the given steady blocks at FTP 200.
fn ride_of(blocks: &[(u32, u32)]) -> Ride {
    Ride::new(plan_of(blocks), Ftp::new(200).expect("a valid FTP"))
}

/// A fake ride clock: the ride, the readings it shows, the trace, and the time, which only the steps move.
struct Rig {
    ride: Ride,
    readings: LiveReadings,
    trace: PowerTrace,
    now: Duration,
}

impl Rig {
    /// Starts the ride at the clock's zero.
    fn new(mut ride: Ride) -> Self {
        ride.start();
        Self {
            ride,
            readings: LiveReadings::default(),
            trace: PowerTrace::default(),
            now: Duration::ZERO,
        }
    }

    /// Moves the ride and the clock on by `by`, records a reading of `watts` if there is one, and samples the trace the way a tick of the ride page does.
    fn step(&mut self, by: Duration, watts: Option<i16>) {
        self.ride.advance(by);
        self.now += by;
        if let Some(watts) = watts {
            self.readings.record_power(self.now, watts);
        }
        self.sample();
    }

    /// Samples the trace at the current time, without moving anything.
    fn sample(&mut self) {
        self.trace.sample(&self.ride, &self.readings, self.now);
    }

    /// Steps by a second at a time for `secs` seconds, each with a reading of `watts`.
    fn steady(&mut self, secs: u64, watts: i16) {
        for _ in 0..secs {
            self.step(s(1), Some(watts));
        }
    }

    /// The last point of the last run, if there is one.
    fn last_point(&self) -> Option<TracePoint> {
        self.trace.runs().last().and_then(|run| run.last()).copied()
    }
}

#[test]
fn nothing_is_recorded_during_the_countdown() {
    let mut rig = Rig::new(ride_of(&[(100, 60)]));

    for _ in 0..4 {
        rig.step(s(1), Some(200));
    }

    assert_eq!(rig.ride.state(), RideState::Countdown);
    assert!(rig.trace.runs().is_empty());

    rig.steady(2, 200);
    assert!(
        !rig.trace.runs().is_empty(),
        "the trace records once the ride is riding"
    );
}

#[test]
fn a_steady_200_watt_ride_is_one_run_whose_points_sit_at_the_ride_position() {
    let mut rig = Rig::new(ride_of(&[(100, 60)]));

    rig.steady(5, 200);
    rig.steady(10, 200);

    let runs = rig.trace.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].len(), 11);
    for (second, point) in runs[0].iter().enumerate() {
        assert_eq!(point.position, s(second as u64));
        assert_eq!(point.watts, 200);
    }
}

#[test]
fn each_point_carries_the_three_second_average_that_the_readout_shows() {
    let mut rig = Rig::new(ride_of(&[(100, 60)]));
    rig.steady(5, 200);

    for second in 1..=20_i16 {
        rig.step(s(1), Some(200 + 10 * second));

        let shown = rig
            .readings
            .power_average(rig.now)
            .expect("a reading is in the window");
        assert_ne!(
            shown,
            200 + 10 * second,
            "the average differs from the raw reading"
        );
        assert_eq!(
            rig.last_point().map(|point| point.watts),
            Some(u32::try_from(shown).expect("a positive average"))
        );
    }
}

#[test]
fn a_ride_stepped_every_100_ms_keeps_one_point_per_whole_second_of_the_ride() {
    let mut rig = Rig::new(ride_of(&[(100, 120)]));
    rig.steady(5, 200);

    for _ in 0..600 {
        rig.step(ms(100), Some(200));
    }

    // The ride has reached 60 s, so its whole seconds 0 to 60 each hold one point.
    let seconds = rig.ride.position().as_secs() + 1;
    let runs = rig.trace.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].len() as u64, seconds);
}

#[test]
fn the_last_point_of_the_open_run_follows_the_ride_position() {
    let mut rig = Rig::new(ride_of(&[(100, 120)]));
    rig.steady(5, 200);

    for _ in 0..30 {
        rig.step(ms(250), Some(200));
        assert_eq!(
            rig.last_point().map(|point| point.position),
            Some(rig.ride.position())
        );
    }
}

#[test]
fn a_pause_leaves_a_break_and_nothing_is_recorded_while_paused() {
    let mut rig = Rig::new(ride_of(&[(100, 120)]));
    rig.steady(5, 200);
    rig.steady(10, 200);

    rig.ride.pause();
    rig.steady(5, 200);
    assert_eq!(rig.trace.runs().len(), 1);
    assert_eq!(rig.trace.runs()[0].len(), 11);

    rig.ride.resume();
    assert_eq!(
        rig.ride.position(),
        s(10),
        "the pause does not move the ride"
    );
    rig.step(s(1), Some(200));

    let runs = rig.trace.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1][0].position, s(11));
}

#[test]
fn a_pause_and_resume_inside_one_tick_leaves_a_break_when_the_page_ends_the_run() {
    let mut rig = Rig::new(ride_of(&[(100, 120)]));
    rig.steady(5, 200);
    rig.steady(3, 200);

    rig.ride.pause();
    rig.trace.end_run();
    rig.ride.resume();
    rig.trace.end_run();
    rig.sample();

    let runs = rig.trace.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1][0].position, s(3));
}

#[test]
fn a_missing_reading_ends_the_run_and_the_next_reading_starts_a_new_one() {
    let mut rig = Rig::new(ride_of(&[(100, 120)]));
    rig.steady(5, 200);
    rig.steady(5, 200);

    // The last reading was at 10 s on the clock. It is still in the 3 s window at 13 s and gone at 14 s.
    for _ in 0..4 {
        rig.step(s(1), None);
    }
    assert_eq!(rig.trace.runs().len(), 1);
    assert_eq!(rig.last_point().map(|point| point.position), Some(s(8)));

    rig.step(s(1), Some(200));
    let runs = rig.trace.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1][0].position, s(10));
}

#[test]
fn a_reading_that_comes_back_after_a_gap_does_not_extend_the_run_before_it() {
    let mut rig = Rig::new(ride_of(&[(100, 120)]));
    rig.steady(5, 200);
    rig.steady(5, 200);
    for _ in 0..4 {
        rig.step(s(1), None);
    }

    rig.step(s(1), Some(300));

    let runs = rig.trace.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(
        runs[0].last().copied(),
        Some(TracePoint {
            position: s(8),
            watts: 200
        })
    );
    assert_eq!(
        runs[1][0],
        TracePoint {
            position: s(10),
            watts: 300
        }
    );
}

#[test]
fn a_skip_with_end_run_leaves_a_break_even_though_the_next_block_is_close() {
    let mut rig = Rig::new(ride_of(&[(100, 60), (120, 60)]));
    rig.steady(5, 200);
    rig.steady(59, 200);

    // The skip moves the ride from 59 s to the start of the next block at 60 s, one second on.
    rig.ride.skip_block();
    rig.trace.end_run();
    rig.sample();

    let runs = rig.trace.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].last().map(|point| point.position), Some(s(59)));
    assert_eq!(runs[1][0].position, s(60));
}

#[test]
fn a_jump_of_more_than_max_join_gap_in_position_starts_a_new_run_on_its_own() {
    let mut rig = Rig::new(ride_of(&[(100, 120)]));
    rig.steady(5, 200);
    rig.steady(2, 200);

    rig.step(MAX_JOIN_GAP + ms(500), Some(200));

    let runs = rig.trace.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1][0].position, rig.ride.position());
}

#[test]
fn a_jump_of_exactly_max_join_gap_in_position_still_joins_the_run() {
    let mut rig = Rig::new(ride_of(&[(100, 120)]));
    rig.steady(5, 200);
    rig.steady(2, 200);

    rig.step(MAX_JOIN_GAP, Some(200));

    assert_eq!(rig.trace.runs().len(), 1);
}

#[test]
fn a_negative_average_is_recorded_as_zero_watts() {
    let mut rig = Rig::new(ride_of(&[(100, 60)]));
    rig.steady(5, -40);
    rig.steady(3, -40);

    let runs = rig.trace.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].len(), 4);
    assert!(runs[0].iter().all(|point| point.watts == 0));
}

#[test]
fn the_trace_never_holds_a_point_past_the_ride_position() {
    let mut rig = Rig::new(ride_of(&[(100, 60), (120, 60)]));
    rig.steady(5, 200);

    for _ in 0..120 {
        rig.step(s(1), Some(200));
        let position = rig.ride.position();
        assert!(
            rig.trace
                .runs()
                .iter()
                .flatten()
                .all(|point| point.position <= position)
        );
    }
    assert!(
        !rig.trace.runs().is_empty(),
        "the trace records the ride it checks"
    );
}

#[test]
fn a_ride_that_is_over_records_nothing_more() {
    let mut rig = Rig::new(ride_of(&[(100, 10)]));
    rig.steady(10, 200);
    assert!(
        !rig.trace.runs().is_empty(),
        "the trace records the ride before it ends"
    );
    rig.steady(5, 200);
    assert_eq!(rig.ride.state(), RideState::Complete);
    let before = rig.trace.clone();

    rig.steady(5, 200);

    assert_eq!(rig.trace.runs(), before.runs());
}

#[test]
fn a_stopped_ride_records_nothing_more() {
    let mut rig = Rig::new(ride_of(&[(100, 60)]));
    rig.steady(8, 200);
    assert!(
        !rig.trace.runs().is_empty(),
        "the trace records the ride before it stops"
    );
    rig.ride.stop();
    let before = rig.trace.clone();

    rig.steady(5, 200);

    assert_eq!(rig.trace.runs(), before.runs());
}

#[test]
fn an_ftp_test_ride_records_a_trace_too() {
    let ride = Ride::test(plan_of(&[(100, 60)]), Ftp::new(200).expect("a valid FTP"));
    let mut rig = Rig::new(ride);

    rig.steady(5, 200);
    rig.steady(3, 200);

    let runs = rig.trace.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].len(), 4);
}
