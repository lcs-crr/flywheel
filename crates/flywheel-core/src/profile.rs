//! The drawable profile of a workout: where each piece of power sits on the time axis, plus the axis labels and the sentence that describes the workout to a screen reader. Everything is whole seconds and whole percents; only the app turns these into pixels.

use crate::{
    Block, Ftp, IntensityChange, PowerTarget, Purpose, StepTarget, Workout, WorkoutStep,
    format_total, stepped_level, target_watts,
};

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

    /// This profile as the trainer was sent its targets. Each intensity change applies from its position, floored to whole seconds, until the next change, and the last one applies to the end, so an empty history leaves the profile as it is. A level that a change cuts is split at the change's second, and each piece is scaled by the percent of its own stretch; a ramp keeps its slope, so the level at the cut is the base ramp's value at that second, taken exactly before scaling. A free band that a change cuts is split too and stays free. Scaled levels round half up to a whole percent, the length does not change, and the peak is the highest level of any piece as drawn.
    pub fn as_sent(&self, history: &[IntensityChange]) -> Profile {
        let cuts = whole_second_cuts(history);
        if cuts.is_empty() {
            return self.clone();
        }
        let mut segments = Vec::new();
        for segment in &self.segments {
            let mut bounds = vec![segment.start_secs];
            bounds.extend(
                cuts.iter()
                    .map(|&(at, _)| at)
                    .filter(|&at| segment.start_secs < at && at < segment.end_secs),
            );
            bounds.push(segment.end_secs);
            for pair in bounds.windows(2) {
                let (from, to) = (pair[0], pair[1]);
                let percent = percent_at(&cuts, from);
                let shape = match segment.shape {
                    Shape::Level {
                        start_percent,
                        end_percent,
                    } => Shape::Level {
                        start_percent: scaled_level(
                            segment,
                            start_percent,
                            end_percent,
                            from,
                            percent,
                        ),
                        end_percent: scaled_level(segment, start_percent, end_percent, to, percent),
                    },
                    Shape::Free => Shape::Free,
                };
                segments.push(Segment {
                    start_secs: from,
                    end_secs: to,
                    shape,
                });
            }
        }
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
        match block {
            Block::Steady {
                target_percent,
                duration_secs,
                ..
            } => builder.level(*target_percent, *target_percent, *duration_secs),
            Block::Ramp {
                start_percent,
                end_percent,
                duration_secs,
                ..
            } => builder.level(*start_percent, *end_percent, *duration_secs),
            Block::Step { step } => profile_step(&mut builder, step),
            Block::Repeat { repetitions, steps } => {
                for _ in 0..*repetitions {
                    for step in steps {
                        profile_step(&mut builder, step);
                    }
                }
            }
            Block::Intervals {
                repetitions,
                work_percent,
                work_secs,
                rest_percent,
                rest_secs,
            } => {
                for _ in 0..*repetitions {
                    builder.level(*work_percent, *work_percent, *work_secs);
                    if *rest_secs > 0 {
                        builder.level(*rest_percent, *rest_percent, *rest_secs);
                    }
                }
            }
            Block::SteppedRamp {
                start_percent,
                end_percent,
                steps,
                step_secs,
            } => {
                for index in 0..*steps {
                    let level = stepped_level(*start_percent, *end_percent, *steps, index);
                    builder.level(level, level, *step_secs);
                }
            }
            Block::Pattern { repetitions, parts } => {
                for _ in 0..*repetitions {
                    for part in parts.as_slice() {
                        builder.level(part.target_percent, part.target_percent, part.duration_secs);
                    }
                }
            }
            Block::FreeRide { duration_secs } => builder.free(*duration_secs),
        }
    }
    builder.finish()
}

/// Adds the profile for a custom step. A power range is drawn at its midpoint; the ride retains
/// and displays the actual range.
fn profile_step(builder: &mut Builder, step: &WorkoutStep) {
    match &step.target {
        StepTarget::Power { target } => {
            let percent = target.midpoint_percent();
            builder.level(percent, percent, step.duration_secs);
        }
        StepTarget::Ramp {
            start_percent,
            end_percent,
        } => builder.level(*start_percent, *end_percent, step.duration_secs),
        StepTarget::SteppedRamp {
            start_percent,
            end_percent,
            steps,
        } => {
            let step_secs = step.duration_secs / *steps;
            for index in 0..*steps {
                let percent = stepped_level(*start_percent, *end_percent, *steps, index);
                builder.level(percent, percent, step_secs);
            }
        }
        StepTarget::FreeRide => builder.free(step.duration_secs),
    }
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
    for (index, block) in workout.blocks.iter().enumerate() {
        text.push(' ');
        text.push_str(&block_sentence(index + 1, block.clone(), ftp));
    }
    text
}

/// The sentence for the block at `number` (counted from 1).
fn block_sentence(number: usize, block: Block, ftp: Option<Ftp>) -> String {
    let body = match block {
        Block::Steady {
            target_percent,
            duration_secs,
            purpose,
        } => format!(
            "{}, {} at {}",
            kind_word(purpose, "steady"),
            duration_text(duration_secs),
            target_text(target_percent, ftp)
        ),
        Block::Ramp {
            start_percent,
            end_percent,
            duration_secs,
            purpose,
        } => format!(
            "{}, {} from {} to {}",
            kind_word(purpose, "ramp"),
            duration_text(duration_secs),
            target_text(start_percent, ftp),
            target_text(end_percent, ftp)
        ),
        Block::Step { step } => step_sentence(&step, ftp),
        Block::Repeat { repetitions, steps } => {
            let each = steps
                .iter()
                .map(|step| step_sentence(step, ftp))
                .collect::<Vec<_>>()
                .join(" then ");
            format!("{}, {each}", times_text(repetitions))
        }
        Block::Intervals {
            repetitions,
            work_percent,
            work_secs,
            rest_percent,
            rest_secs,
        } => {
            let work = format!(
                "{} {} at {}",
                times_text(repetitions),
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
        Block::SteppedRamp {
            start_percent,
            end_percent,
            steps,
            ..
        } => format!(
            "stepped ramp, {} from {} to {} in {steps} steps",
            duration_text(block.duration_secs()),
            target_text(start_percent, ftp),
            target_text(end_percent, ftp)
        ),
        Block::Pattern { repetitions, parts } => {
            let each = parts
                .as_slice()
                .iter()
                .map(|part| {
                    format!(
                        "{} at {}",
                        duration_text(part.duration_secs),
                        target_text(part.target_percent, ftp)
                    )
                })
                .collect::<Vec<_>>()
                .join(" then ");
            format!("pattern, {} {each}", times_text(repetitions))
        }
        Block::FreeRide { duration_secs } => {
            format!("free ride, {}, no target", duration_text(duration_secs))
        }
    };
    format!("Block {number}: {body}.")
}

fn step_sentence(step: &WorkoutStep, ftp: Option<Ftp>) -> String {
    let target = match &step.target {
        StepTarget::Power { target } => power_target_text(target, ftp),
        StepTarget::Ramp {
            start_percent,
            end_percent,
        } => format!(
            "{} to {}",
            target_text(*start_percent, ftp),
            target_text(*end_percent, ftp)
        ),
        StepTarget::SteppedRamp {
            start_percent,
            end_percent,
            steps,
        } => format!(
            "{} to {} in {steps} steps",
            target_text(*start_percent, ftp),
            target_text(*end_percent, ftp)
        ),
        StepTarget::FreeRide => "no target".to_owned(),
    };
    let open = if step.open_ended { ", open-ended" } else { "" };
    if step.name.trim().is_empty() {
        format!("{}, {target}{open}", duration_text(step.duration_secs))
    } else {
        format!(
            "{}, {} at {target}{open}",
            step.name,
            duration_text(step.duration_secs)
        )
    }
}

fn power_target_text(target: &PowerTarget, ftp: Option<Ftp>) -> String {
    let (lower, upper) = target.bounds_percent();
    let bounds = if lower == upper {
        target_text(lower, ftp)
    } else if let Some(ftp) = ftp {
        format!(
            "{lower}%–{upper}% FTP ({}–{} W)",
            target_watts(ftp, lower),
            target_watts(ftp, upper)
        )
    } else {
        format!("{lower}%–{upper}% FTP")
    };
    match target {
        PowerTarget::Zone { name, .. } => format!("{name} ({bounds})"),
        PowerTarget::Percent { .. } | PowerTarget::Range { .. } => bounds,
    }
}

/// The word that names a steady or ramp block in the summary: its purpose's label in lower case when it has a purpose, and the kind's own word otherwise.
fn kind_word(purpose: Option<Purpose>, kind: &str) -> String {
    match purpose {
        Some(purpose) => purpose.label().to_lowercase(),
        None => kind.to_owned(),
    }
}

/// A repetition count as the rider reads it: "1 time", or "4 times" and so on.
fn times_text(repetitions: u32) -> String {
    if repetitions == 1 {
        "1 time".to_owned()
    } else {
        format!("{repetitions} times")
    }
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

/// The history as (whole second, percent) cuts in order. An entry in the same whole second as the one before replaces it, so the later change in that second wins and no piece has zero width.
fn whole_second_cuts(history: &[IntensityChange]) -> Vec<(u64, u32)> {
    let mut cuts: Vec<(u64, u32)> = Vec::new();
    for change in history {
        let at = change.position.as_secs();
        match cuts.last_mut() {
            Some(last) if last.0 == at => last.1 = change.percent,
            _ => cuts.push((at, change.percent)),
        }
    }
    cuts
}

/// The percent in force at whole second `at`: the last cut at or before it, or the first cut when none is before it. The cuts must not be empty.
fn percent_at(cuts: &[(u64, u32)], at: u64) -> u32 {
    cuts.iter()
        .take_while(|cut| cut.0 <= at)
        .last()
        .unwrap_or(&cuts[0])
        .1
}

/// The level at whole second `at` of a level that runs from `start_percent` to `end_percent` across `segment`, scaled to `percent` and rounded half up. The level comes from the exact fraction of the way along the segment, so a cut inside a ramp keeps the ramp's slope.
fn scaled_level(
    segment: &Segment,
    start_percent: u32,
    end_percent: u32,
    at: u64,
    percent: u32,
) -> u32 {
    let start = u128::from(start_percent);
    let end = u128::from(end_percent);
    let percent = u128::from(percent);
    let span = u128::from(segment.end_secs - segment.start_secs);
    if span == 0 {
        return u32::try_from((2 * start * percent + 100) / 200).unwrap_or(u32::MAX);
    }
    let into = u128::from(at - segment.start_secs);
    let numerator = start * (span - into) + end * into;
    u32::try_from((2 * numerator * percent + 100 * span) / (200 * span)).unwrap_or(u32::MAX)
}
