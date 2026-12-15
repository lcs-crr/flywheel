//! The ride: the plan built from a workout, and the state machine that counts the countdown, moves through the blocks, pauses, resumes and stops, and says what the trainer must be told at each step.

use std::time::Duration;

use flywheel_core::{
    Block, Ftp, IntensityChange, IntervalPart, PartLabel, PartTarget, PatternPart, PowerTarget,
    Purpose, Ride, RideCommand, RideState, StepTarget, Workout, WorkoutStep, plan, profile,
};

use RideCommand::{Pause, Resume, SetSimulationGrade, SetTargetWatts, Start, Stop};

fn s(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn steady(percent: u32, secs: u32) -> Block {
    Block::steady(percent, secs).expect("a valid steady block")
}

fn cool_down(percent: u32, secs: u32) -> Block {
    Block::labelled_steady(Purpose::CoolDown, percent, secs).expect("a valid cool-down block")
}

fn labelled(purpose: Purpose, percent: u32, secs: u32) -> Block {
    Block::labelled_steady(purpose, percent, secs).expect("a valid labelled steady block")
}

fn warm_up_ramp(start: u32, end: u32, secs: u32) -> Block {
    Block::labelled_ramp(Purpose::WarmUp, start, end, secs).expect("a valid warm-up ramp")
}

fn ramp(start: u32, end: u32, secs: u32) -> Block {
    Block::ramp(start, end, secs).expect("a valid ramp block")
}

fn intervals(
    repetitions: u32,
    work_percent: u32,
    work_secs: u32,
    rest_percent: u32,
    rest_secs: u32,
) -> Block {
    Block::intervals(
        repetitions,
        work_percent,
        work_secs,
        rest_percent,
        rest_secs,
    )
    .expect("a valid intervals block")
}

fn pattern_part(percent: u32, secs: u32) -> PatternPart {
    PatternPart {
        target_percent: percent,
        duration_secs: secs,
    }
}

fn pattern(repetitions: u32, parts: &[PatternPart]) -> Block {
    Block::pattern(repetitions, parts).expect("a valid pattern block")
}

/// The part label the ride shows, as the rider reads it, or None when it shows none.
fn label_text(ride: &Ride) -> Option<String> {
    ride.part_label().map(|label| label.to_string())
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

/// A ride that has not started yet, for the given blocks at FTP 200.
fn ride_of(blocks: &[Block]) -> Ride {
    ride_at_ftp(200, blocks)
}

/// A ride that has not started yet, for the given blocks at the given FTP.
fn ride_at_ftp(ftp: i64, blocks: &[Block]) -> Ride {
    Ride::new(
        plan(&workout_of(blocks)).expect("a rideable workout"),
        Ftp::new(ftp).expect("a valid FTP"),
    )
}

fn workout_of(blocks: &[Block]) -> Workout {
    let mut workout = Workout::new("Test workout").expect("a valid name");
    for block in blocks.iter().cloned() {
        workout.add_block(block).expect("room for the block");
    }
    workout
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
fn an_open_ended_step_keeps_riding_past_its_planned_duration_until_advanced() {
    let open = WorkoutStep {
        open_ended: true,
        ..WorkoutStep::new(
            "Open step",
            StepTarget::Power {
                target: PowerTarget::Percent { percent: 75 },
            },
            10,
        )
        .expect("a valid step")
    };
    let next = WorkoutStep::new(
        "Next step",
        StepTarget::Power {
            target: PowerTarget::Percent { percent: 100 },
        },
        20,
    )
    .expect("a valid step");
    let mut workout = Workout::new("Open step").expect("a valid name");
    workout
        .add_block(Block::step(open).expect("a valid step block"))
        .expect("room for the step");
    workout
        .add_block(Block::step(next).expect("a valid step block"))
        .expect("room for the next step");
    let plan = plan(&workout).expect("a rideable workout");

    assert_eq!(workout.total_secs(), 30);
    assert_eq!(plan.total(), s(30));

    let mut ride = Ride::new(plan, ftp200());
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(150)]);
    assert_eq!(ride.time_left_in_part(), None);
    assert_eq!(ride.advance(s(10)), vec![]);
    assert_eq!(ride.time_left_in_part(), None);
    assert_eq!(ride.state(), RideState::Riding);
    assert_eq!(
        ride.current_step().map(|step| step.name.as_str()),
        Some("Open step")
    );

    assert_eq!(ride.advance(s(5)), vec![]);
    assert_eq!(
        ride.current_step().map(|step| step.name.as_str()),
        Some("Open step"),
        "the open-ended step ended after its planned duration"
    );
    assert_eq!(ride.advance_step(), vec![SetTargetWatts(200)]);
    assert_eq!(
        ride.current_step().map(|step| step.name.as_str()),
        Some("Next step")
    );
}

#[test]
fn an_open_ended_step_keeps_the_workout_position_at_its_estimate_until_advanced() {
    let open = WorkoutStep {
        open_ended: true,
        ..WorkoutStep::new(
            "Open step",
            StepTarget::Power {
                target: PowerTarget::percent(75).expect("a valid target"),
            },
            10,
        )
        .expect("a valid step")
    };
    let next = WorkoutStep::new(
        "Next step",
        StepTarget::Power {
            target: PowerTarget::percent(50).expect("a valid target"),
        },
        20,
    )
    .expect("a valid step");
    let mut workout = Workout::new("Open timeline").expect("a valid name");
    workout
        .add_block(Block::step(open).expect("a valid step block"))
        .expect("room for the step");
    workout
        .add_block(Block::step(next).expect("a valid step block"))
        .expect("room for the next step");
    let mut ride = Ride::new(plan(&workout).expect("a rideable workout"), ftp200());

    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(150)]);
    assert_eq!(ride.advance(s(15)), vec![]);
    assert_eq!(ride.position(), s(10));

    assert_eq!(ride.nudge_up(), vec![SetTargetWatts(158)]);
    assert_eq!(ride.position(), s(10));
    assert_eq!(ride.advance_step(), vec![SetTargetWatts(105)]);
    assert_eq!(ride.position(), s(10));
    assert_eq!(ride.nudge_down(), vec![SetTargetWatts(100)]);
    assert_eq!(ride.position(), s(10));
    assert_eq!(
        ride.intensity_history(),
        &[
            IntensityChange {
                position: s(0),
                percent: 100,
            },
            IntensityChange {
                position: s(10),
                percent: 100,
            },
        ],
        "intensity history stayed ordered while nudging across the advance"
    );
}

#[test]
fn advancing_an_open_ended_repeat_step_starts_the_next_step_in_that_repeat() {
    let open = WorkoutStep {
        open_ended: true,
        ..WorkoutStep::new(
            "Open work",
            StepTarget::Power {
                target: PowerTarget::Percent { percent: 75 },
            },
            10,
        )
        .expect("a valid step")
    };
    let next = WorkoutStep::new(
        "Recovery",
        StepTarget::Power {
            target: PowerTarget::Percent { percent: 50 },
        },
        5,
    )
    .expect("a valid step");
    let blocks = [Block::repeat(2, &[open, next]).expect("a valid repeat")];
    let mut ride = ride_at_ftp(200, &blocks);

    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(150)]);
    assert_eq!(ride.advance(s(12)), vec![]);
    assert_eq!(
        ride.current_step().map(|step| step.name.as_str()),
        Some("Open work")
    );

    assert_eq!(ride.advance_step(), vec![SetTargetWatts(100)]);
    assert_eq!(
        ride.current_step().map(|step| step.name.as_str()),
        Some("Recovery"),
        "advancing skipped the rest of the current repeat"
    );
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(150)]);
    assert_eq!(
        ride.current_step().map(|step| step.name.as_str()),
        Some("Open work"),
        "the next repeat did not start after the recovery step"
    );
}

#[test]
fn advancing_a_stepped_ramp_in_a_repeat_skips_its_remaining_ramp_stages() {
    let ramp = WorkoutStep {
        open_ended: true,
        ..WorkoutStep::new(
            "Open ramp",
            StepTarget::SteppedRamp {
                start_percent: 50,
                end_percent: 100,
                steps: 2,
            },
            10,
        )
        .expect("a valid stepped ramp")
    };
    let next = WorkoutStep::new(
        "Recovery",
        StepTarget::Power {
            target: PowerTarget::Percent { percent: 50 },
        },
        5,
    )
    .expect("a valid step");
    let blocks = [Block::repeat(2, &[ramp, next]).expect("a valid repeat")];
    let mut ride = ride_at_ftp(200, &blocks);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    assert_eq!(ride.advance(s(2)), vec![]);
    assert_eq!(
        ride.current_step().map(|step| step.name.as_str()),
        Some("Open ramp")
    );

    assert_eq!(ride.advance_step(), vec![SetTargetWatts(100)]);
    assert_eq!(
        ride.current_step().map(|step| step.name.as_str()),
        Some("Recovery"),
        "advancing entered the next ramp stage instead of the next logical step"
    );
}

#[test]
fn advancing_an_open_ended_step_while_paused_waits_for_resume_to_set_the_next_target() {
    let open = WorkoutStep {
        open_ended: true,
        ..WorkoutStep::new(
            "Open step",
            StepTarget::Power {
                target: PowerTarget::Percent { percent: 75 },
            },
            10,
        )
        .expect("a valid step")
    };
    let next = WorkoutStep::new(
        "Next step",
        StepTarget::Power {
            target: PowerTarget::Percent { percent: 100 },
        },
        20,
    )
    .expect("a valid step");
    let blocks = [
        Block::step(open).expect("a valid step block"),
        Block::step(next).expect("a valid step block"),
    ];
    let mut ride = ride_at_ftp(200, &blocks);
    ride.start();
    ride.advance(s(5));
    ride.advance(s(12));
    assert_eq!(ride.pause(), vec![Pause]);

    assert_eq!(ride.advance_step(), vec![]);
    assert_eq!(ride.state(), RideState::Paused);
    assert_eq!(
        ride.current_step().map(|step| step.name.as_str()),
        Some("Next step")
    );
    assert_eq!(ride.resume(), vec![Resume, SetTargetWatts(200)]);
}

#[test]
fn advancing_the_last_open_ended_step_completes_the_ride() {
    let open = WorkoutStep {
        open_ended: true,
        ..WorkoutStep::new(
            "Final step",
            StepTarget::Power {
                target: PowerTarget::Percent { percent: 75 },
            },
            10,
        )
        .expect("a valid step")
    };
    let blocks = [Block::step(open).expect("a valid step block")];
    let mut ride = ride_at_ftp(200, &blocks);
    ride.start();
    ride.advance(s(5));
    ride.advance(s(12));

    assert_eq!(ride.advance_step(), vec![Stop]);
    assert_eq!(ride.state(), RideState::Complete);
}

#[test]
fn an_open_ended_free_ride_keeps_simulation_mode_until_advanced() {
    let free = WorkoutStep {
        open_ended: true,
        ..WorkoutStep::new("Free ride", StepTarget::FreeRide, 10).expect("a valid free-ride step")
    };
    let next = WorkoutStep::new(
        "Next step",
        StepTarget::Power {
            target: PowerTarget::Percent { percent: 100 },
        },
        10,
    )
    .expect("a valid step");
    let blocks = [
        Block::step(free).expect("a valid step block"),
        Block::step(next).expect("a valid step block"),
    ];
    assert!(
        plan(&workout_of(&blocks))
            .expect("a rideable workout")
            .needs_simulation()
    );
    let mut ride = ride_at_ftp(200, &blocks);

    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetSimulationGrade(0)]);
    assert_eq!(ride.advance(s(12)), vec![]);
    assert_eq!(ride.state(), RideState::Riding);
    assert_eq!(ride.grade_percent(), Some(0));
    assert!(!ride.can_nudge_up());
    assert_eq!(ride.advance_step(), vec![SetTargetWatts(200)]);
    assert_eq!(ride.grade_percent(), None);
}

#[test]
fn an_open_ended_stepped_ramp_holds_its_final_target_until_advanced() {
    let ramp = WorkoutStep {
        open_ended: true,
        ..WorkoutStep::new(
            "Ramp up",
            StepTarget::SteppedRamp {
                start_percent: 50,
                end_percent: 100,
                steps: 2,
            },
            10,
        )
        .expect("a valid stepped ramp")
    };
    let next = WorkoutStep::new(
        "Next step",
        StepTarget::Power {
            target: PowerTarget::Percent { percent: 75 },
        },
        10,
    )
    .expect("a valid step");
    let blocks = [
        Block::step(ramp).expect("a valid step block"),
        Block::step(next).expect("a valid step block"),
    ];
    let mut ride = ride_at_ftp(200, &blocks);

    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)]);
    assert_eq!(ride.advance(s(7)), vec![]);
    assert_eq!(ride.state(), RideState::Riding);
    assert_eq!(ride.target_watts(), Some(200));
    assert_eq!(ride.advance_step(), vec![SetTargetWatts(150)]);
}

#[test]
fn an_open_ended_continuous_ramp_holds_its_endpoint_after_its_estimate() {
    let ramp = WorkoutStep {
        open_ended: true,
        ..WorkoutStep::new(
            "Open ramp",
            StepTarget::Ramp {
                start_percent: 50,
                end_percent: 100,
            },
            10,
        )
        .expect("a valid ramp step")
    };
    let next = WorkoutStep::new(
        "Next step",
        StepTarget::Power {
            target: PowerTarget::Percent { percent: 75 },
        },
        10,
    )
    .expect("a valid step");
    let blocks = [
        Block::step(ramp).expect("a valid step block"),
        Block::step(next).expect("a valid step block"),
    ];
    let mut ride = ride_at_ftp(200, &blocks);

    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    let endpoint = ride.advance(s(10));
    assert_eq!(endpoint.last(), Some(&SetTargetWatts(200)));
    assert_eq!(ride.target_watts(), Some(200));
    assert_eq!(ride.state(), RideState::Riding);

    assert_eq!(ride.advance(s(3)), vec![]);
    assert_eq!(ride.target_watts(), Some(200));
    assert_eq!(ride.advance_step(), vec![SetTargetWatts(150)]);
}

#[test]
fn a_power_range_uses_its_fractional_midpoint_for_erg_watts() {
    let step = WorkoutStep::new(
        "Narrow range",
        StepTarget::Power {
            target: PowerTarget::range(100, 101).expect("a valid range"),
        },
        10,
    )
    .expect("a valid step");
    let blocks = [Block::step(step).expect("a valid step block")];
    let mut ride = ride_at_ftp(200, &blocks);

    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(201)]);
    assert_eq!(ride.target_watts(), Some(201));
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
    assert_eq!(plan.blocks()[0].parts()[0].target, PartTarget::Hold(50));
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

/// A ride of the given blocks at FTP 200, started and moved past its five-second countdown, so the first block is running.
fn riding(blocks: &[Block]) -> Ride {
    let mut ride = ride_of(blocks);
    ride.start();
    ride.advance(s(5));
    ride
}

#[test]
fn a_free_ride_block_plans_as_one_part_with_no_target() {
    let mut free = workout(&[]);
    free.add_block(Block::free_ride(600).expect("a valid free ride"))
        .expect("room for the block");

    let planned = plan(&free).expect("a free ride can be planned");

    assert_eq!(planned.blocks().len(), 1);
    let parts = planned.blocks()[0].parts();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].target, PartTarget::Free);
    assert_eq!(parts[0].duration, s(600));
    assert_eq!(parts[0].label, None);
}

#[test]
fn only_a_plan_with_a_free_ride_needs_simulation() {
    assert!(plan(&workout(&[(50, 60)])).is_ok());
    assert!(!ride(&[(50, 60)]).plan().needs_simulation());
    assert!(
        ride_of(&[Block::free_ride(60).expect("a valid free ride")])
            .plan()
            .needs_simulation()
    );
}

#[test]
fn a_free_ride_starts_at_grade_zero_when_its_countdown_ends() {
    let mut ride = ride_of(&[Block::free_ride(600).expect("a valid free ride")]);

    assert_eq!(ride.start(), vec![Start]);
    assert_eq!(ride.advance(s(4)), Vec::new());
    assert_eq!(ride.advance(s(1)), vec![SetSimulationGrade(0)]);
    assert_eq!(ride.grade_percent(), Some(0));
    assert_eq!(ride.target_watts(), None);
    assert_eq!(ride.target_percent(), None);
    assert_eq!(label_text(&ride), None);
}

#[test]
fn the_grade_moves_in_whole_percent_and_stops_at_the_limits() {
    let mut ride = riding(&[Block::free_ride(600).expect("a valid free ride")]);

    for grade in (-10..0).rev() {
        assert_eq!(ride.grade_down(), vec![SetSimulationGrade(grade)]);
    }
    assert!(!ride.can_grade_down());
    assert_eq!(ride.grade_down(), Vec::new());
    assert_eq!(ride.grade_percent(), Some(-10));

    for grade in -9..=20 {
        assert_eq!(ride.grade_up(), vec![SetSimulationGrade(grade)]);
    }
    assert!(!ride.can_grade_up());
    assert_eq!(ride.grade_up(), Vec::new());
    assert_eq!(ride.grade_percent(), Some(20));
}

#[test]
fn a_grade_change_outside_a_free_ride_sends_nothing() {
    let mut steady = riding(&[Block::steady(50, 60).expect("a valid block")]);

    assert_eq!(steady.grade_percent(), None);
    assert!(!steady.can_grade_up());
    assert_eq!(steady.grade_up(), Vec::new());
    assert_eq!(steady.grade_down(), Vec::new());
}

#[test]
fn a_grade_change_while_paused_waits_for_the_resume() {
    let mut ride = riding(&[Block::free_ride(600).expect("a valid free ride")]);
    assert_eq!(ride.grade_up(), vec![SetSimulationGrade(1)]);
    assert_eq!(ride.pause(), vec![Pause]);

    assert_eq!(ride.grade_up(), Vec::new());
    assert_eq!(ride.grade_percent(), Some(2));
    assert_eq!(ride.resume(), vec![Resume, SetSimulationGrade(2)]);
}

#[test]
fn a_second_free_ride_starts_at_grade_zero_again() {
    let mut ride = riding(&[
        Block::free_ride(10).expect("a valid free ride"),
        Block::free_ride(10).expect("a valid free ride"),
    ]);
    for grade in 1..=3 {
        assert_eq!(ride.grade_up(), vec![SetSimulationGrade(grade)]);
    }

    assert_eq!(ride.advance(s(10)), vec![SetSimulationGrade(0)]);
    assert_eq!(ride.grade_percent(), Some(0));
}

#[test]
fn a_steady_block_after_a_free_ride_sends_its_target() {
    let mut ride = ride_of(&[
        Block::free_ride(10).expect("a valid free ride"),
        Block::steady(50, 10).expect("a valid block"),
    ]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetSimulationGrade(0)]);
    assert_eq!(ride.advance(s(10)), vec![SetTargetWatts(100)]);
    assert_eq!(ride.grade_percent(), None);
    assert_eq!(ride.target_watts(), Some(100));
}

#[test]
fn resuming_a_free_ride_starts_the_trainer_then_sends_the_grade() {
    let mut ride = riding(&[Block::free_ride(600).expect("a valid free ride")]);
    assert_eq!(ride.grade_up(), vec![SetSimulationGrade(1)]);
    assert_eq!(ride.grade_up(), vec![SetSimulationGrade(2)]);
    assert_eq!(ride.pause(), vec![Pause]);

    assert_eq!(ride.resume(), vec![Resume, SetSimulationGrade(2)]);
}

#[test]
fn skipping_into_a_free_ride_starts_it_at_grade_zero_and_a_paused_skip_waits() {
    let mut ride = riding(&[
        Block::steady(50, 60).expect("a valid block"),
        Block::free_ride(60).expect("a valid free ride"),
    ]);
    assert_eq!(ride.pause(), vec![Pause]);
    assert_eq!(ride.skip_block(), Vec::new());
    assert_eq!(ride.grade_up(), Vec::new());

    assert_eq!(ride.resume(), vec![Resume, SetSimulationGrade(1)]);
}

#[test]
fn skipping_into_a_free_ride_while_running_sends_grade_zero() {
    let mut ride = riding(&[
        Block::steady(50, 60).expect("a valid block"),
        Block::free_ride(60).expect("a valid free ride"),
    ]);

    assert_eq!(ride.skip_block(), vec![SetSimulationGrade(0)]);
    assert_eq!(ride.grade_percent(), Some(0));
}

#[test]
fn skipping_out_of_a_free_ride_sends_the_next_target() {
    let mut ride = riding(&[
        Block::free_ride(60).expect("a valid free ride"),
        Block::steady(50, 60).expect("a valid block"),
    ]);
    assert_eq!(ride.grade_up(), vec![SetSimulationGrade(1)]);

    assert_eq!(ride.skip_block(), vec![SetTargetWatts(100)]);
    assert_eq!(ride.grade_percent(), None);
}

#[test]
fn a_free_ride_that_ends_the_workout_sends_one_stop() {
    let mut ride = ride_of(&[Block::free_ride(10).expect("a valid free ride")]);
    ride.start();

    assert_eq!(ride.advance(s(15)), vec![SetSimulationGrade(0), Stop]);
    assert_eq!(ride.state(), RideState::Complete);
    assert_eq!(ride.stop(), Vec::new());
}

#[test]
fn skipping_a_final_free_ride_sends_one_stop() {
    let mut ride = riding(&[
        Block::steady(50, 60).expect("a valid block"),
        Block::free_ride(60).expect("a valid free ride"),
    ]);
    assert_eq!(ride.skip_block(), vec![SetSimulationGrade(0)]);

    assert_eq!(ride.skip_block(), vec![Stop]);
    assert_eq!(ride.skip_block(), Vec::new());
}

#[test]
fn the_nudge_sends_nothing_during_a_free_ride_and_keeps_its_value() {
    let mut ride = riding(&[Block::free_ride(60).expect("a valid free ride")]);

    assert!(!ride.can_nudge_up());
    assert_eq!(ride.nudge_up(), Vec::new());
    assert_eq!(ride.nudge_percent(), 100);
}

#[test]
fn the_next_line_and_the_time_left_treat_a_free_ride_as_a_block() {
    let ride = riding(&[
        Block::steady(50, 60).expect("a valid block"),
        Block::free_ride(600).expect("a valid free ride"),
    ]);

    assert_eq!(ride.next_text().as_deref(), Some("Next: Free ride, 10:00"));
    assert_eq!(ride.time_left_in_block(), Some(s(60)));
    assert_eq!(ride.time_left_in_workout(), Some(s(660)));
}

#[test]
fn a_ramp_block_makes_a_plan_block_of_its_duration() {
    let mut ramped = workout(&[]);
    ramped
        .add_block(Block::ramp(50, 100, 60).expect("a valid ramp"))
        .expect("room for the block");

    let plan = plan(&ramped).expect("a ramp is rideable");

    assert_eq!(plan.blocks().len(), 1);
    assert_eq!(plan.blocks()[0].duration, s(60));
    assert_eq!(plan.total(), s(60));
}

#[test]
fn a_ramp_starts_at_its_start_level_exactly() {
    let mut ride = ride_of(&[ramp(50, 100, 10)]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    assert_eq!(ride.target_percent(), Some(50));
    assert_eq!(ride.target_watts(), Some(100));
    assert_eq!(ride.part_label(), None);
}

#[test]
fn a_rising_ramp_sends_its_target_at_every_whole_second() {
    let mut ride = ride_of(&[ramp(50, 100, 10)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);

    // The ramp rises 10 W a second, and its last target is the end level at 10 s.
    for watts in [110, 120, 130, 140, 150, 160, 170, 180, 190] {
        assert_eq!(ride.advance(s(1)), vec![SetTargetWatts(watts)]);
    }
    assert_eq!(ride.advance(s(1)), vec![SetTargetWatts(200), Stop]);
    assert_eq!(ride.state(), RideState::Complete);
}

#[test]
fn a_falling_ramp_sends_each_second_down_to_its_end_level() {
    let mut ride = ride_of(&[ramp(100, 50, 10)]);
    ride.start();

    assert_eq!(
        ride.advance(s(5)),
        vec![SetTargetWatts(200)],
        "the start level"
    );
    assert_eq!(
        ride.advance(s(10)),
        vec![
            SetTargetWatts(190),
            SetTargetWatts(180),
            SetTargetWatts(170),
            SetTargetWatts(160),
            SetTargetWatts(150),
            SetTargetWatts(140),
            SetTargetWatts(130),
            SetTargetWatts(120),
            SetTargetWatts(110),
            SetTargetWatts(100),
            Stop,
        ]
    );
}

#[test]
fn a_flat_ramp_sends_its_target_every_second_even_when_it_does_not_change() {
    let mut ride = ride_of(&[ramp(80, 80, 3)]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(160)]);
    assert_eq!(ride.advance(s(1)), vec![SetTargetWatts(160)]);
    assert_eq!(ride.advance(s(1)), vec![SetTargetWatts(160)]);
    assert_eq!(
        ride.advance(s(1)),
        vec![SetTargetWatts(160), Stop],
        "the end level, then the stop"
    );
}

#[test]
fn a_one_second_ramp_sends_its_start_level_and_then_its_end_level() {
    let mut ride = ride_of(&[ramp(50, 100, 1)]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    assert_eq!(ride.advance(s(1)), vec![SetTargetWatts(200), Stop]);
    assert_eq!(ride.state(), RideState::Complete);
}

#[test]
fn a_ramp_ends_on_its_end_level_before_the_next_block_starts() {
    let steady = Block::steady(50, 10).expect("a valid block");
    let mut ride = ride_of(&[ramp(50, 100, 10), steady]);
    ride.start();

    assert_eq!(
        ride.advance(s(15)),
        vec![
            SetTargetWatts(100),
            SetTargetWatts(110),
            SetTargetWatts(120),
            SetTargetWatts(130),
            SetTargetWatts(140),
            SetTargetWatts(150),
            SetTargetWatts(160),
            SetTargetWatts(170),
            SetTargetWatts(180),
            SetTargetWatts(190),
            SetTargetWatts(200),
            SetTargetWatts(100),
        ]
    );
    assert_eq!(ride.advance(s(10)), vec![Stop]);
}

#[test]
fn a_ramp_rounds_each_target_half_up_to_whole_watts() {
    // At FTP 200 the ramp is at 50.25, 50.5, 50.75 and 51 percent at 1, 2, 3 and 4 seconds: 100.5 W rounds up to 101 W, and so on.
    let mut ride = ride_of(&[ramp(50, 51, 4)]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    assert_eq!(
        ride.advance(s(4)),
        vec![
            SetTargetWatts(101),
            SetTargetWatts(101),
            SetTargetWatts(102),
            SetTargetWatts(102),
            Stop,
        ]
    );
}

#[test]
fn a_ramp_rounds_half_watts_up_at_a_low_ftp() {
    // At FTP 100 the ramp is at 50.5 percent after one second: 50.5 W rounds up to 51 W.
    let mut ride = ride_at_ftp(100, &[ramp(50, 51, 2)]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(50)]);
    assert_eq!(ride.advance(s(1)), vec![SetTargetWatts(51)]);
    assert_eq!(ride.advance(s(1)), vec![SetTargetWatts(51), Stop]);
}

#[test]
fn a_paused_ramp_resumes_at_its_interpolated_target_without_a_burst() {
    let mut ride = ride_of(&[ramp(50, 100, 10)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    assert_eq!(
        ride.advance(ms(3_500)),
        vec![
            SetTargetWatts(110),
            SetTargetWatts(120),
            SetTargetWatts(130),
        ]
    );

    assert_eq!(ride.pause(), vec![Pause]);
    assert_eq!(ride.advance(s(30)), vec![]);
    assert_eq!(ride.target_watts(), Some(135), "the paused target");

    assert_eq!(ride.resume(), vec![Resume, SetTargetWatts(135)]);
    assert_eq!(ride.advance(ms(500)), vec![SetTargetWatts(140)]);
    assert_eq!(ride.advance(ms(500)), vec![]);
    assert_eq!(ride.advance(ms(500)), vec![SetTargetWatts(150)]);
}

#[test]
fn one_big_advance_across_a_ramp_emits_every_second_in_order() {
    let mut ride = ride_of(&[ramp(50, 100, 10)]);
    ride.start();

    // The countdown is 5 s, so the ramp runs from 5 s to 15 s.
    assert_eq!(
        ride.advance(s(15)),
        vec![
            SetTargetWatts(100),
            SetTargetWatts(110),
            SetTargetWatts(120),
            SetTargetWatts(130),
            SetTargetWatts(140),
            SetTargetWatts(150),
            SetTargetWatts(160),
            SetTargetWatts(170),
            SetTargetWatts(180),
            SetTargetWatts(190),
            SetTargetWatts(200),
            Stop,
        ]
    );
}

#[test]
fn a_six_hour_ramp_sends_one_target_a_second_and_ends_on_its_end_level() {
    // At FTP 600 the ramp runs from 1 percent (6 W) to 300 percent (1800 W) over 21600 s.
    let mut ride = ride_at_ftp(600, &[ramp(1, 300, 21_600)]);
    ride.start();
    assert_eq!(
        ride.advance(s(5)),
        vec![SetTargetWatts(6)],
        "the start level"
    );

    let commands = ride.advance(s(21_600));

    assert_eq!(commands.len(), 21_601, "one target a second, then the stop");
    assert_eq!(commands[0], SetTargetWatts(6), "the first second");
    assert_eq!(
        commands[10_799],
        SetTargetWatts(903),
        "the halfway second, at 150.5 percent"
    );
    assert_eq!(commands[21_599], SetTargetWatts(1_800), "the end level");
    assert_eq!(commands[21_600], Stop);
}

#[test]
fn an_intervals_block_plans_a_work_and_a_rest_part_for_each_repetition() {
    let mut intervals_workout = workout(&[]);
    intervals_workout
        .add_block(intervals(2, 120, 30, 50, 60))
        .expect("room for the block");

    let plan = plan(&intervals_workout).expect("intervals are rideable");
    let parts = plan.blocks()[0].parts();

    assert_eq!(parts.len(), 4);
    assert_eq!(parts[0].target, PartTarget::Hold(120));
    assert_eq!(parts[0].duration, s(30));
    assert_eq!(
        parts[0].label,
        Some(PartLabel {
            part: IntervalPart::Work,
            repetition: 1,
            repetitions: 2,
        })
    );
    assert_eq!(parts[1].target, PartTarget::Hold(50));
    assert_eq!(parts[1].duration, s(60));
    assert_eq!(
        parts[1].label,
        Some(PartLabel {
            part: IntervalPart::Rest,
            repetition: 1,
            repetitions: 2,
        })
    );
    assert_eq!(
        parts[2].label,
        Some(PartLabel {
            part: IntervalPart::Work,
            repetition: 2,
            repetitions: 2,
        })
    );
    assert_eq!(
        parts[3].label,
        Some(PartLabel {
            part: IntervalPart::Rest,
            repetition: 2,
            repetitions: 2,
        })
    );
    assert_eq!(
        plan.blocks()[0].duration,
        s(180),
        "two repetitions of 30 s work and 60 s rest"
    );
}

#[test]
fn a_zero_second_rest_is_left_out_of_the_plan() {
    let mut skipping = workout(&[]);
    skipping
        .add_block(intervals(3, 100, 20, 50, 0))
        .expect("room for the block");

    let plan = plan(&skipping).expect("intervals are rideable");
    let parts = plan.blocks()[0].parts();

    assert_eq!(parts.len(), 3);
    assert!(parts.iter().all(|planned| matches!(
        planned.label,
        Some(PartLabel {
            part: IntervalPart::Work,
            ..
        })
    )));
    assert_eq!(
        parts[2].label,
        Some(PartLabel {
            part: IntervalPart::Work,
            repetition: 3,
            repetitions: 3,
        })
    );
    assert_eq!(
        plan.blocks()[0].duration,
        s(60),
        "three repetitions of 20 s work"
    );
}

#[test]
fn intervals_send_each_work_and_rest_target_and_end_on_a_final_rest() {
    let mut ride = ride_of(&[intervals(3, 100, 10, 50, 5)]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)], "work 1");
    assert_eq!(ride.advance(s(10)), vec![SetTargetWatts(100)], "rest 1");
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)], "work 2");
    assert_eq!(ride.advance(s(10)), vec![SetTargetWatts(100)], "rest 2");
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)], "work 3");
    assert_eq!(
        ride.advance(s(10)),
        vec![SetTargetWatts(100)],
        "rest 3, the final rest"
    );
    assert_eq!(ride.advance(s(5)), vec![Stop]);
    assert_eq!(ride.state(), RideState::Complete);
}

#[test]
fn the_part_label_names_the_work_or_rest_part_being_ridden() {
    let mut ride = ride_of(&[intervals(2, 100, 10, 50, 5)]);
    assert_eq!(label_text(&ride), None, "no part before the countdown ends");
    ride.start();
    ride.advance(s(5));
    assert_eq!(label_text(&ride).as_deref(), Some("Work 1 of 2"));

    ride.advance(s(10));
    assert_eq!(label_text(&ride).as_deref(), Some("Rest 1 of 2"));
    ride.advance(s(5));
    assert_eq!(label_text(&ride).as_deref(), Some("Work 2 of 2"));
    ride.advance(s(10));
    assert_eq!(label_text(&ride).as_deref(), Some("Rest 2 of 2"));

    assert_eq!(ride.advance(s(5)), vec![Stop]);
    assert_eq!(label_text(&ride), None, "no part after the ride ends");
}

#[test]
fn the_time_left_in_a_part_stops_at_each_work_and_rest_boundary() {
    let mut ride = ride_of(&[intervals(2, 100, 10, 50, 5)]);
    assert_eq!(
        ride.time_left_in_part(),
        None,
        "there is no part in countdown"
    );
    ride.start();
    ride.advance(s(5));
    assert_eq!(ride.time_left_in_part(), Some(s(10)));

    ride.advance(s(7));
    assert_eq!(ride.time_left_in_part(), Some(s(3)));
    ride.advance(s(3));
    assert_eq!(
        ride.time_left_in_part(),
        Some(s(5)),
        "the first rest starts"
    );
    ride.advance(s(5));
    assert_eq!(
        ride.time_left_in_part(),
        Some(s(10)),
        "the next work starts"
    );

    ride.advance(s(10));
    assert_eq!(ride.time_left_in_part(), Some(s(5)), "the last rest starts");
    ride.advance(s(5));
    assert_eq!(
        ride.time_left_in_part(),
        None,
        "there is no part after finish"
    );
}

#[test]
fn a_paused_rest_stays_the_same_part_and_resumes_with_its_rest_target() {
    let mut ride = ride_of(&[intervals(2, 100, 10, 50, 10)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)]);
    assert_eq!(
        ride.advance(s(10)),
        vec![SetTargetWatts(100)],
        "the rest starts"
    );
    assert_eq!(ride.advance(s(4)), vec![]);

    assert_eq!(ride.pause(), vec![Pause]);
    assert_eq!(ride.advance(s(30)), vec![]);
    assert_eq!(label_text(&ride).as_deref(), Some("Rest 1 of 2"));

    assert_eq!(ride.resume(), vec![Resume, SetTargetWatts(100)]);
    assert_eq!(
        ride.advance(s(6)),
        vec![SetTargetWatts(200)],
        "work 2 starts when the rest ends"
    );
    assert_eq!(ride.advance(s(10)), vec![SetTargetWatts(100)], "rest 2");
    assert_eq!(ride.advance(s(10)), vec![Stop]);
}

#[test]
fn a_new_ride_starts_at_100_percent_intensity() {
    let ride = ride(&[(100, 60)]);

    assert_eq!(ride.nudge_percent(), 100);
    assert!(ride.can_nudge_up());
    assert!(ride.can_nudge_down());
}

#[test]
fn harder_resends_the_active_steady_target_nudged_by_5_percent() {
    let mut ride = ride(&[(100, 60)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)]);

    assert_eq!(ride.nudge_up(), vec![SetTargetWatts(210)]);
    assert_eq!(ride.nudge_percent(), 105);
    assert_eq!(ride.target_watts(), Some(210));
    assert_eq!(
        ride.target_percent(),
        Some(100),
        "the percent is the plan's, and the nudge is shown apart"
    );
}

#[test]
fn the_nudge_stops_at_50_and_150_percent_and_sends_nothing_past_them() {
    let mut ride = ride(&[(100, 600)]);
    ride.start();
    ride.advance(s(5));

    for _ in 0..20 {
        ride.nudge_up();
    }
    assert_eq!(ride.nudge_percent(), 150);
    assert!(!ride.can_nudge_up());
    assert_eq!(ride.nudge_up(), vec![]);

    for _ in 0..40 {
        ride.nudge_down();
    }
    assert_eq!(ride.nudge_percent(), 50);
    assert!(!ride.can_nudge_down());
    assert_eq!(ride.nudge_down(), vec![]);
}

#[test]
fn nudging_sends_nothing_in_the_countdown_or_while_paused_and_resume_sends_the_nudged_target() {
    let mut ride = ride(&[(100, 60)]);
    ride.start();

    assert_eq!(ride.nudge_up(), vec![], "nothing is sent in the countdown");
    assert_eq!(ride.nudge_percent(), 105);
    assert_eq!(
        ride.advance(s(5)),
        vec![SetTargetWatts(210)],
        "the first target carries the nudge"
    );

    assert_eq!(ride.pause(), vec![Pause]);
    assert_eq!(ride.nudge_down(), vec![], "nothing is sent while paused");
    assert_eq!(ride.nudge_percent(), 100);
    assert_eq!(ride.resume(), vec![Resume, SetTargetWatts(200)]);
}

#[test]
fn nudging_after_the_end_sends_nothing() {
    let mut ride = ride(&[(100, 5)]);
    ride.start();
    ride.advance(s(10));
    assert_eq!(ride.state(), RideState::Complete);

    assert_eq!(ride.nudge_up(), vec![]);
    assert_eq!(ride.nudge_percent(), 100);
}

#[test]
fn a_nudge_applies_to_the_rest_of_a_ramp_second_by_second() {
    let mut ride = ride_of(&[ramp(100, 200, 10)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)]);
    assert_eq!(
        ride.advance(s(2)),
        vec![SetTargetWatts(220), SetTargetWatts(240)]
    );

    // 120% of 200 W at 105% is 252 W, and the active target is sent again at once.
    assert_eq!(ride.nudge_up(), vec![SetTargetWatts(252)]);
    // 130% of 200 W at 105% is 273 W, the next whole-second value of the ramp.
    assert_eq!(ride.advance(s(1)), vec![SetTargetWatts(273)]);
}

#[test]
fn a_nudge_applies_to_the_rest_part_of_an_intervals_block_too() {
    let mut ride = ride_of(&[intervals(2, 100, 60, 50, 60)]);
    ride.start();
    ride.advance(s(5));
    assert_eq!(ride.advance(s(60)), vec![SetTargetWatts(100)]);
    assert_eq!(
        ride.part_label().map(|label| label.part),
        Some(IntervalPart::Rest)
    );

    assert_eq!(ride.nudge_up(), vec![SetTargetWatts(105)]);
    assert_eq!(ride.advance(s(60)), vec![SetTargetWatts(210)]);
}

#[test]
fn a_nudge_changes_the_first_target_of_the_next_block() {
    let mut ride = ride(&[(100, 5), (50, 5)]);
    ride.start();
    ride.advance(s(5));

    assert_eq!(ride.nudge_down(), vec![SetTargetWatts(190)]);
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(95)]);
}

#[test]
fn skip_jumps_to_the_start_of_the_next_block_and_sends_its_first_target() {
    let mut ride = ride(&[(100, 60), (50, 60), (80, 60)]);
    ride.start();
    ride.advance(s(5));
    ride.advance(s(10));

    assert_eq!(ride.skip_block(), vec![SetTargetWatts(100)]);
    assert_eq!(ride.block_index(), Some(1));
    assert_eq!(ride.state(), RideState::Riding);
    assert_eq!(ride.time_left_in_block(), Some(s(60)));
}

#[test]
fn skip_in_an_intervals_block_moves_past_all_its_parts_to_the_next_block() {
    let mut ride = ride_of(&[
        intervals(3, 120, 30, 50, 30),
        Block::steady(60, 60).expect("a valid block"),
    ]);
    ride.start();
    ride.advance(s(5));
    ride.advance(s(40));
    assert_eq!(
        ride.part_label().map(|label| label.part),
        Some(IntervalPart::Rest)
    );

    assert_eq!(ride.skip_block(), vec![SetTargetWatts(120)]);
    assert_eq!(ride.block_index(), Some(1));
    assert_eq!(ride.part_label(), None);
}

#[test]
fn skipping_the_last_block_completes_the_ride_with_one_stop() {
    let mut ride = ride(&[(100, 60), (40, 60)]);
    ride.start();
    ride.advance(s(5));
    assert_eq!(ride.skip_block(), vec![SetTargetWatts(80)]);

    assert_eq!(ride.skip_block(), vec![Stop]);
    assert_eq!(ride.state(), RideState::Complete);
    assert_eq!(ride.skip_block(), vec![]);
    assert_eq!(ride.stop(), vec![]);
}

#[test]
fn skipping_a_one_block_workout_ends_the_ride_with_one_stop() {
    let mut ride = ride(&[(100, 60)]);
    ride.start();
    ride.advance(s(5));

    assert_eq!(ride.skip_block(), vec![Stop]);
    assert_eq!(ride.state(), RideState::Complete);
}

#[test]
fn skip_does_nothing_before_the_start_in_the_countdown_or_after_the_end() {
    let mut ride = ride(&[(100, 60)]);
    assert_eq!(ride.skip_block(), vec![], "before the start");

    ride.start();
    assert_eq!(ride.skip_block(), vec![], "in the countdown");
    assert_eq!(ride.state(), RideState::Countdown);

    ride.advance(s(65));
    assert_eq!(ride.state(), RideState::Complete);
    assert_eq!(ride.skip_block(), vec![], "after the end");
}

#[test]
fn skip_while_paused_sends_nothing_until_resume_sends_the_new_target() {
    let mut ride = ride(&[(100, 60), (50, 60)]);
    ride.start();
    ride.advance(s(5));
    assert_eq!(ride.pause(), vec![Pause]);

    assert_eq!(ride.skip_block(), vec![], "nothing is sent while paused");
    assert_eq!(ride.block_index(), Some(1));
    assert_eq!(ride.state(), RideState::Paused);
    assert_eq!(ride.resume(), vec![Resume, SetTargetWatts(100)]);
}

#[test]
fn skip_keeps_the_elapsed_time_counting_real_riding_time() {
    let mut ride = ride(&[(100, 60), (50, 60)]);
    ride.start();
    ride.advance(s(15));
    assert_eq!(ride.elapsed(), s(10));

    ride.skip_block();
    assert_eq!(
        ride.elapsed(),
        s(10),
        "skipping does not add the skipped time"
    );
    ride.advance(s(5));
    assert_eq!(ride.elapsed(), s(15));
}

#[test]
fn time_left_in_the_workout_counts_the_plan_from_the_new_position() {
    let mut ride = ride(&[(100, 60), (50, 120), (80, 30)]);
    assert_eq!(ride.time_left_in_workout(), None, "before the start");

    ride.start();
    ride.advance(s(5));
    ride.advance(s(10));
    assert_eq!(ride.time_left_in_workout(), Some(s(200)));

    ride.skip_block();
    assert_eq!(ride.time_left_in_workout(), Some(s(150)));

    ride.skip_block();
    assert_eq!(ride.time_left_in_workout(), Some(s(30)));
}

#[test]
fn next_block_is_the_block_after_the_one_being_ridden() {
    let mut ride = ride(&[(100, 60), (50, 120), (80, 30)]);
    assert_eq!(
        ride.next_block().map(|block| block.duration),
        None,
        "before the start"
    );

    ride.start();
    ride.advance(s(5));
    assert_eq!(ride.next_block().map(|block| block.duration), Some(s(120)));
    assert_eq!(
        ride.next_block().map(|block| block.block()),
        Some(Block::steady(50, 120).expect("a valid block"))
    );

    ride.skip_block();
    ride.skip_block();
    assert_eq!(
        ride.next_block().map(|block| block.duration),
        None,
        "on the last block"
    );
}

#[test]
fn riding_a_cool_down_names_its_purpose_and_sends_its_target_in_watts() {
    let mut ride = ride_of(&[steady(100, 60), cool_down(45, 300)]);
    assert_eq!(ride.purpose(), None, "not riding yet");

    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)]);
    assert_eq!(ride.purpose(), None, "the first block is not labelled");

    assert_eq!(ride.advance(s(60)), vec![SetTargetWatts(90)]);
    assert_eq!(ride.purpose(), Some(Purpose::CoolDown));
    assert_eq!(ride.target_percent(), Some(45));
    assert_eq!(ride.target_watts(), Some(90));

    assert_eq!(ride.advance(s(300)), vec![Stop]);
    assert_eq!(ride.purpose(), None, "the ride is over");
}

#[test]
fn riding_a_rising_warm_up_names_its_purpose_and_sends_a_target_that_grows_from_45_to_75_percent() {
    let mut ride = ride_of(&[warm_up_ramp(45, 75, 300)]);
    assert_eq!(ride.purpose(), None, "not riding yet");

    ride.start();
    assert_eq!(
        ride.advance(s(5)),
        vec![SetTargetWatts(90)],
        "the start level, 45 percent of 200 W"
    );
    assert_eq!(ride.purpose(), Some(Purpose::WarmUp));

    assert_eq!(
        ride.advance(s(5)),
        vec![
            SetTargetWatts(90),
            SetTargetWatts(90),
            SetTargetWatts(91),
            SetTargetWatts(91),
            SetTargetWatts(91),
        ],
        "one target a second: 90.2, 90.4, 90.6, 90.8 and 91 W, rounded half up"
    );
    let halfway = ride.advance(s(145));
    assert_eq!(halfway.len(), 145, "one target a second");
    assert_eq!(
        halfway.last(),
        Some(&SetTargetWatts(120)),
        "150 seconds in, 60 percent is 120 W"
    );

    let end = ride.advance(s(150));
    assert_eq!(
        &end[end.len() - 2..],
        &[SetTargetWatts(150), Stop],
        "the end level, 75 percent is 150 W, then the stop"
    );
    assert_eq!(ride.purpose(), None, "the ride is over");
}

#[test]
fn a_rising_warm_up_is_scaled_by_the_ride_intensity_like_a_ramp() {
    let mut ride = ride_of(&[warm_up_ramp(45, 75, 300)]);
    ride.start();
    assert_eq!(ride.advance(s(155)).last(), Some(&SetTargetWatts(120)));

    assert_eq!(ride.nudge_up(), vec![SetTargetWatts(126)]);
    assert_eq!(ride.nudge_percent(), 105);
    assert_eq!(ride.nudge_down(), vec![SetTargetWatts(120)]);
}

#[test]
fn a_cool_down_is_scaled_by_the_ride_intensity_like_a_steady_block() {
    let mut ride = ride_at_ftp(400, &[cool_down(45, 300)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(180)]);

    assert_eq!(ride.nudge_up(), vec![SetTargetWatts(189)]);
    assert_eq!(ride.nudge_down(), vec![SetTargetWatts(180)]);
    assert_eq!(ride.nudge_down(), vec![SetTargetWatts(171)]);
    assert_eq!(
        ride.target_percent(),
        Some(45),
        "the percent is the plan's, and the nudge is shown apart"
    );
}

#[test]
fn the_next_line_names_a_cool_down_by_its_purpose_with_its_watts() {
    let mut ride = ride_of(&[steady(100, 60), cool_down(45, 300)]);
    ride.start();
    ride.advance(s(5));
    assert_eq!(
        ride.next_text(),
        Some("Next: Cool-down 45% (90 W), 5:00".to_owned())
    );
}

#[test]
fn the_next_line_names_a_steady_block_with_its_watts_at_the_intensity() {
    let mut ride = ride(&[(100, 60), (60, 300)]);
    assert_eq!(ride.next_text(), None, "not riding yet");

    ride.start();
    ride.advance(s(5));
    assert_eq!(
        ride.next_text(),
        Some("Next: Steady 60% (120 W), 5:00".to_owned())
    );

    ride.nudge_up();
    assert_eq!(
        ride.next_text(),
        Some("Next: Steady 60% (126 W), 5:00".to_owned())
    );
}

#[test]
fn the_next_line_names_intervals_a_ramp_and_then_the_finish() {
    let mut ride = ride_of(&[
        Block::steady(100, 60).expect("a valid block"),
        intervals(4, 120, 180, 50, 180),
        ramp(50, 100, 600),
    ]);
    ride.start();
    ride.advance(s(5));
    assert_eq!(
        ride.next_text(),
        Some("Next: Intervals 4 × 3:00 / 3:00, 24:00".to_owned())
    );

    ride.skip_block();
    assert_eq!(
        ride.next_text(),
        Some("Next: Ramp 50% to 100%, 10:00".to_owned())
    );

    ride.skip_block();
    assert_eq!(ride.next_text(), Some("Next: Finish".to_owned()));
}

#[test]
fn a_steady_block_before_intervals_numbers_the_blocks_and_labels_only_the_intervals_parts() {
    let steady = Block::steady(50, 10).expect("a valid block");
    let mut ride = ride_of(&[steady, intervals(2, 100, 5, 50, 5)]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    assert_eq!(ride.block_index(), Some(0));
    assert_eq!(label_text(&ride), None, "a steady part has no label");

    assert_eq!(ride.advance(s(10)), vec![SetTargetWatts(200)]);
    assert_eq!(ride.block_index(), Some(1));
    assert_eq!(label_text(&ride).as_deref(), Some("Work 1 of 2"));
    assert_eq!(ride.time_left_in_block(), Some(s(20)));

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    assert_eq!(label_text(&ride).as_deref(), Some("Rest 1 of 2"));
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)]);
    assert_eq!(label_text(&ride).as_deref(), Some("Work 2 of 2"));
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(100)]);
    assert_eq!(label_text(&ride).as_deref(), Some("Rest 2 of 2"));
    assert_eq!(ride.advance(s(5)), vec![Stop]);
}

/// A test ride that has not started yet, for the given steady blocks at FTP 200.
fn test_ride(blocks: &[(u32, u32)]) -> Ride {
    let plan = plan(&workout(blocks)).expect("a rideable workout");
    Ride::test(plan, ftp200())
}

#[test]
fn a_ride_reports_the_ftp_it_is_at() {
    assert_eq!(ride(&[(100, 60)]).ftp(), ftp200());
}

#[test]
fn a_test_ride_refuses_the_intensity_and_sends_nothing_for_it() {
    let mut ride = test_ride(&[(100, 60)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)]);

    assert!(!ride.can_nudge_up());
    assert!(!ride.can_nudge_down());
    assert_eq!(ride.nudge_up(), Vec::new());
    assert_eq!(ride.nudge_down(), Vec::new());
    assert_eq!(ride.nudge_percent(), 100);
    assert_eq!(ride.target_watts(), Some(200));
}

#[test]
fn a_test_ride_refuses_skip_and_stays_in_its_block() {
    let mut ride = test_ride(&[(100, 60), (50, 60)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)]);

    assert!(!ride.can_skip());
    assert_eq!(ride.skip_block(), Vec::new());
    assert_eq!(ride.block_index(), Some(0));
    assert_eq!(ride.target_watts(), Some(200));
}

#[test]
fn a_test_ride_pauses_and_resumes_like_any_ride() {
    let mut ride = test_ride(&[(100, 60)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(200)]);

    assert_eq!(ride.pause(), vec![Pause]);
    assert_eq!(ride.resume(), vec![Resume, SetTargetWatts(200)]);
}

#[test]
fn a_normal_ride_can_skip_while_riding_and_not_in_the_countdown() {
    let mut ride = ride(&[(100, 60), (50, 60)]);
    assert!(!ride.can_skip(), "no skip before the ride starts");
    ride.start();
    assert!(!ride.can_skip(), "no skip in the countdown");
    ride.advance(s(5));
    assert!(ride.can_skip());
    assert!(ride.can_nudge_up());
    assert!(ride.can_nudge_down());
}

#[test]
fn a_normal_ride_can_skip_its_last_block() {
    let mut ride = ride(&[(100, 60)]);
    ride.start();
    ride.advance(s(5));
    assert!(ride.can_skip());
}

#[test]
fn the_position_is_zero_before_the_ride_starts_and_through_the_countdown() {
    let mut ride = ride(&[(50, 60)]);
    assert_eq!(ride.position(), s(0));

    ride.start();
    ride.advance(s(4));
    assert_eq!(ride.position(), s(0));
}

#[test]
fn the_position_is_the_time_into_the_first_block_once_it_starts() {
    let mut ride = ride(&[(50, 60), (100, 30)]);
    ride.start();
    ride.advance(s(5 + 25));
    assert_eq!(ride.position(), s(25));
}

#[test]
fn the_position_in_a_later_block_counts_the_blocks_before_it() {
    let mut ride = ride(&[(50, 60), (100, 120)]);
    ride.start();
    ride.advance(s(5 + 60 + 30));
    assert_eq!(ride.position(), s(90));
}

#[test]
fn the_position_in_an_intervals_block_counts_the_parts_before_it() {
    // The first block is 60 s. The intervals block is work 30 s, rest 20 s, work 30 s, rest 20 s.
    let mut ride = ride_of(&[
        Block::steady(50, 60).expect("a valid block"),
        intervals(2, 120, 30, 50, 20),
    ]);
    ride.start();
    ride.advance(s(5 + 60 + 30 + 20 + 10));
    assert_eq!(label_text(&ride).as_deref(), Some("Work 2 of 2"));
    assert_eq!(ride.position(), s(120));
}

#[test]
fn the_position_does_not_move_while_paused() {
    let mut ride = ride(&[(50, 60), (100, 120)]);
    ride.start();
    ride.advance(s(5 + 70));
    ride.pause();
    ride.advance(s(30));
    assert_eq!(ride.position(), s(70));
}

#[test]
fn a_skip_moves_the_position_to_the_start_of_the_next_block() {
    let mut ride = ride(&[(50, 60), (100, 120), (80, 60)]);
    ride.start();
    ride.advance(s(5 + 10));
    ride.skip_block();
    assert_eq!(ride.position(), s(60));

    ride.advance(s(20));
    assert_eq!(ride.position(), s(80));
}

#[test]
fn the_position_is_the_plans_total_once_the_ride_is_complete() {
    let mut ride = ride(&[(50, 60), (100, 30)]);
    ride.start();
    ride.advance(s(5 + 90));
    assert_eq!(ride.state(), RideState::Complete);
    assert_eq!(ride.position(), s(90));
}

#[test]
fn the_position_is_zero_after_a_stop() {
    let mut ride = ride(&[(50, 60)]);
    ride.start();
    ride.advance(s(5 + 20));
    ride.stop();
    assert_eq!(ride.position(), s(0));
}

#[test]
fn the_plan_of_every_kind_of_block_runs_for_the_same_time_as_its_profile() {
    let mut workout = Workout::new("Every kind").expect("a valid name");
    for block in [
        Block::steady(50, 60).expect("a valid block"),
        ramp(50, 100, 30),
        Block::free_ride(45).expect("a valid free ride"),
        intervals(2, 120, 10, 50, 5),
    ] {
        workout.add_block(block).expect("room for the block");
    }

    let planned = plan(&workout).expect("a rideable workout");

    assert_eq!(planned.total(), s(165));
    assert_eq!(profile(&workout).total_secs(), planned.total().as_secs());
}

#[test]
fn a_new_ride_has_one_intensity_change_at_the_start_at_100_percent() {
    let ride = ride(&[(100, 60)]);

    assert_eq!(
        ride.intensity_history(),
        &[IntensityChange {
            position: s(0),
            percent: 100,
        }]
    );
}

#[test]
fn a_nudge_mid_block_records_its_position_and_percent() {
    let mut ride = ride(&[(100, 600)]);
    ride.start();
    ride.advance(s(5 + 120));

    ride.nudge_up();

    assert_eq!(
        ride.intensity_history(),
        &[
            IntensityChange {
                position: s(0),
                percent: 100,
            },
            IntensityChange {
                position: s(120),
                percent: 105,
            },
        ]
    );
}

#[test]
fn a_second_nudge_later_in_the_ride_is_added_after_the_first() {
    let mut ride = ride(&[(100, 600)]);
    ride.start();
    ride.advance(s(5 + 120));
    ride.nudge_up();
    ride.advance(s(180));

    ride.nudge_down();

    assert_eq!(
        ride.intensity_history(),
        &[
            IntensityChange {
                position: s(0),
                percent: 100,
            },
            IntensityChange {
                position: s(120),
                percent: 105,
            },
            IntensityChange {
                position: s(300),
                percent: 100,
            },
        ]
    );
}

#[test]
fn two_nudges_at_one_position_leave_one_entry_holding_the_last_percent() {
    let mut ride = ride(&[(100, 600)]);
    ride.start();
    ride.advance(s(5 + 120));
    ride.nudge_up();

    ride.nudge_up();

    assert_eq!(
        ride.intensity_history(),
        &[
            IntensityChange {
                position: s(0),
                percent: 100,
            },
            IntensityChange {
                position: s(120),
                percent: 110,
            },
        ]
    );
}

#[test]
fn a_nudge_in_the_countdown_replaces_the_starting_entry_at_position_zero() {
    let mut ride = ride(&[(100, 600)]);
    ride.start();

    ride.nudge_down();

    assert_eq!(
        ride.intensity_history(),
        &[IntensityChange {
            position: s(0),
            percent: 95,
        }]
    );
}

#[test]
fn a_nudge_refused_at_a_limit_records_nothing() {
    let mut ride = ride(&[(100, 600)]);
    ride.start();
    ride.advance(s(5 + 30));
    for _ in 0..10 {
        ride.nudge_up();
    }
    let at_limit = ride.intensity_history().to_vec();
    assert_eq!(ride.nudge_percent(), 150);
    assert_eq!(
        at_limit,
        vec![
            IntensityChange {
                position: s(0),
                percent: 100,
            },
            IntensityChange {
                position: s(30),
                percent: 150,
            },
        ]
    );

    ride.nudge_up();

    assert_eq!(ride.intensity_history(), at_limit.as_slice());
}

#[test]
fn a_nudge_refused_in_a_free_ride_or_an_ftp_test_records_nothing() {
    let mut free = riding(&[Block::free_ride(60).expect("a valid free ride")]);
    free.nudge_up();
    assert_eq!(
        free.intensity_history(),
        &[IntensityChange {
            position: s(0),
            percent: 100,
        }]
    );

    let mut test = test_ride(&[(100, 60)]);
    test.start();
    test.advance(s(5));
    test.nudge_up();
    test.nudge_down();
    assert_eq!(
        test.intensity_history(),
        &[IntensityChange {
            position: s(0),
            percent: 100,
        }]
    );
}

#[test]
fn pausing_and_skipping_do_not_change_the_intensity_history() {
    let mut ride = ride(&[(100, 120), (100, 120)]);
    ride.start();
    ride.advance(s(5 + 60));
    ride.nudge_up();
    let before = ride.intensity_history().to_vec();

    ride.pause();
    ride.resume();
    ride.skip_block();

    assert_eq!(ride.intensity_history(), before.as_slice());
}

#[test]
fn the_intensity_history_is_still_there_once_the_ride_is_complete() {
    let mut ride = ride(&[(100, 60)]);
    ride.start();
    ride.advance(s(5 + 30));
    ride.nudge_up();
    ride.advance(s(60));
    assert_eq!(ride.state(), RideState::Complete);

    assert_eq!(
        ride.intensity_history(),
        &[
            IntensityChange {
                position: s(0),
                percent: 100,
            },
            IntensityChange {
                position: s(30),
                percent: 105,
            },
        ]
    );
}

#[test]
fn a_nudge_refused_at_the_lower_limit_records_nothing() {
    let mut ride = ride(&[(100, 600)]);
    ride.start();
    ride.advance(s(5 + 30));
    for _ in 0..10 {
        ride.nudge_down();
    }
    let at_limit = ride.intensity_history().to_vec();
    assert_eq!(ride.nudge_percent(), 50);
    assert_eq!(
        at_limit,
        vec![
            IntensityChange {
                position: s(0),
                percent: 100,
            },
            IntensityChange {
                position: s(30),
                percent: 50,
            },
        ]
    );

    ride.nudge_down();

    assert_eq!(ride.intensity_history(), at_limit.as_slice());
}

#[test]
fn a_nudge_after_the_ride_is_complete_records_nothing() {
    let mut ride = ride(&[(100, 60)]);
    ride.start();
    ride.advance(s(5 + 30));
    ride.nudge_up();
    ride.advance(s(60));
    assert_eq!(ride.state(), RideState::Complete);
    let at_completion = ride.intensity_history().to_vec();

    ride.nudge_up();
    ride.nudge_down();

    assert_eq!(ride.intensity_history(), at_completion.as_slice());
}

#[test]
fn riding_an_active_block_then_a_recovery_block_names_each_purpose_and_sends_its_watts() {
    let mut ride = ride_of(&[
        labelled(Purpose::Active, 75, 300),
        labelled(Purpose::Recovery, 55, 180),
    ]);
    assert_eq!(ride.purpose(), None, "not riding yet");

    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(150)]);
    assert_eq!(ride.purpose(), Some(Purpose::Active));
    assert_eq!(ride.target_percent(), Some(75));
    assert_eq!(ride.target_watts(), Some(150));

    assert_eq!(ride.advance(s(300)), vec![SetTargetWatts(110)]);
    assert_eq!(ride.purpose(), Some(Purpose::Recovery));
    assert_eq!(ride.target_percent(), Some(55));
    assert_eq!(ride.target_watts(), Some(110));

    assert_eq!(ride.advance(s(180)), vec![Stop]);
    assert_eq!(ride.purpose(), None, "the ride is over");
}

#[test]
fn an_active_block_is_scaled_by_the_ride_intensity_like_a_steady_block() {
    let mut ride = ride_at_ftp(400, &[labelled(Purpose::Active, 75, 300)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(300)]);

    assert_eq!(ride.nudge_up(), vec![SetTargetWatts(315)]);
    assert_eq!(ride.nudge_down(), vec![SetTargetWatts(300)]);
    assert_eq!(ride.nudge_down(), vec![SetTargetWatts(285)]);
    assert_eq!(
        ride.target_percent(),
        Some(75),
        "the percent is the plan's, and the nudge is shown apart"
    );
}

#[test]
fn a_recovery_block_is_scaled_by_the_ride_intensity_like_a_steady_block() {
    let mut ride = ride_at_ftp(400, &[labelled(Purpose::Recovery, 55, 180)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(220)]);

    assert_eq!(ride.nudge_up(), vec![SetTargetWatts(231)]);
    assert_eq!(ride.nudge_down(), vec![SetTargetWatts(220)]);
    assert_eq!(ride.nudge_down(), vec![SetTargetWatts(209)]);
    assert_eq!(
        ride.target_percent(),
        Some(55),
        "the percent is the plan's, and the nudge is shown apart"
    );
}

fn stepped(start: u32, end: u32, steps: u32, step_secs: u32) -> Block {
    Block::stepped_ramp(start, end, steps, step_secs).expect("a valid stepped ramp block")
}

#[test]
fn a_stepped_ramp_makes_a_plan_block_with_one_hold_part_per_step() {
    let mut stepped_workout = workout(&[]);
    stepped_workout
        .add_block(stepped(60, 90, 4, 60))
        .expect("room for the block");

    let plan = plan(&stepped_workout).expect("a stepped ramp is rideable");

    assert_eq!(plan.blocks().len(), 1);
    assert_eq!(plan.blocks()[0].duration, s(240));
    assert_eq!(plan.total(), s(240));
    let parts = plan.blocks()[0].parts();
    assert_eq!(parts.len(), 4);
    for (part, percent) in parts.iter().zip([60, 70, 80, 90]) {
        assert_eq!(part.target, PartTarget::Hold(percent));
        assert_eq!(part.duration, s(60));
        assert_eq!(part.label, None);
    }
}

#[test]
fn a_stepped_ramp_up_holds_each_step_level_for_its_step() {
    let mut ride = ride_of(&[stepped(60, 90, 4, 60)]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(120)]);
    assert_eq!(ride.target_percent(), Some(60));
    assert_eq!(ride.part_label(), None);
    assert_eq!(ride.advance(s(59)), vec![]);
    assert_eq!(ride.advance(s(1)), vec![SetTargetWatts(140)]);
    assert_eq!(ride.target_percent(), Some(70));
    assert_eq!(ride.advance(s(60)), vec![SetTargetWatts(160)]);
    assert_eq!(ride.advance(s(60)), vec![SetTargetWatts(180)]);
    assert_eq!(ride.target_percent(), Some(90));
    assert_eq!(ride.advance(s(59)), vec![]);
    assert_eq!(ride.advance(s(1)), vec![Stop]);
    assert_eq!(ride.state(), RideState::Complete);
}

#[test]
fn a_stepped_ramp_down_holds_each_step_level_in_reverse() {
    let mut ride = ride_of(&[stepped(90, 60, 4, 60)]);
    ride.start();

    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(180)]);
    assert_eq!(ride.advance(s(60)), vec![SetTargetWatts(160)]);
    assert_eq!(ride.advance(s(60)), vec![SetTargetWatts(140)]);
    assert_eq!(ride.advance(s(60)), vec![SetTargetWatts(120)]);
    assert_eq!(ride.target_percent(), Some(60));
    assert_eq!(ride.advance(s(59)), vec![]);
    assert_eq!(ride.advance(s(1)), vec![Stop]);
}

#[test]
fn one_big_advance_across_a_stepped_ramp_emits_every_step_in_order() {
    let mut ride = ride_of(&[stepped(60, 90, 4, 60)]);
    ride.start();

    assert_eq!(
        ride.advance(s(250)),
        vec![
            SetTargetWatts(120),
            SetTargetWatts(140),
            SetTargetWatts(160),
            SetTargetWatts(180),
            Stop,
        ]
    );
}

#[test]
fn a_nudge_scales_the_step_being_ridden_and_the_steps_after_it() {
    let mut ride = ride_of(&[stepped(60, 90, 4, 60)]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(120)]);

    assert_eq!(ride.nudge_up(), vec![SetTargetWatts(126)]);
    assert_eq!(ride.advance(s(60)), vec![SetTargetWatts(147)]);
    assert_eq!(ride.target_percent(), Some(70));
}

#[test]
fn the_next_line_names_a_stepped_ramp_by_its_levels_steps_and_total() {
    let mut ride = ride_of(&[steady(100, 60), stepped(60, 90, 4, 60)]);
    ride.start();
    ride.advance(s(5));

    assert_eq!(
        ride.next_text(),
        Some("Next: Stepped ramp 60% to 90%, 4 steps, 4:00".to_owned())
    );
}

#[test]
fn a_pattern_plans_each_part_of_every_repetition_in_order_with_its_part_label() {
    let mut patterned = workout(&[]);
    patterned
        .add_block(pattern(2, &[pattern_part(90, 180), pattern_part(55, 120)]))
        .expect("room for the block");

    let plan = plan(&patterned).expect("a pattern is rideable");
    let block = &plan.blocks()[0];
    let parts = block.parts();

    assert_eq!(parts.len(), 4);
    assert_eq!(parts[0].target, PartTarget::Hold(90));
    assert_eq!(parts[0].duration, s(180));
    assert_eq!(
        parts[0].label,
        Some(PartLabel {
            part: IntervalPart::Part {
                number: 1,
                count: 2
            },
            repetition: 1,
            repetitions: 2,
        })
    );
    assert_eq!(parts[1].target, PartTarget::Hold(55));
    assert_eq!(parts[1].duration, s(120));
    assert_eq!(
        parts[1].label,
        Some(PartLabel {
            part: IntervalPart::Part {
                number: 2,
                count: 2
            },
            repetition: 1,
            repetitions: 2,
        })
    );
    assert_eq!(parts[2].target, PartTarget::Hold(90));
    assert_eq!(
        parts[2].label,
        Some(PartLabel {
            part: IntervalPart::Part {
                number: 1,
                count: 2
            },
            repetition: 2,
            repetitions: 2,
        })
    );
    assert_eq!(parts[3].target, PartTarget::Hold(55));
    assert_eq!(
        parts[3].label,
        Some(PartLabel {
            part: IntervalPart::Part {
                number: 2,
                count: 2
            },
            repetition: 2,
            repetitions: 2,
        })
    );
    assert_eq!(block.duration, s(600), "two repetitions of 180 s and 120 s");
}

#[test]
fn the_next_line_names_a_pattern_by_its_repetitions_and_parts_and_its_length() {
    let mut ride = ride_of(&[
        Block::steady(100, 60).expect("a valid block"),
        pattern(4, &[pattern_part(90, 180), pattern_part(55, 180)]),
        ramp(50, 100, 600),
    ]);
    ride.start();
    ride.advance(s(5));
    assert_eq!(
        ride.next_text(),
        Some("Next: Pattern 4 × 2 parts, 24:00".to_owned())
    );

    ride.skip_block();
    assert_eq!(
        ride.next_text(),
        Some("Next: Ramp 50% to 100%, 10:00".to_owned())
    );
}

#[test]
fn a_pattern_sends_each_part_target_in_order_in_every_repetition_and_labels_the_part() {
    let mut ride = ride_of(&[pattern(
        2,
        &[
            pattern_part(90, 10),
            pattern_part(55, 20),
            pattern_part(120, 5),
        ],
    )]);
    ride.start();

    assert_eq!(
        ride.advance(s(5)),
        vec![SetTargetWatts(180)],
        "part 1, repetition 1"
    );
    assert_eq!(
        label_text(&ride).as_deref(),
        Some("Part 1 of 3, repetition 1 of 2")
    );
    assert_eq!(
        ride.advance(s(10)),
        vec![SetTargetWatts(110)],
        "part 2, repetition 1"
    );
    assert_eq!(
        label_text(&ride).as_deref(),
        Some("Part 2 of 3, repetition 1 of 2")
    );
    assert_eq!(
        ride.advance(s(20)),
        vec![SetTargetWatts(240)],
        "part 3, repetition 1"
    );
    assert_eq!(
        label_text(&ride).as_deref(),
        Some("Part 3 of 3, repetition 1 of 2")
    );

    assert_eq!(
        ride.advance(s(5)),
        vec![SetTargetWatts(180)],
        "part 1, repetition 2"
    );
    assert_eq!(
        label_text(&ride).as_deref(),
        Some("Part 1 of 3, repetition 2 of 2")
    );
    assert_eq!(
        ride.advance(s(10)),
        vec![SetTargetWatts(110)],
        "part 2, repetition 2"
    );
    assert_eq!(
        ride.advance(s(20)),
        vec![SetTargetWatts(240)],
        "part 3, the final part"
    );
    assert_eq!(
        label_text(&ride).as_deref(),
        Some("Part 3 of 3, repetition 2 of 2")
    );

    assert_eq!(ride.advance(s(5)), vec![Stop]);
    assert_eq!(ride.state(), RideState::Complete);
}

#[test]
fn a_late_part_of_a_later_repetition_is_labelled_with_its_part_and_repetition() {
    let mut ride = ride_of(&[pattern(
        4,
        &[
            pattern_part(90, 10),
            pattern_part(55, 10),
            pattern_part(80, 10),
            pattern_part(60, 10),
        ],
    )]);
    ride.start();
    // The countdown is 5 s, then one repetition takes 40 s: part 4 of repetition 2 starts at 75 s.
    ride.advance(s(75));
    assert_eq!(
        label_text(&ride).as_deref(),
        Some("Part 4 of 4, repetition 2 of 4")
    );
    assert_eq!(ride.target_watts(), Some(120));
}

#[test]
fn a_nudge_applies_to_every_part_of_a_pattern_and_rounds_half_up() {
    let mut ride = ride_of(&[pattern(2, &[pattern_part(90, 10), pattern_part(55, 10)])]);
    ride.start();
    assert_eq!(ride.advance(s(5)), vec![SetTargetWatts(180)]);

    assert_eq!(ride.nudge_up(), vec![SetTargetWatts(189)], "90% at 105%");
    assert_eq!(
        ride.advance(s(10)),
        vec![SetTargetWatts(116)],
        "55% at 105% is 115.5 W, which rounds half up to 116"
    );
    assert_eq!(
        ride.advance(s(10)),
        vec![SetTargetWatts(189)],
        "the next repetition keeps the nudge"
    );
}

#[test]
fn an_edited_part_two_plans_its_new_target_in_the_first_and_the_last_repetition() {
    let mut patterned = workout(&[]);
    patterned
        .add_block(pattern(3, &[pattern_part(90, 180), pattern_part(55, 180)]))
        .expect("room for the block");
    patterned
        .set_part_target(0, 1, 70)
        .expect("70 percent is a valid target");

    let plan = plan(&patterned).expect("a pattern is rideable");
    let parts = plan.blocks()[0].parts();
    let targets: Vec<PartTarget> = parts.iter().map(|part| part.target).collect();

    assert_eq!(
        targets,
        [
            PartTarget::Hold(90),
            PartTarget::Hold(70),
            PartTarget::Hold(90),
            PartTarget::Hold(70),
            PartTarget::Hold(90),
            PartTarget::Hold(70),
        ]
    );
    assert_eq!(
        parts[5].label,
        Some(PartLabel {
            part: IntervalPart::Part {
                number: 2,
                count: 2
            },
            repetition: 3,
            repetitions: 3,
        })
    );
}

#[test]
fn a_pattern_grown_to_four_parts_with_an_edited_part_plans_each_part_in_order() {
    let mut patterned = workout(&[]);
    patterned
        .add_block(pattern(2, &[pattern_part(90, 180), pattern_part(55, 180)]))
        .expect("room for the block");
    patterned.add_part(0).expect("a third part fits");
    patterned.add_part(0).expect("a fourth part fits");
    patterned
        .set_part_target(0, 2, 40)
        .expect("40 percent is a valid target");
    patterned
        .set_part_duration(0, 3, 60)
        .expect("one minute is a valid duration");

    let plan = plan(&patterned).expect("a pattern is rideable");
    let parts = plan.blocks()[0].parts();
    let targets: Vec<PartTarget> = parts.iter().map(|part| part.target).collect();
    let durations: Vec<_> = parts.iter().map(|part| part.duration).collect();

    assert_eq!(
        targets,
        [
            PartTarget::Hold(90),
            PartTarget::Hold(55),
            PartTarget::Hold(40),
            PartTarget::Hold(55),
            PartTarget::Hold(90),
            PartTarget::Hold(55),
            PartTarget::Hold(40),
            PartTarget::Hold(55),
        ]
    );
    assert_eq!(
        durations,
        [s(180), s(180), s(180), s(60), s(180), s(180), s(180), s(60)]
    );
    assert_eq!(
        parts[7].label.as_ref().map(ToString::to_string).as_deref(),
        Some("Part 4 of 4, repetition 2 of 2")
    );
}

#[test]
fn a_three_part_pattern_plans_its_three_targets_in_order_in_every_repetition() {
    let mut patterned = workout(&[]);
    patterned
        .add_block(pattern(
            2,
            &[
                pattern_part(80, 180),
                pattern_part(95, 180),
                pattern_part(55, 180),
            ],
        ))
        .expect("room for the block");

    let plan = plan(&patterned).expect("a pattern is rideable");
    let targets: Vec<PartTarget> = plan.blocks()[0]
        .parts()
        .iter()
        .map(|part| part.target)
        .collect();

    assert_eq!(
        targets,
        [
            PartTarget::Hold(80),
            PartTarget::Hold(95),
            PartTarget::Hold(55),
            PartTarget::Hold(80),
            PartTarget::Hold(95),
            PartTarget::Hold(55),
        ]
    );
}
