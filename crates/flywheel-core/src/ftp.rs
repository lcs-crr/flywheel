//! The rider's FTP, the functional threshold power that every target power is a percent of.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The rider's FTP in whole watts. Its bounds are part of the type, so an `Ftp` is always within [`Ftp::MIN`] and [`Ftp::MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "i64", into = "u32")]
pub struct Ftp(u32);

impl Ftp {
    /// The lowest FTP the rider can enter, in watts.
    pub const MIN: u32 = 50;

    /// The highest FTP the rider can enter, in watts.
    pub const MAX: u32 = 600;

    /// Checks that `watts` is a FTP the rider can enter.
    pub fn new(watts: i64) -> Result<Self, FtpError> {
        match u32::try_from(watts) {
            Ok(watts) if (Self::MIN..=Self::MAX).contains(&watts) => Ok(Self(watts)),
            _ => Err(FtpError::OutOfRange { watts }),
        }
    }

    /// The FTP in watts.
    pub fn watts(self) -> u32 {
        self.0
    }
}

impl From<Ftp> for u32 {
    fn from(ftp: Ftp) -> Self {
        ftp.0
    }
}

impl TryFrom<i64> for Ftp {
    type Error = FtpError;

    fn try_from(watts: i64) -> Result<Self, FtpError> {
        Self::new(watts)
    }
}

/// Reads what the rider typed: surrounding spaces are ignored, and anything else that is not a whole number is not an FTP.
impl FromStr for Ftp {
    type Err = FtpError;

    fn from_str(text: &str) -> Result<Self, FtpError> {
        let watts = text
            .trim()
            .parse::<i64>()
            .map_err(|_| FtpError::NotAWholeNumber)?;
        Self::new(watts)
    }
}

/// Why a value is not an FTP.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FtpError {
    #[error("FTP must be a whole number of watts")]
    NotAWholeNumber,
    #[error("FTP must be from {} to {} watts, not {watts}", Ftp::MIN, Ftp::MAX)]
    OutOfRange { watts: i64 },
}
