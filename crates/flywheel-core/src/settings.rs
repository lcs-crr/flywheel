//! The content of the settings file and its JSON format.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::Ftp;

/// The settings the app keeps between runs. The file carries a schema version so that a later release can add fields. A field that an older release does not know is ignored when that release reads the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub version: u32,
    pub ftp: Ftp,
    /// The one trainer that Flywheel reconnects to at launch. Files from before trainers existed have none, and a file with none does not get the field when it is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trainer: Option<RememberedTrainer>,
}

/// The trainer the rider picked last. The ID is whatever the Bluetooth backend uses to find the trainer again, and the name is what the rider sees.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RememberedTrainer {
    pub id: String,
    pub name: String,
}

/// The ID is a Bluetooth address on real hardware and the name identifies a rider's equipment, so neither goes into debug output or diagnostics.
impl std::fmt::Debug for RememberedTrainer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RememberedTrainer(<redacted>)")
    }
}

impl Settings {
    /// The schema version this release writes, and the newest it reads.
    pub const VERSION: u32 = 1;

    /// Settings in the current schema version, with no remembered trainer.
    pub fn new(ftp: Ftp) -> Self {
        Self {
            version: Self::VERSION,
            ftp,
            trainer: None,
        }
    }

    /// Reads settings from JSON. The version is checked before the rest of the file, so a newer file is reported as newer even if its other fields have changed shape.
    pub fn from_json(text: &str) -> Result<Self, SettingsError> {
        #[derive(Deserialize)]
        struct VersionOnly {
            version: u32,
        }

        let found = serde_json::from_str::<VersionOnly>(text)
            .map_err(SettingsError::Malformed)?
            .version;
        if found > Self::VERSION {
            return Err(SettingsError::NewerVersion {
                found,
                supported: Self::VERSION,
            });
        }
        serde_json::from_str(text).map_err(SettingsError::Malformed)
    }

    /// The settings as pretty-printed JSON, with a final newline.
    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self).expect("settings serialize to JSON");
        json.push('\n');
        json
    }
}

/// Why a settings file holds no valid settings. The variant names the cause, for a diagnostics line. The text of a malformed file's error gives only where the file went wrong, because serde's own text repeats the value that it met, which can be a saved trainer's ID or name.
#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("there is no settings file")]
    Missing,
    #[error("the settings file cannot be read: {0}")]
    Unreadable(#[source] std::io::Error),
    #[error("the settings file is not valid settings, at line {}, column {}", .0.line(), .0.column())]
    Malformed(#[source] serde_json::Error),
    #[error(
        "the settings file has schema version {found}, but this release reads up to version {supported}"
    )]
    NewerVersion { found: u32, supported: u32 },
}
