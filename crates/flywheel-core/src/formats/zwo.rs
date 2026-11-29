//! Zwift's `.zwo` workout files. A block of a workout becomes one element of the `<workout>` list, and power is written as a fraction of FTP, so 55 percent is `0.55`.

use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer, XmlVersion};

use super::{ImportError, ImportNote, ImportedWorkout, MAX_FILE_BYTES, imported_name};
use crate::{
    BLOCK_SECS_MAX, BLOCK_SECS_MIN, Block, PowerTarget, Purpose, REPETITIONS_MAX, REPETITIONS_MIN,
    StepTarget, TARGET_PERCENT_MAX, TARGET_PERCENT_MIN, Workout, WorkoutStep, stepped_level,
};

/// The most elements a file may nest. A Zwift file nests four deep, so this only stops a garbage file from running the reader on.
const MAX_DEPTH: usize = 32;

/// Writes `workout` as the text of a `.zwo` file, with a trailing newline.
pub(super) fn write(workout: &Workout) -> String {
    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
    emit(
        &mut writer,
        Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)),
    );
    emit(&mut writer, Event::Start(BytesStart::new("workout_file")));
    text_element(&mut writer, "name", &workout.name);
    if !workout.description.is_empty() {
        text_element(&mut writer, "description", &workout.description);
    }
    text_element(&mut writer, "sportType", "bike");
    emit(&mut writer, Event::Start(BytesStart::new("workout")));
    for block in &workout.blocks {
        write_block(&mut writer, block.clone());
    }
    emit(&mut writer, Event::End(BytesEnd::new("workout")));
    emit(&mut writer, Event::End(BytesEnd::new("workout_file")));
    let mut text = String::from_utf8(writer.into_inner()).unwrap_or_default();
    text.push('\n');
    text
}

/// Writes one block as its element. A steady block is a `SteadyState`.
fn write_block(writer: &mut Writer<Vec<u8>>, block: Block) {
    match block {
        Block::Step { step } => {
            let duration = step.duration_secs.to_string();
            let cadence = step.cadence_target.map(|value| value.to_string());
            match step.target {
                StepTarget::FreeRide => {
                    let mut element = BytesStart::new("FreeRide");
                    element.push_attribute(("Duration", duration.as_str()));
                    if let Some(ref cadence) = cadence {
                        element.push_attribute(("Cadence", cadence.as_str()));
                    }
                    emit(writer, Event::Empty(element));
                }
                StepTarget::Power {
                    target: PowerTarget::Percent { percent },
                } => {
                    let power = percent_fraction(percent);
                    let mut element = BytesStart::new("SteadyState");
                    element.push_attribute(("Duration", duration.as_str()));
                    element.push_attribute(("Power", power.as_str()));
                    if let Some(ref cadence) = cadence {
                        element.push_attribute(("Cadence", cadence.as_str()));
                    }
                    emit(writer, Event::Empty(element));
                }
                StepTarget::Ramp {
                    start_percent,
                    end_percent,
                } => {
                    let low = percent_fraction(start_percent);
                    let high = percent_fraction(end_percent);
                    let element_name = match step.name.as_str() {
                        "Warm-up" => "Warmup",
                        "Cool-down" => "Cooldown",
                        _ => "Ramp",
                    };
                    let mut element = BytesStart::new(element_name);
                    element.push_attribute(("Duration", duration.as_str()));
                    element.push_attribute(("PowerLow", low.as_str()));
                    element.push_attribute(("PowerHigh", high.as_str()));
                    if let Some(ref cadence) = cadence {
                        element.push_attribute(("Cadence", cadence.as_str()));
                    }
                    emit(writer, Event::Empty(element));
                }
                _ => unreachable!("export_workout validates the step target"),
            }
        }
        Block::Repeat { repetitions, steps } => {
            let [first, second] = steps.as_slice() else {
                unreachable!("export_workout validates repeat blocks")
            };
            let (
                StepTarget::Power {
                    target:
                        PowerTarget::Percent {
                            percent: work_percent,
                        },
                },
                StepTarget::Power {
                    target:
                        PowerTarget::Percent {
                            percent: rest_percent,
                        },
                },
            ) = (&first.target, &second.target)
            else {
                unreachable!("export_workout validates repeat targets")
            };
            write_block(
                writer,
                Block::Intervals {
                    repetitions,
                    work_percent: *work_percent,
                    work_secs: first.duration_secs,
                    rest_percent: *rest_percent,
                    rest_secs: second.duration_secs,
                },
            );
        }
        Block::Steady {
            target_percent,
            duration_secs,
            ..
        } => steady_state(writer, duration_secs, target_percent),
        Block::Ramp {
            start_percent,
            end_percent,
            duration_secs,
            purpose,
        } => {
            // PowerLow is the start and PowerHigh the end, regardless of direction.
            let element = match purpose {
                Some(Purpose::WarmUp) => "Warmup",
                Some(Purpose::CoolDown) => "Cooldown",
                _ => "Ramp",
            };
            let duration = duration_secs.to_string();
            let power_low = percent_fraction(start_percent);
            let power_high = percent_fraction(end_percent);
            emit(
                writer,
                Event::Empty(BytesStart::new(element).with_attributes([
                    ("Duration", duration.as_str()),
                    ("PowerLow", power_low.as_str()),
                    ("PowerHigh", power_high.as_str()),
                ])),
            );
        }
        Block::Intervals {
            repetitions,
            work_percent,
            work_secs,
            rest_percent,
            rest_secs,
        } => {
            let repeat = repetitions.to_string();
            let on_duration = work_secs.to_string();
            let off_duration = rest_secs.to_string();
            let on_power = percent_fraction(work_percent);
            let off_power = percent_fraction(rest_percent);
            emit(
                writer,
                Event::Empty(BytesStart::new("IntervalsT").with_attributes([
                    ("Repeat", repeat.as_str()),
                    ("OnDuration", on_duration.as_str()),
                    ("OffDuration", off_duration.as_str()),
                    ("OnPower", on_power.as_str()),
                    ("OffPower", off_power.as_str()),
                ])),
            );
        }
        Block::SteppedRamp {
            start_percent,
            end_percent,
            steps,
            step_secs,
        } => {
            for index in 0..steps {
                let percent = stepped_level(start_percent, end_percent, steps, index);
                steady_state(writer, step_secs, percent);
            }
        }
        Block::Pattern { repetitions, parts } => {
            // Zwift has no element for a pattern, so each part is written as a steady state, once for every repetition, in the order the parts are ridden.
            for _ in 0..repetitions {
                for part in parts.as_slice() {
                    steady_state(writer, part.duration_secs, part.target_percent);
                }
            }
        }
        Block::FreeRide { duration_secs } => {
            let duration = duration_secs.to_string();
            emit(
                writer,
                Event::Empty(
                    BytesStart::new("FreeRide").with_attributes([("Duration", duration.as_str())]),
                ),
            );
        }
    }
}

/// Writes a percent of FTP as Zwift's fraction: 55 is `0.55`, 50 is `0.5`, 100 is `1`, and 105 is `1.05`.
fn percent_fraction(percent: u32) -> String {
    let whole = percent / 100;
    let hundredths = percent % 100;
    if hundredths == 0 {
        whole.to_string()
    } else if hundredths.is_multiple_of(10) {
        format!("{whole}.{}", hundredths / 10)
    } else {
        format!("{whole}.{hundredths:02}")
    }
}

/// Writes one `SteadyState` element that holds `target_percent` of FTP for `duration_secs` seconds.
fn steady_state(writer: &mut Writer<Vec<u8>>, duration_secs: u32, target_percent: u32) {
    let duration = duration_secs.to_string();
    let power = percent_fraction(target_percent);
    emit(
        writer,
        Event::Empty(
            BytesStart::new("SteadyState")
                .with_attributes([("Duration", duration.as_str()), ("Power", power.as_str())]),
        ),
    );
}

/// Writes `<name>text</name>`, with the text escaped.
fn text_element(writer: &mut Writer<Vec<u8>>, name: &str, text: &str) {
    emit(writer, Event::Start(BytesStart::new(name)));
    emit(writer, Event::Text(BytesText::new(text)));
    emit(writer, Event::End(BytesEnd::new(name)));
}

/// Writes one event into the buffer. Writing into a Vec does not fail, so an error here has no meaning and is left out of the text.
fn emit(writer: &mut Writer<Vec<u8>>, event: Event<'_>) {
    let _ = writer.write_event(event);
}

/// An element of a parsed file: its name, its attributes, the text directly inside it, and the elements inside it.
#[derive(Debug, Default)]
struct Node {
    name: String,
    attributes: Vec<(String, String)>,
    text: String,
    children: Vec<Node>,
}

/// Why an element gave no block. A text event is counted apart from the other elements that are dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Skip {
    Dropped,
    TooLong,
    Text,
}

/// How many values or elements of a file were changed or left out, by kind. A block that is dropped takes none of its counts with it.
#[derive(Debug, Default)]
struct Tally {
    power: usize,
    duration: usize,
    repetitions: usize,
    cadence: usize,
    text: usize,
    dropped: usize,
    too_long: usize,
}

impl Tally {
    /// Adds the counts of `other`, which was for a block that was kept.
    fn absorb(&mut self, other: &Tally) {
        self.power += other.power;
        self.duration += other.duration;
        self.repetitions += other.repetitions;
        self.cadence += other.cadence;
    }

    /// The notes for the counts that are above zero, in the order the summary shows them.
    fn push_notes(&self, notes: &mut Vec<ImportNote>) {
        if self.power > 0 {
            notes.push(ImportNote::PowerClamped(self.power));
        }
        if self.duration > 0 {
            notes.push(ImportNote::DurationClamped(self.duration));
        }
        if self.repetitions > 0 {
            notes.push(ImportNote::RepetitionsClamped(self.repetitions));
        }
        if self.cadence > 0 {
            notes.push(ImportNote::CadenceDropped(self.cadence));
        }
        if self.text > 0 {
            notes.push(ImportNote::TextDropped(self.text));
        }
        if self.dropped > 0 {
            notes.push(ImportNote::ElementsDropped(self.dropped));
        }
        if self.too_long > 0 {
            notes.push(ImportNote::TooLongDropped(self.too_long));
        }
    }
}

/// Reads the text of a `.zwo` file. The name the file gives is used, or `fallback_name` when it gives none.
pub(super) fn read(text: &str, fallback_name: &str) -> Result<ImportedWorkout, ImportError> {
    if text.len() > MAX_FILE_BYTES {
        return Err(ImportError::TooLarge);
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let root = parse_document(text)?;
    if root.name != "workout_file" {
        return Err(ImportError::WrongRoot);
    }
    if root
        .children
        .iter()
        .filter(|child| child.name == "workout")
        .count()
        > 1
    {
        return Err(ImportError::Unrepresentable {
            reason: "The file contains multiple workouts.".to_owned(),
        });
    }
    let sport = child_text(&root, "sportType");
    if !sport.is_empty() && !sport.eq_ignore_ascii_case("bike") {
        return Err(ImportError::Unrepresentable {
            reason: "The workout's sport is not cycling.".to_owned(),
        });
    }
    let mut notes = Vec::new();
    let name = imported_name(&child_text(&root, "name"), fallback_name, &mut notes);

    let mut tally = Tally::default();
    let mut blocks = Vec::new();
    for workout in root.children.iter().filter(|child| child.name == "workout") {
        for element in &workout.children {
            if has_unknown_setting(element) {
                return Err(ImportError::Unrepresentable {
                    reason: "A block has an unrecognized setting.".to_owned(),
                });
            }
            if element.attributes.iter().any(|(key, value)| {
                matches!(
                    key.as_str(),
                    "Power" | "PowerLow" | "PowerHigh" | "OnPower" | "OffPower"
                ) && has_nonzero_extra_digits(value, 2)
            }) {
                return Err(ImportError::Unrepresentable {
                    reason: "A power target is not a whole percent of FTP.".to_owned(),
                });
            }
            if element.attributes.iter().any(|(key, value)| {
                matches!(key.as_str(), "Duration" | "OnDuration" | "OffDuration")
                    && has_nonzero_extra_digits(value, 0)
            }) {
                return Err(ImportError::Unrepresentable {
                    reason: "A duration is not a whole number of seconds.".to_owned(),
                });
            }
            if element
                .attributes
                .iter()
                .any(|(key, value)| key == "Repeat" && has_nonzero_extra_digits(value, 0))
            {
                return Err(ImportError::Unrepresentable {
                    reason: "A repeat count is not a whole number.".to_owned(),
                });
            }
            match read_element(element, &mut tally) {
                Ok(block) => blocks.push(block),
                Err(Skip::Dropped) => tally.dropped += 1,
                Err(Skip::TooLong) => tally.too_long += 1,
                Err(Skip::Text) => tally.text += 1,
            }
        }
    }
    if blocks.is_empty() {
        return Err(ImportError::NoBlocks);
    }

    let mut workout = Workout::new(&name)?;
    workout.set_description(&child_text(&root, "description"));
    for (index, block) in blocks.iter().enumerate() {
        if workout.add_block(block.clone()).is_err() {
            tally.too_long += blocks.len() - index;
            break;
        }
    }
    tally.push_notes(&mut notes);
    Ok(ImportedWorkout { workout, notes })
}

/// Whether a decimal has non-zero digits beyond the precision the model holds.
fn has_nonzero_extra_digits(value: &str, precision: usize) -> bool {
    value
        .trim()
        .split_once('.')
        .is_some_and(|(_, fraction)| fraction.bytes().skip(precision).any(|digit| digit != b'0'))
}

/// Whether a known workout element has a setting the reader cannot preserve.
fn has_unknown_setting(element: &Node) -> bool {
    let allowed: &[&str] = match element.name.as_str() {
        "SteadyState" | "SolidState" => &["Duration", "Power"],
        "Warmup" | "Cooldown" | "Ramp" => &["Duration", "PowerLow", "PowerHigh"],
        "IntervalsT" => &["Repeat", "OnDuration", "OffDuration", "OnPower", "OffPower"],
        "FreeRide" => &["Duration"],
        _ => return false,
    };
    element
        .attributes
        .iter()
        .any(|(key, _)| !allowed.contains(&key.as_str()) && !key.starts_with("Cadence"))
}

/// Reads one element of a workout into its block. A text event is only counted, and the children of a block element are counted as text events or as dropped elements.
fn read_element(element: &Node, tally: &mut Tally) -> Result<Block, Skip> {
    if element.name == "textevent" {
        return Err(Skip::Text);
    }
    let mut local = Tally::default();
    let block = match element.name.as_str() {
        "SteadyState" | "SolidState" => steady(element, &mut local),
        "Warmup" | "Cooldown" | "Ramp" => ramp(element, "PowerLow", "PowerHigh", &mut local),
        "IntervalsT" => intervals(element, &mut local),
        "FreeRide" => free_ride(element, &mut local),
        _ => return Err(Skip::Dropped),
    };
    for child in &element.children {
        if child.name == "textevent" {
            tally.text += 1;
        } else {
            tally.dropped += 1;
        }
    }
    let mut block = block?;
    let cadence_settings: Vec<_> = element
        .attributes
        .iter()
        .filter(|(key, _)| key.starts_with("Cadence"))
        .collect();
    if !cadence_settings.is_empty() {
        if let [(key, value)] = cadence_settings.as_slice()
            && key == "Cadence"
            && !has_nonzero_extra_digits(value, 0)
            && let Some(cadence) = round_half_up(value, 0)
            && let Ok(cadence) = u32::try_from(cadence)
            && cadence > 0
        {
            let step_target = match &block {
                Block::Steady {
                    target_percent,
                    duration_secs,
                    ..
                } => Some((
                    StepTarget::Power {
                        target: PowerTarget::percent(*target_percent).map_err(|_| Skip::Dropped)?,
                    },
                    *duration_secs,
                )),
                Block::Ramp {
                    start_percent,
                    end_percent,
                    duration_secs,
                    ..
                } => Some((
                    StepTarget::Ramp {
                        start_percent: *start_percent,
                        end_percent: *end_percent,
                    },
                    *duration_secs,
                )),
                Block::FreeRide { duration_secs } => Some((StepTarget::FreeRide, *duration_secs)),
                _ => None,
            };
            if let Some((target, duration)) = step_target {
                let name = match &block {
                    Block::FreeRide { .. } => "Free ride",
                    Block::Steady { .. } => "Step",
                    Block::Ramp { .. } => block.purpose().map_or("Ramp", Purpose::label),
                    _ => "",
                };
                let mut step =
                    WorkoutStep::new(name, target, duration).map_err(|_| Skip::Dropped)?;
                step.cadence_target = Some(cadence);
                block = Block::step(step).map_err(|_| Skip::Dropped)?;
            } else {
                local.cadence += 1;
            }
        } else {
            local.cadence += 1;
        }
    }
    tally.absorb(&local);
    Ok(block)
}

/// A steady block from its `Power` and `Duration`.
fn steady(element: &Node, tally: &mut Tally) -> Result<Block, Skip> {
    let target = percent(element, "Power", tally)?;
    let secs = seconds(element, "Duration", BLOCK_SECS_MIN, tally)?;
    Block::steady(target, secs).map_err(|_| Skip::Dropped)
}

/// A ramp block. `start` and `end` name the attributes of its two ends. A missing end is the start, so the ramp is flat.
fn ramp(element: &Node, start: &str, end: &str, tally: &mut Tally) -> Result<Block, Skip> {
    let start_percent = percent(element, start, tally)?;
    let end_percent = if attribute(element, end).is_some() {
        percent(element, end, tally)?
    } else {
        start_percent
    };
    let secs = seconds(element, "Duration", BLOCK_SECS_MIN, tally)?;
    match element.name.as_str() {
        "Warmup" => Block::labelled_ramp(Purpose::WarmUp, start_percent, end_percent, secs),
        "Cooldown" => Block::labelled_ramp(Purpose::CoolDown, start_percent, end_percent, secs),
        _ => Block::ramp(start_percent, end_percent, secs),
    }
    .map_err(|_| Skip::Dropped)
}

/// An intervals block. A missing `Repeat` means one repetition. Repetitions are shortened to what fits in six hours, and a single repetition that does not fit is too long.
fn intervals(element: &Node, tally: &mut Tally) -> Result<Block, Skip> {
    let repeat = if attribute(element, "Repeat").is_some() {
        decimal(element, "Repeat", 0)?
    } else {
        1
    };
    let work_percent = percent(element, "OnPower", tally)?;
    let work_secs = seconds(element, "OnDuration", BLOCK_SECS_MIN, tally)?;
    let rest_percent = percent(element, "OffPower", tally)?;
    let rest_secs = seconds(element, "OffDuration", 0, tally)?;
    let one_repetition = u64::from(work_secs) + u64::from(rest_secs);
    let fitting = u64::from(BLOCK_SECS_MAX) / one_repetition;
    if fitting == 0 {
        return Err(Skip::TooLong);
    }
    let repetitions = repeat
        .clamp(u64::from(REPETITIONS_MIN), u64::from(REPETITIONS_MAX))
        .min(fitting);
    if repetitions != repeat {
        tally.repetitions += 1;
    }
    let repetitions = u32::try_from(repetitions).map_err(|_| Skip::Dropped)?;
    Block::intervals(
        repetitions,
        work_percent,
        work_secs,
        rest_percent,
        rest_secs,
    )
    .map_err(|_| Skip::Dropped)
}

/// A free-ride block from its `Duration`.
fn free_ride(element: &Node, tally: &mut Tally) -> Result<Block, Skip> {
    let secs = seconds(element, "Duration", BLOCK_SECS_MIN, tally)?;
    Block::free_ride(secs).map_err(|_| Skip::Dropped)
}

/// A percent of FTP from the attribute `name`, as a whole percent. A value outside 1 to 300 is held at the nearest limit and counted.
fn percent(element: &Node, name: &str, tally: &mut Tally) -> Result<u32, Skip> {
    let raw = decimal(element, name, 2)?;
    let clamped = raw.clamp(u64::from(TARGET_PERCENT_MIN), u64::from(TARGET_PERCENT_MAX));
    if clamped != raw {
        tally.power += 1;
    }
    u32::try_from(clamped).map_err(|_| Skip::Dropped)
}

/// A duration in seconds from the attribute `name`, rounded half up. A value outside the block limits is held at the nearest limit, where `min` is the least it may be, and counted.
fn seconds(element: &Node, name: &str, min: u32, tally: &mut Tally) -> Result<u32, Skip> {
    let raw = decimal(element, name, 0)?;
    let clamped = raw.clamp(u64::from(min), u64::from(BLOCK_SECS_MAX));
    if clamped != raw {
        tally.duration += 1;
    }
    u32::try_from(clamped).map_err(|_| Skip::Dropped)
}

/// A number from the attribute `name`, rounded half up to `digits` decimal places and then scaled to a whole number. A missing or unreadable value drops the element.
fn decimal(element: &Node, name: &str, digits: u32) -> Result<u64, Skip> {
    let text = attribute(element, name).ok_or(Skip::Dropped)?;
    round_half_up(text, digits).ok_or(Skip::Dropped)
}

/// The value of attribute `name` on the element, if it has it.
fn attribute<'a>(element: &'a Node, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// The trimmed text of the first child element called `name`, or an empty text when there is none.
fn child_text(node: &Node, name: &str) -> String {
    node.children
        .iter()
        .find(|child| child.name == name)
        .map(|child| child.text.trim().to_string())
        .unwrap_or_default()
}

/// Reads a plain decimal such as `0.755` as a whole number of `10^digits` units, rounded half up. The digits are read as digits, so no float rounding can move a half: `0.755` with two digits is 76, and `1.005` is 101. Only digits and one point are allowed.
fn round_half_up(text: &str, digits: u32) -> Option<u64> {
    let text = text.trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    if !whole
        .bytes()
        .chain(fraction.bytes())
        .all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let whole = whole.bytes().fold(0u64, |acc, byte| {
        acc.saturating_mul(10)
            .saturating_add(u64::from(byte - b'0'))
    });
    let mut fraction_digits = fraction.bytes().map(|byte| u64::from(byte - b'0'));
    let mut kept = 0u64;
    for _ in 0..digits {
        kept = kept * 10 + fraction_digits.next().unwrap_or(0);
    }
    let round_up = u64::from(fraction_digits.next().unwrap_or(0) >= 5);
    Some(
        whole
            .saturating_mul(10u64.pow(digits))
            .saturating_add(kept)
            .saturating_add(round_up),
    )
}

/// Reads the whole document into a tree. A DOCTYPE is refused, so no entity it declares is ever read, and the five predefined entities and character references are the only ones resolved.
fn parse_document(text: &str) -> Result<Node, ImportError> {
    let mut reader = Reader::from_str(text);
    // The bottom of this stack is a document node, which holds the root element.
    let mut open = vec![Node::default()];
    loop {
        match reader.read_event().map_err(|_| ImportError::NotXml)? {
            Event::Start(start) => {
                if open.len() > MAX_DEPTH {
                    return Err(ImportError::TooDeep);
                }
                open.push(element_node(&start)?);
            }
            Event::Empty(start) => {
                let node = element_node(&start)?;
                push_child(&mut open, node);
            }
            Event::End(_) => {
                let node = open.pop().ok_or(ImportError::NotXml)?;
                if open.is_empty() {
                    return Err(ImportError::NotXml);
                }
                push_child(&mut open, node);
            }
            // Only the root element may hold anything but white space, so text, CDATA and references outside it are not XML.
            Event::Text(text) => {
                if open.len() == 1 && !text.trim().is_empty() {
                    return Err(ImportError::NotXml);
                }
                push_text(&mut open, &text);
            }
            Event::CData(data) => {
                if open.len() == 1 {
                    return Err(ImportError::NotXml);
                }
                push_text(&mut open, &data);
            }
            Event::GeneralRef(reference) => {
                if open.len() == 1 {
                    return Err(ImportError::NotXml);
                }
                let character = match reference
                    .resolve_char_ref()
                    .map_err(|_| ImportError::NotXml)?
                {
                    Some(character) => character,
                    None => match &reference[..] {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => return Err(ImportError::NotXml),
                    },
                };
                push_text(&mut open, character.encode_utf8(&mut [0; 4]));
            }
            Event::DocType(_) => return Err(ImportError::DocType),
            Event::Eof => break,
            _ => {}
        }
    }
    if open.len() != 1 {
        return Err(ImportError::NotXml);
    }
    let document = open.pop().ok_or(ImportError::NotXml)?;
    let mut roots = document.children;
    if roots.len() != 1 {
        return Err(ImportError::NotXml);
    }
    Ok(roots.remove(0))
}

/// The node for an opening or empty tag, with its name and attributes read and unescaped.
fn element_node(start: &BytesStart<'_>) -> Result<Node, ImportError> {
    let name = start.name().as_ref().to_string();
    let mut attributes = Vec::new();
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|_| ImportError::NotXml)?;
        let key = attribute.key.as_ref().to_string();
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|_| ImportError::NotXml)?;
        attributes.push((key, value.into_owned()));
    }
    Ok(Node {
        name,
        attributes,
        text: String::new(),
        children: Vec::new(),
    })
}

/// Adds a finished element to the element that is open around it.
fn push_child(open: &mut [Node], node: Node) {
    if let Some(parent) = open.last_mut() {
        parent.children.push(node);
    }
}

/// Adds text to the element that is open. Text can arrive in pieces around entities, so the pieces are joined as they come.
fn push_text(open: &mut [Node], text: &str) {
    if let Some(top) = open.last_mut() {
        top.text.push_str(text);
    }
}
