//! The workout files that Flywheel reads and writes besides its own JSON store. A format turns a workout into text and text into a workout; the types here are the same for every format, so the app shows one summary whatever the file was.

mod zwo;

use std::collections::HashSet;
use std::fmt;

use thiserror::Error;

use crate::{LimitError, NAME_CHARS_MAX, Workout};

/// The most bytes a workout file may have. A larger file is refused before its text is read.
pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;

/// A workout read from a file, with the notes that say what was changed or left out to read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedWorkout {
    /// The workout, with a new id, so it can be saved next to the workouts already there.
    pub workout: Workout,
    /// What was changed or left out. A note is only given for a kind that happened at least once.
    pub notes: Vec<ImportNote>,
}

/// What was changed or left out while a file was read. Each count is how many values or elements it covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportNote {
    /// The file gave no name, so the file name is used.
    NameMissing,
    /// The name was longer than 100 characters, so it was cut.
    NameCut,
    /// Power targets outside 1 to 300 percent of FTP were held at the nearest limit.
    PowerClamped(usize),
    /// Durations outside the block limits were held at the nearest limit.
    DurationClamped(usize),
    /// Repetition counts outside 1 to 99, or too long to fit in six hours, were shortened.
    RepetitionsClamped(usize),
    /// Cadence settings, which Flywheel does not use, were left out.
    CadenceDropped(usize),
    /// Text events, which Flywheel does not show, were left out.
    TextDropped(usize),
    /// Elements that Flywheel cannot read, or that lack a value it needs, were left out.
    ElementsDropped(usize),
    /// Blocks that would take the workout past six hours, and the blocks after them, were left out.
    TooLongDropped(usize),
}

impl fmt::Display for ImportNote {
    /// The line the summary shows for the note, with its count where it has one.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match *self {
            Self::NameMissing => "The file has no name, so the file name is used.".to_string(),
            Self::NameCut => format!("The name was cut to {NAME_CHARS_MAX} characters."),
            Self::PowerClamped(count) => format!(
                "{} held within 1% to 300% of FTP.",
                counted(count, "power target", "power targets")
            ),
            Self::DurationClamped(count) => format!(
                "{} held within 1 second to 6 hours.",
                counted(count, "duration", "durations")
            ),
            Self::RepetitionsClamped(count) => format!(
                "{} held within 1 to 99 repetitions and within six hours.",
                counted(count, "repeat count", "repeat counts")
            ),
            Self::CadenceDropped(count) => format!(
                "{} left out.",
                counted(count, "cadence setting", "cadence settings")
            ),
            Self::TextDropped(count) => {
                format!("{} left out.", counted(count, "text event", "text events"))
            }
            Self::ElementsDropped(count) => format!(
                "{} left out.",
                counted(count, "unreadable element", "unreadable elements")
            ),
            Self::TooLongDropped(count) => format!(
                "{} left out, as the workout would pass six hours.",
                counted(count, "block", "blocks")
            ),
        };
        f.write_str(&text)
    }
}

/// The count with its noun and the verb that agrees with it, such as "1 block was" or "2 blocks were".
fn counted(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular} was")
    } else {
        format!("{count} {plural} were")
    }
}

/// A name for a workout that does not clash with the names in `taken`, compared without case. A clashing name gets the first free number in brackets, such as "Name (2)". The name is cut before the number is added, so the result is at most 100 characters.
pub fn unique_name<'a>(name: &str, taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: HashSet<String> = taken.into_iter().map(str::to_lowercase).collect();
    if !taken.contains(&name.to_lowercase()) {
        return name.to_string();
    }
    let mut number = 2;
    loop {
        let suffix = format!(" ({number})");
        let room = NAME_CHARS_MAX - suffix.chars().count();
        let base: String = name.chars().take(room).collect();
        let candidate = format!("{}{suffix}", base.trim_end());
        if !taken.contains(&candidate.to_lowercase()) {
            return candidate;
        }
        number += 1;
    }
}

/// Why a file could not be read as a workout. Each message is the line the summary shows for the file.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ImportError {
    #[error("The file is larger than 2 MiB.")]
    TooLarge,
    #[error("The file is not well-formed XML.")]
    NotXml,
    #[error("The file nests its elements too deeply.")]
    TooDeep,
    #[error("The file has a DOCTYPE declaration, which is not read.")]
    DocType,
    #[error("The root element is not workout_file, so this is not a Zwift workout.")]
    WrongRoot,
    #[error("The file has no blocks that Flywheel can read.")]
    NoBlocks,
    #[error(transparent)]
    Limit(#[from] LimitError),
}

/// Reads `text` as a workout in `format`. `fallback_name` names the workout when the file gives none.
pub fn import_workout(
    format: Format,
    text: &str,
    fallback_name: &str,
) -> Result<ImportedWorkout, ImportError> {
    match format {
        Format::Zwo => zwo::read(text, fallback_name),
    }
}

/// The name of an imported workout: the name the file gives, trimmed and cut to 100 characters, or the fallback when the file gives none. Each change adds its note.
fn imported_name(given: &str, fallback: &str, notes: &mut Vec<ImportNote>) -> String {
    let mut name = given.trim().to_string();
    if name.is_empty() {
        notes.push(ImportNote::NameMissing);
        name = fallback.trim().to_string();
        if name.is_empty() {
            name = "Imported workout".to_string();
        }
    }
    if name.chars().count() > NAME_CHARS_MAX {
        notes.push(ImportNote::NameCut);
        name = name
            .chars()
            .take(NAME_CHARS_MAX)
            .collect::<String>()
            .trim_end()
            .to_string();
    }
    name
}

/// A file format that a workout can be exported to and imported from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Zwift's workout files, with the `.zwo` extension.
    Zwo,
}

impl Format {
    /// The extension that the format's files carry, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zwo => "zwo",
        }
    }
}

/// Writes `workout` as text in `format`.
pub fn export_workout(format: Format, workout: &Workout) -> String {
    match format {
        Format::Zwo => zwo::write(workout),
    }
}
