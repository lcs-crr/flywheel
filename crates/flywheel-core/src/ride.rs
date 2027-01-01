//! The ride: the plan a workout becomes, and the state machine that runs it. Time comes in as steps (`advance`), and each step returns the trainer commands it causes, so the machine is tested without a clock or a trainer.

use std::fmt;
use std::time::Duration;

use crate::{
    Block, Ftp, PatternPart, Purpose, StepTarget, Workout, WorkoutStep, format_total, stepped_level,
};

/// How long the countdown before the first block lasts.
const COUNTDOWN: Duration = Duration::from_secs(5);

/// The intensity a ride starts at, in whole percent of its plan's targets.
const NUDGE_START: u32 = 100;

/// How far one intensity step moves, in percent.
const NUDGE_STEP: u32 = 5;

/// The lowest intensity a ride can be nudged to, in percent.
const NUDGE_MIN: u32 = 50;

/// The highest intensity a ride can be nudged to, in percent.
const NUDGE_MAX: u32 = 150;

/// The road grade of a free ride, in whole percent: it starts at 0 and moves in steps of 1 within these limits.
const GRADE_MIN: i32 = -10;
const GRADE_MAX: i32 = 20;

/// Which part a planned part is: the work or rest of an intervals block, or the part of a pattern block, counted from 1 among the parts of one repetition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntervalPart {
    /// The work part of a repetition.
    Work,
    /// The rest part of a repetition.
    Rest,
    /// Part `number` of `count` parts in each repetition of a pattern block.
    Part { number: u32, count: u32 },
}

/// The label of a planned part: which part it is and which repetition of how many it belongs to. Repetitions count from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartLabel {
    pub part: IntervalPart,
    pub repetition: u32,
    pub repetitions: u32,
}

impl fmt::Display for PartLabel {
    /// Writes the label as the rider reads it, such as "Work 2 of 4".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.part {
            IntervalPart::Work => write!(f, "Work {} of {}", self.repetition, self.repetitions),
            IntervalPart::Rest => write!(f, "Rest {} of {}", self.repetition, self.repetitions),
            IntervalPart::Part { number, count } => write!(
                f,
                "Part {number} of {count}, repetition {} of {}",
                self.repetition, self.repetitions
            ),
        }
    }
}

/// How the target of a part is set: at one percent of FTP for the whole part, or moving in a straight line from a start percent to an end percent over it. A free-ride part has no target: the trainer simulates the road at the grade the rider sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartTarget {
    Hold(u32),
    Range { lower: u32, upper: u32 },
    Ramp { start: u32, end: u32 },
    Free,
}

/// One part of a planned block: a span of the ride with its target, how long it lasts, and the label of an intervals part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedPart {
    pub target: PartTarget,
    pub duration: Duration,
    pub label: Option<PartLabel>,
    /// Whether the rider can continue this part past its planned duration.
    pub open_ended: bool,
}

/// One block of a plan: its parts in the order they are ridden, and the time they take together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedBlock {
    pub duration: Duration,
    block: Block,
    parts: Vec<PlannedPart>,
}

impl PlannedBlock {
    fn new(block: Block, parts: Vec<PlannedPart>) -> Self {
        let duration = parts.iter().map(|part| part.duration).sum();
        Self {
            duration,
            block,
            parts,
        }
    }

    /// The block of the workout that this one is planned from.
    pub fn block(&self) -> Block {
        self.block.clone()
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

    /// Whether the ride needs the trainer's simulation mode, which a free-ride block uses.
    pub fn needs_simulation(&self) -> bool {
        self.blocks
            .iter()
            .flat_map(|block| block.parts.iter())
            .any(|part| part.target == PartTarget::Free)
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

    /// The part after the current logical custom step, skipping any planned ramp stages that belong to it.
    fn next_step(&self, block: usize, part: usize) -> Option<(usize, usize)> {
        match &self.blocks[block].block {
            Block::Step { .. } => (block + 1 < self.blocks.len()).then_some((block + 1, 0)),
            Block::Repeat { .. } => {
                let current_label = self.blocks[block].parts.get(part)?.label?;
                let next_part = self.blocks[block]
                    .parts
                    .iter()
                    .enumerate()
                    .skip(part + 1)
                    .find(|(_, candidate)| candidate.label != Some(current_label))
                    .map(|(index, _)| (block, index));
                next_part.or_else(|| (block + 1 < self.blocks.len()).then_some((block + 1, 0)))
            }
            _ => None,
        }
    }
}

/// Why a workout cannot be ridden.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("Nothing to ride: this workout has no blocks.")]
    Empty,
}

/// The plan of a workout: its blocks as the ride runs them. A steady block is one part at its target, a ramp block is one part that moves from its start to its end, a stepped ramp block is one part at each step's level, an intervals block is a work part and a rest part for each repetition, and a free-ride block is one part with no target.
pub fn plan(workout: &Workout) -> Result<Plan, PlanError> {
    if workout.blocks.is_empty() {
        return Err(PlanError::Empty);
    }
    let blocks = workout
        .blocks
        .iter()
        .map(|block| match block {
            Block::Steady {
                target_percent,
                duration_secs,
                ..
            } => Ok(PlannedBlock::new(
                block.clone(),
                vec![PlannedPart {
                    target: PartTarget::Hold(*target_percent),
                    duration: secs(*duration_secs),
                    label: None,
                    open_ended: false,
                }],
            )),
            Block::Ramp {
                start_percent,
                end_percent,
                duration_secs,
                ..
            } => Ok(PlannedBlock::new(
                block.clone(),
                vec![PlannedPart {
                    target: PartTarget::Ramp {
                        start: *start_percent,
                        end: *end_percent,
                    },
                    duration: secs(*duration_secs),
                    label: None,
                    open_ended: false,
                }],
            )),
            Block::Step { step } => Ok(PlannedBlock::new(block.clone(), planned_step(step, None))),
            Block::Repeat { repetitions, steps } => {
                Ok(repeat_block(block.clone(), *repetitions, steps))
            }
            Block::Intervals {
                repetitions,
                work_percent,
                work_secs,
                rest_percent,
                rest_secs,
            } => Ok(intervals_block(
                block.clone(),
                *repetitions,
                *work_percent,
                *work_secs,
                *rest_percent,
                *rest_secs,
            )),
            Block::SteppedRamp {
                start_percent,
                end_percent,
                steps,
                step_secs,
            } => Ok(PlannedBlock::new(
                block.clone(),
                (0..*steps)
                    .map(|index| PlannedPart {
                        target: PartTarget::Hold(stepped_level(
                            *start_percent,
                            *end_percent,
                            *steps,
                            index,
                        )),
                        duration: secs(*step_secs),
                        label: None,
                        open_ended: false,
                    })
                    .collect(),
            )),
            Block::Pattern { repetitions, parts } => {
                Ok(pattern_block(block.clone(), *repetitions, parts.as_slice()))
            }
            Block::FreeRide { duration_secs } => Ok(PlannedBlock::new(
                block.clone(),
                vec![PlannedPart {
                    target: PartTarget::Free,
                    duration: secs(*duration_secs),
                    label: None,
                    open_ended: false,
                }],
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Plan { blocks })
}

fn secs(count: u32) -> Duration {
    Duration::from_secs(u64::from(count))
}

fn planned_step(step: &WorkoutStep, label: Option<PartLabel>) -> Vec<PlannedPart> {
    let duration = secs(step.duration_secs);
    let part = |target, duration, open_ended| PlannedPart {
        target,
        duration,
        label,
        open_ended,
    };
    match &step.target {
        StepTarget::Power { target } => {
            let (lower, upper) = target.bounds_percent();
            let target = if lower == upper {
                PartTarget::Hold(lower)
            } else {
                PartTarget::Range { lower, upper }
            };
            vec![part(target, duration, step.open_ended)]
        }
        StepTarget::Ramp {
            start_percent,
            end_percent,
        } => vec![part(
            PartTarget::Ramp {
                start: *start_percent,
                end: *end_percent,
            },
            duration,
            step.open_ended,
        )],
        StepTarget::SteppedRamp {
            start_percent,
            end_percent,
            steps,
        } => {
            let count = usize::try_from(*steps).unwrap_or(usize::MAX);
            (0..count)
                .map(|index| {
                    part(
                        PartTarget::Hold(stepped_level(
                            *start_percent,
                            *end_percent,
                            *steps,
                            u32::try_from(index).unwrap_or(u32::MAX),
                        )),
                        secs(step.duration_secs / *steps),
                        step.open_ended && index + 1 == count,
                    )
                })
                .collect()
        }
        StepTarget::FreeRide => vec![part(PartTarget::Free, duration, step.open_ended)],
    }
}

fn repeat_block(source: Block, repetitions: u32, steps: &[WorkoutStep]) -> PlannedBlock {
    let count = u32::try_from(steps.len()).unwrap_or(u32::MAX);
    let mut parts = Vec::new();
    for repetition in 1..=repetitions {
        for (index, step) in steps.iter().enumerate() {
            let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            parts.extend(planned_step(
                step,
                Some(PartLabel {
                    part: IntervalPart::Part { number, count },
                    repetition,
                    repetitions,
                }),
            ));
        }
    }
    PlannedBlock::new(source, parts)
}

/// The parts of an intervals block: each repetition is a work part and then a rest part, so the last repetition ends with its rest too. A rest of 0 s is left out.
fn intervals_block(
    source: Block,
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
            open_ended: false,
        });
        if rest_secs > 0 {
            parts.push(PlannedPart {
                target: PartTarget::Hold(rest_percent),
                duration: secs(rest_secs),
                label: Some(label(IntervalPart::Rest)),
                open_ended: false,
            });
        }
    }
    PlannedBlock::new(source, parts)
}

/// The parts of a pattern block: every repetition runs each of its parts in order, so a part is planned once per repetition. Each planned part is labelled with its place among the parts of one repetition.
fn pattern_block(source: Block, repetitions: u32, parts: &[PatternPart]) -> PlannedBlock {
    let count = u32::try_from(parts.len()).unwrap_or(u32::MAX);
    let mut planned = Vec::new();
    for repetition in 1..=repetitions {
        for (index, part) in parts.iter().enumerate() {
            let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            planned.push(PlannedPart {
                target: PartTarget::Hold(part.target_percent),
                duration: secs(part.duration_secs),
                label: Some(PartLabel {
                    part: IntervalPart::Part { number, count },
                    repetition,
                    repetitions,
                }),
                open_ended: false,
            });
        }
    }
    PlannedBlock::new(source, planned)
}

/// What the trainer must be told. `Start` and `Resume` both start the trainer; `Pause` pauses it, and `Stop` ends the ride.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RideCommand {
    Start,
    SetTargetWatts(u32),
    /// Sets the road grade of a free ride, in whole percent.
    SetSimulationGrade(i32),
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

/// The moment the ride's intensity was set to a percent, in the ride's position in the workout. The position is the one `Ride::position` reports when the intensity changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntensityChange {
    pub position: Duration,
    pub percent: u32,
}

/// A ride through a plan at an FTP. Its clock only moves when `advance` is called, and does not move while paused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ride {
    plan: Plan,
    ftp: Ftp,
    phase: Phase,
    elapsed: Duration,
    nudge: u32,
    grade: i32,
    /// Whether this is an FTP test, which refuses the intensity and skipping so that the rider rides the plan as written.
    locked: bool,
    /// Every change of intensity, in the order the ride made them, starting with the intensity it began at. The positions are strictly increasing.
    history: Vec<IntensityChange>,
}

impl Ride {
    /// A ride that has not started. Nothing moves until `start`.
    pub fn new(plan: Plan, ftp: Ftp) -> Self {
        Self::build(plan, ftp, false)
    }

    /// A ride of an FTP test that has not started. It is like `new`, except that the intensity and skipping are refused, so the test is ridden exactly as its plan is written.
    pub fn test(plan: Plan, ftp: Ftp) -> Self {
        Self::build(plan, ftp, true)
    }

    fn build(plan: Plan, ftp: Ftp, locked: bool) -> Self {
        Self {
            plan,
            ftp,
            phase: Phase::Ready,
            elapsed: Duration::ZERO,
            nudge: NUDGE_START,
            grade: 0,
            locked,
            history: vec![IntensityChange {
                position: Duration::ZERO,
                percent: NUDGE_START,
            }],
        }
    }

    /// The plan this ride runs.
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// The FTP this ride is at, which sets the watts of every target.
    pub fn ftp(&self) -> Ftp {
        self.ftp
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
                commands.push(self.enter(0, 0, Duration::ZERO));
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
            if current.open_ended && into_part >= end {
                self.elapsed += left;
                self.phase = Phase::Running(Stage::Riding {
                    block,
                    part,
                    into_part: into_part + left,
                });
                return commands;
            }
            let event = match current.target {
                PartTarget::Hold(_) | PartTarget::Range { .. } | PartTarget::Free => end,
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
            if current.open_ended {
                self.elapsed += left;
                self.phase = Phase::Running(Stage::Riding {
                    block,
                    part,
                    into_part: into_part + left,
                });
                return commands;
            }
            let Some((next_block, next_part)) = self.plan.next_part(block, part) else {
                self.phase = Phase::Complete;
                commands.push(RideCommand::Stop);
                return commands;
            };
            (block, part) = (next_block, next_part);
            into_part = Duration::ZERO;
            commands.push(self.enter(block, part, into_part));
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

    /// The custom step being ridden or paused in. A repeat block returns the child step currently in its sequence.
    pub fn current_step(&self) -> Option<&WorkoutStep> {
        let Stage::Riding { block, part, .. } = self.stage()? else {
            return None;
        };
        match &self.plan.blocks[block].block {
            Block::Step { step } => Some(step),
            Block::Repeat { steps, .. } => {
                let PartLabel {
                    part: IntervalPart::Part { number, .. },
                    ..
                } = self.plan.part(block, part).label?
                else {
                    return None;
                };
                steps.get(usize::try_from(number.checked_sub(1)?).ok()?)
            }
            _ => None,
        }
    }

    /// The planned time left in the block being ridden: the rest of its current part, if any, and of the parts after it. An open-ended part has no planned time left once its estimate has passed.
    pub fn time_left_in_block(&self) -> Option<Duration> {
        match self.stage()? {
            Stage::Riding {
                block,
                part,
                into_part,
            } => {
                let parts = self.plan.blocks[block].parts();
                let after: Duration = parts[part + 1..].iter().map(|part| part.duration).sum();
                Some(parts[part].duration.saturating_sub(into_part) + after)
            }
            Stage::Countdown { .. } => None,
        }
    }

    /// The planned time left in the current part of a block. An open-ended part and a ride outside a part have no planned remaining time.
    pub fn time_left_in_part(&self) -> Option<Duration> {
        match self.stage()? {
            Stage::Riding {
                block,
                part,
                into_part,
            } => {
                let part = self.plan.part(block, part);
                (!part.open_ended).then(|| part.duration.saturating_sub(into_part))
            }
            Stage::Countdown { .. } => None,
        }
    }

    /// The time left in the workout: the time left in the block being ridden and the time of every block after it. None outside the riding.
    pub fn time_left_in_workout(&self) -> Option<Duration> {
        let Some(Stage::Riding { block, .. }) = self.stage() else {
            return None;
        };
        let after: Duration = self.plan.blocks[block + 1..]
            .iter()
            .map(|later| later.duration)
            .sum();
        Some(self.time_left_in_block()? + after)
    }

    /// The block after the one being ridden, or None on the last block and outside the riding.
    pub fn next_block(&self) -> Option<&PlannedBlock> {
        let block = self.block_index()?;
        self.plan.blocks.get(block + 1)
    }

    /// Preview the next repeat step, falling back to the next block at the end of a sequence.
    pub fn next_effort_text(&self) -> Option<String> {
        let Stage::Riding { block, part, .. } = self.stage()? else {
            return None;
        };
        let current = &self.plan.blocks[block];
        // Several stages of a stepped ramp can belong to the same named step.
        let label = current.parts[part].label;
        let (effort_block, next) =
            if let Some(next) = current.parts[part + 1..].iter().find(|p| p.label != label) {
                (current, next)
            } else if let Some(block) = self.next_block().filter(|b| b.parts[0].label.is_some()) {
                (block, &block.parts[0])
            } else {
                return self.next_text();
            };
        let mut duration = next.duration.as_secs();
        let name = match next.label?.part {
            IntervalPart::Work => "Work".to_owned(),
            IntervalPart::Rest => "Rest".to_owned(),
            IntervalPart::Part { number, .. } => match &effort_block.block {
                Block::Repeat { steps, .. } => {
                    let step = steps.get(usize::try_from(number.checked_sub(1)?).ok()?)?;
                    if step.open_ended {
                        return Some(format!("Next: {}, open-ended", step.name));
                    }
                    duration = u64::from(step.duration_secs);
                    step.name.clone()
                }
                _ => format!("Part {number}"),
            },
        };
        Some(format!("Next: {name}, {}", format_total(duration)))
    }

    /// The line the rider reads for the block after the one being ridden, such as "Next: Steady 60% (120 W), 5:00", or "Next: Finish" on the last block. None unless a block is being ridden or is paused.
    pub fn next_text(&self) -> Option<String> {
        self.block_index()?;
        let text = match self.next_block() {
            Some(next) => self.describe(next),
            None => "Finish".to_owned(),
        };
        Some(format!("Next: {text}"))
    }

    /// The text of a block in the "Next:" line. A steady block shows the watts its target has at this ride's intensity, which is what the trainer is sent.
    fn describe(&self, next: &PlannedBlock) -> String {
        let duration = format_total(next.duration.as_secs());
        match &next.block {
            Block::Step { step } => {
                format!("{}, {duration}", self.describe_step(step, &next.parts[0]))
            }
            Block::Repeat { repetitions, steps } => {
                format!("Repeat {repetitions} × {} steps, {duration}", steps.len())
            }
            Block::Steady {
                target_percent,
                purpose,
                ..
            } => {
                let watts = self.resolve(&next.parts[0], Duration::ZERO).watts;
                let name = (*purpose).map_or("Steady", Purpose::label);
                format!("{name} {target_percent}% ({watts} W), {duration}")
            }
            Block::Ramp {
                start_percent,
                end_percent,
                purpose,
                ..
            } => {
                let name = (*purpose).map_or("Ramp", Purpose::label);
                format!("{name} {start_percent}% to {end_percent}%, {duration}")
            }
            Block::Intervals {
                repetitions,
                work_secs,
                rest_secs,
                ..
            } => format!(
                "Intervals {repetitions} × {} / {}, {duration}",
                format_total(u64::from(*work_secs)),
                format_total(u64::from(*rest_secs)),
            ),
            Block::SteppedRamp {
                start_percent,
                end_percent,
                steps,
                ..
            } => format!(
                "Stepped ramp {start_percent}% to {end_percent}%, {steps} steps, {duration}"
            ),
            Block::Pattern {
                repetitions, parts, ..
            } => format!("Pattern {repetitions} × {} parts, {duration}", parts.len()),
            Block::FreeRide { .. } => format!("Free ride, {duration}"),
        }
    }

    fn describe_step(&self, step: &WorkoutStep, part: &PlannedPart) -> String {
        let target = match &step.target {
            StepTarget::Power { target } => {
                let (lower, upper) = target.bounds_percent();
                let watts = self.resolve(part, Duration::ZERO).watts;
                if lower == upper {
                    format!("{lower}% ({watts} W)")
                } else {
                    format!("{lower}–{upper}% ({watts} W)")
                }
            }
            StepTarget::Ramp {
                start_percent,
                end_percent,
            } => format!("{start_percent}% to {end_percent}%"),
            StepTarget::SteppedRamp {
                start_percent,
                end_percent,
                steps,
            } => format!("{start_percent}% to {end_percent}% in {steps} steps"),
            StepTarget::FreeRide => "Free ride".to_owned(),
        };
        format!("{} {target}", step.name)
    }

    /// The purpose of the block being ridden, while it is running or paused. None before the start, after the end, and for a block with no purpose.
    pub fn purpose(&self) -> Option<Purpose> {
        let block = self.block_index()?;
        self.plan.blocks[block].block().purpose()
    }

    /// The label of the part being ridden: which part of an intervals block it is. None while the countdown runs, and for a steady or ramp part.
    pub fn part_label(&self) -> Option<PartLabel> {
        self.riding()?.0.label
    }

    /// The target being ridden, as a whole percent of FTP. A ramp's percent moves as the ramp does, and is rounded half up.
    pub fn target_percent(&self) -> Option<u32> {
        let (part, into_part) = self.riding_with_target()?;
        Some(self.resolve(&part, into_part).percent)
    }

    /// The target being ridden, in whole watts at this ride's FTP. None in a free ride, which has no target.
    pub fn target_watts(&self) -> Option<u32> {
        let (part, into_part) = self.riding_with_target()?;
        Some(self.resolve(&part, into_part).watts)
    }

    /// The road grade of the free ride being ridden or paused in, in whole percent. None outside a free ride.
    pub fn grade_percent(&self) -> Option<i32> {
        self.in_free_ride().then_some(self.grade)
    }

    /// Whether the grade of the free ride can go up by a step. It is fixed once the ride is over.
    pub fn can_grade_up(&self) -> bool {
        self.in_free_ride() && self.grade < GRADE_MAX
    }

    /// Whether the grade of the free ride can go down by a step. It is fixed once the ride is over.
    pub fn can_grade_down(&self) -> bool {
        self.in_free_ride() && self.grade > GRADE_MIN
    }

    /// Raises the grade of the free ride by a step and sends it while the ride runs. Paused, the new grade waits for the resume. Outside a free ride or at the limit nothing changes and nothing is sent.
    pub fn grade_up(&mut self) -> Vec<RideCommand> {
        if !self.can_grade_up() {
            return Vec::new();
        }
        self.grade += 1;
        self.send_grade()
    }

    /// Lowers the grade of the free ride by a step and sends it while the ride runs. Paused, the new grade waits for the resume. Outside a free ride or at the limit nothing changes and nothing is sent.
    pub fn grade_down(&mut self) -> Vec<RideCommand> {
        if !self.can_grade_down() {
            return Vec::new();
        }
        self.grade -= 1;
        self.send_grade()
    }

    /// The grade as the trainer should now have it. Nothing is sent while paused, because the next resume sends it.
    fn send_grade(&self) -> Vec<RideCommand> {
        match self.phase {
            Phase::Running(_) => vec![RideCommand::SetSimulationGrade(self.grade)],
            _ => Vec::new(),
        }
    }

    /// The part being ridden with a target, and how far into it the ride is. None in a countdown, and in a free ride.
    fn riding_with_target(&self) -> Option<(PlannedPart, Duration)> {
        self.riding()
            .filter(|(part, _)| part.target != PartTarget::Free)
    }

    /// The riding time so far. The countdown and the paused time do not count.
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    /// The ride's place in the planned workout: the time of the blocks and parts before the part being ridden plus the time into it. An open-ended part stays at its planned end after its estimate, so advancing it never moves the graph back. It is zero before the countdown ends and after a stop, where there is no place to show, and the plan's total once the ride is complete. It does not move while paused, and a skip moves it to the start of the next block. Unlike `elapsed`, it counts the blocks a skip jumps over.
    pub fn position(&self) -> Duration {
        match self.stage() {
            Some(Stage::Riding {
                block,
                part,
                into_part,
            }) => {
                let current = self.plan.part(block, part);
                let into_part = if current.open_ended {
                    into_part.min(current.duration)
                } else {
                    into_part
                };
                let blocks: Duration = self.plan.blocks[..block]
                    .iter()
                    .map(|earlier| earlier.duration)
                    .sum();
                let parts: Duration = self.plan.blocks[block].parts()[..part]
                    .iter()
                    .map(|earlier| earlier.duration)
                    .sum();
                blocks + parts + into_part
            }
            Some(Stage::Countdown { .. }) => Duration::ZERO,
            None if self.phase == Phase::Complete => self.plan.total(),
            None => Duration::ZERO,
        }
    }

    /// The ride-wide intensity, in whole percent of every target. It starts at 100 and moves in steps of 5 within 50 to 150.
    pub fn nudge_percent(&self) -> u32 {
        self.nudge
    }

    /// Every change of the intensity so far, in order, starting with the intensity the ride began at at position zero. A change made at the same position as the last one replaces it, so the positions are strictly increasing. An FTP test keeps its one starting entry.
    pub fn intensity_history(&self) -> &[IntensityChange] {
        &self.history
    }

    /// Whether the intensity can go up by a step. It is fixed once the ride is over, during a free ride, which has no target to scale, and throughout an FTP test.
    pub fn can_nudge_up(&self) -> bool {
        !self.locked && !self.is_over() && !self.in_free_ride() && self.nudge < NUDGE_MAX
    }

    /// Whether the intensity can go down by a step. It is fixed once the ride is over, during a free ride, which has no target to scale, and throughout an FTP test.
    pub fn can_nudge_down(&self) -> bool {
        !self.locked && !self.is_over() && !self.in_free_ride() && self.nudge > NUDGE_MIN
    }

    /// Whether the rider can skip to the next block now. That is only while a block is being ridden, paused or running, and never in an FTP test.
    pub fn can_skip(&self) -> bool {
        !self.locked && !self.is_over() && self.block_index().is_some()
    }

    fn is_over(&self) -> bool {
        matches!(self.phase, Phase::Complete | Phase::Stopped)
    }

    /// Raises the intensity by a step and sends the active target again at the new level. At the limit nothing changes and nothing is sent.
    pub fn nudge_up(&mut self) -> Vec<RideCommand> {
        if !self.can_nudge_up() {
            return Vec::new();
        }
        self.nudge += NUDGE_STEP;
        self.record_intensity();
        self.resend_target()
    }

    /// Lowers the intensity by a step and sends the active target again at the new level. At the limit nothing changes and nothing is sent.
    pub fn nudge_down(&mut self) -> Vec<RideCommand> {
        if !self.can_nudge_down() {
            return Vec::new();
        }
        self.nudge -= NUDGE_STEP;
        self.record_intensity();
        self.resend_target()
    }

    /// Records the intensity as it now is at the ride's position. A change at the same position as the last one replaces it, so the history keeps strictly increasing positions.
    fn record_intensity(&mut self) {
        let change = IntensityChange {
            position: self.position(),
            percent: self.nudge,
        };
        match self.history.last_mut() {
            Some(last) if last.position == change.position => *last = change,
            _ => self.history.push(change),
        }
    }

    /// The active part's target, as the trainer should now have it. Nothing is sent in the countdown, after the end, or while paused, because the next resume sends it.
    fn resend_target(&self) -> Vec<RideCommand> {
        match self.phase {
            Phase::Running(Stage::Riding {
                block,
                part,
                into_part,
            }) => vec![self.command(block, part, into_part)],
            _ => Vec::new(),
        }
    }

    /// Jumps to the start of the next block of the workout, past any intervals parts still to come. While running, the next block's first target is sent at once. While paused, nothing is sent and the next resume sends it. Skipping the last block ends the ride with the usual stop. It does nothing in the countdown or after the end.
    pub fn skip_block(&mut self) -> Vec<RideCommand> {
        if !self.can_skip() {
            return Vec::new();
        }
        let (running, block) = match self.phase {
            Phase::Running(Stage::Riding { block, .. }) => (true, block),
            Phase::Paused(Stage::Riding { block, .. }) => (false, block),
            _ => return Vec::new(),
        };
        let next = block + 1;
        if next == self.plan.blocks.len() {
            self.phase = Phase::Complete;
            return vec![RideCommand::Stop];
        }
        let stage = Stage::Riding {
            block: next,
            part: 0,
            into_part: Duration::ZERO,
        };
        let command = self.enter(next, 0, Duration::ZERO);
        if running {
            self.phase = Phase::Running(stage);
            vec![command]
        } else {
            self.phase = Phase::Paused(stage);
            Vec::new()
        }
    }

    /// Advances an open-ended custom step to the next planned step. A running ride starts the next target at once; a paused ride waits until resume. Advancing the final step completes the ride. Outside an open-ended step, or outside the ride, nothing happens.
    pub fn advance_step(&mut self) -> Vec<RideCommand> {
        if !self.can_skip() || !self.current_step().is_some_and(|step| step.open_ended) {
            return Vec::new();
        }
        let (running, block, part) = match self.phase {
            Phase::Running(Stage::Riding { block, part, .. }) => (true, block, part),
            Phase::Paused(Stage::Riding { block, part, .. }) => (false, block, part),
            _ => return Vec::new(),
        };
        let Some((next_block, next_part)) = self.plan.next_step(block, part) else {
            self.phase = Phase::Complete;
            return vec![RideCommand::Stop];
        };
        let stage = Stage::Riding {
            block: next_block,
            part: next_part,
            into_part: Duration::ZERO,
        };
        let command = self.enter(next_block, next_part, Duration::ZERO);
        if running {
            self.phase = Phase::Running(stage);
            vec![command]
        } else {
            self.phase = Phase::Paused(stage);
            Vec::new()
        }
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

    /// Enters the part at `block` and `part`, and returns the command that starts it. A free ride starts at grade 0, so every free ride begins there whatever the last one ended at.
    fn enter(&mut self, block: usize, part: usize, into_part: Duration) -> RideCommand {
        if self.plan.part(block, part).target == PartTarget::Free {
            self.grade = 0;
        }
        self.command(block, part, into_part)
    }

    /// The trainer command that sets a part at `into_part` into it: its target watts, or for a free ride the grade.
    fn command(&self, block: usize, part: usize, into_part: Duration) -> RideCommand {
        let part = self.plan.part(block, part);
        match part.target {
            PartTarget::Free => RideCommand::SetSimulationGrade(self.grade),
            _ => RideCommand::SetTargetWatts(self.resolve(part, into_part).watts),
        }
    }

    /// Whether the part being ridden, or paused in, is a free ride.
    fn in_free_ride(&self) -> bool {
        self.riding()
            .is_some_and(|(part, _)| part.target == PartTarget::Free)
    }

    /// Works out the target of a part at `into` it. Every target the ride sends or shows goes through here, so the ride-wide intensity belongs here and nowhere else. The percent is the plan's, and the watts include the intensity.
    fn resolve(&self, part: &PlannedPart, into: Duration) -> Resolved {
        let (numerator, denominator) = match part.target {
            PartTarget::Hold(percent) => (u128::from(percent), 1),
            PartTarget::Range { lower, upper } => (u128::from(lower) + u128::from(upper), 2),
            // A free ride has no target, so callers never ask for its watts; this arm only keeps the match whole.
            PartTarget::Free => (0, 1),
            PartTarget::Ramp { start, end } => {
                let span = part.duration.as_nanos().max(1);
                let into = into.as_nanos().min(span);
                let numerator = u128::from(start) * (span - into) + u128::from(end) * into;
                (numerator, span)
            }
        };
        let ftp = u128::from(self.ftp.watts());
        let nudge = u128::from(self.nudge);
        let watts = (ftp * numerator * nudge + 5_000 * denominator) / (10_000 * denominator);
        let percent = (2 * numerator + denominator) / (2 * denominator);
        Resolved {
            watts: u32::try_from(watts).unwrap_or(u32::MAX),
            percent: u32::try_from(percent).unwrap_or(u32::MAX),
        }
    }
}
