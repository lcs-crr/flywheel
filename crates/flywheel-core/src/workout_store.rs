//! The workouts folder: one JSON file per workout, named by its id. Loading skips and reports the files it cannot use and leaves them as they are.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;
use uuid::Uuid;

use crate::limits::LimitError;
use crate::store::write_then_rename;
use crate::workout::{Workout, WorkoutError, sort_workouts};

/// The workouts folder, where each workout is saved as `<id>.json`.
#[derive(Debug, Clone)]
pub struct WorkoutStore {
    folder: PathBuf,
}

/// What loading the folder found: the workouts that load, sorted by name, and the files that were skipped, sorted by file name.
#[derive(Debug)]
pub struct LoadedWorkouts {
    pub workouts: Vec<Workout>,
    pub skipped: Vec<SkippedWorkout>,
}

/// A workout file that was skipped, and why.
#[derive(Debug)]
pub struct SkippedWorkout {
    pub file_name: String,
    pub cause: WorkoutError,
}

/// Why a workout could not be saved.
#[derive(Debug, Error)]
pub enum SaveError {
    #[error("{0}")]
    Invalid(LimitError),
    #[error("the workout could not be written: {0}")]
    Io(#[from] io::Error),
}

impl WorkoutStore {
    /// A store for the workouts folder at `folder`. Nothing is read or created until a workout is loaded or saved.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// Reads every `*.json` file in the folder. A missing folder is an empty library. A file that cannot be used is skipped and reported, and it is not changed.
    pub fn load_all(&self) -> io::Result<LoadedWorkouts> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(LoadedWorkouts {
                    workouts: Vec::new(),
                    skipped: Vec::new(),
                });
            }
            Err(error) => return Err(error),
        };

        let mut workouts = Vec::new();
        let mut skipped = Vec::new();
        for entry in entries {
            let path = entry?.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") || !path.is_file() {
                continue;
            }
            let file_name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            match load_one(&path, &file_name) {
                Ok(workout) => workouts.push(workout),
                Err(cause) => skipped.push(SkippedWorkout { file_name, cause }),
            }
        }
        sort_workouts(&mut workouts);
        skipped.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        Ok(LoadedWorkouts { workouts, skipped })
    }

    /// Writes a workout to `<id>.json`, creating the folder if needed. The workout is checked first, so an invalid one writes nothing. The JSON goes to a temporary file that is then renamed over the old one.
    pub fn save(&self, workout: &Workout) -> Result<(), SaveError> {
        workout.validate().map_err(SaveError::Invalid)?;
        fs::create_dir_all(&self.folder)?;
        let temporary = self.folder.join(format!("{}.json.tmp", workout.id));
        if let Err(error) = write_then_rename(
            &temporary,
            &self.path_of(workout.id),
            workout.to_json().as_bytes(),
        ) {
            let _ = fs::remove_file(&temporary);
            return Err(error.into());
        }
        Ok(())
    }

    /// Deletes the file of the workout with `id`. A file that is already gone is not an error.
    pub fn delete(&self, id: Uuid) -> io::Result<()> {
        match fs::remove_file(self.path_of(id)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn path_of(&self, id: Uuid) -> PathBuf {
        self.folder.join(format!("{id}.json"))
    }
}

/// Reads one workout file. The id inside must match the file name, so that saving or deleting a workout never touches another file.
fn load_one(path: &Path, file_name: &str) -> Result<Workout, WorkoutError> {
    let text = fs::read_to_string(path).map_err(WorkoutError::Unreadable)?;
    let workout = Workout::from_json(&text)?;
    if file_name != format!("{}.json", workout.id) {
        return Err(WorkoutError::IdMismatch {
            file_name: file_name.to_owned(),
            id: workout.id,
        });
    }
    Ok(workout)
}
