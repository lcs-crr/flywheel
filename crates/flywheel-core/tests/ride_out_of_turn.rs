//! A ride asked to do something that does not fit where it is: it sends the trainer nothing and keeps its place.

use flywheel_core::{Block, Ftp, Ride, RideState, Workout, plan};

fn ride() -> Ride {
    let mut workout = Workout::new("Test Workout A").expect("a valid name");
    workout
        .add_block(Block::steady(100, 60).expect("a valid steady block"))
        .expect("the block fits");
    Ride::new(
        plan(&workout).expect("a rideable workout"),
        Ftp::new(200).expect("a valid FTP"),
    )
}

#[test]
fn a_ride_that_has_not_started_is_ready_and_can_be_neither_paused_nor_resumed() {
    let mut ride = ride();

    assert_eq!(ride.state(), RideState::Ready);
    assert!(ride.pause().is_empty());
    assert!(ride.resume().is_empty());
    assert_eq!(ride.state(), RideState::Ready);
}

#[test]
fn a_ride_that_never_started_is_stopped_without_telling_the_trainer() {
    let mut ride = ride();

    assert!(ride.stop().is_empty());
    assert_eq!(ride.state(), RideState::Stopped);
    assert!(ride.start().is_empty());
}

#[test]
fn starting_a_ride_twice_starts_it_once() {
    let mut ride = ride();

    assert!(!ride.start().is_empty());
    assert!(ride.start().is_empty());
    assert_eq!(ride.state(), RideState::Countdown);
}

#[test]
fn a_ride_that_is_running_cannot_be_resumed_and_one_that_is_paused_cannot_be_paused() {
    let mut ride = ride();
    ride.start();

    assert!(ride.resume().is_empty());
    assert!(!ride.pause().is_empty());
    assert!(ride.pause().is_empty());
    assert_eq!(ride.state(), RideState::Paused);
    assert!(!ride.resume().is_empty());
}

#[test]
fn the_time_left_in_a_block_is_not_known_during_the_countdown() {
    let mut ride = ride();
    ride.start();

    assert_eq!(ride.state(), RideState::Countdown);
    assert_eq!(ride.time_left_in_block(), None);
}
