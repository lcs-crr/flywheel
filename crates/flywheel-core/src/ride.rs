//! The ride: the plan a workout becomes, and the state machine that runs it. Time comes in as steps (`advance`), and each step returns the trainer commands it causes, so the machine is tested without a clock or a trainer.

use std::time::Duration;

use crate::{Block, Ftp, Workout, target_watts};

/// How long the countdown before the first block lasts.
const COUNTDOWN: Duration = Duration::from_secs(5);

/// One block of a plan: its target as a percent of FTP, and how long it lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedBlock {
    pub target_percent: u32,
    pub duration: Duration,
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
}

/// Why a workout cannot be ridden.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("Nothing to ride: this workout has no blocks.")]
    Empty,
    #[error("This workout has a block that cannot be ridden yet.")]
    Unsupported,
}

/// The plan of a workout: its blocks as the ride runs them. Only steady blocks can be ridden so far.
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
            } => Ok(PlannedBlock {
                target_percent,
                duration: Duration::from_secs(u64::from(duration_secs)),
            }),
            _ => Err(PlanError::Unsupported),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Plan { blocks })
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

/// Where a running or paused ride is within its countdown or its blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Countdown { elapsed: Duration },
    Riding { block: usize, into_block: Duration },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Running(Stage),
    Paused(Stage),
    Complete,
    Stopped,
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

    /// Starts the countdown. The trainer is started now, and the first block sets its target when the countdown ends.
    pub fn start(&mut self) -> Vec<RideCommand> {
        if self.phase != Phase::Ready {
            return Vec::new();
        }
        self.phase = Phase::Running(Stage::Countdown {
            elapsed: Duration::ZERO,
        });
        vec![RideCommand::Start]
    }

    /// Moves the clock on by `by`, through the countdown and any blocks it reaches.
    pub fn advance(&mut self, by: Duration) -> Vec<RideCommand> {
        let mut commands = Vec::new();
        let Phase::Running(stage) = self.phase else {
            return commands;
        };
        let mut left = by;
        let (mut block, mut into_block) = match stage {
            Stage::Countdown { elapsed } => {
                let to_go = COUNTDOWN - elapsed;
                if left < to_go {
                    self.phase = Phase::Running(Stage::Countdown {
                        elapsed: elapsed + left,
                    });
                    return commands;
                }
                left -= to_go;
                commands.push(self.target(0));
                (0, Duration::ZERO)
            }
            Stage::Riding { block, into_block } => (block, into_block),
        };
        loop {
            let to_end = self.plan.blocks[block].duration - into_block;
            if left < to_end {
                self.elapsed += left;
                self.phase = Phase::Running(Stage::Riding {
                    block,
                    into_block: into_block + left,
                });
                return commands;
            }
            self.elapsed += to_end;
            left -= to_end;
            block += 1;
            if block == self.plan.blocks.len() {
                self.phase = Phase::Complete;
                commands.push(RideCommand::Stop);
                return commands;
            }
            commands.push(self.target(block));
            into_block = Duration::ZERO;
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

    /// Resumes the clock and the trainer. A paused block sets its target again, because the trainer may have lost it.
    pub fn resume(&mut self) -> Vec<RideCommand> {
        let Phase::Paused(stage) = self.phase else {
            return Vec::new();
        };
        self.phase = Phase::Running(stage);
        match stage {
            Stage::Countdown { .. } => vec![RideCommand::Resume],
            Stage::Riding { block, .. } => vec![RideCommand::Resume, self.target(block)],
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

    /// The time left in the block being ridden.
    pub fn time_left_in_block(&self) -> Option<Duration> {
        match self.stage()? {
            Stage::Riding { block, into_block } => {
                Some(self.plan.blocks[block].duration - into_block)
            }
            Stage::Countdown { .. } => None,
        }
    }

    /// The target of the block being ridden, as a percent of FTP.
    pub fn target_percent(&self) -> Option<u32> {
        let block = self.block_index()?;
        Some(self.plan.blocks[block].target_percent)
    }

    /// The target of the block being ridden, in whole watts at this ride's FTP.
    pub fn target_watts(&self) -> Option<u32> {
        let percent = self.target_percent()?;
        Some(target_watts(self.ftp, percent))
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

    fn target(&self, block: usize) -> RideCommand {
        let percent = self.plan.blocks[block].target_percent;
        RideCommand::SetTargetWatts(target_watts(self.ftp, percent))
    }
}
