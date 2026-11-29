//! The MRC and ERG workout files, which hold a workout as points on a line of time and power: each data row gives a minute and the power from that minute on. MRC gives power as percent of FTP; ERG gives it in watts at the FTP in its header.
//!
//! The layout written is the one that the ticket records from the community documentation of these files: a `[COURSE HEADER]` block with `VERSION = 2`, `UNITS = ENGLISH`, `DESCRIPTION = <name>` and `FILE NAME = <name>.mrc` or `<name>.erg`, then the column line (`MINUTES PERCENT` for MRC; `FTP = <watts>` and `MINUTES WATTS` for ERG), then `[END COURSE HEADER]`, then `[COURSE DATA]` with one `minutes<TAB>power` row per point, then `[END COURSE DATA]`.
//! Minutes are written with two decimals. MRC power is written as percent with two decimals, such as `50.00`; ERG power is written in watts, retaining hundredths where needed.
//! The layout was not checked against the documentation itself, which the author could not read, so files from other software may differ in details such as the header lines or the decimal places.

use super::{
    ExportError, Format, ImportError, ImportNote, ImportedWorkout, MAX_FILE_BYTES, imported_name,
};
use crate::{
    BLOCK_SECS_MAX, Block, Ftp, PowerTarget, StepTarget, TARGET_PERCENT_MAX, TARGET_PERCENT_MIN,
    Workout, stepped_level,
};

/// How a point file gives power.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Power {
    /// Percent of FTP, as MRC files give it.
    Percent,
    /// Watts at the rider's FTP, as ERG files give them. None when the rider has not set an FTP, which the export refuses.
    Watts(Option<Ftp>),
}

/// A stretch of a workout that runs from `start_secs` to `end_secs` into it, at a power that moves from `start_percent` to `end_percent`.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    start_secs: u64,
    end_secs: u64,
    start_percent: u32,
    end_percent: u32,
}

/// Writes `workout` as a point file of `format` with the power given as `power`. A workout with a free-ride block is refused, as is an ERG file without an FTP. The free-ride refusal comes first, because it is about the workout itself.
pub(super) fn write(
    workout: &Workout,
    format: Format,
    power: Power,
) -> Result<String, ExportError> {
    if workout.blocks.iter().any(|block| match block {
        Block::Ramp {
            start_percent,
            end_percent,
            ..
        }
        | Block::Step {
            step:
                crate::WorkoutStep {
                    target:
                        StepTarget::Ramp {
                            start_percent,
                            end_percent,
                        },
                    ..
                },
        } => start_percent == end_percent,
        _ => false,
    }) {
        return Err(ExportError::FlatRamp);
    }
    let stretches = stretches(workout)?;
    if stretches.windows(2).any(|pair| {
        pair[0].start_percent == pair[0].end_percent
            && pair[1].start_percent == pair[1].end_percent
            && pair[0].end_percent == pair[1].start_percent
    }) {
        return Err(ExportError::BlockBoundary);
    }
    if stretches
        .iter()
        .any(|stretch| stretch.start_secs % 3 != 0 || stretch.end_secs % 3 != 0)
    {
        return Err(ExportError::DurationPrecision);
    }
    let ftp = match power {
        Power::Percent => None,
        Power::Watts(ftp) => Some(ftp.ok_or(ExportError::FtpNeeded)?),
    };
    let name = header_name(&workout.name);
    let column = match ftp {
        None => "MINUTES PERCENT\n".to_owned(),
        Some(ftp) => format!("FTP = {}\nMINUTES WATTS\n", ftp.watts()),
    };
    let mut text = format!(
        "[COURSE HEADER]\nVERSION = 2\nUNITS = ENGLISH\nDESCRIPTION = {name}\nFILE NAME = {name}.{}\n",
        format.extension()
    );
    text.push_str(&column);
    text.push_str("[END COURSE HEADER]\n[COURSE DATA]\n");
    for (secs, percent) in points(&stretches) {
        let power = match ftp {
            None => format!("{percent}.00"),
            Some(ftp) => {
                let hundredths = u64::from(ftp.watts()) * u64::from(percent);
                if hundredths % 100 == 0 {
                    (hundredths / 100).to_string()
                } else {
                    format!("{}.{:02}", hundredths / 100, hundredths % 100)
                }
            }
        };
        text.push_str(&format!("{}\t{power}\n", minutes(secs)));
    }
    text.push_str("[END COURSE DATA]\n");
    Ok(text)
}

/// Every stretch of `workout` in order, with the repetitions of intervals expanded into work and rest, and each pattern expanded into its parts in every repetition. A rest of 0 seconds is left out.
fn stretches(workout: &Workout) -> Result<Vec<Stretch>, ExportError> {
    let mut stretches = Vec::new();
    let mut at = 0;
    for block in &workout.blocks {
        match block.clone() {
            Block::Step { step } => {
                let (start, end) = match step.target {
                    StepTarget::Power {
                        target: PowerTarget::Percent { percent },
                    } => (percent, percent),
                    StepTarget::Ramp {
                        start_percent,
                        end_percent,
                    } => (start_percent, end_percent),
                    _ => unreachable!("export_workout validates the step target"),
                };
                push(&mut stretches, &mut at, step.duration_secs, start, end);
            }
            Block::Repeat { .. } => return Err(ExportError::Repeat),
            Block::Steady {
                target_percent,
                duration_secs,
                ..
            } => push(
                &mut stretches,
                &mut at,
                duration_secs,
                target_percent,
                target_percent,
            ),
            Block::Ramp {
                start_percent,
                end_percent,
                duration_secs,
                ..
            } => push(
                &mut stretches,
                &mut at,
                duration_secs,
                start_percent,
                end_percent,
            ),
            Block::SteppedRamp {
                start_percent,
                end_percent,
                steps,
                step_secs,
            } => {
                for index in 0..steps {
                    let percent = stepped_level(start_percent, end_percent, steps, index);
                    push(&mut stretches, &mut at, step_secs, percent, percent);
                }
            }
            Block::Intervals {
                repetitions,
                work_percent,
                work_secs,
                rest_percent,
                rest_secs,
            } => {
                for _ in 0..repetitions {
                    push(
                        &mut stretches,
                        &mut at,
                        work_secs,
                        work_percent,
                        work_percent,
                    );
                    if rest_secs > 0 {
                        push(
                            &mut stretches,
                            &mut at,
                            rest_secs,
                            rest_percent,
                            rest_percent,
                        );
                    }
                }
            }
            Block::Pattern { repetitions, parts } => {
                for _ in 0..repetitions {
                    for part in parts.as_slice() {
                        let percent = part.target_percent;
                        push(
                            &mut stretches,
                            &mut at,
                            part.duration_secs,
                            percent,
                            percent,
                        );
                    }
                }
            }
            Block::FreeRide { .. } => return Err(ExportError::FreeRideBlock),
        }
    }
    Ok(stretches)
}

/// Adds a stretch of `secs` seconds after the time `at`, and moves `at` to its end.
fn push(
    stretches: &mut Vec<Stretch>,
    at: &mut u64,
    secs: u32,
    start_percent: u32,
    end_percent: u32,
) {
    let start_secs = *at;
    *at += u64::from(secs);
    stretches.push(Stretch {
        start_secs,
        end_secs: *at,
        start_percent,
        end_percent,
    });
}

/// The points of the stretches in order: where each one starts and where it ends. A start that is the same time and power as the end before it is the same point, so it is written once. Where the power changes at one time, both points are kept, which is a step.
fn points(stretches: &[Stretch]) -> Vec<(u64, u32)> {
    let mut points: Vec<(u64, u32)> = Vec::new();
    for stretch in stretches {
        let start = (stretch.start_secs, stretch.start_percent);
        if points.last() != Some(&start) {
            points.push(start);
        }
        points.push((stretch.end_secs, stretch.end_percent));
    }
    points
}

/// A time in seconds as minutes with two decimals, rounded half up to the hundredth of a minute. The arithmetic stays in whole numbers.
fn minutes(secs: u64) -> String {
    let hundredths = (secs * 100 + 30) / 60;
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}

/// The name as the header writes it: tabs and line breaks become spaces, so each header line stays one line.
fn header_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if matches!(c, '\t' | '\r' | '\n') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Reads an MRC or ERG file. An ERG file needs the rider's FTP, because its power is in watts. `fallback_name` names the workout when the file gives no name.
pub(super) fn read(
    text: &str,
    fallback_name: &str,
    power: Power,
) -> Result<ImportedWorkout, ImportError> {
    if text.len() > MAX_FILE_BYTES {
        return Err(ImportError::TooLarge);
    }
    let ftp = match power {
        Power::Percent => None,
        Power::Watts(ftp) => Some(ftp.ok_or(ImportError::FtpNeeded)?),
    };
    let parsed = parse(text, power)?;
    if parsed.points.len() < 2 {
        return Err(ImportError::TooFewPoints);
    }
    if parsed.points[0].0 != Fixed(0) {
        return Err(ImportError::Unrepresentable {
            reason: "The first point does not start at zero.".to_owned(),
        });
    }
    if parsed
        .points
        .iter()
        .any(|(time, _)| time.0 * 60 % SCALE != 0)
    {
        return Err(ImportError::Unrepresentable {
            reason: "A duration is not a whole number of seconds.".to_owned(),
        });
    }
    if parsed.points.iter().any(|(_, value)| match ftp {
        None => value.0 % SCALE != 0,
        Some(ftp) => value.0 * 100 % (SCALE * u128::from(ftp.watts())) != 0,
    }) {
        return Err(ImportError::Unrepresentable {
            reason: "A power target is not a whole percent of FTP.".to_owned(),
        });
    }
    let mut notes = Vec::new();
    let file_stem = parsed.file_name.as_deref().map(file_stem);
    let given = [parsed.description.as_deref(), file_stem]
        .into_iter()
        .flatten()
        .find(|name| !name.trim().is_empty())
        .unwrap_or("");
    let name = imported_name(given, fallback_name, &mut notes);
    if parsed.sections_dropped > 0 {
        notes.push(ImportNote::SectionsDropped(parsed.sections_dropped));
    }
    if parsed.lines_dropped > 0 {
        notes.push(ImportNote::LinesDropped(parsed.lines_dropped));
    }
    if let Some(ftp) = ftp {
        notes.push(ImportNote::WattsConverted(ftp.watts()));
        if let Some(file_ftp) = parsed
            .header_ftp
            .filter(|file_ftp| *file_ftp != ftp.watts())
        {
            notes.push(ImportNote::FtpDiffers(file_ftp));
        }
    }

    // A point that goes back in time is left out, and so is the segment it would start.
    let mut kept: Vec<(Fixed, Fixed)> = Vec::new();
    let mut backwards = 0;
    for (minutes, power) in parsed.points {
        match kept.last() {
            Some(&(last, _)) if minutes < last => backwards += 1,
            _ => kept.push((minutes, power)),
        }
    }
    if backwards > 0 {
        notes.push(ImportNote::PointsDropped(backwards));
    }

    let mut clamped = 0;
    let points: Vec<(Fixed, u32)> = kept
        .into_iter()
        .map(|(minutes, power)| {
            let raw = match ftp {
                None => power.round(),
                Some(ftp) => power.percent_of(ftp.watts()),
            };
            let percent = raw.clamp(
                u128::from(TARGET_PERCENT_MIN),
                u128::from(TARGET_PERCENT_MAX),
            );
            if percent != raw {
                clamped += 1;
            }
            (
                minutes,
                u32::try_from(percent).unwrap_or(TARGET_PERCENT_MAX),
            )
        })
        .collect();
    if clamped > 0 {
        notes.push(ImportNote::PowerClamped(clamped));
    }

    let spans = spans(&points, &mut notes);
    let mut workout = Workout::new(&name)?;
    let blocks = spans
        .into_iter()
        .map(|span| span.block())
        .collect::<Result<Vec<Block>, _>>()?;
    let total = blocks.len();
    let mut too_long = 0;
    for (index, block) in blocks.into_iter().enumerate() {
        // Every block was checked as it was made, so the only error that adding one can give is that the workout would pass six hours.
        if workout.add_block(block).is_err() {
            too_long = total - index;
            break;
        }
    }
    if too_long > 0 {
        notes.push(ImportNote::TooLongDropped(too_long));
    }
    if workout.blocks.is_empty() {
        return Err(ImportError::NoBlocks);
    }
    Ok(ImportedWorkout { workout, notes })
}

/// The part of a file name before its last dot, which is the name a file gives its workout when the file has no DESCRIPTION.
fn file_stem(file_name: &str) -> &str {
    file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem)
}

/// A stretch of a workout at one power, or a ramp from one power to another, in whole seconds.
#[derive(Debug, Clone, Copy)]
struct Span {
    start_percent: u32,
    end_percent: u32,
    secs: u32,
}

impl Span {
    /// The block this span becomes: a steady block when the power does not change, otherwise a ramp.
    fn block(self) -> Result<Block, crate::LimitError> {
        if self.start_percent == self.end_percent {
            Block::steady(self.start_percent, self.secs)
        } else {
            Block::ramp(self.start_percent, self.end_percent, self.secs)
        }
    }
}

/// The spans between consecutive points, in order. A step, where two points share a time, has no span. A span that rounds to no whole second is left out and counted. A span over six hours is held at six hours and counted. A span at the same power as the steady span before it is added to that span, unless the result would be over six hours.
fn spans(points: &[(Fixed, u32)], notes: &mut Vec<ImportNote>) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut short = 0;
    let mut long = 0;
    for pair in points.windows(2) {
        let ((from, from_percent), (to, to_percent)) = (pair[0], pair[1]);
        if to == from {
            continue;
        }
        let secs = Fixed(to.0 - from.0).seconds();
        if secs == 0 {
            short += 1;
            continue;
        }
        let secs = if secs > u128::from(BLOCK_SECS_MAX) {
            long += 1;
            BLOCK_SECS_MAX
        } else {
            u32::try_from(secs).unwrap_or(BLOCK_SECS_MAX)
        };
        match spans.last_mut() {
            Some(last)
                if from_percent == to_percent
                    && last.start_percent == from_percent
                    && last.end_percent == from_percent
                    && last.secs + secs <= BLOCK_SECS_MAX =>
            {
                last.secs += secs;
            }
            _ => spans.push(Span {
                start_percent: from_percent,
                end_percent: to_percent,
                secs,
            }),
        }
    }
    if short > 0 {
        notes.push(ImportNote::ShortSegmentsDropped(short));
    }
    if long > 0 {
        notes.push(ImportNote::DurationClamped(long));
    }
    spans
}

/// A decimal number as a whole number of 10^-18, so that rounding and comparing are exact. A number with more than 18 digits is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Fixed(u128);

/// One whole unit in the fixed-point number, which is 10^18.
const SCALE: u128 = 1_000_000_000_000_000_000;

impl Fixed {
    /// The number that `token` writes, such as `50`, `50.5` or `0.025`, or None when it is not a plain decimal number.
    fn parse(token: &str) -> Option<Self> {
        let (whole, fraction) = token.split_once('.').unwrap_or((token, ""));
        let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        if !digits(whole) || !digits(fraction) || (whole.is_empty() && fraction.is_empty()) {
            return None;
        }
        let whole = whole.trim_start_matches('0');
        if whole.len() + fraction.len() > 18 {
            return None;
        }
        let whole: u128 = if whole.is_empty() {
            0
        } else {
            whole.parse().ok()?
        };
        let fraction: u128 = if fraction.is_empty() {
            0
        } else {
            format!("{fraction:0<18}").parse().ok()?
        };
        Some(Self(whole * SCALE + fraction))
    }

    /// The number rounded half up to a whole number.
    fn round(self) -> u128 {
        (2 * self.0 + SCALE) / (2 * SCALE)
    }

    /// The whole seconds in this many minutes, rounded half up to the second.
    fn seconds(self) -> u128 {
        (2 * self.0 * 60 + SCALE) / (2 * SCALE)
    }

    /// The percent of `ftp` watts that this many watts is, rounded half up to a whole percent.
    fn percent_of(self, ftp: u32) -> u128 {
        let ftp = u128::from(ftp);
        (2 * self.0 * 100 + SCALE * ftp) / (2 * SCALE * ftp)
    }
}

/// What a file holds once it is read: the names and FTP it gives, its points in file order as (minutes, power), and what was left out.
#[derive(Debug, Default)]
struct Parsed {
    description: Option<String>,
    file_name: Option<String>,
    header_ftp: Option<u32>,
    points: Vec<(Fixed, Fixed)>,
    sections_dropped: usize,
    lines_dropped: usize,
}

/// Whether the lines being read are in a section that Flywheel reads, or in one it skips.
#[derive(Debug, PartialEq, Eq)]
enum Section {
    Known,
    /// The name of an unknown section, whose lines are skipped up to its `[END ...]` line.
    Unknown(String),
}

/// Reads the lines of a file into what it holds. A `KEY = value` line is a header line, a line of two numbers is a point, and a line that starts with `;` is a comment. Blank lines and the `MINUTES PERCENT` or `MINUTES WATTS` column line are skipped. A number with a decimal comma is an error, and any other line that is not read is left out and counted.
fn parse(text: &str, power: Power) -> Result<Parsed, ImportError> {
    let mut parsed = Parsed::default();
    let mut section = Section::Known;
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            let name = name.trim().to_ascii_uppercase();
            section = match section {
                Section::Unknown(open) if name == format!("END {open}") => Section::Known,
                Section::Unknown(open) => Section::Unknown(open),
                Section::Known
                    if name.starts_with("END ")
                        || name == "COURSE HEADER"
                        || name == "COURSE DATA" =>
                {
                    Section::Known
                }
                Section::Known => {
                    parsed.sections_dropped += 1;
                    Section::Unknown(name)
                }
            };
            continue;
        }
        if matches!(section, Section::Unknown(_)) {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let value = value.trim();
            match key.trim().to_ascii_uppercase().as_str() {
                "DESCRIPTION" => {
                    parsed.description.get_or_insert_with(|| value.to_owned());
                }
                "FILE NAME" => {
                    parsed.file_name.get_or_insert_with(|| value.to_owned());
                }
                "FTP" => parsed.header_ftp = parsed.header_ftp.or(value.parse().ok()),
                "VERSION" | "UNITS" | "COMMENT" => {}
                _ => parsed.lines_dropped += 1,
            }
            continue;
        }
        let tokens: Vec<&str> = line
            .split(['\t', ' '])
            .filter(|token| !token.is_empty())
            .collect();
        if let [minutes, unit] = tokens.as_slice()
            && minutes.eq_ignore_ascii_case("MINUTES")
            && ((unit.eq_ignore_ascii_case("WATTS") && matches!(power, Power::Percent))
                || (unit.eq_ignore_ascii_case("PERCENT") && matches!(power, Power::Watts(_))))
        {
            return Err(ImportError::Unrepresentable {
                reason: "The power unit does not match the selected file format.".to_owned(),
            });
        }
        if let [minutes, power] = tokens.as_slice() {
            if let (Some(minutes), Some(power)) = (Fixed::parse(minutes), Fixed::parse(power)) {
                parsed.points.push((minutes, power));
                continue;
            }
            if is_decimal_comma(minutes) || is_decimal_comma(power) {
                return Err(ImportError::DecimalComma { line: index + 1 });
            }
        }
        if !is_column_line(&tokens) {
            parsed.lines_dropped += 1;
        }
    }
    Ok(parsed)
}

/// Whether a token is a number written with a decimal comma, such as `0,50`.
fn is_decimal_comma(token: &str) -> bool {
    token.contains(',') && Fixed::parse(&token.replace(',', ".")).is_some()
}

/// Whether the tokens are the column line of an MRC or ERG file, `MINUTES PERCENT` or `MINUTES WATTS`.
fn is_column_line(tokens: &[&str]) -> bool {
    matches!(tokens, [minutes, unit]
        if minutes.eq_ignore_ascii_case("MINUTES")
            && (unit.eq_ignore_ascii_case("PERCENT") || unit.eq_ignore_ascii_case("WATTS")))
}
