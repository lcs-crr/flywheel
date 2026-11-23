//! One block of a workout, and the watts its target resolves to for an FTP.

use serde::{Deserialize, Serialize};

use crate::Ftp;
use crate::limits::{LimitError, check_block_secs, check_target_percent};

/// One block of a workout. A steady block holds one target for one duration. The `kind` tag in the JSON file names the kind of block, so a later release can add kinds that this one reads as unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    /// Hold `target_percent` of FTP for `duration_secs` seconds.
    Steady {
        target_percent: u32,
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

    /// The target, as a whole percent of FTP.
    pub fn target_percent(self) -> u32 {
        match self {
            Self::Steady { target_percent, .. } => target_percent,
        }
    }

    /// The duration in seconds.
    pub fn duration_secs(self) -> u32 {
        match self {
            Self::Steady { duration_secs, .. } => duration_secs,
        }
    }

    /// Checks the limits of a block that was not made by `steady`, such as one read from a file.
    pub(crate) fn check(self) -> Result<(), LimitError> {
        check_target_percent(self.target_percent())?;
        check_block_secs(self.duration_secs())
    }
}

/// The watts a target percent resolves to for an FTP, rounded half up to a whole watt. Targets are stored as percent, so this is worked out only when it is shown or ridden.
pub fn target_watts(ftp: Ftp, percent: u32) -> u32 {
    let watts = (u64::from(ftp.watts()) * u64::from(percent) + 50) / 100;
    u32::try_from(watts).unwrap_or(u32::MAX)
}
