//! One block of a workout, and the watts its target resolves to for an FTP.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Ftp;
use crate::limits::{
    BLOCK_SECS_MAX, LimitError, PATTERN_PARTS_MAX, check_block_secs, check_end_percent,
    check_parts_count, check_repetitions, check_rest_percent, check_rest_secs, check_start_percent,
    check_steps, check_target_percent, check_work_percent, check_work_secs,
};

/// What a steady or ramp block is for: an optional label that names the part of the workout it belongs to. It changes nothing about how the block is ridden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// The portion intended to prepare the rider for the workout.
    WarmUp,
    /// The portion intended for the work of the workout.
    Active,
    /// A low-power portion intended for recovery between efforts.
    Recovery,
    /// The low-power portion at the end of a workout.
    CoolDown,
}

impl Purpose {
    /// The label the rider reads for this purpose, such as "Cool-down".
    pub fn label(self) -> &'static str {
        match self {
            Self::WarmUp => "Warm-up",
            Self::Active => "Active",
            Self::Recovery => "Recovery",
            Self::CoolDown => "Cool-down",
        }
    }
}

/// One part of a pattern block: hold `target_percent` of FTP for `duration_secs` seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatternPart {
    pub target_percent: u32,
    pub duration_secs: u32,
}

/// The parts of a pattern block, two to eight of them in order. The parts are stored inline, so a `Block` stays `Copy`. The slots past the used parts always hold the same filler, so two patterns with the same parts are equal. It serializes as a plain array of the parts.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(try_from = "Vec<PatternPart>", into = "Vec<PatternPart>")]
pub struct PatternParts {
    parts: [PatternPart; PATTERN_PARTS_MAX],
    len: u8,
}

/// The filler in the slots past the used parts of a pattern.
const UNUSED_PART: PatternPart = PatternPart {
    target_percent: 0,
    duration_secs: 0,
};

impl PatternParts {
    /// The parts of a pattern block, in order, checked against the part count limits: two to eight parts.
    pub fn new(parts: &[PatternPart]) -> Result<Self, LimitError> {
        check_parts_count(parts.len())?;
        let mut slots = [UNUSED_PART; PATTERN_PARTS_MAX];
        slots[..parts.len()].copy_from_slice(parts);
        Ok(Self {
            parts: slots,
            len: parts.len() as u8,
        })
    }

    /// The parts, in order.
    pub fn as_slice(&self) -> &[PatternPart] {
        &self.parts[..self.len()]
    }

    /// How many parts there are, from 2 to 8. A pattern is never empty, so there is no `is_empty`.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        usize::from(self.len)
    }
}

impl PartialEq for PatternParts {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for PatternParts {}

impl fmt::Debug for PatternParts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PatternParts")
            .field(&self.as_slice())
            .finish()
    }
}

impl TryFrom<Vec<PatternPart>> for PatternParts {
    type Error = LimitError;

    fn try_from(parts: Vec<PatternPart>) -> Result<Self, Self::Error> {
        Self::new(&parts)
    }
}

impl From<PatternParts> for Vec<PatternPart> {
    fn from(parts: PatternParts) -> Self {
        parts.as_slice().to_vec()
    }
}

/// One block of a workout. A steady block holds one target for a fixed duration. A ramp block moves linearly from its start target to its end target over a fixed duration. A stepped ramp block holds a series of equal steady levels that go in even stages from its start target to its end target, each for the same step duration, so its length is its steps times its step duration. An intervals block repeats a work part and a rest part, and its length is the sum of its parts. A pattern block repeats a series of two or more parts, each with its own target and duration, and its length is its repetitions times the sum of its parts. A free-ride block lasts a fixed duration with no target, and the rider chooses the effort. A steady or ramp block may also carry an optional purpose, a label that says what the block is for. The `kind` tag in the JSON file names the kind of block, so a later release can add kinds that this one reads as unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    /// Hold `target_percent` of FTP for `duration_secs` seconds.
    Steady {
        target_percent: u32,
        duration_secs: u32,
        /// What the block is for. A file written before purposes existed has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        purpose: Option<Purpose>,
    },
    /// Move from `start_percent` to `end_percent` of FTP over `duration_secs` seconds. The ends may be higher, lower or equal.
    Ramp {
        start_percent: u32,
        end_percent: u32,
        duration_secs: u32,
        /// What the block is for. A file written before purposes existed has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        purpose: Option<Purpose>,
    },
    /// Repeat `repetitions` times a work part of `work_secs` seconds at `work_percent` of FTP and a rest part of `rest_secs` seconds (zero allowed) at `rest_percent`. The rest follows every repetition, the last one too, so the block lasts `repetitions` times `work_secs` plus `rest_secs`.
    Intervals {
        repetitions: u32,
        work_percent: u32,
        work_secs: u32,
        rest_percent: u32,
        rest_secs: u32,
    },
    /// Move from `start_percent` to `end_percent` of FTP in `steps` equal steps of `step_secs` seconds each. Step `i` (counted from 0) holds the level `stepped_level` gives it, so the first step is at the start and the last at the end. The direction is not stored: the start below the end is a stepped ramp up, above it a stepped ramp down.
    SteppedRamp {
        start_percent: u32,
        end_percent: u32,
        steps: u32,
        step_secs: u32,
    },
    /// Repeat `repetitions` times the series of `parts`, each part holding its own target for its own duration. The parts go in order within every repetition, so the block lasts `repetitions` times the sum of its parts.
    Pattern {
        repetitions: u32,
        parts: PatternParts,
    },
    /// Last `duration_secs` seconds with no target power: the trainer leaves ERG mode and the rider chooses the effort.
    FreeRide { duration_secs: u32 },
}

impl Block {
    /// A free-ride block, checked against the duration limits.
    pub fn free_ride(duration_secs: u32) -> Result<Self, LimitError> {
        check_block_secs(duration_secs)?;
        Ok(Self::FreeRide { duration_secs })
    }

    /// A steady block, checked against the target and duration limits.
    pub fn steady(target_percent: u32, duration_secs: u32) -> Result<Self, LimitError> {
        steady_with(None, target_percent, duration_secs)
    }

    /// A steady block with a purpose, checked against the same limits as `steady`.
    pub fn labelled_steady(
        purpose: Purpose,
        target_percent: u32,
        duration_secs: u32,
    ) -> Result<Self, LimitError> {
        steady_with(Some(purpose), target_percent, duration_secs)
    }

    /// A ramp block, checked against the limits of each end and of the duration.
    pub fn ramp(
        start_percent: u32,
        end_percent: u32,
        duration_secs: u32,
    ) -> Result<Self, LimitError> {
        ramp_with(None, start_percent, end_percent, duration_secs)
    }

    /// A ramp block with a purpose, checked against the same limits as `ramp`.
    pub fn labelled_ramp(
        purpose: Purpose,
        start_percent: u32,
        end_percent: u32,
        duration_secs: u32,
    ) -> Result<Self, LimitError> {
        ramp_with(Some(purpose), start_percent, end_percent, duration_secs)
    }

    /// An intervals block, checked against the limits of its repetitions, of each part's target and duration, and of the length of the whole block.
    pub fn intervals(
        repetitions: u32,
        work_percent: u32,
        work_secs: u32,
        rest_percent: u32,
        rest_secs: u32,
    ) -> Result<Self, LimitError> {
        check_intervals(
            repetitions,
            work_percent,
            work_secs,
            rest_percent,
            rest_secs,
        )?;
        Ok(Self::Intervals {
            repetitions,
            work_percent,
            work_secs,
            rest_percent,
            rest_secs,
        })
    }

    /// A pattern block, checked against the limits of its repetitions, of each part's target and duration, of the number of parts, and of the length of the whole block.
    pub fn pattern(repetitions: u32, parts: &[PatternPart]) -> Result<Self, LimitError> {
        let parts = PatternParts::new(parts)?;
        check_pattern(repetitions, parts.as_slice())?;
        Ok(Self::Pattern { repetitions, parts })
    }

    /// A stepped ramp block, checked against the limits of each end, of the step count, of the step duration and of the length of the whole block.
    pub fn stepped_ramp(
        start_percent: u32,
        end_percent: u32,
        steps: u32,
        step_secs: u32,
    ) -> Result<Self, LimitError> {
        check_stepped_ramp(start_percent, end_percent, steps, step_secs)?;
        Ok(Self::SteppedRamp {
            start_percent,
            end_percent,
            steps,
            step_secs,
        })
    }

    /// The purpose of a steady or ramp block, or None when it has none. A stepped ramp, an intervals block, a pattern block or a free-ride block has no purpose.
    pub fn purpose(self) -> Option<Purpose> {
        match self {
            Self::Steady { purpose, .. } | Self::Ramp { purpose, .. } => purpose,
            Self::Intervals { .. }
            | Self::SteppedRamp { .. }
            | Self::Pattern { .. }
            | Self::FreeRide { .. } => None,
        }
    }

    /// The target of a steady block, as a whole percent of FTP, or None for any other kind.
    pub fn steady_target(self) -> Option<u32> {
        match self {
            Self::Steady { target_percent, .. } => Some(target_percent),
            Self::Ramp { .. }
            | Self::SteppedRamp { .. }
            | Self::Intervals { .. }
            | Self::Pattern { .. }
            | Self::FreeRide { .. } => None,
        }
    }

    /// The start and end targets of a ramp block, as whole percents of FTP, or None for any other kind.
    pub fn ramp_targets(self) -> Option<(u32, u32)> {
        match self {
            Self::Ramp {
                start_percent,
                end_percent,
                ..
            } => Some((start_percent, end_percent)),
            Self::Steady { .. }
            | Self::SteppedRamp { .. }
            | Self::Intervals { .. }
            | Self::Pattern { .. }
            | Self::FreeRide { .. } => None,
        }
    }

    /// The duration in seconds, for every kind. An intervals block lasts its repetitions times its work and rest, and a pattern block lasts its repetitions times the sum of its parts. A block read from a file can hold values that make that longer than a u32, so the length saturates at the largest u32 instead of overflowing.
    pub fn duration_secs(self) -> u32 {
        match self {
            Self::Steady { duration_secs, .. }
            | Self::Ramp { duration_secs, .. }
            | Self::FreeRide { duration_secs } => duration_secs,
            Self::Intervals {
                repetitions,
                work_secs,
                rest_secs,
                ..
            } => {
                u32::try_from(intervals_secs(repetitions, work_secs, rest_secs)).unwrap_or(u32::MAX)
            }
            Self::SteppedRamp {
                steps, step_secs, ..
            } => u32::try_from(stepped_secs(steps, step_secs)).unwrap_or(u32::MAX),
            Self::Pattern { repetitions, parts } => {
                u32::try_from(pattern_secs(repetitions, parts.as_slice())).unwrap_or(u32::MAX)
            }
        }
    }

    /// Checks the limits of a block that was not made by a constructor, such as one read from a file. An intervals block and a pattern block are checked by the same rules as their constructors.
    pub(crate) fn check(self) -> Result<(), LimitError> {
        match self {
            Self::Steady {
                target_percent,
                duration_secs,
                ..
            } => {
                check_target_percent(target_percent)?;
                check_block_secs(duration_secs)
            }
            Self::Ramp {
                start_percent,
                end_percent,
                duration_secs,
                ..
            } => {
                check_start_percent(start_percent)?;
                check_end_percent(end_percent)?;
                check_block_secs(duration_secs)
            }
            Self::Intervals {
                repetitions,
                work_percent,
                work_secs,
                rest_percent,
                rest_secs,
            } => check_intervals(
                repetitions,
                work_percent,
                work_secs,
                rest_percent,
                rest_secs,
            ),
            Self::SteppedRamp {
                start_percent,
                end_percent,
                steps,
                step_secs,
            } => check_stepped_ramp(start_percent, end_percent, steps, step_secs),
            Self::Pattern { repetitions, parts } => check_pattern(repetitions, parts.as_slice()),
            Self::FreeRide { duration_secs } => check_block_secs(duration_secs),
        }
    }
}

/// Checks the fields of a pattern block: the repetitions first, then each part's target and then its duration, in order, then the length of the whole block. The constructor and `check` share it, so a block made in code and one read from a file are held to the same limits.
fn check_pattern(repetitions: u32, parts: &[PatternPart]) -> Result<(), LimitError> {
    check_repetitions(repetitions)?;
    for part in parts {
        check_target_percent(part.target_percent)?;
        check_block_secs(part.duration_secs)?;
    }
    if pattern_secs(repetitions, parts) > u64::from(BLOCK_SECS_MAX) {
        return Err(LimitError::BlockTooLong);
    }
    Ok(())
}

/// The length of a pattern block in seconds, as a u64: its repetitions times the sum of its parts. The sum cannot overflow, and the product saturates, so any u32 inputs are safe.
fn pattern_secs(repetitions: u32, parts: &[PatternPart]) -> u64 {
    let each_repetition: u64 = parts.iter().map(|part| u64::from(part.duration_secs)).sum();
    u64::from(repetitions).saturating_mul(each_repetition)
}

/// A steady block with the given purpose, checked against the target and duration limits.
fn steady_with(
    purpose: Option<Purpose>,
    target_percent: u32,
    duration_secs: u32,
) -> Result<Block, LimitError> {
    check_target_percent(target_percent)?;
    check_block_secs(duration_secs)?;
    Ok(Block::Steady {
        target_percent,
        duration_secs,
        purpose,
    })
}

/// A ramp block with the given purpose, checked against the limits of each end and of the duration.
fn ramp_with(
    purpose: Option<Purpose>,
    start_percent: u32,
    end_percent: u32,
    duration_secs: u32,
) -> Result<Block, LimitError> {
    check_start_percent(start_percent)?;
    check_end_percent(end_percent)?;
    check_block_secs(duration_secs)?;
    Ok(Block::Ramp {
        start_percent,
        end_percent,
        duration_secs,
        purpose,
    })
}

/// Checks the fields of an intervals block: each field's range first, then the length of the whole block. The constructor and `check` share it, so a block made in code and one read from a file are held to the same limits.
fn check_intervals(
    repetitions: u32,
    work_percent: u32,
    work_secs: u32,
    rest_percent: u32,
    rest_secs: u32,
) -> Result<(), LimitError> {
    check_repetitions(repetitions)?;
    check_work_percent(work_percent)?;
    check_work_secs(work_secs)?;
    check_rest_percent(rest_percent)?;
    check_rest_secs(rest_secs)?;
    if intervals_secs(repetitions, work_secs, rest_secs) > u64::from(BLOCK_SECS_MAX) {
        return Err(LimitError::BlockTooLong);
    }
    Ok(())
}

/// Checks the fields of a stepped ramp: each end's target first, then the step count, then the duration of a step, then the length of the whole block. The constructor and `check` share it, so a block made in code and one read from a file are held to the same limits.
fn check_stepped_ramp(
    start_percent: u32,
    end_percent: u32,
    steps: u32,
    step_secs: u32,
) -> Result<(), LimitError> {
    check_start_percent(start_percent)?;
    check_end_percent(end_percent)?;
    check_steps(steps)?;
    check_block_secs(step_secs)?;
    if stepped_secs(steps, step_secs) > u64::from(BLOCK_SECS_MAX) {
        return Err(LimitError::BlockTooLong);
    }
    Ok(())
}

/// The length of a stepped ramp in seconds, as a u64. Both factors are u32, so the product cannot overflow.
fn stepped_secs(steps: u32, step_secs: u32) -> u64 {
    u64::from(steps) * u64::from(step_secs)
}

/// The length of an intervals block in seconds, as a u64. The sum of the parts cannot overflow, and the product saturates, so any u32 inputs are safe.
fn intervals_secs(repetitions: u32, work_secs: u32, rest_secs: u32) -> u64 {
    u64::from(repetitions).saturating_mul(u64::from(work_secs) + u64::from(rest_secs))
}

/// The watts a target percent resolves to for an FTP, rounded half up to a whole watt. Targets are stored as percent, so this is worked out only when it is shown or ridden.
pub fn target_watts(ftp: Ftp, percent: u32) -> u32 {
    let watts = (u64::from(ftp.watts()) * u64::from(percent) + 50) / 100;
    u32::try_from(watts).unwrap_or(u32::MAX)
}

/// The target of step `index` of a stepped ramp, as a whole percent of FTP. Counted from 0, the steps go in even stages from `start_percent` at the first step to `end_percent` at the last, and each level is rounded half up. An index past the last step gives the end, and a ramp with fewer than two steps has only its start.
pub fn stepped_level(start_percent: u32, end_percent: u32, steps: u32, index: u32) -> u32 {
    if steps < 2 {
        return start_percent;
    }
    let last = u64::from(steps - 1);
    let index = u64::from(index).min(last);
    let weighted = u64::from(start_percent) * (last - index) + u64::from(end_percent) * index;
    let level = (2 * weighted + last) / (2 * last);
    u32::try_from(level).unwrap_or(u32::MAX)
}
