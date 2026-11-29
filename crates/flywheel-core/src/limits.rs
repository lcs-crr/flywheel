//! The limits a workout keeps to, the errors that say which limit a value broke, and the readers that turn what the rider typed into a target or a duration.

use thiserror::Error;

use crate::duration::{MmSsError, parse_mm_ss};

/// The lowest target power a steady block can ask for, as a whole percent of FTP.
pub const TARGET_PERCENT_MIN: u32 = 1;

/// The highest target power a steady block can ask for, as a whole percent of FTP.
pub const TARGET_PERCENT_MAX: u32 = 300;

/// The shortest block, in seconds.
pub const BLOCK_SECS_MIN: u32 = 1;

/// The shortest duration allowed for a custom workout step, in seconds.
pub const CUSTOM_STEP_SECS_MIN: u32 = 5;

/// The longest block, and the longest workout, in seconds: six hours.
pub const BLOCK_SECS_MAX: u32 = 21_600;

/// The longest workout, in seconds: six hours.
pub const WORKOUT_SECS_MAX: u32 = 21_600;

/// The fewest repetitions an intervals block can have.
pub const REPETITIONS_MIN: u32 = 1;

/// The most repetitions an intervals block can have.
pub const REPETITIONS_MAX: u32 = 99;

/// The fewest steps a stepped ramp can have.
pub const STEPS_MIN: u32 = 2;

/// The most steps a stepped ramp can have.
pub const STEPS_MAX: u32 = 99;

/// The fewest parts a pattern block can have.
pub const PATTERN_PARTS_MIN: usize = 2;

/// The most parts a pattern block can have.
pub const PATTERN_PARTS_MAX: usize = 8;

/// The most characters a workout name can have, after its surrounding spaces are trimmed.
pub const NAME_CHARS_MAX: usize = 100;

/// Why a value is outside its limits. Each message says what is allowed, and it is the line the composer shows next to the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LimitError {
    #[error("A workout needs a name.")]
    NameEmpty,
    #[error("A workout name can be at most {NAME_CHARS_MAX} characters.")]
    NameTooLong,
    #[error("Target must be a whole percent from {TARGET_PERCENT_MIN} to {TARGET_PERCENT_MAX}.")]
    InvalidTarget,
    #[error("A power range must have its lower target at or below its upper target.")]
    InvalidPowerRange,
    #[error("A configured power zone needs a name.")]
    InvalidZoneName,
    #[error("The 8- and 20-minute FTP tests cannot be duplicated.")]
    BuiltInTestCannotBeCopied,
    #[error("A stepped ramp's planned duration must divide evenly across its steps.")]
    UnequalSteppedRampDuration,
    #[error("Cadence must be a whole number of revolutions per minute above zero, or empty.")]
    InvalidCadence,
    #[error(
        "Start target must be a whole percent from {TARGET_PERCENT_MIN} to {TARGET_PERCENT_MAX}."
    )]
    InvalidStartTarget,
    #[error(
        "End target must be a whole percent from {TARGET_PERCENT_MIN} to {TARGET_PERCENT_MAX}."
    )]
    InvalidEndTarget,
    #[error("Repetitions must be a whole number from {REPETITIONS_MIN} to {REPETITIONS_MAX}.")]
    InvalidRepetitions,
    #[error("Steps must be a whole number from {STEPS_MIN} to {STEPS_MAX}.")]
    InvalidSteps,
    #[error("A pattern needs at least {PATTERN_PARTS_MIN} parts.")]
    TooFewParts,
    #[error("A repeat needs at least {PATTERN_PARTS_MIN} steps.")]
    TooFewRepeatSteps,
    #[error("A pattern has at most {PATTERN_PARTS_MAX} parts.")]
    TooManyParts,
    #[error(
        "Work target must be a whole percent from {TARGET_PERCENT_MIN} to {TARGET_PERCENT_MAX}."
    )]
    InvalidWorkTarget,
    #[error(
        "Rest target must be a whole percent from {TARGET_PERCENT_MIN} to {TARGET_PERCENT_MAX}."
    )]
    InvalidRestTarget,
    #[error("Work duration must be mm:ss, from 0:01 to 360:00.")]
    InvalidWorkDuration,
    #[error("Rest duration must be mm:ss, from 0:00 to 360:00.")]
    InvalidRestDuration,
    #[error("Duration must be mm:ss, from 0:01 to 360:00.")]
    InvalidDuration,
    #[error("A custom step must last at least 5 seconds and at most 6 hours.")]
    InvalidStepDuration,
    #[error("A block can last at most 6 hours.")]
    BlockTooLong,
    #[error("A workout can last at most 6 hours.")]
    WorkoutTooLong,
}

/// Reads a target from what the rider typed: a whole number of percent from 1 to 300, with spaces around it allowed. Anything else is an invalid target.
pub fn parse_target_percent(text: &str) -> Result<u32, LimitError> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(LimitError::InvalidTarget);
    }
    text.parse::<u32>()
        .ok()
        .filter(|percent| (TARGET_PERCENT_MIN..=TARGET_PERCENT_MAX).contains(percent))
        .ok_or(LimitError::InvalidTarget)
}

/// Reads a block duration from what the rider typed, in mm:ss, from 0:01 to 360:00. Any text that is not a valid duration in that range is an invalid duration.
pub fn parse_block_duration(text: &str) -> Result<u32, LimitError> {
    let secs = parse_mm_ss(text).map_err(|_| LimitError::InvalidDuration)?;
    check_block_secs(secs)?;
    Ok(secs)
}

/// Reads a repetition count from what the rider typed: a whole number from 1 to 99, with spaces around it allowed. Anything else is an invalid repetition count.
pub fn parse_repetitions(text: &str) -> Result<u32, LimitError> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(LimitError::InvalidRepetitions);
    }
    text.parse::<u32>()
        .ok()
        .filter(|count| (REPETITIONS_MIN..=REPETITIONS_MAX).contains(count))
        .ok_or(LimitError::InvalidRepetitions)
}

/// Reads a step count from what the rider typed: a whole number from 2 to 99, with spaces around it allowed. Anything else is an invalid step count.
pub fn parse_steps(text: &str) -> Result<u32, LimitError> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(LimitError::InvalidSteps);
    }
    text.parse::<u32>()
        .ok()
        .filter(|count| (STEPS_MIN..=STEPS_MAX).contains(count))
        .ok_or(LimitError::InvalidSteps)
}

/// Reads the duration of a work part from what the rider typed, in mm:ss, from 0:01 to 360:00. Any other text, zero included, is an invalid work duration.
pub fn parse_work_duration(text: &str) -> Result<u32, LimitError> {
    let secs = parse_mm_ss(text).map_err(|_| LimitError::InvalidWorkDuration)?;
    check_work_secs(secs)?;
    Ok(secs)
}

/// Reads the duration of a rest part from what the rider typed, in mm:ss, from 0:00 to 360:00. Zero is a rest of no time and is allowed. Any other text is an invalid rest duration.
pub fn parse_rest_duration(text: &str) -> Result<u32, LimitError> {
    let secs = match parse_mm_ss(text) {
        Ok(secs) => secs,
        Err(MmSsError::Zero) => 0,
        Err(_) => return Err(LimitError::InvalidRestDuration),
    };
    check_rest_secs(secs)?;
    Ok(secs)
}

/// Checks a target in percent of FTP.
pub(crate) fn check_target_percent(percent: u32) -> Result<(), LimitError> {
    if (TARGET_PERCENT_MIN..=TARGET_PERCENT_MAX).contains(&percent) {
        Ok(())
    } else {
        Err(LimitError::InvalidTarget)
    }
}

/// Checks the start target of a ramp block, in percent of FTP. A refused start is reported as a start, so its message names the field.
pub(crate) fn check_start_percent(percent: u32) -> Result<(), LimitError> {
    check_target_percent(percent).map_err(|_| LimitError::InvalidStartTarget)
}

/// Checks the end target of a ramp block, in percent of FTP. A refused end is reported as an end, so its message names the field.
pub(crate) fn check_end_percent(percent: u32) -> Result<(), LimitError> {
    check_target_percent(percent).map_err(|_| LimitError::InvalidEndTarget)
}

/// Checks the repetitions of an intervals block: a count from 1 to 99.
pub(crate) fn check_repetitions(count: u32) -> Result<(), LimitError> {
    if (REPETITIONS_MIN..=REPETITIONS_MAX).contains(&count) {
        Ok(())
    } else {
        Err(LimitError::InvalidRepetitions)
    }
}

/// Checks the step count of a stepped ramp: a count from 2 to 99.
pub(crate) fn check_steps(count: u32) -> Result<(), LimitError> {
    if (STEPS_MIN..=STEPS_MAX).contains(&count) {
        Ok(())
    } else {
        Err(LimitError::InvalidSteps)
    }
}

/// Checks the number of parts of a pattern block: a count from 2 to 8. Fewer is reported as too few, more as too many.
pub(crate) fn check_parts_count(count: usize) -> Result<(), LimitError> {
    if count < PATTERN_PARTS_MIN {
        Err(LimitError::TooFewParts)
    } else if count > PATTERN_PARTS_MAX {
        Err(LimitError::TooManyParts)
    } else {
        Ok(())
    }
}

/// Checks the work target of an intervals block, in percent of FTP. A refused target is reported as a work target, so its message names the field.
pub(crate) fn check_work_percent(percent: u32) -> Result<(), LimitError> {
    check_target_percent(percent).map_err(|_| LimitError::InvalidWorkTarget)
}

/// Checks the rest target of an intervals block, in percent of FTP. A refused target is reported as a rest target, so its message names the field.
pub(crate) fn check_rest_percent(percent: u32) -> Result<(), LimitError> {
    check_target_percent(percent).map_err(|_| LimitError::InvalidRestTarget)
}

/// Checks the duration of the work part of an intervals block, in seconds: one second to six hours.
pub(crate) fn check_work_secs(secs: u32) -> Result<(), LimitError> {
    if (BLOCK_SECS_MIN..=BLOCK_SECS_MAX).contains(&secs) {
        Ok(())
    } else {
        Err(LimitError::InvalidWorkDuration)
    }
}

/// Checks the duration of the rest part of an intervals block, in seconds: none, or up to six hours.
pub(crate) fn check_rest_secs(secs: u32) -> Result<(), LimitError> {
    if secs <= BLOCK_SECS_MAX {
        Ok(())
    } else {
        Err(LimitError::InvalidRestDuration)
    }
}

/// Checks the duration of one block, in seconds.
pub(crate) fn check_block_secs(secs: u32) -> Result<(), LimitError> {
    if (BLOCK_SECS_MIN..=BLOCK_SECS_MAX).contains(&secs) {
        Ok(())
    } else {
        Err(LimitError::InvalidDuration)
    }
}

/// Checks the duration of a custom step: five seconds to six hours.
pub(crate) fn check_step_secs(secs: u32) -> Result<(), LimitError> {
    if (CUSTOM_STEP_SECS_MIN..=BLOCK_SECS_MAX).contains(&secs) {
        Ok(())
    } else {
        Err(LimitError::InvalidStepDuration)
    }
}

/// Checks the total duration of a workout, in seconds.
pub(crate) fn check_workout_secs(secs: u64) -> Result<(), LimitError> {
    if secs <= u64::from(WORKOUT_SECS_MAX) {
        Ok(())
    } else {
        Err(LimitError::WorkoutTooLong)
    }
}

/// Checks a workout name and returns it trimmed, since the surrounding spaces are not part of the name.
pub(crate) fn checked_name(text: &str) -> Result<String, LimitError> {
    let name = text.trim();
    if name.is_empty() {
        Err(LimitError::NameEmpty)
    } else if name.chars().count() > NAME_CHARS_MAX {
        Err(LimitError::NameTooLong)
    } else {
        Ok(name.to_owned())
    }
}
