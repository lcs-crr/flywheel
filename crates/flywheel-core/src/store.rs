//! The settings file on disk: loading what is there, and saving without leaving a half-written file behind.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::{Settings, SettingsError};

/// What loading the settings file found.
#[derive(Debug)]
pub enum LoadOutcome {
    /// The file holds valid settings.
    Valid(Settings),
    /// There are no valid settings, so the rider has to enter an FTP first. The cause is for a log message.
    NoValidSettings(SettingsError),
}

/// The settings file at one path.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    /// A store for the settings file at `path`. Nothing is read or created until it is loaded or saved.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The path of the settings file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the settings file. A missing, unreadable or invalid file gives no valid settings.
    pub fn load(&self) -> LoadOutcome {
        match fs::read_to_string(&self.path) {
            Ok(text) => match Settings::from_json(&text) {
                Ok(settings) => LoadOutcome::Valid(settings),
                Err(cause) => LoadOutcome::NoValidSettings(cause),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                LoadOutcome::NoValidSettings(SettingsError::Missing)
            }
            Err(error) => LoadOutcome::NoValidSettings(SettingsError::Unreadable(error)),
        }
    }

    /// Writes the settings file, creating its folder if needed. The JSON goes to a temporary file beside the settings file first, which is then renamed over it, so a crash leaves either the old file or the new one.
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        if let Some(folder) = self
            .path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
        {
            fs::create_dir_all(folder)?;
        }
        let temporary = self.path.with_extension("json.tmp");
        let written = write_then_rename(&temporary, &self.path, settings.to_json().as_bytes());
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        written
    }
}

pub(crate) fn write_then_rename(temporary: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary, path)
}
