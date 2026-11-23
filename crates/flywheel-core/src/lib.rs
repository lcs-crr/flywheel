//! The pure logic of Flywheel: the workout model, the ride logic and the FTP analysis. It has no GTK and no Bluetooth dependency, so it is tested without widgets.

mod block;
mod duration;
mod formats;
mod ftp;
mod limits;
mod profile;
mod readings;
mod reconnect;
mod ride;
mod settings;
mod store;
mod workout;
mod workout_store;

pub use block::{Block, target_watts};
pub use duration::{MmSsError, format_mm_ss, format_total, parse_mm_ss};
pub use formats::{
    ExportError, Format, ImportError, ImportNote, ImportedWorkout, MAX_FILE_BYTES, export_workout,
    import_workout, unique_name,
};
pub use ftp::{Ftp, FtpError};
pub use limits::{
    BLOCK_SECS_MAX, BLOCK_SECS_MIN, LimitError, NAME_CHARS_MAX, REPETITIONS_MAX, REPETITIONS_MIN,
    TARGET_PERCENT_MAX, TARGET_PERCENT_MIN, WORKOUT_SECS_MAX, parse_block_duration,
    parse_repetitions, parse_rest_duration, parse_target_percent, parse_work_duration,
};
pub use profile::{
    Profile, Segment, Shape, axis_max_percent, format_axis_time, level_ticks, profile, summary,
    time_ticks,
};
pub use readings::LiveReadings;
pub use reconnect::retry_delay;
pub use ride::{
    IntervalPart, PartLabel, PartTarget, Plan, PlanError, PlannedBlock, PlannedPart, Ride,
    RideCommand, RideState, plan,
};
pub use settings::{RememberedTrainer, Settings, SettingsError};
pub use store::{LoadOutcome, SettingsStore};
pub use workout::{Workout, WorkoutError, sort_workouts};
pub use workout_store::{LoadedWorkouts, SaveError, SkippedWorkout, WorkoutStore};
