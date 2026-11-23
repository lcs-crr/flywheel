//! The limits a workout keeps to, the errors that say which limit a value broke, and the readers that turn what the rider typed into a target or a duration.

use thiserror::Error;

use crate::duration::parse_mm_ss;

/// The lowest target power a steady block can ask for, as a whole percent of FTP.
pub const TARGET_PERCENT_MIN: u32 = 1;

/// The highest target power a steady block can ask for, as a whole percent of FTP.
pub const TARGET_PERCENT_MAX: u32 = 300;

/// The shortest block, in seconds.
pub const BLOCK_SECS_MIN: u32 = 1;

/// The longest block, and the longest workout, in seconds: six hours.
pub const BLOCK_SECS_MAX: u32 = 21_600;

/// The longest workout, in seconds: six hours.
pub const WORKOUT_SECS_MAX: u32 = 21_600;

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
    #[error(
        "Start target must be a whole percent from {TARGET_PERCENT_MIN} to {TARGET_PERCENT_MAX}."
    )]
    InvalidStartTarget,
    #[error(
        "End target must be a whole percent from {TARGET_PERCENT_MIN} to {TARGET_PERCENT_MAX}."
    )]
    InvalidEndTarget,
    #[error("Duration must be mm:ss, from 0:01 to 360:00.")]
    InvalidDuration,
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

/// Checks the duration of one block, in seconds.
pub(crate) fn check_block_secs(secs: u32) -> Result<(), LimitError> {
    if (BLOCK_SECS_MIN..=BLOCK_SECS_MAX).contains(&secs) {
        Ok(())
    } else {
        Err(LimitError::InvalidDuration)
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
