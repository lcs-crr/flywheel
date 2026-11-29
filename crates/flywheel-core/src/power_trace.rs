//! The rider's power trace: the power the rider made over the ridden part of a ride, kept in runs that break wherever the trace does not join.

use std::time::Duration;

use crate::{LiveReadings, Ride, RideState};

/// The most a point may be after the last point of its run and still join that run. A point further on starts a new run, so a gap in the ride is never drawn as a line across it.
pub const MAX_JOIN_GAP: Duration = Duration::from_secs(2);

/// The rider's power at one place in the workout, as the 3 s average the readout shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TracePoint {
    /// The place in the workout, on the same axis as `Ride::position`.
    pub position: Duration,
    /// The rider's power in whole watts, never negative.
    pub watts: u32,
}

/// The rider's power over a ride, as runs of points. A run is drawn as one line, and two runs are never joined. The points sit on the plan's own axis, which an open-ended step stops at its estimate, so while a rider rides past the estimate every sample lands on the same position and the run keeps the latest one there. Showing the overrun as a line would need a timeline of its own beside the plan's.
#[derive(Debug, Default, Clone)]
pub struct PowerTrace {
    runs: Vec<Vec<TracePoint>>,
    /// Whether the last run can still take the next point, which is false after `end_run` and after a sample that had nothing to record.
    open: bool,
}

impl PowerTrace {
    /// Records the rider's power at the ride's position, at the ride-clock time `now`. Nothing is recorded unless the ride is being ridden and a reading is in the 3 s window, and a sample that records nothing ends the open run. A negative average is recorded as 0 W.
    pub fn sample(&mut self, ride: &Ride, readings: &LiveReadings, now: Duration) {
        let average = match (ride.state(), readings.power_average(now)) {
            (RideState::Riding, Some(average)) => average,
            _ => {
                self.end_run();
                return;
            }
        };
        let watts = u32::try_from(average.max(0)).unwrap_or(0);
        self.record(TracePoint {
            position: ride.position(),
            watts,
        });
    }

    /// Ends the open run, so that the next point starts a new one. The ride page calls it when the ride pauses, resumes or skips a block, since the position can move by less than `MAX_JOIN_GAP` across those.
    pub fn end_run(&mut self) {
        self.open = false;
    }

    /// The runs in the order they were recorded. Runs are never empty, and the last one may still be open.
    pub fn runs(&self) -> &[Vec<TracePoint>] {
        &self.runs
    }

    /// Adds a point to the open run when it joins that run, and starts a new run otherwise. A point in the same whole second as the run's last point replaces it, so a run holds about one point per second of the ride.
    fn record(&mut self, point: TracePoint) {
        let head = if self.open {
            self.runs.last().and_then(|run| run.last()).copied()
        } else {
            None
        };
        let joins = head.is_some_and(|head| {
            point.position >= head.position && point.position - head.position <= MAX_JOIN_GAP
        });
        match self.runs.last_mut() {
            Some(run) if joins => {
                let same_second =
                    head.is_some_and(|head| head.position.as_secs() == point.position.as_secs());
                if same_second {
                    if let Some(last) = run.last_mut() {
                        *last = point;
                    }
                } else {
                    run.push(point);
                }
            }
            _ => {
                self.runs.push(vec![point]);
                self.open = true;
            }
        }
    }
}
