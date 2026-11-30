//! The pure logic of Flywheel: the workout model, the ride logic and the FTP analysis. It has no GTK and no Bluetooth dependency, so it is tested without widgets.

mod block;
mod builtin;
mod duration;
mod formats;
mod ftp;
mod ftp_test;
mod limits;
mod power_log;
mod power_trace;
mod profile;
mod readings;
mod reconnect;
mod ride;
mod settings;
mod store;
mod viewport;
mod workout;
mod workout_store;

pub use block::{
    Block, PatternPart, PatternParts, PowerTarget, Purpose, StepTarget, WorkoutStep, stepped_level,
    target_watts,
};
pub use builtin::{
    BuiltIn, EIGHT_EFFORT_SECS, EIGHT_MINUTE_TEST_ID, EIGHT_RECOVERY, EIGHT_ROUTINE, EIGHT_WARM_UP,
    RAMP_END_PERCENT, RAMP_START_PERCENT, RAMP_STEP_PERCENT, RAMP_STEP_SECS, RAMP_WARM_UP_PERCENT,
    RAMP_WARM_UP_SECS, TWENTY_EFFORT_SECS, TWENTY_MINUTE_TEST_ID, TWENTY_WARM_UP,
    built_in_workouts,
};
pub use duration::{MmSsError, format_mm_ss, format_total, parse_mm_ss};
pub use formats::{
    ExportError, ExportNote, ExportedWorkout, Format, ImportError, ImportNote, ImportedWorkout,
    MAX_FILE_BYTES, export_workout, import_workout, unique_name,
};
pub use ftp::{Ftp, FtpError};
pub use ftp_test::{
    Effort, FtpTest, SHORTFALL_RATIO_PERCENT, SHORTFALL_SECONDS, STEP_GRACE_SECONDS, Score,
    Shortfall, TestOutcome,
};
pub use limits::{
    BLOCK_SECS_MAX, BLOCK_SECS_MIN, CUSTOM_STEP_SECS_MIN, LimitError, NAME_CHARS_MAX,
    PATTERN_PARTS_MAX, PATTERN_PARTS_MIN, REPETITIONS_MAX, REPETITIONS_MIN, STEPS_MAX, STEPS_MIN,
    TARGET_PERCENT_MAX, TARGET_PERCENT_MIN, WORKOUT_SECS_MAX, parse_block_duration,
    parse_repetitions, parse_rest_duration, parse_steps, parse_target_percent, parse_work_duration,
};
pub use power_log::PowerLog;
pub use power_trace::{MAX_JOIN_GAP, PowerTrace, TracePoint};
pub use profile::{
    Profile, Segment, Shape, axis_max_percent, format_axis_time, level_ticks, profile, summary,
    time_ticks, time_ticks_between,
};
pub use readings::LiveReadings;
pub use reconnect::retry_delay;
pub use ride::{
    IntensityChange, IntervalPart, PartLabel, PartTarget, Plan, PlanError, PlannedBlock,
    PlannedPart, Ride, RideCommand, RideState, plan,
};
pub use settings::{
    PowerZone, PowerZoneError, RememberedTrainer, RememberedWindow, Settings, SettingsError,
};
pub use store::{LoadOutcome, SettingsStore};
pub use viewport::{RETURN_AFTER, ViewControl, Viewport};
pub use workout::{Workout, WorkoutError, sort_workouts};
pub use workout_store::{LoadedWorkouts, SaveError, SkippedWorkout, WorkoutStore};
