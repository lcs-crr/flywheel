//! One block of a workout, and the watts its target resolves to for an FTP.

use serde::{Deserialize, Serialize};

use crate::Ftp;
use crate::limits::{
    LimitError, check_block_secs, check_end_percent, check_start_percent, check_target_percent,
};

/// One block of a workout, with a fixed duration. A steady block holds one target. A ramp block moves linearly from its start target to its end target. The `kind` tag in the JSON file names the kind of block, so a later release can add kinds that this one reads as unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    /// Hold `target_percent` of FTP for `duration_secs` seconds.
    Steady {
        target_percent: u32,
        duration_secs: u32,
    },
    /// Move from `start_percent` to `end_percent` of FTP over `duration_secs` seconds. The ends may be higher, lower or equal.
    Ramp {
        start_percent: u32,
        end_percent: u32,
        duration_secs: u32,
    },
}

impl Block {
    /// A steady block, checked against the target and duration limits.
    pub fn steady(target_percent: u32, duration_secs: u32) -> Result<Self, LimitError> {
        check_target_percent(target_percent)?;
        check_block_secs(duration_secs)?;
        Ok(Self::Steady {
            target_percent,
            duration_secs,
        })
    }

    /// A ramp block, checked against the limits of each end and of the duration.
    pub fn ramp(
        start_percent: u32,
        end_percent: u32,
        duration_secs: u32,
    ) -> Result<Self, LimitError> {
        check_start_percent(start_percent)?;
        check_end_percent(end_percent)?;
        check_block_secs(duration_secs)?;
        Ok(Self::Ramp {
            start_percent,
            end_percent,
            duration_secs,
        })
    }

    /// The target of a steady block, as a whole percent of FTP, or None for any other kind.
    pub fn steady_target(self) -> Option<u32> {
        match self {
            Self::Steady { target_percent, .. } => Some(target_percent),
            Self::Ramp { .. } => None,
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
            Self::Steady { .. } => None,
        }
    }

    /// The duration in seconds, for every kind.
    pub fn duration_secs(self) -> u32 {
        match self {
            Self::Steady { duration_secs, .. } | Self::Ramp { duration_secs, .. } => duration_secs,
        }
    }

    /// The duration in seconds, to be changed in place. It is private so that only the workout changes a duration, and only after the limits of the workout are checked.
    pub(crate) fn duration_secs_mut(&mut self) -> &mut u32 {
        match self {
            Self::Steady { duration_secs, .. } | Self::Ramp { duration_secs, .. } => duration_secs,
        }
    }

    /// Checks the limits of a block that was not made by `steady` or `ramp`, such as one read from a file.
    pub(crate) fn check(self) -> Result<(), LimitError> {
        match self {
            Self::Steady {
                target_percent,
                duration_secs,
            } => {
                check_target_percent(target_percent)?;
                check_block_secs(duration_secs)
            }
            Self::Ramp {
                start_percent,
                end_percent,
                duration_secs,
            } => {
                check_start_percent(start_percent)?;
                check_end_percent(end_percent)?;
                check_block_secs(duration_secs)
            }
        }
    }
}

/// The watts a target percent resolves to for an FTP, rounded half up to a whole watt. Targets are stored as percent, so this is worked out only when it is shown or ridden.
pub fn target_watts(ftp: Ftp, percent: u32) -> u32 {
    let watts = (u64::from(ftp.watts()) * u64::from(percent) + 50) / 100;
    u32::try_from(watts).unwrap_or(u32::MAX)
}
