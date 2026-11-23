//! The ride: the plan a workout becomes, and the state machine that runs it. Time comes in as steps (`advance`), and each step returns the trainer commands it causes, so the machine is tested without a clock or a trainer.

use std::fmt;
use std::time::Duration;

use crate::{Block, Ftp, Workout};

/// How long the countdown before the first block lasts.
const COUNTDOWN: Duration = Duration::from_secs(5);

/// Which part of an intervals block a part is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntervalPart {
    /// The work part of a repetition.
    Work,
    /// The rest part of a repetition.
    Rest,
}

/// The label of a part of an intervals block: whether it is work or rest, and which repetition of how many it belongs to. Repetitions count from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartLabel {
    pub part: IntervalPart,
    pub repetition: u32,
    pub repetitions: u32,
}

impl fmt::Display for PartLabel {
    /// Writes the label as the rider reads it, such as "Work 2 of 4".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.part {
            IntervalPart::Work => "Work",
            IntervalPart::Rest => "Rest",
        };
        write!(f, "{name} {} of {}", self.repetition, self.repetitions)
    }
}

/// How the target of a part is set: at one percent of FTP for the whole part, or moving in a straight line from a start percent to an end percent over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartTarget {
    Hold(u32),
    Ramp { start: u32, end: u32 },
}

/// One part of a planned block: a span of the ride with its target, how long it lasts, and the label of an intervals part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedPart {
    pub target: PartTarget,
    pub duration: Duration,
    pub label: Option<PartLabel>,
}

/// One block of a plan: its parts in the order they are ridden, and the time they take together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedBlock {
    pub duration: Duration,
    parts: Vec<PlannedPart>,
}

impl PlannedBlock {
    fn new(parts: Vec<PlannedPart>) -> Self {
        let duration = parts.iter().map(|part| part.duration).sum();
        Self { duration, parts }
    }

    /// The parts of the block, in the order they are ridden.
    pub fn parts(&self) -> &[PlannedPart] {
        &self.parts
    }
}

/// The blocks of a workout, in the order they are ridden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    blocks: Vec<PlannedBlock>,
}

impl Plan {
    /// The blocks, in the order they are ridden.
    pub fn blocks(&self) -> &[PlannedBlock] {
        &self.blocks
    }

    /// The time the blocks take together.
    pub fn total(&self) -> Duration {
        self.blocks.iter().map(|block| block.duration).sum()
    }

    fn part(&self, block: usize, part: usize) -> &PlannedPart {
        &self.blocks[block].parts[part]
    }

    /// The part that follows the one at `block` and `part`, or None when that one is the last.
    fn next_part(&self, block: usize, part: usize) -> Option<(usize, usize)> {
        if part + 1 < self.blocks[block].parts.len() {
            Some((block, part + 1))
        } else if block + 1 < self.blocks.len() {
            Some((block + 1, 0))
        } else {
            None
        }
    }
}

/// Why a workout cannot be ridden.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("Nothing to ride: this workout has no blocks.")]
    Empty,
    #[error("This workout has a block that cannot be ridden yet.")]
    Unsupported,
}

/// The plan of a workout: its blocks as the ride runs them. A steady block is one part at its target, a ramp block is one part that moves from its start to its end, and an intervals block is a work part and a rest part for each repetition. A free-ride block has no plan yet, so a workout with one is refused as unsupported.
pub fn plan(workout: &Workout) -> Result<Plan, PlanError> {
    if workout.blocks.is_empty() {
        return Err(PlanError::Empty);
    }
    let blocks = workout
        .blocks
        .iter()
        .map(|block| match *block {
            Block::Steady {
                target_percent,
                duration_secs,
            } => Ok(PlannedBlock::new(vec![PlannedPart {
                target: PartTarget::Hold(target_percent),
                duration: secs(duration_secs),
                label: None,
            }])),
            Block::Ramp {
                start_percent,
                end_percent,
                duration_secs,
            } => Ok(PlannedBlock::new(vec![PlannedPart {
                target: PartTarget::Ramp {
                    start: start_percent,
                    end: end_percent,
                },
                duration: secs(duration_secs),
                label: None,
            }])),
            Block::Intervals {
                repetitions,
                work_percent,
                work_secs,
                rest_percent,
                rest_secs,
            } => Ok(intervals_block(
                repetitions,
                work_percent,
                work_secs,
                rest_percent,
                rest_secs,
            )),
            Block::FreeRide { .. } => Err(PlanError::Unsupported),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Plan { blocks })
}

fn secs(count: u32) -> Duration {
    Duration::from_secs(u64::from(count))
}

/// The parts of an intervals block: each repetition is a work part and then a rest part, so the last repetition ends with its rest too. A rest of 0 s is left out.
fn intervals_block(
    repetitions: u32,
    work_percent: u32,
    work_secs: u32,
    rest_percent: u32,
    rest_secs: u32,
) -> PlannedBlock {
    let mut parts = Vec::new();
    for repetition in 1..=repetitions {
        let label = |part: IntervalPart| PartLabel {
            part,
            repetition,
            repetitions,
        };
        parts.push(PlannedPart {
            target: PartTarget::Hold(work_percent),
            duration: secs(work_secs),
            label: Some(label(IntervalPart::Work)),
        });
        if rest_secs > 0 {
            parts.push(PlannedPart {
                target: PartTarget::Hold(rest_percent),
                duration: secs(rest_secs),
                label: Some(label(IntervalPart::Rest)),
            });
        }
    }
    PlannedBlock::new(parts)
}

/// What the trainer must be told. `Start` and `Resume` both start the trainer; `Pause` pauses it, and `Stop` ends the ride.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RideCommand {
    Start,
    SetTargetWatts(u32),
    Pause,
    Resume,
    Stop,
}

/// Where the ride is, as the rider sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RideState {
    Ready,
    Countdown,
    Riding,
    Paused,
    Complete,
    Stopped,
}

/// Where a running or paused ride is within its countdown or its parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Countdown {
        elapsed: Duration,
    },
    Riding {
        block: usize,
        part: usize,
        into_part: Duration,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Running(Stage),
    Paused(Stage),
    Complete,
    Stopped,
}

/// The target at one instant: the whole watts the trainer is asked for, and the whole percent the rider sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Resolved {
    watts: u32,
    percent: u32,
}

/// A ride through a plan at an FTP. Its clock only moves when `advance` is called, and does not move while paused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ride {
    plan: Plan,
    ftp: Ftp,
    phase: Phase,
    elapsed: Duration,
}

impl Ride {
    /// A ride that has not started. Nothing moves until `start`.
    pub fn new(plan: Plan, ftp: Ftp) -> Self {
        Self {
            plan,
            ftp,
            phase: Phase::Ready,
            elapsed: Duration::ZERO,
        }
    }

    /// The plan this ride runs.
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Starts the countdown. The trainer is started now, and the first part sets its target when the countdown ends.
    pub fn start(&mut self) -> Vec<RideCommand> {
        if self.phase != Phase::Ready {
            return Vec::new();
        }
        self.phase = Phase::Running(Stage::Countdown {
            elapsed: Duration::ZERO,
        });
        vec![RideCommand::Start]
    }

    /// Moves the clock on by `by`, through the countdown and any parts it reaches.
    pub fn advance(&mut self, by: Duration) -> Vec<RideCommand> {
        let mut commands = Vec::new();
        let Phase::Running(stage) = self.phase else {
            return commands;
        };
        let mut left = by;
        let (mut block, mut part, mut into_part) = match stage {
            Stage::Countdown { elapsed } => {
                let to_go = COUNTDOWN - elapsed;
                if left < to_go {
                    self.phase = Phase::Running(Stage::Countdown {
                        elapsed: elapsed + left,
                    });
                    return commands;
                }
                left -= to_go;
                commands.push(self.command(0, 0, Duration::ZERO));
                (0, 0, Duration::ZERO)
            }
            Stage::Riding {
                block,
                part,
                into_part,
            } => (block, part, into_part),
        };
        loop {
            let current = *self.plan.part(block, part);
            let end = current.duration;
            let event = match current.target {
                PartTarget::Hold(_) => end,
                PartTarget::Ramp { .. } => end.min(Duration::from_secs(into_part.as_secs() + 1)),
            };
            let step = event - into_part;
            if left < step {
                self.elapsed += left;
                self.phase = Phase::Running(Stage::Riding {
                    block,
                    part,
                    into_part: into_part + left,
                });
                return commands;
            }
            self.elapsed += step;
            left -= step;
            into_part = event;
            if matches!(current.target, PartTarget::Ramp { .. }) {
                commands.push(self.command(block, part, into_part));
            }
            if into_part < end {
                continue;
            }
            let Some((next_block, next_part)) = self.plan.next_part(block, part) else {
                self.phase = Phase::Complete;
                commands.push(RideCommand::Stop);
                return commands;
            };
            (block, part) = (next_block, next_part);
            into_part = Duration::ZERO;
            commands.push(self.command(block, part, into_part));
        }
    }

    /// Pauses the clock and the trainer. Pausing again, or after the ride has ended, does nothing.
    pub fn pause(&mut self) -> Vec<RideCommand> {
        match self.phase {
            Phase::Running(stage) => {
                self.phase = Phase::Paused(stage);
                vec![RideCommand::Pause]
            }
            _ => Vec::new(),
        }
    }

    /// Resumes the clock and the trainer. A paused part sets its target again, because the trainer may have lost it.
    pub fn resume(&mut self) -> Vec<RideCommand> {
        let Phase::Paused(stage) = self.phase else {
            return Vec::new();
        };
        self.phase = Phase::Running(stage);
        match stage {
            Stage::Countdown { .. } => vec![RideCommand::Resume],
            Stage::Riding {
                block,
                part,
                into_part,
            } => vec![RideCommand::Resume, self.command(block, part, into_part)],
        }
    }

    /// Ends the ride. The trainer is told to stop once, when the ride is running or paused.
    pub fn stop(&mut self) -> Vec<RideCommand> {
        match self.phase {
            Phase::Running(_) | Phase::Paused(_) => {
                self.phase = Phase::Stopped;
                vec![RideCommand::Stop]
            }
            Phase::Ready => {
                self.phase = Phase::Stopped;
                Vec::new()
            }
            Phase::Complete | Phase::Stopped => Vec::new(),
        }
    }

    /// Where the ride is, as the rider sees it.
    pub fn state(&self) -> RideState {
        match self.phase {
            Phase::Ready => RideState::Ready,
            Phase::Running(Stage::Countdown { .. }) => RideState::Countdown,
            Phase::Running(Stage::Riding { .. }) => RideState::Riding,
            Phase::Paused(_) => RideState::Paused,
            Phase::Complete => RideState::Complete,
            Phase::Stopped => RideState::Stopped,
        }
    }

    /// The whole seconds left in the countdown, rounded up, while it runs or is paused.
    pub fn countdown_secs_left(&self) -> Option<u64> {
        match self.stage()? {
            Stage::Countdown { elapsed } => {
                let millis = (COUNTDOWN - elapsed).as_millis();
                Some(millis.div_ceil(1000) as u64)
            }
            Stage::Riding { .. } => None,
        }
    }

    /// The index of the block being ridden, while it is running or paused.
    pub fn block_index(&self) -> Option<usize> {
        match self.stage()? {
            Stage::Riding { block, .. } => Some(block),
            Stage::Countdown { .. } => None,
        }
    }

    /// The time left in the block being ridden: the rest of its current part and of the parts after it.
    pub fn time_left_in_block(&self) -> Option<Duration> {
        match self.stage()? {
            Stage::Riding {
                block,
                part,
                into_part,
            } => {
                let parts = self.plan.blocks[block].parts();
                let after: Duration = parts[part + 1..].iter().map(|part| part.duration).sum();
                Some(parts[part].duration - into_part + after)
            }
            Stage::Countdown { .. } => None,
        }
    }

    /// The label of the part being ridden: which part of an intervals block it is. None while the countdown runs, and for a steady or ramp part.
    pub fn part_label(&self) -> Option<PartLabel> {
        self.riding()?.0.label
    }

    /// The target being ridden, as a whole percent of FTP. A ramp's percent moves as the ramp does, and is rounded half up.
    pub fn target_percent(&self) -> Option<u32> {
        let (part, into_part) = self.riding()?;
        Some(self.resolve(&part, into_part).percent)
    }

    /// The target being ridden, in whole watts at this ride's FTP.
    pub fn target_watts(&self) -> Option<u32> {
        let (part, into_part) = self.riding()?;
        Some(self.resolve(&part, into_part).watts)
    }

    /// The riding time so far. The countdown and the paused time do not count.
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    fn stage(&self) -> Option<Stage> {
        match self.phase {
            Phase::Running(stage) | Phase::Paused(stage) => Some(stage),
            Phase::Ready | Phase::Complete | Phase::Stopped => None,
        }
    }

    /// The part being ridden and how far into it the ride is, while the ride is running or paused past its countdown.
    fn riding(&self) -> Option<(PlannedPart, Duration)> {
        match self.stage()? {
            Stage::Riding {
                block,
                part,
                into_part,
            } => Some((*self.plan.part(block, part), into_part)),
            Stage::Countdown { .. } => None,
        }
    }

    /// The trainer command that sets the target of a part at `into_part` into it.
    fn command(&self, block: usize, part: usize, into_part: Duration) -> RideCommand {
        let part = self.plan.part(block, part);
        RideCommand::SetTargetWatts(self.resolve(part, into_part).watts)
    }

    /// Works out the target of a part at `into` it. Every target the ride sends or shows goes through here, so a ride-wide intensity multiplier belongs here and nowhere else.
    fn resolve(&self, part: &PlannedPart, into: Duration) -> Resolved {
        let (numerator, denominator) = match part.target {
            PartTarget::Hold(percent) => (u128::from(percent), 1),
            PartTarget::Ramp { start, end } => {
                let span = part.duration.as_nanos().max(1);
                let into = into.as_nanos();
                let numerator = u128::from(start) * (span - into) + u128::from(end) * into;
                (numerator, span)
            }
        };
        let ftp = u128::from(self.ftp.watts());
        let watts = (ftp * numerator + 50 * denominator) / (100 * denominator);
        let percent = (2 * numerator + denominator) / (2 * denominator);
        Resolved {
            watts: u32::try_from(watts).unwrap_or(u32::MAX),
            percent: u32::try_from(percent).unwrap_or(u32::MAX),
        }
    }
}
