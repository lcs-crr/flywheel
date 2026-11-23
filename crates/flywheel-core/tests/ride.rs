//! The ride: the plan built from a workout, and the state machine that counts the countdown, moves through the blocks, pauses, resumes and stops, and says what the trainer must be told at each step.

use std::time::Duration;

use flywheel_core::{Block, Ftp, Ride, RideCommand, RideState, Workout, plan};

use RideCommand::{Pause, Resume, SetTargetWatts, Start, Stop};

fn s(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn ftp200() -> Ftp {
    Ftp::new(200).expect("a valid FTP")
}

/// A workout of steady blocks, given as (target percent, duration in seconds).
fn workout(blocks: &[(u32, u32)]) -> Workout {
    let mut workout = Workout::new("Test workout").expect("a valid name");
    for &(percent, secs) in blocks {
        workout
            .add_block(Block::steady(percent, secs).expect("a valid block"))
            .expect("room for the block");
    }
    workout
}

/// A ride that has not started yet, for the given steady blocks at FTP 200.
fn ride(blocks: &[(u32, u32)]) -> Ride {
    let plan = plan(&workout(blocks)).expect("a rideable workout");
    Ride::new(plan, ftp200())
}

#[test]
fn the_countdown_lasts_five_seconds_and_then_the_first_block_sets_its_target() {
    let mut ride = ride(&[(50, 60)]);

    assert_eq!(ride.start(), vec![Start]);
    assert_eq!(ride.state(), RideState::Countdown);
    assert_eq!(ride.countdown_secs_left(), Some(5));

    assert_eq!(ride.advance(ms(4_900)), vec![]);
    assert_eq!(ride.state(), RideState::Countdown);
    assert_eq!(ride.countdown_secs_left(), Some(1));

    assert_eq!(ride.advance(ms(100)), vec![SetTargetWatts(100)]);
    assert_eq!(ride.state(), RideState::Riding);
    assert_eq!(ride.countdown_secs_left(), None);
    assert_eq!(ride.block_index(), Some(0));
}

#[test]
fn two_blocks_change_the_target_in_order_and_stop_the_trainer_at_the_end() {
    let mut ride = ride(&[(50, 60), (100, 60)]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    assert_eq!(ride.advance(s(59)), vec![]);
    assert_eq!(ride.advance(s(1)), vec![SetTargetWatts(200)]);
    assert_eq!(ride.block_index(), Some(1));

    assert_eq!(ride.advance(s(59)), vec![]);
    assert_eq!(ride.advance(s(1)), vec![Stop]);
    assert_eq!(ride.state(), RideState::Complete);
}

#[test]
fn one_big_advance_emits_every_block_change_in_order() {
    let mut ride = ride(&[(50, 10), (100, 20), (75, 30)]);
    ride.start();

    // The countdown is 5 s, so the three blocks end at 15 s, 35 s and 65 s.
    assert_eq!(
        ride.advance(s(65)),
        vec![
            SetTargetWatts(100),
            SetTargetWatts(200),
            SetTargetWatts(150),
            Stop
        ]
    );
    assert_eq!(ride.state(), RideState::Complete);
}

#[test]
fn pause_freezes_the_clock_and_resume_sends_the_block_target_again() {
    let mut ride = ride(&[(50, 60)]);
    ride.start();
    ride.advance(s(5));
    ride.advance(s(10));

    assert_eq!(ride.pause(), vec![Pause]);
    assert_eq!(ride.state(), RideState::Paused);
    assert_eq!(ride.advance(s(100)), vec![]);
    assert_eq!(ride.elapsed(), s(10));
    assert_eq!(ride.time_left_in_block(), Some(s(50)));

    assert_eq!(ride.resume(), vec![Resume, SetTargetWatts(100)]);
    assert_eq!(ride.state(), RideState::Riding);
    assert_eq!(ride.time_left_in_block(), Some(s(50)));
}

#[test]
fn stop_sends_stop_once_and_nothing_after_it() {
    let mut ride = ride(&[(50, 60)]);
    ride.start();
    ride.advance(s(5));

    assert_eq!(ride.stop(), vec![Stop]);
    assert_eq!(ride.state(), RideState::Stopped);
    assert_eq!(ride.stop(), vec![]);
    assert_eq!(ride.advance(s(100)), vec![]);
}

#[test]
fn stop_while_paused_sends_stop_once() {
    let mut ride = ride(&[(50, 60)]);
    ride.start();
    ride.advance(s(5));
    assert_eq!(ride.pause(), vec![Pause]);

    assert_eq!(ride.stop(), vec![Stop]);
    assert_eq!(ride.stop(), vec![]);
}

#[test]
fn completion_sends_stop_and_a_later_stop_sends_nothing() {
    let mut ride = ride(&[(50, 10)]);
    ride.start();

    assert_eq!(ride.advance(s(15)), vec![SetTargetWatts(100), Stop]);
    assert_eq!(ride.state(), RideState::Complete);
    assert_eq!(ride.stop(), vec![]);
}

#[test]
fn elapsed_time_leaves_out_the_countdown_and_the_pauses() {
    let mut ride = ride(&[(50, 60)]);
    ride.start();
    ride.advance(s(3));
    assert_eq!(ride.elapsed(), s(0));

    ride.advance(s(2));
    ride.advance(s(10));
    assert_eq!(ride.elapsed(), s(10));

    ride.pause();
    ride.advance(s(30));
    ride.resume();
    ride.advance(s(5));
    assert_eq!(ride.elapsed(), s(15));
}

#[test]
fn pause_and_stop_work_during_the_countdown() {
    let mut ride = ride(&[(50, 60)]);
    ride.start();
    ride.advance(s(2));
    assert_eq!(ride.countdown_secs_left(), Some(3));

    assert_eq!(ride.pause(), vec![Pause]);
    assert_eq!(ride.advance(s(10)), vec![]);
    assert_eq!(ride.countdown_secs_left(), Some(3));
    assert_eq!(ride.elapsed(), s(0));

    assert_eq!(ride.resume(), vec![Resume]);
    assert_eq!(ride.state(), RideState::Countdown);
    assert_eq!(ride.advance(s(3)), vec![SetTargetWatts(100)]);

    let mut stopped = ride_started_in_countdown();
    assert_eq!(stopped.stop(), vec![Stop]);
    assert_eq!(stopped.stop(), vec![]);
}

fn ride_started_in_countdown() -> Ride {
    let mut ride = ride(&[(50, 60)]);
    ride.start();
    ride
}

#[test]
fn advance_does_nothing_after_completion_or_stop() {
    let mut finished = ride(&[(50, 10)]);
    finished.start();
    finished.advance(s(15));
    assert_eq!(finished.advance(s(100)), vec![]);
    assert_eq!(finished.state(), RideState::Complete);

    let mut stopped = ride(&[(50, 10)]);
    stopped.start();
    stopped.stop();
    assert_eq!(stopped.advance(s(100)), vec![]);
    assert_eq!(stopped.state(), RideState::Stopped);
}

#[test]
fn a_steady_workout_makes_a_plan_of_its_blocks() {
    let plan = plan(&workout(&[(50, 60), (100, 30)])).expect("a rideable workout");

    assert_eq!(plan.blocks().len(), 2);
    assert_eq!(plan.blocks()[0].target_percent, 50);
    assert_eq!(plan.blocks()[1].duration, s(30));
    assert_eq!(plan.total(), s(90));
}

#[test]
fn an_empty_workout_has_nothing_to_ride() {
    let error = plan(&Workout::new("Empty").expect("a valid name"))
        .expect_err("an empty workout has no plan");

    assert_eq!(
        error.to_string(),
        "Nothing to ride: this workout has no blocks."
    );
}

#[test]
fn a_workout_with_a_ramp_block_cannot_be_ridden_yet() {
    let mut mixed = workout(&[(50, 60)]);
    mixed
        .add_block(Block::ramp(50, 100, 60).expect("a valid ramp"))
        .expect("room for the block");

    let error = plan(&mixed).expect_err("a ramp has no plan yet");

    assert_eq!(
        error.to_string(),
        "This workout has a block that cannot be ridden yet."
    );
}
