//! Reads and writes the mm:ss times the composer shows, and the total time the library shows.

use thiserror::Error;

/// Why a text is not an mm:ss time. The variant names the first problem found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MmSsError {
    #[error("a time is written as minutes, a colon and seconds")]
    Format,
    #[error("the minutes or the seconds are missing")]
    Empty,
    #[error("a time has only digits and one colon")]
    NotDigits,
    #[error("the seconds must be from 0 to 59")]
    SecondsOutOfRange,
    #[error("a time must be longer than zero")]
    Zero,
    #[error("the minutes are too many to count")]
    TooLong,
}

/// Reads an mm:ss time into seconds. The minutes may run past 59, and the leading zeros and the spaces around the text are optional.
pub fn parse_mm_ss(text: &str) -> Result<u32, MmSsError> {
    let text = text.trim();
    let (minutes, seconds) = text.split_once(':').ok_or(MmSsError::Format)?;
    if seconds.contains(':') {
        return Err(MmSsError::Format);
    }
    if minutes.is_empty() || seconds.is_empty() {
        return Err(MmSsError::Empty);
    }
    if !is_digits(minutes) || !is_digits(seconds) {
        return Err(MmSsError::NotDigits);
    }
    let minutes: u64 = minutes.parse().map_err(|_| MmSsError::TooLong)?;
    let seconds: u64 = seconds.parse().map_err(|_| MmSsError::SecondsOutOfRange)?;
    if seconds > 59 {
        return Err(MmSsError::SecondsOutOfRange);
    }
    let total = minutes
        .checked_mul(60)
        .and_then(|minutes| minutes.checked_add(seconds))
        .ok_or(MmSsError::TooLong)?;
    if total == 0 {
        return Err(MmSsError::Zero);
    }
    u32::try_from(total).map_err(|_| MmSsError::TooLong)
}

/// Writes seconds as mm:ss, with at least two digits for the minutes and the seconds.
pub fn format_mm_ss(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

/// Writes a total duration as m:ss below an hour and h:mm:ss from an hour on.
pub fn format_total(secs: u64) -> String {
    let hours = secs / 3600;
    let minutes = secs % 3600 / 60;
    let seconds = secs % 60;
    if hours == 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    }
}

fn is_digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}
