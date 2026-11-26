//! The drawable profile of a workout: where each piece of power sits on the time axis, plus the axis labels and the sentence that describes the workout to a screen reader. Everything is whole seconds and whole percents; only the app turns these into pixels.

use crate::{Block, Ftp, Workout, format_total, target_watts};

/// What a segment of the profile draws: a level in percent of FTP, or a free-ride band with no level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// A level that moves from `start_percent` to `end_percent`. Equal ends make a flat level.
    Level {
        start_percent: u32,
        end_percent: u32,
    },
    /// A free-ride band with no target power.
    Free,
}

/// One piece of the profile, from `start_secs` to `end_secs` on the workout's clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub start_secs: u64,
    pub end_secs: u64,
    pub shape: Shape,
}

/// The segments of a workout in time order, with its total length and its highest target. The default is the profile of an empty workout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    segments: Vec<Segment>,
    total_secs: u64,
    peak_percent: u32,
}

impl Profile {
    /// The segments in time order.
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// The length of the workout in seconds.
    pub fn total_secs(&self) -> u64 {
        self.total_secs
    }

    /// The highest target in percent of FTP, or 0 when no segment has a level.
    pub fn peak_percent(&self) -> u32 {
        self.peak_percent
    }

    /// This profile with every level scaled to `percent` of its targets, so the ride screen can draw the targets at the intensity then in force. Each scaled percent rounds half up to a whole percent, and a scale of 100 leaves the profile unchanged. Free bands stay free, the length does not change, and the peak is taken from the scaled levels.
    pub fn at_intensity(&self, percent: u32) -> Profile {
        let scale = |target: u32| (target * percent + 50) / 100;
        let segments: Vec<Segment> = self
            .segments
            .iter()
            .map(|segment| Segment {
                shape: match segment.shape {
                    Shape::Level {
                        start_percent,
                        end_percent,
                    } => Shape::Level {
                        start_percent: scale(start_percent),
                        end_percent: scale(end_percent),
                    },
                    Shape::Free => Shape::Free,
                },
                ..*segment
            })
            .collect();
        let peak_percent = segments
            .iter()
            .filter_map(|segment| match segment.shape {
                Shape::Level {
                    start_percent,
                    end_percent,
                } => Some(start_percent.max(end_percent)),
                Shape::Free => None,
            })
            .max()
            .unwrap_or(0);
        Profile {
            segments,
            total_secs: self.total_secs,
            peak_percent,
        }
    }
}

/// The profile of `workout`.
pub fn profile(workout: &Workout) -> Profile {
    let mut builder = Builder::default();
    for block in &workout.blocks {
        match *block {
            Block::Steady {
                target_percent,
                duration_secs,
            } => builder.level(target_percent, target_percent, duration_secs),
            Block::Ramp {
                start_percent,
                end_percent,
                duration_secs,
            } => builder.level(start_percent, end_percent, duration_secs),
            Block::Intervals {
                repetitions,
                work_percent,
                work_secs,
                rest_percent,
                rest_secs,
            } => {
                for _ in 0..repetitions {
                    builder.level(work_percent, work_percent, work_secs);
                    if rest_secs > 0 {
                        builder.level(rest_percent, rest_percent, rest_secs);
                    }
                }
            }
            Block::FreeRide { duration_secs } => builder.free(duration_secs),
        }
    }
    builder.finish()
}

/// Collects the segments of a profile while it walks the blocks in time order.
#[derive(Default)]
struct Builder {
    segments: Vec<Segment>,
    clock_secs: u64,
    peak_percent: u32,
}

impl Builder {
    /// A level from `start_percent` to `end_percent` for `secs` seconds.
    fn level(&mut self, start_percent: u32, end_percent: u32, secs: u32) {
        let start_secs = self.clock_secs;
        self.clock_secs += u64::from(secs);
        self.peak_percent = self.peak_percent.max(start_percent).max(end_percent);
        self.segments.push(Segment {
            start_secs,
            end_secs: self.clock_secs,
            shape: Shape::Level {
                start_percent,
                end_percent,
            },
        });
    }

    /// A free-ride band for `secs` seconds.
    fn free(&mut self, secs: u32) {
        let start_secs = self.clock_secs;
        self.clock_secs += u64::from(secs);
        self.segments.push(Segment {
            start_secs,
            end_secs: self.clock_secs,
            shape: Shape::Free,
        });
    }

    fn finish(self) -> Profile {
        Profile {
            segments: self.segments,
            total_secs: self.clock_secs,
            peak_percent: self.peak_percent,
        }
    }
}

/// The step of the time axis in seconds, from the finest to the coarsest.
const TIME_STEPS_SECS: [u64; 16] = [
    1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1_800, 3_600, 7_200, 10_800, 21_600,
];

/// The most marks the time axis shows, the zero mark included.
const TIME_TICKS_MAX: u64 = 8;

/// The percent step of the level axis up to 200, and the step above it.
const LEVEL_STEP_PERCENT: u32 = 25;
const LEVEL_STEP_HIGH_PERCENT: u32 = 50;
const LEVEL_STEP_HIGH_FROM_PERCENT: u32 = 200;

/// The top of the percent axis: the peak rounded up to a multiple of 25, and at least 100.
pub fn axis_max_percent(profile: &Profile) -> u32 {
    let peak = u64::from(profile.peak_percent.max(100));
    u32::try_from(peak.div_ceil(25) * 25).unwrap_or(u32::MAX)
}

/// The marks on the time axis for a workout of `total_secs`, in seconds: the zero mark and then multiples of the finest step that keeps the marks to at most eight.
pub fn time_ticks(total_secs: u64) -> Vec<u32> {
    time_ticks_between(0, total_secs)
}

/// The marks on the time axis for the stretch from `start_secs` to `end_secs`, in seconds: the multiples of the finest step that keeps the marks in the stretch to at most eight, the step being chosen from the stretch's width. The marks include either edge when it falls on a multiple, and the list is empty when the stretch has no width.
pub fn time_ticks_between(start_secs: u64, end_secs: u64) -> Vec<u32> {
    if end_secs <= start_secs {
        return Vec::new();
    }
    let width = end_secs - start_secs;
    let step = TIME_STEPS_SECS
        .into_iter()
        .find(|step| width / step < TIME_TICKS_MAX)
        .unwrap_or(width);
    let first = start_secs.div_ceil(step) * step;
    (first..=end_secs)
        .step_by(usize::try_from(step).unwrap_or(usize::MAX))
        .filter_map(|secs| u32::try_from(secs).ok())
        .collect()
}

/// The percent marks on the level axis for an axis that tops out at `axis_max`: every 25 up to 200, then every 50 above 200.
pub fn level_ticks(axis_max: u32) -> Vec<u32> {
    let low_top = axis_max.min(LEVEL_STEP_HIGH_FROM_PERCENT);
    let high_first = LEVEL_STEP_HIGH_FROM_PERCENT / LEVEL_STEP_HIGH_PERCENT + 1;
    (0..=low_top / LEVEL_STEP_PERCENT)
        .map(|index| index * LEVEL_STEP_PERCENT)
        .chain(
            (high_first..=axis_max / LEVEL_STEP_HIGH_PERCENT)
                .map(|index| index * LEVEL_STEP_HIGH_PERCENT),
        )
        .collect()
}

/// A time on the axis as text, such as "0", "10:00" or "1:30:00".
pub fn format_axis_time(secs: u64) -> String {
    if secs == 0 {
        "0".to_owned()
    } else {
        format_total(secs)
    }
}

/// One sentence per block that describes `workout`, with watts when the FTP is known.
pub fn summary(workout: &Workout, ftp: Option<Ftp>) -> String {
    if workout.blocks.is_empty() {
        return "Empty workout. Add a block to see its profile.".to_owned();
    }
    let count = workout.blocks.len();
    let noun = if count == 1 { "block" } else { "blocks" };
    let mut text = format!(
        "Workout of {} in {count} {noun}.",
        format_total(workout.total_secs())
    );
    for (index, &block) in workout.blocks.iter().enumerate() {
        text.push(' ');
        text.push_str(&block_sentence(index + 1, block, ftp));
    }
    text
}

/// The sentence for the block at `number` (counted from 1).
fn block_sentence(number: usize, block: Block, ftp: Option<Ftp>) -> String {
    let body = match block {
        Block::Steady {
            target_percent,
            duration_secs,
        } => format!(
            "steady, {} at {}",
            duration_text(duration_secs),
            target_text(target_percent, ftp)
        ),
        Block::Ramp {
            start_percent,
            end_percent,
            duration_secs,
        } => format!(
            "ramp, {} from {} to {}",
            duration_text(duration_secs),
            target_text(start_percent, ftp),
            target_text(end_percent, ftp)
        ),
        Block::Intervals {
            repetitions,
            work_percent,
            work_secs,
            rest_percent,
            rest_secs,
        } => {
            let times = if repetitions == 1 {
                "1 time".to_owned()
            } else {
                format!("{repetitions} times")
            };
            let work = format!(
                "{times} {} at {}",
                duration_text(work_secs),
                target_text(work_percent, ftp)
            );
            if rest_secs == 0 {
                format!("intervals, {work}")
            } else {
                format!(
                    "intervals, {work} then {} at {}",
                    duration_text(rest_secs),
                    target_text(rest_percent, ftp)
                )
            }
        }
        Block::FreeRide { duration_secs } => {
            format!("free ride, {}, no target", duration_text(duration_secs))
        }
    };
    format!("Block {number}: {body}.")
}

/// A duration as the rider reads it, such as "10:00".
fn duration_text(secs: u32) -> String {
    format_total(u64::from(secs))
}

/// A target as a percent, with its watts in brackets when the FTP is known.
fn target_text(percent: u32, ftp: Option<Ftp>) -> String {
    match ftp {
        Some(ftp) => format!("{percent}% ({} W)", target_watts(ftp, percent)),
        None => format!("{percent}%"),
    }
}
