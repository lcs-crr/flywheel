//! The workout files that Flywheel reads and writes besides its own JSON store. A format turns a workout into text and text into a workout; the types here are the same for every format, so the app shows one summary whatever the file was.

mod points;
mod zwo;

use std::collections::HashSet;
use std::fmt;

use thiserror::Error;

use crate::{
    Block, CUSTOM_STEP_SECS_MIN, Ftp, LimitError, NAME_CHARS_MAX, PowerTarget, StepTarget, Workout,
    WorkoutStep,
};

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
    /// Cadence settings the reader could not represent were left out.
    CadenceDropped(usize),
    /// Text events the reader could not represent were left out.
    TextDropped(usize),
    /// Elements that Flywheel cannot read, or that lack a value it needs, were left out.
    ElementsDropped(usize),
    /// Blocks that would take the workout past six hours, and the blocks after them, were left out.
    TooLongDropped(usize),
    /// Unknown sections, which Flywheel does not read, were left out with the lines in them.
    SectionsDropped(usize),
    /// Lines that Flywheel cannot read were left out.
    LinesDropped(usize),
    /// Points that go back in time were left out.
    PointsDropped(usize),
    /// Segments that round to no whole second were left out.
    ShortSegmentsDropped(usize),
    /// Watts were converted to percent of the rider's FTP, which is the number given.
    WattsConverted(u32),
    /// The file was written for an FTP that is not the rider's, which is the number given.
    FtpDiffers(u32),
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
            Self::SectionsDropped(count) => format!(
                "{} left out.",
                counted(count, "unknown section", "unknown sections")
            ),
            Self::LinesDropped(count) => format!(
                "{} left out.",
                counted(count, "unreadable line", "unreadable lines")
            ),
            Self::PointsDropped(count) => format!(
                "{} left out.",
                counted(
                    count,
                    "point that goes back in time",
                    "points that go back in time"
                )
            ),
            Self::ShortSegmentsDropped(count) => format!(
                "{} left out.",
                counted(
                    count,
                    "segment shorter than half a second",
                    "segments shorter than half a second"
                )
            ),
            Self::WattsConverted(ftp) => {
                format!("Converted watts to percent of your FTP of {ftp} W.")
            }
            Self::FtpDiffers(ftp) => format!("The file was written for an FTP of {ftp} W."),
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
    #[error("The file cannot be imported without changing the workout: {reason}")]
    Unrepresentable { reason: String },
    #[error("The file is larger than 2 MiB.")]
    TooLarge,
    #[error("The file is not well-formed XML.")]
    NotXml,
    #[error("The file is not plain text in UTF-8.")]
    NotText,
    #[error("The file nests its elements too deeply.")]
    TooDeep,
    #[error("The file has a DOCTYPE declaration, which is not read.")]
    DocType,
    #[error("The root element is not workout_file, so this is not a Zwift workout.")]
    WrongRoot,
    #[error("The file has no blocks that Flywheel can read.")]
    NoBlocks,
    #[error("The file has fewer than two points that Flywheel can read.")]
    TooFewPoints,
    #[error("Line {line} has a decimal comma. Use a decimal point, such as 0.50.")]
    DecimalComma { line: usize },
    #[error("Set your FTP in Preferences to import an ERG file, because its targets are in watts.")]
    FtpNeeded,
    #[error(transparent)]
    Limit(#[from] LimitError),
}

/// Reads `text` as a workout in `format`. `fallback_name` names the workout when the file gives none. `ftp` is the rider's current FTP, which the formats that give power in watts need to convert it to percent of FTP.
pub fn import_workout(
    format: Format,
    text: &str,
    fallback_name: &str,
    ftp: Option<Ftp>,
) -> Result<ImportedWorkout, ImportError> {
    let imported = match format {
        Format::Zwo => zwo::read(text, fallback_name),
        Format::Mrc => points::read(text, fallback_name, points::Power::Percent),
        Format::Erg => points::read(text, fallback_name, points::Power::Watts(ftp)),
    }?;
    if let Some(note) = imported.notes.iter().find(|note| {
        matches!(
            note,
            ImportNote::PowerClamped(_)
                | ImportNote::DurationClamped(_)
                | ImportNote::RepetitionsClamped(_)
                | ImportNote::CadenceDropped(_)
                | ImportNote::TextDropped(_)
                | ImportNote::ElementsDropped(_)
                | ImportNote::TooLongDropped(_)
                | ImportNote::SectionsDropped(_)
                | ImportNote::LinesDropped(_)
                | ImportNote::PointsDropped(_)
                | ImportNote::ShortSegmentsDropped(_)
        )
    }) {
        return Err(ImportError::Unrepresentable {
            reason: note.to_string(),
        });
    }
    // Only a custom step or repeat has the five-second minimum. A legacy block that is shorter stays in its original form, the form the files write it in, so it imports as it is.
    let too_short = imported.workout.blocks.iter().any(|block| match block {
        Block::Step { step } => step.duration_secs < CUSTOM_STEP_SECS_MIN,
        Block::Repeat { steps, .. } => steps
            .iter()
            .any(|step| step.duration_secs < CUSTOM_STEP_SECS_MIN),
        _ => false,
    });
    if too_short {
        return Err(ImportError::Unrepresentable {
            reason: "A custom step lasts less than five seconds.".to_owned(),
        });
    }
    Ok(imported)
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

/// Why a workout cannot be written in a format. Each message is the line the app shows the rider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ExportError {
    #[error("This format cannot preserve the stepped ramp's settings.")]
    SteppedRamp,
    #[error("This format cannot preserve the repeat block's settings.")]
    Repeat,
    #[error("This format cannot preserve the workout description.")]
    WorkoutDescription,
    #[error("This format cannot preserve an open-ended step.")]
    OpenEnded,
    #[error("This format cannot preserve a power range or zone.")]
    PowerRange,
    #[error("This format cannot preserve a cadence target.")]
    Cadence,
    #[error("A cadence target must be above zero, so no format can preserve it.")]
    InvalidCadence,
    #[error("This format cannot preserve a duration with its minute precision.")]
    DurationPrecision,
    #[error("This format cannot preserve the boundary between equal-power blocks.")]
    BlockBoundary,
    #[error("This format cannot preserve a flat ramp's settings.")]
    FlatRamp,
    #[error(
        "This workout has a free-ride block, which MRC and ERG files cannot hold. Use ZWO to export it."
    )]
    FreeRideBlock,
    #[error("Set your FTP in Preferences to export an ERG file.")]
    FtpNeeded,
}

/// A file format that a workout can be exported to and imported from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Zwift's workout files, with the `.zwo` extension.
    Zwo,
    /// MRC files, which give power as percent of FTP, with the `.mrc` extension.
    Mrc,
    /// ERG files, which give power in watts, with the `.erg` extension.
    Erg,
}

impl Format {
    /// The extension that the format's files carry, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zwo => "zwo",
            Self::Mrc => "mrc",
            Self::Erg => "erg",
        }
    }

    /// The name of the format that the rider sees, with its extension.
    pub fn label(self) -> &'static str {
        match self {
            Self::Zwo => "Zwift workout (.zwo)",
            Self::Mrc => "Mac/PC MRC workout (.mrc)",
            Self::Erg => "ERG workout, watts (.erg)",
        }
    }

    /// The format of a file with the extension `extension`, without the dot. The extension is compared without case, so `MRC` and `mrc` are the same format. An extension that no format has gives None.
    pub fn from_extension(extension: &str) -> Option<Self> {
        [Self::Zwo, Self::Mrc, Self::Erg]
            .into_iter()
            .find(|format| format.extension().eq_ignore_ascii_case(extension))
    }
}

/// A workout written as text in a format, with what the format could not hold and so left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedWorkout {
    /// The text of the file.
    pub text: String,
    /// What was left out. A note is only given for a kind that was left out at least once.
    pub left_out: Vec<ExportNote>,
}

/// What a format could not hold, so the file was written without it. Each count is how many steps it covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportNote {
    /// Step names that the file does not give back when it is read.
    StepNamesLeftOut(usize),
    /// Step notes, which no format has a place for.
    StepNotesLeftOut(usize),
}

impl fmt::Display for ExportNote {
    /// The line that tells the rider what was left out, with its count.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::StepNamesLeftOut(count) => {
                write!(f, "{} left out.", counted(count, "step name", "step names"))
            }
            Self::StepNotesLeftOut(count) => {
                write!(f, "{} left out.", counted(count, "step note", "step notes"))
            }
        }
    }
}

/// Whether reading a file that `format` wrote from `step` gives the step's name back. A name that comes back is not left out, so the rider is not told about it.
fn name_comes_back(format: Format, step: &WorkoutStep) -> bool {
    match step.target {
        StepTarget::Power { .. } => step.name == "Step",
        StepTarget::Ramp { .. } => {
            step.name == "Ramp"
                || (format == Format::Zwo && matches!(step.name.as_str(), "Warm-up" | "Cool-down"))
        }
        StepTarget::FreeRide => format == Format::Zwo && step.name == "Free ride",
        _ => false,
    }
}

/// Writes `workout` as text in `format`. `ftp` is the rider's current FTP, which the formats that give power in watts need to convert percent of FTP to watts. A workout that a format cannot hold is refused, except for what does not change how it rides, such as a step's name, which is left out of the file and reported in `left_out`.
pub fn export_workout(
    format: Format,
    workout: &Workout,
    ftp: Option<Ftp>,
) -> Result<ExportedWorkout, ExportError> {
    if format != Format::Zwo && !workout.description.is_empty() {
        return Err(ExportError::WorkoutDescription);
    }
    if workout
        .blocks
        .iter()
        .any(|block| matches!(block, Block::SteppedRamp { .. }))
    {
        return Err(ExportError::SteppedRamp);
    }
    if workout.blocks.iter().any(|block| {
        matches!(block, Block::Pattern { .. })
            || (format != Format::Zwo && matches!(block, Block::Intervals { .. }))
    }) {
        return Err(ExportError::Repeat);
    }
    // The blocks and steps are public, so a workout can hold a cadence target of 0 that `WorkoutStep::check` would have refused. The ZWO reader refuses it, so the file could not be reopened.
    let zero_cadence = |step: &WorkoutStep| step.cadence_target == Some(0);
    if workout.blocks.iter().any(|block| match block {
        Block::Step { step } => zero_cadence(step),
        Block::Repeat { steps, .. } => steps.iter().any(zero_cadence),
        _ => false,
    }) {
        return Err(ExportError::InvalidCadence);
    }
    let mut names_left_out = 0;
    let mut notes_left_out = 0;
    for block in &workout.blocks {
        // A legacy block's purpose is the name its step gets when the block is converted, so it is left out like a name. A ZWO file writes a warm-up or cool-down ramp as the element that gives the purpose back.
        let purpose_comes_back = format == Format::Zwo
            && matches!(
                block,
                Block::Ramp {
                    purpose: Some(crate::Purpose::WarmUp | crate::Purpose::CoolDown),
                    ..
                }
            );
        if block.purpose().is_some() && !purpose_comes_back {
            names_left_out += 1;
        }
        if let Block::Repeat { steps, .. } = block {
            if format != Format::Zwo || steps.len() != 2 {
                return Err(ExportError::Repeat);
            }
            for (index, step) in steps.iter().enumerate() {
                if step.open_ended {
                    return Err(ExportError::OpenEnded);
                }
                let implied_name = if index == 0 { "Work" } else { "Recovery" };
                if step.name != implied_name {
                    names_left_out += 1;
                }
                if !step.notes.is_empty() {
                    notes_left_out += 1;
                }
                if step.cadence_target.is_some() {
                    return Err(ExportError::Cadence);
                }
                match step.target {
                    StepTarget::Power {
                        target: PowerTarget::Percent { .. },
                    } => {}
                    StepTarget::Power { .. } => return Err(ExportError::PowerRange),
                    _ => return Err(ExportError::Repeat),
                }
            }
        }
        if let Block::Step { step } = block {
            if step.open_ended {
                return Err(ExportError::OpenEnded);
            }
            if format != Format::Zwo && matches!(step.target, StepTarget::FreeRide) {
                return Err(ExportError::FreeRideBlock);
            }
            if !name_comes_back(format, step) {
                names_left_out += 1;
            }
            if !step.notes.is_empty() {
                notes_left_out += 1;
            }
            if step.cadence_target.is_some() && format != Format::Zwo {
                return Err(ExportError::Cadence);
            }
            match &step.target {
                StepTarget::Power {
                    target: PowerTarget::Range { .. } | PowerTarget::Zone { .. },
                } => {
                    return Err(ExportError::PowerRange);
                }
                StepTarget::SteppedRamp { .. } => return Err(ExportError::SteppedRamp),
                _ => {}
            }
        }
    }
    let text = match format {
        Format::Zwo => zwo::write(workout),
        Format::Mrc => points::write(workout, Format::Mrc, points::Power::Percent)?,
        Format::Erg => points::write(workout, Format::Erg, points::Power::Watts(ftp))?,
    };
    let mut left_out = Vec::new();
    if names_left_out > 0 {
        left_out.push(ExportNote::StepNamesLeftOut(names_left_out));
    }
    if notes_left_out > 0 {
        left_out.push(ExportNote::StepNotesLeftOut(notes_left_out));
    }
    Ok(ExportedWorkout { text, left_out })
}
