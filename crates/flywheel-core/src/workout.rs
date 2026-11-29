//! A named workout: its blocks, the editing rules that keep it within the limits, the JSON file format, and the order the library lists workouts in.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::block::{Block, PatternPart, PowerTarget, Purpose, StepTarget, WorkoutStep};
use crate::limits::{
    LimitError, PATTERN_PARTS_MAX, PATTERN_PARTS_MIN, TARGET_PERCENT_MAX, check_block_secs,
    check_end_percent, check_repetitions, check_rest_percent, check_rest_secs, check_start_percent,
    check_steps, check_target_percent, check_work_percent, check_work_secs, check_workout_secs,
    checked_name,
};

/// The file format version this release writes, and the newest it reads.
const FORMAT_VERSION: u32 = 2;
/// The oldest workout file version this release can read.
const OLDEST_FORMAT_VERSION: u32 = 1;

/// How many percentage points of FTP a steady warm-up rises when it is made to rise, before the end is capped at the top of the range.
const WARM_UP_RISE_POINTS: u32 = 30;

/// The number of steps a continuous ramp becomes when `make_stepped` makes it a stepped ramp.
const STEPS_FROM_RAMP: u32 = 4;

/// A workout: a name, a description and an ordered list of blocks. Its id is also the stem of its file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workout {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub blocks: Vec<Block>,
}

/// Why a workout file cannot be used. The variant names the cause, for the line that tells the rider about the skipped file.
#[derive(Debug, Error)]
pub enum WorkoutError {
    #[error("the workout file cannot be read: {0}")]
    Unreadable(#[source] std::io::Error),
    #[error("the workout file is not a valid workout: {0}")]
    Malformed(#[source] serde_json::Error),
    #[error("the workout file has format version {found}, which this release does not read")]
    UnsupportedVersion { found: u32 },
    #[error(
        "the workout file has format version {found}, but this release reads up to version {supported}"
    )]
    NewerVersion { found: u32, supported: u32 },
    #[error("the workout file holds a value outside its limits: {0}")]
    Invalid(LimitError),
    #[error("the file is named {file_name}, but the workout inside has the id {id}")]
    IdMismatch { file_name: String, id: Uuid },
}

/// The JSON shape of a workout file. The version is checked before this is read, so the fields can change in a later version.
#[derive(Serialize, Deserialize)]
struct FileFormat {
    version: u32,
    id: Uuid,
    name: String,
    #[serde(default)]
    description: String,
    blocks: Vec<Block>,
}

/// The five fields of an intervals block, copied out so that some of them can change and the block be built again.
#[derive(Clone, Copy)]
struct IntervalsParts {
    repetitions: u32,
    work_percent: u32,
    work_secs: u32,
    rest_percent: u32,
    rest_secs: u32,
}

/// The four fields of a stepped ramp, copied out so that some of them can change and the block be built again.
#[derive(Clone, Copy)]
struct SteppedParts {
    start_percent: u32,
    end_percent: u32,
    steps: u32,
    step_secs: u32,
}

impl Workout {
    /// A new, empty workout with a random id.
    pub fn new(name: &str) -> Result<Self, LimitError> {
        Self::with_id(Uuid::new_v4(), name)
    }

    /// An empty workout with the given id. The name is trimmed and must be 1 to 100 characters.
    pub fn with_id(id: Uuid, name: &str) -> Result<Self, LimitError> {
        Ok(Self {
            id,
            name: checked_name(name)?,
            description: String::new(),
            blocks: Vec::new(),
        })
    }

    /// The total duration of all blocks, in seconds.
    pub fn total_secs(&self) -> u64 {
        self.blocks
            .iter()
            .map(|block| u64::from(block.duration_secs()))
            .sum()
    }

    /// Renames the workout. A name that is empty or too long is refused and the old name is kept.
    pub fn set_name(&mut self, name: &str) -> Result<(), LimitError> {
        self.name = checked_name(name)?;
        Ok(())
    }

    /// Replaces the description. Any text is allowed.
    pub fn set_description(&mut self, description: &str) {
        self.description = description.to_owned();
    }

    /// Adds a block at the end. A block that breaks a limit, or that takes the workout past six hours, is refused and the workout is unchanged.
    pub fn add_block(&mut self, block: Block) -> Result<(), LimitError> {
        block.check()?;
        check_workout_secs(self.total_secs() + u64::from(block.duration_secs()))?;
        self.blocks.push(block);
        Ok(())
    }

    /// Converts valid legacy blocks into editable custom steps when a workout enters the composer.
    /// Blocks with a duration below the new five-second minimum stay in their original form.
    pub fn convert_legacy_steps(&mut self) -> bool {
        let mut changed = false;
        let old_blocks = std::mem::take(&mut self.blocks);
        self.blocks = old_blocks
            .into_iter()
            .map(|block| match block {
                Block::Steady {
                    target_percent,
                    duration_secs,
                    purpose,
                } => {
                    let old = Block::Steady {
                        target_percent,
                        duration_secs,
                        purpose,
                    };
                    if duration_secs < crate::limits::CUSTOM_STEP_SECS_MIN {
                        return old;
                    }
                    let name = purpose
                        .map_or_else(|| "Step".to_owned(), |purpose| purpose.label().to_owned());
                    let target = StepTarget::Power {
                        target: PowerTarget::Percent {
                            percent: target_percent,
                        },
                    };
                    convert_one_step(&name, target, duration_secs)
                        .and_then(|step| Block::step(step).ok())
                        .map_or(old.clone(), |new| {
                            changed = true;
                            new
                        })
                }
                Block::Ramp {
                    start_percent,
                    end_percent,
                    duration_secs,
                    purpose,
                } => {
                    let old = Block::Ramp {
                        start_percent,
                        end_percent,
                        duration_secs,
                        purpose,
                    };
                    if duration_secs < crate::limits::CUSTOM_STEP_SECS_MIN {
                        return old;
                    }
                    let name = purpose
                        .map_or_else(|| "Ramp".to_owned(), |purpose| purpose.label().to_owned());
                    convert_one_step(
                        &name,
                        StepTarget::Ramp {
                            start_percent,
                            end_percent,
                        },
                        duration_secs,
                    )
                    .and_then(|step| Block::step(step).ok())
                    .map_or(old.clone(), |new| {
                        changed = true;
                        new
                    })
                }
                Block::SteppedRamp {
                    start_percent,
                    end_percent,
                    steps,
                    step_secs,
                } => {
                    let old = Block::SteppedRamp {
                        start_percent,
                        end_percent,
                        steps,
                        step_secs,
                    };
                    let duration_secs = old.duration_secs();
                    if duration_secs < crate::limits::CUSTOM_STEP_SECS_MIN {
                        return old;
                    }
                    convert_one_step(
                        "Ramp",
                        StepTarget::SteppedRamp {
                            start_percent,
                            end_percent,
                            steps,
                        },
                        duration_secs,
                    )
                    .and_then(|step| Block::step(step).ok())
                    .map_or(old.clone(), |new| {
                        changed = true;
                        new
                    })
                }
                Block::Intervals {
                    repetitions,
                    work_percent,
                    work_secs,
                    rest_percent,
                    rest_secs,
                } => {
                    let old = Block::Intervals {
                        repetitions,
                        work_percent,
                        work_secs,
                        rest_percent,
                        rest_secs,
                    };
                    let mut steps = Vec::new();
                    let work = convert_one_step(
                        "Work",
                        StepTarget::Power {
                            target: PowerTarget::Percent {
                                percent: work_percent,
                            },
                        },
                        work_secs,
                    );
                    let Some(work) = work else {
                        return old;
                    };
                    steps.push(work);
                    if rest_secs > 0 {
                        let Some(rest) = convert_one_step(
                            "Recovery",
                            StepTarget::Power {
                                target: PowerTarget::Percent {
                                    percent: rest_percent,
                                },
                            },
                            rest_secs,
                        ) else {
                            return old;
                        };
                        steps.push(rest);
                    }
                    Block::repeat(repetitions, &steps).map_or(old, |new| {
                        changed = true;
                        new
                    })
                }
                Block::Pattern { repetitions, parts } => {
                    let old = Block::Pattern { repetitions, parts };
                    let Block::Pattern { parts, .. } = &old else {
                        unreachable!()
                    };
                    let steps: Option<Vec<_>> = parts
                        .as_slice()
                        .iter()
                        .enumerate()
                        .map(|(index, part)| {
                            convert_one_step(
                                &format!("Step {}", index + 1),
                                StepTarget::Power {
                                    target: PowerTarget::Percent {
                                        percent: part.target_percent,
                                    },
                                },
                                part.duration_secs,
                            )
                        })
                        .collect();
                    let Some(steps) = steps else {
                        return old;
                    };
                    Block::repeat(repetitions, &steps).map_or(old, |new| {
                        changed = true;
                        new
                    })
                }
                Block::FreeRide { duration_secs } => {
                    let old = Block::FreeRide { duration_secs };
                    if duration_secs < crate::limits::CUSTOM_STEP_SECS_MIN {
                        return old;
                    }
                    convert_one_step("Free ride", StepTarget::FreeRide, duration_secs)
                        .and_then(|step| Block::step(step).ok())
                        .map_or(old.clone(), |new| {
                            changed = true;
                            new
                        })
                }
                step_or_repeat @ (Block::Step { .. } | Block::Repeat { .. }) => step_or_repeat,
            })
            .collect();
        changed
    }

    /// Inserts a copy of the block at `index` right after it. Nothing happens when there is no block at `index`. A copy that takes the workout past six hours is refused and the workout is unchanged.
    pub fn duplicate_block(&mut self, index: usize) -> Result<(), LimitError> {
        let Some(block) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        check_workout_secs(self.total_secs() + u64::from(block.duration_secs()))?;
        self.blocks.insert(index + 1, block);
        Ok(())
    }

    /// Swaps the block at `index` with the one before it. Nothing happens for the first block.
    pub fn move_block_up(&mut self, index: usize) {
        if index > 0 && index < self.blocks.len() {
            self.blocks.swap(index - 1, index);
        }
    }

    /// Swaps the block at `index` with the one after it. Nothing happens for the last block.
    pub fn move_block_down(&mut self, index: usize) {
        if index + 1 < self.blocks.len() {
            self.blocks.swap(index, index + 1);
        }
    }

    /// Removes the block at `index`. Nothing happens when there is no block there.
    pub fn delete_block(&mut self, index: usize) {
        if index < self.blocks.len() {
            self.blocks.remove(index);
        }
    }

    /// Makes the steady warm-up at `index` rise: it becomes a warm-up ramp that starts at its target and ends 30 percentage points higher. Its duration and purpose stay, and the total length of the workout is unchanged. A block that is not a steady warm-up is left alone, and so is a missing one.
    pub fn make_rising(&mut self, index: usize) -> Result<(), LimitError> {
        let Some(Block::Steady {
            target_percent,
            duration_secs,
            purpose: Some(Purpose::WarmUp),
        }) = self.blocks.get(index).cloned()
        else {
            return Ok(());
        };
        let end_percent = (target_percent + WARM_UP_RISE_POINTS).min(TARGET_PERCENT_MAX);
        let block =
            Block::labelled_ramp(Purpose::WarmUp, target_percent, end_percent, duration_secs)?;
        if let Some(slot) = self.blocks.get_mut(index) {
            *slot = block;
        }
        Ok(())
    }

    /// Makes the warm-up ramp at `index` steady: it becomes a steady warm-up at its start target, with the same duration and purpose. The total length of the workout is unchanged. A block that is not a warm-up ramp is left alone, and so is a missing one.
    pub fn make_steady(&mut self, index: usize) -> Result<(), LimitError> {
        let Some(Block::Ramp {
            start_percent,
            duration_secs,
            purpose: Some(Purpose::WarmUp),
            ..
        }) = self.blocks.get(index).cloned()
        else {
            return Ok(());
        };
        let block = Block::labelled_steady(Purpose::WarmUp, start_percent, duration_secs)?;
        if let Some(slot) = self.blocks.get_mut(index) {
            *slot = block;
        }
        Ok(())
    }

    /// Sets the target of the steady block at `index`, keeping its duration. A target outside 1 to 300 percent is refused. A ramp or free-ride block at `index` is left alone.
    pub fn set_steady_target(
        &mut self,
        index: usize,
        target_percent: u32,
    ) -> Result<(), LimitError> {
        check_target_percent(target_percent)?;
        if let Some(Block::Steady {
            target_percent: target,
            ..
        }) = self.blocks.get_mut(index)
        {
            *target = target_percent;
        }
        Ok(())
    }

    /// Sets the start target of the ramp or stepped ramp block at `index`, keeping its other fields. A start outside 1 to 300 percent is refused. A steady block at `index` is left alone.
    pub fn set_start(&mut self, index: usize, start_percent: u32) -> Result<(), LimitError> {
        check_start_percent(start_percent)?;
        if let Some(
            Block::Ramp {
                start_percent: start,
                ..
            }
            | Block::SteppedRamp {
                start_percent: start,
                ..
            },
        ) = self.blocks.get_mut(index)
        {
            *start = start_percent;
        }
        Ok(())
    }

    /// Sets the end target of the ramp or stepped ramp block at `index`, keeping its other fields. An end outside 1 to 300 percent is refused. A steady block at `index` is left alone.
    pub fn set_end(&mut self, index: usize, end_percent: u32) -> Result<(), LimitError> {
        check_end_percent(end_percent)?;
        if let Some(
            Block::Ramp {
                end_percent: end, ..
            }
            | Block::SteppedRamp {
                end_percent: end, ..
            },
        ) = self.blocks.get_mut(index)
        {
            *end = end_percent;
        }
        Ok(())
    }

    /// Sets the number of steps of the stepped ramp at `index`, keeping its other fields. A count outside 2 to 99 is refused whatever the block at `index` is. A block that would make the stepped ramp longer than six hours, or the workout pass six hours, is refused and the workout is unchanged. A block of another kind is left alone.
    pub fn set_steps(&mut self, index: usize, steps: u32) -> Result<(), LimitError> {
        check_steps(steps)?;
        self.replace_stepped(index, |parts| SteppedParts { steps, ..parts })
    }

    /// Sets the duration of each step of the stepped ramp at `index` in seconds, keeping its other fields. A duration outside one second to six hours is refused whatever the block at `index` is. A block that would make the stepped ramp longer than six hours, or the workout pass six hours, is refused and the workout is unchanged. A block of another kind is left alone.
    pub fn set_step_duration(&mut self, index: usize, step_secs: u32) -> Result<(), LimitError> {
        check_block_secs(step_secs)?;
        self.replace_stepped(index, |parts| SteppedParts { step_secs, ..parts })
    }

    /// Turns the ramp at `index` into a stepped ramp from the same start to the same end, in four equal steps that last a quarter of the ramp each, and at least a second. A ramp whose length is not a multiple of four seconds loses the seconds left over, up to three, so the stepped ramp is never longer than the ramp was, unless the ramp lasted under four seconds. A ramp with a purpose, a block of another kind and a missing index are left alone. A stepped ramp that takes the workout past six hours is refused and the workout is unchanged.
    pub fn make_stepped(&mut self, index: usize) -> Result<(), LimitError> {
        let Some(old) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        let Block::Ramp {
            start_percent,
            end_percent,
            duration_secs,
            purpose: None,
        } = &old
        else {
            return Ok(());
        };
        let step_secs = (*duration_secs / STEPS_FROM_RAMP).max(1);
        let block = Block::stepped_ramp(*start_percent, *end_percent, STEPS_FROM_RAMP, step_secs)?;
        self.replace_block(index, old, block)
    }

    /// Turns the stepped ramp at `index` into a ramp with no purpose from the same start to the same end, lasting as long as its steps together. A block of another kind and a missing index are left alone. A ramp that takes the workout past six hours is refused and the workout is unchanged.
    pub fn make_continuous(&mut self, index: usize) -> Result<(), LimitError> {
        let Some(old) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        let Block::SteppedRamp {
            start_percent,
            end_percent,
            ..
        } = &old
        else {
            return Ok(());
        };
        let block = Block::ramp(*start_percent, *end_percent, old.duration_secs())?;
        self.replace_block(index, old, block)
    }

    /// Sets the repetitions of the intervals, pattern or repeat block at `index`, keeping its other fields. A count outside 1 to 99 is refused whatever the block at `index` is. A block that would make the workout pass six hours is refused and the workout is unchanged. A block of another kind is left alone.
    pub fn set_repetitions(&mut self, index: usize, repetitions: u32) -> Result<(), LimitError> {
        check_repetitions(repetitions)?;
        if let Some(Block::Repeat { .. }) = self.blocks.get(index) {
            return self.set_custom_repetitions(index, repetitions);
        }
        if let Some(Block::Pattern { .. }) = self.blocks.get(index) {
            return self.replace_pattern(index, |_, parts| Ok((repetitions, parts)));
        }
        self.replace_intervals(index, |parts| IntervalsParts {
            repetitions,
            ..parts
        })
    }

    /// Sets the work target of the intervals block at `index`, keeping its other fields. A target outside 1 to 300 percent is refused whatever the block at `index` is. A block of another kind is left alone.
    pub fn set_work_target(&mut self, index: usize, work_percent: u32) -> Result<(), LimitError> {
        check_work_percent(work_percent)?;
        self.replace_intervals(index, |parts| IntervalsParts {
            work_percent,
            ..parts
        })
    }

    /// Sets the work duration of the intervals block at `index` in seconds, keeping its other fields. A duration outside one second to six hours is refused whatever the block at `index` is. A block that would make the workout pass six hours is refused and the workout is unchanged.
    pub fn set_work_duration(&mut self, index: usize, work_secs: u32) -> Result<(), LimitError> {
        check_work_secs(work_secs)?;
        self.replace_intervals(index, |parts| IntervalsParts { work_secs, ..parts })
    }

    /// Sets the rest target of the intervals block at `index`, keeping its other fields. A target outside 1 to 300 percent is refused whatever the block at `index` is. A block of another kind is left alone.
    pub fn set_rest_target(&mut self, index: usize, rest_percent: u32) -> Result<(), LimitError> {
        check_rest_percent(rest_percent)?;
        self.replace_intervals(index, |parts| IntervalsParts {
            rest_percent,
            ..parts
        })
    }

    /// Sets the rest duration of the intervals block at `index` in seconds, keeping its other fields. Zero is allowed. A duration over six hours is refused whatever the block at `index` is. A block that would make the workout pass six hours is refused and the workout is unchanged.
    pub fn set_rest_duration(&mut self, index: usize, rest_secs: u32) -> Result<(), LimitError> {
        check_rest_secs(rest_secs)?;
        self.replace_intervals(index, |parts| IntervalsParts { rest_secs, ..parts })
    }

    /// Updates one custom step, validates the block and workout total, and leaves the workout
    /// unchanged if the edit breaks a limit. A `Step` uses part index 0; `Repeat` uses its part
    /// index. Other block kinds and missing steps are left alone.
    pub fn update_custom_step(
        &mut self,
        index: usize,
        part: usize,
        change: impl FnOnce(&mut WorkoutStep),
    ) -> Result<(), LimitError> {
        let Some(old) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        let mut edited = old.clone();
        let step = match &mut edited {
            Block::Step { step } if part == 0 => Some(step),
            Block::Repeat { steps, .. } => steps.get_mut(part),
            _ => None,
        };
        let Some(step) = step else {
            return Ok(());
        };
        change(step);
        edited.check()?;
        self.replace_block(index, old, edited)
    }

    /// Changes the repetition count of a custom repeat block, validating its resulting duration.
    pub fn set_custom_repetitions(
        &mut self,
        index: usize,
        repetitions: u32,
    ) -> Result<(), LimitError> {
        let Some(old) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        let Block::Repeat { steps, .. } = &old else {
            return Ok(());
        };
        let block = Block::repeat(repetitions, steps)?;
        self.replace_block(index, old, block)
    }

    /// Adds a custom repeat step by copying the last step. A repeat already at the part limit is refused.
    pub fn add_custom_repeat_step(&mut self, index: usize) -> Result<(), LimitError> {
        let Some(old) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        let Block::Repeat { repetitions, steps } = &old else {
            return Ok(());
        };
        if steps.len() >= PATTERN_PARTS_MAX {
            return Err(LimitError::TooManyParts);
        }
        let mut steps = steps.clone();
        if let Some(last) = steps.last().cloned() {
            steps.push(last);
        }
        let block = Block::repeat(*repetitions, &steps)?;
        self.replace_block(index, old, block)
    }

    /// Removes a custom repeat step. A repeat must keep at least two steps.
    pub fn remove_custom_repeat_step(
        &mut self,
        index: usize,
        part: usize,
    ) -> Result<(), LimitError> {
        let Some(old) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        let Block::Repeat { repetitions, steps } = &old else {
            return Ok(());
        };
        if part >= steps.len() {
            return Ok(());
        }
        if steps.len() <= PATTERN_PARTS_MIN {
            return Err(LimitError::TooFewParts);
        }
        let mut steps = steps.clone();
        steps.remove(part);
        let block = Block::repeat(*repetitions, &steps)?;
        self.replace_block(index, old, block)
    }

    /// Sets the target of one part of the pattern block at `index`, counted from 0, keeping its other fields. A target outside 1 to 300 percent is refused whatever the block at `index` is. A part that is not in the block, or a block of another kind, leaves the workout alone.
    pub fn set_part_target(
        &mut self,
        index: usize,
        part: usize,
        target_percent: u32,
    ) -> Result<(), LimitError> {
        check_target_percent(target_percent)?;
        self.replace_pattern(index, |repetitions, mut parts| {
            if let Some(slot) = parts.get_mut(part) {
                slot.target_percent = target_percent;
            }
            Ok((repetitions, parts))
        })
    }

    /// Sets the duration of one part of the pattern block at `index` in seconds, counted from 0, keeping its other fields. A duration outside one second to six hours is refused whatever the block at `index` is. A block that would make the workout pass six hours is refused and the workout is unchanged. A part that is not in the block, or a block of another kind, leaves the workout alone.
    pub fn set_part_duration(
        &mut self,
        index: usize,
        part: usize,
        duration_secs: u32,
    ) -> Result<(), LimitError> {
        check_block_secs(duration_secs)?;
        self.replace_pattern(index, |repetitions, mut parts| {
            if let Some(slot) = parts.get_mut(part) {
                slot.duration_secs = duration_secs;
            }
            Ok((repetitions, parts))
        })
    }

    /// Adds a part to the pattern block at `index`, as a copy of its last part at the end. A pattern that already has the most parts is refused with `TooManyParts`, and a block that would make the workout pass six hours is refused. A block of another kind is left alone.
    pub fn add_part(&mut self, index: usize) -> Result<(), LimitError> {
        self.replace_pattern(index, |repetitions, mut parts| {
            if let Some(&last) = parts.last() {
                parts.push(last);
            }
            Ok((repetitions, parts))
        })
    }

    /// Removes one part of the pattern block at `index`, counted from 0, and the parts after it move up. A pattern that has only the fewest parts is refused with `TooFewParts`. A part that is not in the block, or a block of another kind, leaves the workout alone.
    pub fn remove_part(&mut self, index: usize, part: usize) -> Result<(), LimitError> {
        self.replace_pattern(index, |repetitions, mut parts| {
            if part < parts.len() {
                if parts.len() <= PATTERN_PARTS_MIN {
                    return Err(LimitError::TooFewParts);
                }
                parts.remove(part);
            }
            Ok((repetitions, parts))
        })
    }

    /// Sets the duration of the steady, ramp or free-ride block at `index` in seconds, keeping its targets. A duration that breaks a block limit, or that takes the workout past six hours, is refused and the workout is unchanged. An intervals, stepped ramp or pattern block lasts as long as its parts, so it is left alone and the call returns Ok without a change.
    pub fn set_duration(&mut self, index: usize, duration_secs: u32) -> Result<(), LimitError> {
        check_block_secs(duration_secs)?;
        let Some(old) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        let resized = match &old {
            Block::Steady {
                target_percent,
                purpose,
                ..
            } => Block::Steady {
                target_percent: *target_percent,
                duration_secs,
                purpose: *purpose,
            },
            Block::Ramp {
                start_percent,
                end_percent,
                purpose,
                ..
            } => Block::Ramp {
                start_percent: *start_percent,
                end_percent: *end_percent,
                duration_secs,
                purpose: *purpose,
            },
            Block::FreeRide { .. } => Block::FreeRide { duration_secs },
            Block::Step { step } => {
                let mut step = step.clone();
                step.duration_secs = duration_secs;
                let block = Block::Step { step };
                block.check()?;
                block
            }
            // An intervals, stepped ramp or pattern block lasts as long as its parts, so its length is set through them.
            Block::Intervals { .. }
            | Block::SteppedRamp { .. }
            | Block::Pattern { .. }
            | Block::Repeat { .. } => {
                return Ok(());
            }
        };
        let total = self.total_secs() - u64::from(old.duration_secs()) + u64::from(duration_secs);
        check_workout_secs(total)?;
        if let Some(slot) = self.blocks.get_mut(index) {
            *slot = resized;
        }
        Ok(())
    }

    /// Rebuilds the intervals block at `index` with some of its fields changed by `change`. The new block is checked as a whole, and the workout total with it, before anything is written. A missing block, or one of another kind, is left alone.
    fn replace_intervals(
        &mut self,
        index: usize,
        change: impl FnOnce(IntervalsParts) -> IntervalsParts,
    ) -> Result<(), LimitError> {
        let Some(old) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        let Block::Intervals {
            repetitions,
            work_percent,
            work_secs,
            rest_percent,
            rest_secs,
        } = &old
        else {
            return Ok(());
        };
        let parts = change(IntervalsParts {
            repetitions: *repetitions,
            work_percent: *work_percent,
            work_secs: *work_secs,
            rest_percent: *rest_percent,
            rest_secs: *rest_secs,
        });
        let block = Block::intervals(
            parts.repetitions,
            parts.work_percent,
            parts.work_secs,
            parts.rest_percent,
            parts.rest_secs,
        )?;
        let total =
            self.total_secs() - u64::from(old.duration_secs()) + u64::from(block.duration_secs());
        check_workout_secs(total)?;
        if let Some(slot) = self.blocks.get_mut(index) {
            *slot = block;
        }
        Ok(())
    }

    /// Rebuilds the pattern block at `index` from its repetitions and its parts, which `change` may change or refuse. The new block is checked as a whole, and the workout total with it, before anything is written. A missing block, or one of another kind, is left alone.
    fn replace_pattern(
        &mut self,
        index: usize,
        change: impl FnOnce(u32, Vec<PatternPart>) -> Result<(u32, Vec<PatternPart>), LimitError>,
    ) -> Result<(), LimitError> {
        let Some(old) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        let Block::Pattern { repetitions, parts } = &old else {
            return Ok(());
        };
        let (repetitions, parts) = change(*repetitions, parts.as_slice().to_vec())?;
        let block = Block::pattern(repetitions, &parts)?;
        self.replace_block(index, old, block)
    }

    /// Rebuilds the stepped ramp at `index` with some of its fields changed by `change`. The new block is checked as a whole, and the workout total with it, before anything is written. A missing block, or one of another kind, is left alone.
    fn replace_stepped(
        &mut self,
        index: usize,
        change: impl FnOnce(SteppedParts) -> SteppedParts,
    ) -> Result<(), LimitError> {
        let Some(old) = self.blocks.get(index).cloned() else {
            return Ok(());
        };
        let Block::SteppedRamp {
            start_percent,
            end_percent,
            steps,
            step_secs,
        } = &old
        else {
            return Ok(());
        };
        let parts = change(SteppedParts {
            start_percent: *start_percent,
            end_percent: *end_percent,
            steps: *steps,
            step_secs: *step_secs,
        });
        let block = Block::stepped_ramp(
            parts.start_percent,
            parts.end_percent,
            parts.steps,
            parts.step_secs,
        )?;
        self.replace_block(index, old, block)
    }

    /// Puts `block` in place of `old`, the block at `index`, after checking the workout total with it. A refused total changes nothing.
    fn replace_block(&mut self, index: usize, old: Block, block: Block) -> Result<(), LimitError> {
        let total =
            self.total_secs() - u64::from(old.duration_secs()) + u64::from(block.duration_secs());
        check_workout_secs(total)?;
        if let Some(slot) = self.blocks.get_mut(index) {
            *slot = block;
        }
        Ok(())
    }

    /// Checks the whole workout against the limits: the name, every block, and the total length.
    pub fn validate(&self) -> Result<(), LimitError> {
        checked_name(&self.name)?;
        for block in &self.blocks {
            block.check()?;
        }
        check_workout_secs(self.total_secs())
    }

    /// The workout as pretty-printed JSON, with a final newline.
    pub fn to_json(&self) -> String {
        let file = FileFormat {
            version: FORMAT_VERSION,
            id: self.id,
            name: self.name.clone(),
            description: self.description.clone(),
            blocks: self.blocks.clone(),
        };
        let mut json = serde_json::to_string_pretty(&file).expect("workouts serialize to JSON");
        json.push('\n');
        json
    }

    /// Reads a workout from JSON. The version is checked first, so a newer file is reported as newer even if its blocks have changed shape. Then the file is checked against the same limits as an edited workout.
    pub fn from_json(text: &str) -> Result<Self, WorkoutError> {
        #[derive(Deserialize)]
        struct VersionOnly {
            version: u32,
        }

        let found = serde_json::from_str::<VersionOnly>(text)
            .map_err(WorkoutError::Malformed)?
            .version;
        if found > FORMAT_VERSION {
            return Err(WorkoutError::NewerVersion {
                found,
                supported: FORMAT_VERSION,
            });
        }
        if found < OLDEST_FORMAT_VERSION {
            return Err(WorkoutError::UnsupportedVersion { found });
        }
        let file: FileFormat = serde_json::from_str(text).map_err(WorkoutError::Malformed)?;
        let workout = Self {
            id: file.id,
            name: file.name,
            description: file.description,
            blocks: file.blocks,
        };
        workout.validate().map_err(WorkoutError::Invalid)?;
        Ok(workout)
    }
}

fn convert_one_step(name: &str, target: StepTarget, duration_secs: u32) -> Option<WorkoutStep> {
    WorkoutStep::new(name, target, duration_secs).ok()
}

/// Sorts workouts by name, ignoring case, and then by id so that two workouts with the same name always come in the same order.
pub fn sort_workouts(workouts: &mut [Workout]) {
    workouts.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
}
