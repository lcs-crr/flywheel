//! The content of the settings file and its JSON format.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::Ftp;
use crate::limits::{NAME_CHARS_MAX, TARGET_PERCENT_MAX, TARGET_PERCENT_MIN};

/// A rider-configured power zone, expressed as whole percentages of FTP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "PowerZoneFields")]
pub struct PowerZone {
    name: String,
    lower_percent: u32,
    upper_percent: u32,
}

/// The fields read from settings before the power-zone bounds are checked.
#[derive(Deserialize)]
struct PowerZoneFields {
    name: String,
    lower_percent: u32,
    upper_percent: u32,
}

impl TryFrom<PowerZoneFields> for PowerZone {
    type Error = PowerZoneError;

    fn try_from(fields: PowerZoneFields) -> Result<Self, Self::Error> {
        Self::new(&fields.name, fields.lower_percent, fields.upper_percent)
    }
}

impl PowerZone {
    /// A named FTP-relative range, with a trimmed name and whole-percent bounds from 1 to 300.
    pub fn new(name: &str, lower_percent: u32, upper_percent: u32) -> Result<Self, PowerZoneError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(PowerZoneError::NameEmpty);
        }
        if name.chars().count() > NAME_CHARS_MAX {
            return Err(PowerZoneError::NameTooLong);
        }
        if !(TARGET_PERCENT_MIN..=TARGET_PERCENT_MAX).contains(&lower_percent)
            || upper_percent < lower_percent
            || upper_percent > TARGET_PERCENT_MAX
        {
            return Err(PowerZoneError::InvalidRange);
        }
        Ok(Self {
            name: name.to_owned(),
            lower_percent,
            upper_percent,
        })
    }

    /// The label the rider gives this zone.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The lower bound, as a whole percent of FTP.
    pub fn lower_percent(&self) -> u32 {
        self.lower_percent
    }

    /// The upper bound, as a whole percent of FTP.
    pub fn upper_percent(&self) -> u32 {
        self.upper_percent
    }
}

/// Why a configured power zone is not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PowerZoneError {
    #[error("a power zone needs a name")]
    NameEmpty,
    #[error("a power zone name must be at most {NAME_CHARS_MAX} characters")]
    NameTooLong,
    #[error(
        "power zone bounds must be ordered whole percentages from {TARGET_PERCENT_MIN} to {TARGET_PERCENT_MAX}"
    )]
    InvalidRange,
}

/// The settings the app keeps between runs. The file carries a schema version so that a later release can add fields. A field that an older release does not know is ignored when that release reads the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub version: u32,
    pub ftp: Ftp,
    /// The rider's configured FTP-relative zones. Files from before zones existed load with none, and settings with none omit this field when written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub power_zones: Vec<PowerZone>,
    /// The one trainer that Flywheel reconnects to at launch. Files from before trainers existed have none, and a file with none does not get the field when it is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trainer: Option<RememberedTrainer>,
    /// Trainers Flywheel has successfully used, in most-recently-used order. Files without a history load with none, and an empty history is omitted when written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trainer_history: Vec<RememberedTrainer>,
    /// The main window's size, and whether it was maximized, from the last time it was closed. Files from before this field existed have none, and a file with none does not get the field when it is written. A value that is not a window, such as a width that does not fit in 32 bits or a missing height, reads as none, so a size that cannot be read never costs the rider the rest of their settings.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "window_or_none"
    )]
    pub window: Option<RememberedWindow>,
}

/// Reads the `window` field, and gives None for a value that is not a window.
fn window_or_none<'de, D>(deserializer: D) -> Result<Option<RememberedWindow>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value::<Option<RememberedWindow>>(value)
        .ok()
        .flatten())
}

/// The size the main window had when it was last closed, in logical pixels, and whether it was maximized then. The exception is a size larger than the monitor the window was on, which stays until the rider changes it, see [`RememberedWindow::at_close`]. The numbers are signed so that a file that holds a zero or negative size still loads as settings, and [`RememberedWindow::size`] then refuses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RememberedWindow {
    pub width: i32,
    pub height: i32,
    /// Whether the window was maximized when it was last closed. The size is the size it had while it was not maximized, so that restoring the window after a relaunch gives that size back. A window that is not maximized is written without this key, and a file from before this key existed loads as not maximized.
    #[serde(default, skip_serializing_if = "is_false")]
    pub maximized: bool,
}

/// Whether a flag is off, which is the value that a file leaves out of its JSON.
fn is_false(value: &bool) -> bool {
    !*value
}

impl RememberedWindow {
    /// The smallest width and height that count as a real size for a touch-only phone.
    pub const MIN_WIDTH: i32 = 360;
    pub const MIN_HEIGHT: i32 = 294;

    /// A window size of the given width and height in logical pixels, not yet checked, for a window that is not maximized. [`RememberedWindow::size`] is what decides whether it is a real size.
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            maximized: false,
        }
    }

    /// The saved size as (width, height), or None when either side is smaller than the minimum (which covers zero and negative), so the window opens at its default size instead. A size of exactly 360 × 294 is valid.
    pub fn size(&self) -> Option<(i32, i32)> {
        if self.width >= Self::MIN_WIDTH && self.height >= Self::MIN_HEIGHT {
            Some((self.width, self.height))
        } else {
            None
        }
    }

    /// What to remember when the window closes, given the `live` window as it reads back, the `saved` window it was opened from and the `monitor` size it is on, if that is known. Normally that is the live window. But a saved size larger than the monitor cannot be shown: the window system clamps it to the monitor, and often maximizes the window as well, so the live window then says nothing about what the rider chose, and remembering it would shrink the saved size every time the window is closed on a smaller monitor. So a saved size that does not fit the monitor is kept while the live window is only what the clamp made of it: a maximized live window keeps the saved window as it is, and otherwise each side of the saved size is kept unless the rider made that side smaller than the monitor.
    pub fn at_close(live: Self, saved: Option<Self>, monitor: Option<(i32, i32)>) -> Self {
        let (Some(saved), Some((monitor_width, monitor_height))) = (saved, monitor) else {
            return live;
        };
        let Some((saved_width, saved_height)) = saved.size() else {
            return live;
        };
        if saved_width <= monitor_width && saved_height <= monitor_height {
            return live;
        }
        if live.maximized {
            return saved;
        }
        // A side that the monitor clamped reads back as the monitor's side, and the rider cannot make it larger, so only a smaller side is the rider's.
        let side = |saved: i32, live: i32, monitor: i32| {
            if saved > monitor && live >= monitor {
                saved
            } else {
                live
            }
        };
        Self {
            width: side(saved_width, live.width, monitor_width),
            height: side(saved_height, live.height, monitor_height),
            maximized: false,
        }
    }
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

    /// Settings in the current schema version, with no remembered trainer and no remembered window size.
    pub fn new(ftp: Ftp) -> Self {
        Self {
            version: Self::VERSION,
            ftp,
            power_zones: Vec::new(),
            trainer: None,
            trainer_history: Vec::new(),
            window: None,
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
