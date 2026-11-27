//! The composer: one workout's name, description and blocks. Each valid change is saved to the workout's file as it is made, and each refused one shows its message and leaves the file as it was.

use std::cmp::Ordering;

use adw::prelude::*;
use flywheel_core::{
    Block, Ftp, LimitError, PATTERN_PARTS_MAX, PATTERN_PARTS_MIN, PatternPart, Purpose, Workout,
    WorkoutStore, format_mm_ss, format_total, parse_block_duration, parse_repetitions,
    parse_rest_duration, parse_steps, parse_target_percent, parse_work_duration, target_watts,
};
use flywheel_trainer::Features;
use relm4::prelude::*;

use crate::chart::Chart;
use crate::primary_menu_button;
use crate::ride::blocked_reason;

/// The target of a steady block that Add steady block makes: 100 percent of the FTP.
const NEW_BLOCK_TARGET_PERCENT: u32 = 100;
/// The duration of a steady block that Add steady block makes: five minutes.
const NEW_BLOCK_SECS: u32 = 300;
/// The target of the cool-down block that Add cool-down makes: 45 percent of the FTP.
const NEW_COOL_DOWN_PERCENT: u32 = 45;
/// The duration of the cool-down block that Add cool-down makes: five minutes.
const NEW_COOL_DOWN_SECS: u32 = 300;
/// The target of the active block that Add active block makes: 75 percent of the FTP.
const NEW_ACTIVE_PERCENT: u32 = 75;
/// The duration of the active block that Add active block makes: five minutes.
const NEW_ACTIVE_SECS: u32 = 300;
/// The target of the recovery block that Add recovery block makes: 55 percent of the FTP.
const NEW_RECOVERY_PERCENT: u32 = 55;
/// The duration of the recovery block that Add recovery block makes: three minutes.
const NEW_RECOVERY_SECS: u32 = 180;
/// The target of the warm-up block that Add warm-up makes: 45 percent of the FTP.
const NEW_WARM_UP_PERCENT: u32 = 45;
/// The duration of the warm-up block that Add warm-up makes: five minutes.
const NEW_WARM_UP_SECS: u32 = 300;
/// The start target of a ramp block that Add ramp block makes: 50 percent of the FTP.
const NEW_RAMP_START_PERCENT: u32 = 50;
/// The end target of a ramp block that Add ramp block makes: 100 percent of the FTP.
const NEW_RAMP_END_PERCENT: u32 = 100;
/// The duration of a ramp block that Add ramp block makes: ten minutes.
const NEW_RAMP_SECS: u32 = 600;
/// The start target of the ramp up block that Add ramp up makes: 60 percent of the FTP.
const NEW_RAMP_UP_START_PERCENT: u32 = 60;
/// The end target of the ramp up block that Add ramp up makes: 90 percent of the FTP.
const NEW_RAMP_UP_END_PERCENT: u32 = 90;
/// The duration of the ramp up block that Add ramp up makes: four minutes.
const NEW_RAMP_UP_SECS: u32 = 240;
/// The start target of the ramp down block that Add ramp down makes: 90 percent of the FTP.
const NEW_RAMP_DOWN_START_PERCENT: u32 = 90;
/// The end target of the ramp down block that Add ramp down makes: 60 percent of the FTP.
const NEW_RAMP_DOWN_END_PERCENT: u32 = 60;
/// The duration of the ramp down block that Add ramp down makes: four minutes.
const NEW_RAMP_DOWN_SECS: u32 = 240;
/// The repetitions of an intervals block that Add intervals block makes: four.
const NEW_INTERVALS_REPETITIONS: u32 = 4;
/// The work target of an intervals block that Add intervals block makes: 100 percent of the FTP.
const NEW_INTERVALS_WORK_PERCENT: u32 = 100;
/// The work duration of an intervals block that Add intervals block makes: three minutes.
const NEW_INTERVALS_WORK_SECS: u32 = 180;
/// The rest target of an intervals block that Add intervals block makes: 50 percent of the FTP.
const NEW_INTERVALS_REST_PERCENT: u32 = 50;
/// The rest duration of an intervals block that Add intervals block makes: three minutes.
const NEW_INTERVALS_REST_SECS: u32 = 180;
/// The duration of a free-ride block that Add free-ride block makes: ten minutes.
const NEW_FREE_RIDE_SECS: u32 = 600;

/// The repetitions that a new pattern block starts with.
const NEW_PATTERN_REPETITIONS: u32 = 4;

/// The duration of each part that a new pattern block starts with, in seconds: 3:00.
const NEW_PATTERN_PART_SECS: u32 = 180;

/// The target of each part of a new two-part pattern block, in percent of FTP.
const NEW_TWO_PART_PATTERN_PERCENTS: [u32; 2] = [90, 55];

/// The target of each part of a new three-part pattern block, in percent of FTP.
const NEW_THREE_PART_PATTERN_PERCENTS: [u32; 3] = [80, 95, 55];
/// The entries of the Target shape row of a warm-up, in the order the row lists them: a steady target, then a target that rises.
const WARM_UP_SHAPES: [&str; 2] = ["Steady", "Rising"];
/// The position of Steady in `WARM_UP_SHAPES`.
const STEADY_SHAPE: u32 = 0;
/// The position of Rising in `WARM_UP_SHAPES`.
const RISING_SHAPE: u32 = 1;

/// What the composer starts from.
pub struct ComposerInit {
    /// The store that holds the workout's file.
    pub store: WorkoutStore,
    /// The workout to compose.
    pub workout: Workout,
    /// The FTP that the targets are shown in watts of, or None while the FTP is unknown.
    pub ftp: Option<Ftp>,
}

/// What the composer reacts to: the rider's edits, and the FTP that the window holds.
#[derive(Debug)]
pub enum ComposerInput {
    /// The rider changed the name.
    NameEdited(String),
    /// The rider changed the description.
    DescriptionEdited(String),
    /// The rider changed the target of the steady block at `index`.
    TargetEdited { index: usize, text: String },
    /// The rider changed the start target of the ramp block at `index`.
    StartEdited { index: usize, text: String },
    /// The rider changed the end target of the ramp block at `index`.
    EndEdited { index: usize, text: String },
    /// The rider changed the duration of the block at `index`.
    DurationEdited { index: usize, text: String },
    /// The rider pressed Add steady block.
    AddSteadyBlock,
    /// The rider pressed Add cool-down.
    AddCoolDownBlock,
    /// The rider pressed Add active block.
    AddActiveBlock,
    /// The rider pressed Add recovery block.
    AddRecoveryBlock,
    /// The rider pressed Add warm-up.
    AddWarmUpBlock,
    /// The rider chose the target shape of the warm-up at `index`: a target that rises when `rising` is set, a steady one otherwise.
    WarmUpShapeChosen { index: usize, rising: bool },
    /// The rider pressed Add ramp block.
    AddRampBlock,
    /// The rider pressed Add ramp up.
    AddRampUpBlock,
    /// The rider pressed Add ramp down.
    AddRampDownBlock,
    /// The rider chose Stepped (`stepped` true) or Continuous in the Ramp shape row of the ramp block at `index`.
    RampShapeChosen { index: usize, stepped: bool },
    /// The rider changed the steps of the stepped ramp block at `index`.
    StepsEdited { index: usize, text: String },
    /// The rider changed the step duration of the stepped ramp block at `index`.
    StepDurationEdited { index: usize, text: String },
    /// The rider pressed Add intervals block.
    AddIntervalsBlock,
    /// The rider pressed Add free-ride block.
    AddFreeRideBlock,
    /// The rider pressed Add two-part pattern.
    AddTwoPartPattern,
    /// The rider pressed Add three-part pattern.
    AddThreePartPattern,
    /// The rider changed the repetitions of the intervals or pattern block at `index`.
    RepetitionsEdited { index: usize, text: String },
    /// The rider changed the target of part `part` (counted from 0) of the pattern block at `index`.
    PartTargetEdited {
        index: usize,
        part: usize,
        text: String,
    },
    /// The rider changed the duration of part `part` (counted from 0) of the pattern block at `index`.
    PartDurationEdited {
        index: usize,
        part: usize,
        text: String,
    },
    /// The rider pressed Add part on the pattern block at `index`.
    AddPart { index: usize },
    /// The rider pressed Remove part on part `part` (counted from 0) of the pattern block at `index`.
    RemovePart { index: usize, part: usize },
    /// The rider changed the work target of the intervals block at `index`.
    WorkTargetEdited { index: usize, text: String },
    /// The rider changed the work duration of the intervals block at `index`.
    WorkDurationEdited { index: usize, text: String },
    /// The rider changed the rest target of the intervals block at `index`.
    RestTargetEdited { index: usize, text: String },
    /// The rider changed the rest duration of the intervals block at `index`.
    RestDurationEdited { index: usize, text: String },
    /// The rider pressed Move block up on the block at this index.
    MoveUp(usize),
    /// The rider pressed Move block down on the block at this index.
    MoveDown(usize),
    /// The rider pressed Duplicate block on the block at this index.
    Duplicate(usize),
    /// The rider pressed Delete block on the block at this index.
    Delete(usize),
    /// The FTP changed, so the targets show in new watts.
    SetFtp(Ftp),
    /// The rider pressed Ride.
    Ride,
    /// A trainer was connected or lost, as the features of the connected trainer or None, so the Ride button is enabled or says why not.
    TrainerConnected(Option<Features>),
}

/// What the composer reports to the workspace.
#[derive(Debug)]
pub enum ComposerOutput {
    /// The rider pressed Ride, with the workout as it is now.
    Ride(Workout),
}

/// The composer's page. It keeps the workout the rider edits, and the widgets that show what needs to change in place.
pub struct Composer {
    page: adw::NavigationPage,
    store: WorkoutStore,
    workout: Workout,
    ftp: Option<Ftp>,
    name_message: gtk::Label,
    chart: Chart,
    blocks_box: gtk::Box,
    blocks_message: gtk::Label,
    total: gtk::Label,
    save_error: gtk::Label,
    /// The widgets of each block, in the order of the workout's blocks.
    rows: Vec<BlockRows>,
    ride_button: gtk::Button,
    /// The reason the workout cannot be ridden yet, shown beside the Ride button while there is one.
    ride_reason: gtk::Label,
    /// The features of the connected trainer, or None when none is connected.
    trainer: Option<Features>,
}

/// The widgets of one block that change after it is built: its group, its target fields, the message under its duration, and for an intervals, stepped ramp or pattern block its own messages and length.
struct BlockRows {
    /// The group of the block, whose description says what the block is.
    group: adw::PreferencesGroup,
    /// One per target field of the block: the target of a steady block, the start and the end of a ramp or stepped ramp block, the work and the rest of an intervals block, or the target of each part of a pattern block.
    targets: Vec<TargetRow>,
    /// The message under the Duration row of a steady or continuous ramp block. An intervals, stepped ramp or pattern block has no such row.
    duration_message: Option<gtk::Label>,
    /// The messages and the length of an intervals block, or None for another kind.
    intervals: Option<IntervalsRows>,
    /// The messages and the length of a stepped ramp block, or None for another kind.
    stepped: Option<SteppedRows>,
    /// The messages and the length of a pattern block, or None for another kind.
    pattern: Option<PatternRows>,
}

/// The widgets of a pattern block that change after it is built: the message under its repetitions, the message under the duration of each part in order, and its length.
struct PatternRows {
    repetitions_message: gtk::Label,
    duration_messages: Vec<gtk::Label>,
    length: gtk::Label,
}

/// The widgets of a stepped ramp block that change after it is built: the messages under its steps and its step duration, and its length.
struct SteppedRows {
    steps_message: gtk::Label,
    step_duration_message: gtk::Label,
    length: gtk::Label,
}

/// The widgets of an intervals block that change after it is built: the messages under its repetitions and its part durations, and its length.
struct IntervalsRows {
    repetitions_message: gtk::Label,
    work_duration_message: gtk::Label,
    rest_duration_message: gtk::Label,
    length: gtk::Label,
}

/// The widgets of one target field that change after it is built: the watts beside it, and the message under it.
struct TargetRow {
    watts: gtk::Label,
    message: gtk::Label,
}

/// A label for a message the rider sees under a field. It is hidden until a message is shown.
fn message_label() -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class("error");
    label.set_wrap(true);
    label.set_xalign(0.0);
    label.set_visible(false);
    label
}

/// Shows `text` in `label`.
fn show(label: &gtk::Label, text: &str) {
    label.set_label(text);
    label.set_visible(true);
}

/// Hides `label`, which clears the message it showed.
fn hide(label: &gtk::Label) {
    label.set_visible(false);
}

/// The target percents a block shows, in the order of its target fields: the target of a steady block, the start and the end of a ramp or stepped ramp block, or the target of each part of a pattern block in order.
fn field_percents(block: Block) -> Vec<u32> {
    match block {
        Block::Steady { target_percent, .. } => vec![target_percent],
        Block::Ramp {
            start_percent,
            end_percent,
            ..
        } => vec![start_percent, end_percent],
        Block::Intervals {
            work_percent,
            rest_percent,
            ..
        } => vec![work_percent, rest_percent],
        Block::SteppedRamp {
            start_percent,
            end_percent,
            ..
        } => vec![start_percent, end_percent],
        Block::Pattern { parts, .. } => parts
            .as_slice()
            .iter()
            .map(|part| part.target_percent)
            .collect(),
        Block::FreeRide { .. } => Vec::new(),
    }
}

/// A flat icon button for one block. It is insensitive when `enabled` is false, and it sends `make(index)` when pressed.
fn block_button(
    icon: &str,
    tooltip: &str,
    enabled: bool,
    make: impl Fn() -> ComposerInput + 'static,
    sender: &ComponentSender<Composer>,
) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("flat");
    button.set_sensitive(enabled);
    let press = sender.clone();
    button.connect_clicked(move |_| press.input(make()));
    button
}

/// Adds an entry row titled `title` to `group`, showing `text`. Each change sends `make(text)`. The text is set before the change signal is connected, so building the row sends no edit.
fn entry_row(
    group: &adw::PreferencesGroup,
    title: &str,
    text: &str,
    make: impl Fn(String) -> ComposerInput + 'static,
    sender: &ComponentSender<Composer>,
) -> adw::EntryRow {
    let row = adw::EntryRow::builder().title(title).build();
    row.set_text(text);
    let edits = sender.clone();
    row.connect_changed(move |row| edits.input(make(row.text().to_string())));
    group.add(&row);
    row
}

/// Adds the entry row of one target field to `group`, showing `percent`, and returns the row's watts label and message.
fn target_field(
    group: &adw::PreferencesGroup,
    title: &str,
    percent: u32,
    make: impl Fn(String) -> ComposerInput + 'static,
    sender: &ComponentSender<Composer>,
) -> TargetRow {
    let row = entry_row(group, title, &percent.to_string(), make, sender);
    let watts = gtk::Label::new(None);
    watts.add_css_class("dim-label");
    row.add_suffix(&watts);
    TargetRow {
        watts,
        message: message_label(),
    }
}

/// Adds the Target shape row of the warm-up at `index` to `group`, selecting Rising when `rising` is set. Choosing an entry sends `WarmUpShapeChosen`. The entry is selected before its change signal is connected, so building the row sends nothing.
fn shape_row(
    group: &adw::PreferencesGroup,
    index: usize,
    rising: bool,
    sender: &ComponentSender<Composer>,
) {
    let shapes = gtk::StringList::new(&WARM_UP_SHAPES);
    let row = adw::ComboRow::builder()
        .title("Target shape")
        .model(&shapes)
        .build();
    row.set_selected(if rising { RISING_SHAPE } else { STEADY_SHAPE });
    let choices = sender.clone();
    row.connect_selected_notify(move |row| {
        choices.input(ComposerInput::WarmUpShapeChosen {
            index,
            rising: row.selected() == RISING_SHAPE,
        });
    });
    group.add(&row);
}

/// Adds the entry row of one duration to `group`, showing `secs` in mm:ss, and returns the message under it.
fn duration_field(
    group: &adw::PreferencesGroup,
    title: &str,
    secs: u32,
    make: impl Fn(String) -> ComposerInput + 'static,
    sender: &ComponentSender<Composer>,
) -> gtk::Label {
    entry_row(group, title, &format_mm_ss(secs), make, sender);
    message_label()
}

/// Adds the Ramp shape row to `group`, showing Stepped when `stepped` is true and Continuous otherwise. Choosing a shape sends `RampShapeChosen` for the block at `index`. The shape is set before the change signal is connected, so building the row sends no choice.
fn ramp_shape_row(
    group: &adw::PreferencesGroup,
    stepped: bool,
    index: usize,
    sender: &ComponentSender<Composer>,
) {
    let shapes = gtk::StringList::new(&["Continuous", "Stepped"]);
    let row = adw::ComboRow::builder()
        .title("Ramp shape")
        .model(&shapes)
        .build();
    row.set_selected(u32::from(stepped));
    let choices = sender.clone();
    row.connect_selected_notify(move |row| {
        choices.input(ComposerInput::RampShapeChosen {
            index,
            stepped: row.selected() == 1,
        });
    });
    group.add(&row);
}

/// The description of a stepped ramp block: its direction, or plain when its start and end targets are equal.
fn stepped_description(start_percent: u32, end_percent: u32) -> &'static str {
    match start_percent.cmp(&end_percent) {
        Ordering::Less => "Stepped ramp up",
        Ordering::Greater => "Stepped ramp down",
        Ordering::Equal => "Stepped ramp",
    }
}

/// The widgets of block `index` out of `count` blocks: its group with the target fields, the duration row and the block's buttons, and the messages under the group.
fn block_widgets(
    index: usize,
    count: usize,
    block: Block,
    sender: &ComponentSender<Composer>,
) -> (gtk::Box, BlockRows) {
    let group = adw::PreferencesGroup::new();
    group.set_title(&format!("Block {}", index + 1));
    if block.purpose() == Some(Purpose::WarmUp) {
        shape_row(&group, index, matches!(block, Block::Ramp { .. }), sender);
    }
    let (targets, duration_message, intervals, stepped, pattern) = match block {
        Block::Steady {
            target_percent,
            duration_secs,
            purpose,
        } => {
            group.set_description(Some(purpose.map_or("Steady", Purpose::label)));
            let target = target_field(
                &group,
                "Target",
                target_percent,
                move |text| ComposerInput::TargetEdited { index, text },
                sender,
            );
            let duration = duration_field(
                &group,
                "Duration",
                duration_secs,
                move |text| ComposerInput::DurationEdited { index, text },
                sender,
            );
            (vec![target], Some(duration), None, None, None)
        }
        Block::Ramp {
            start_percent,
            end_percent,
            duration_secs,
            purpose,
        } => {
            group.set_description(Some(purpose.map_or("Ramp", Purpose::label)));
            if purpose.is_none() {
                ramp_shape_row(&group, false, index, sender);
            }
            let start = target_field(
                &group,
                "Start target",
                start_percent,
                move |text| ComposerInput::StartEdited { index, text },
                sender,
            );
            let end = target_field(
                &group,
                "End target",
                end_percent,
                move |text| ComposerInput::EndEdited { index, text },
                sender,
            );
            let duration = duration_field(
                &group,
                "Duration",
                duration_secs,
                move |text| ComposerInput::DurationEdited { index, text },
                sender,
            );
            (vec![start, end], Some(duration), None, None, None)
        }
        Block::Intervals {
            repetitions,
            work_percent,
            work_secs,
            rest_percent,
            rest_secs,
        } => {
            group.set_description(Some("Intervals"));
            entry_row(
                &group,
                "Repetitions",
                &repetitions.to_string(),
                move |text| ComposerInput::RepetitionsEdited { index, text },
                sender,
            );
            let repetitions_message = message_label();
            let work_duration_message = duration_field(
                &group,
                "Work duration",
                work_secs,
                move |text| ComposerInput::WorkDurationEdited { index, text },
                sender,
            );
            let work = target_field(
                &group,
                "Work target",
                work_percent,
                move |text| ComposerInput::WorkTargetEdited { index, text },
                sender,
            );
            let rest_duration_message = duration_field(
                &group,
                "Rest duration",
                rest_secs,
                move |text| ComposerInput::RestDurationEdited { index, text },
                sender,
            );
            let rest = target_field(
                &group,
                "Rest target",
                rest_percent,
                move |text| ComposerInput::RestTargetEdited { index, text },
                sender,
            );
            let length = gtk::Label::new(None);
            length.add_css_class("dim-label");
            length.set_xalign(0.0);
            let intervals = IntervalsRows {
                repetitions_message,
                work_duration_message,
                rest_duration_message,
                length,
            };
            (vec![work, rest], None, Some(intervals), None, None)
        }
        Block::Pattern { repetitions, parts } => {
            group.set_description(Some("Pattern"));
            entry_row(
                &group,
                "Repetitions",
                &repetitions.to_string(),
                move |text| ComposerInput::RepetitionsEdited { index, text },
                sender,
            );
            let repetitions_message = message_label();
            let part_count = parts.len();
            let mut targets = Vec::new();
            let mut duration_messages = Vec::new();
            for (part, pattern_part) in parts.as_slice().iter().enumerate() {
                let number = part + 1;
                let header = adw::ActionRow::builder()
                    .title(format!("Part {number}"))
                    .build();
                header.add_suffix(&block_button(
                    "list-remove-symbolic",
                    &format!("Remove part {number}"),
                    part_count > PATTERN_PARTS_MIN,
                    move || ComposerInput::RemovePart { index, part },
                    sender,
                ));
                group.add(&header);
                duration_messages.push(duration_field(
                    &group,
                    &format!("Part {number} duration"),
                    pattern_part.duration_secs,
                    move |text| ComposerInput::PartDurationEdited { index, part, text },
                    sender,
                ));
                targets.push(target_field(
                    &group,
                    &format!("Part {number} target"),
                    pattern_part.target_percent,
                    move |text| ComposerInput::PartTargetEdited { index, part, text },
                    sender,
                ));
            }
            let add_part = gtk::Button::with_label("Add part");
            add_part.set_tooltip_text(Some("Add part"));
            add_part.set_sensitive(part_count < PATTERN_PARTS_MAX);
            let add_part_sender = sender.clone();
            add_part
                .connect_clicked(move |_| add_part_sender.input(ComposerInput::AddPart { index }));
            group.add(&add_part);
            let length = gtk::Label::new(None);
            length.add_css_class("dim-label");
            length.set_xalign(0.0);
            let pattern = PatternRows {
                repetitions_message,
                duration_messages,
                length,
            };
            (targets, None, None, None, Some(pattern))
        }
        Block::FreeRide { duration_secs } => {
            group.set_title("Free ride");
            group.set_description(Some("You choose the effort."));
            let duration = duration_field(
                &group,
                "Duration",
                duration_secs,
                move |text| ComposerInput::DurationEdited { index, text },
                sender,
            );
            (Vec::new(), Some(duration), None, None, None)
        }
        Block::SteppedRamp {
            start_percent,
            end_percent,
            steps,
            step_secs,
        } => {
            group.set_description(Some(stepped_description(start_percent, end_percent)));
            ramp_shape_row(&group, true, index, sender);
            let start = target_field(
                &group,
                "Start target",
                start_percent,
                move |text| ComposerInput::StartEdited { index, text },
                sender,
            );
            let end = target_field(
                &group,
                "End target",
                end_percent,
                move |text| ComposerInput::EndEdited { index, text },
                sender,
            );
            entry_row(
                &group,
                "Steps",
                &steps.to_string(),
                move |text| ComposerInput::StepsEdited { index, text },
                sender,
            );
            let steps_message = message_label();
            let step_duration_message = duration_field(
                &group,
                "Step duration",
                step_secs,
                move |text| ComposerInput::StepDurationEdited { index, text },
                sender,
            );
            let length = gtk::Label::new(None);
            length.add_css_class("dim-label");
            length.set_xalign(0.0);
            let stepped_rows = SteppedRows {
                steps_message,
                step_duration_message,
                length,
            };
            (vec![start, end], None, None, Some(stepped_rows), None)
        }
    };

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.append(&block_button(
        "go-up-symbolic",
        "Move block up",
        index > 0,
        move || ComposerInput::MoveUp(index),
        sender,
    ));
    buttons.append(&block_button(
        "go-down-symbolic",
        "Move block down",
        index + 1 < count,
        move || ComposerInput::MoveDown(index),
        sender,
    ));
    buttons.append(&block_button(
        "edit-copy-symbolic",
        "Duplicate block",
        true,
        move || ComposerInput::Duplicate(index),
        sender,
    ));
    buttons.append(&block_button(
        "user-trash-symbolic",
        "Delete block",
        true,
        move || ComposerInput::Delete(index),
        sender,
    ));
    group.set_header_suffix(Some(&buttons));

    let container = gtk::Box::new(gtk::Orientation::Vertical, 6);
    container.append(&group);
    for target in &targets {
        container.append(&target.message);
    }
    if let Some(message) = &duration_message {
        container.append(message);
    }
    if let Some(intervals) = &intervals {
        container.append(&intervals.repetitions_message);
        container.append(&intervals.work_duration_message);
        container.append(&intervals.rest_duration_message);
        container.append(&intervals.length);
    }
    if let Some(stepped) = &stepped {
        container.append(&stepped.steps_message);
        container.append(&stepped.step_duration_message);
        container.append(&stepped.length);
    }
    if let Some(pattern) = &pattern {
        container.append(&pattern.repetitions_message);
        for message in &pattern.duration_messages {
            container.append(message);
        }
        container.append(&pattern.length);
    }

    (
        container,
        BlockRows {
            group,
            targets,
            duration_message,
            intervals,
            stepped,
            pattern,
        },
    )
}

impl Composer {
    /// Rebuilds the block groups from the workout's blocks. It runs only after a change of the block list, so value edits keep their rows.
    fn rebuild_blocks(&mut self, sender: &ComponentSender<Self>) {
        while let Some(child) = self.blocks_box.first_child() {
            self.blocks_box.remove(&child);
        }
        self.rows.clear();
        let blocks = self.workout.blocks.clone();
        let count = blocks.len();
        for (index, block) in blocks.into_iter().enumerate() {
            let (container, rows) = block_widgets(index, count, block, sender);
            self.blocks_box.append(&container);
            self.rows.push(rows);
        }
        self.update_watts();
        self.update_lengths();
        self.update_total();
    }

    /// Shows the length of each intervals block, worked out from its repetitions and parts, the length of each stepped ramp block, worked out from its steps, and the length of each pattern block, worked out from its repetitions and parts.
    fn update_lengths(&self) {
        for (block, rows) in self.workout.blocks.iter().zip(&self.rows) {
            let length = match (&rows.intervals, &rows.stepped, &rows.pattern) {
                (Some(intervals), _, _) => &intervals.length,
                (None, Some(stepped), _) => &stepped.length,
                (None, None, Some(pattern)) => &pattern.length,
                (None, None, None) => continue,
            };
            length.set_label(&format!(
                "Block length {}",
                format_total(u64::from(block.duration_secs()))
            ));
        }
    }

    /// Shows the description of each stepped ramp block, which follows its start and end targets.
    fn update_descriptions(&self) {
        for (block, rows) in self.workout.blocks.iter().zip(&self.rows) {
            if let Block::SteppedRamp {
                start_percent,
                end_percent,
                ..
            } = *block
            {
                rows.group
                    .set_description(Some(stepped_description(start_percent, end_percent)));
            }
        }
    }

    /// Shows each target in watts of the FTP, or hides the watts while the FTP is unknown.
    fn update_watts(&self) {
        for (block, rows) in self.workout.blocks.iter().zip(&self.rows) {
            for (percent, target) in field_percents(*block).into_iter().zip(&rows.targets) {
                match self.ftp {
                    Some(ftp) => {
                        target
                            .watts
                            .set_label(&format!("{} W", target_watts(ftp, percent)));
                        target.watts.set_visible(true);
                    }
                    None => target.watts.set_visible(false),
                }
            }
        }
    }

    /// Shows the total time of all blocks, ramps included.
    fn update_total(&self) {
        self.total.set_label(&format!(
            "Total time {}",
            format_total(self.workout.total_secs())
        ));
    }

    /// The message under target field `field` of the block at `index`, if the composer shows that block.
    fn target_message(&self, index: usize, field: usize) -> Option<gtk::Label> {
        self.rows
            .get(index)?
            .targets
            .get(field)
            .map(|target| target.message.clone())
    }

    /// The messages and the length of the intervals block at `index`, if the composer shows an intervals block there.
    fn intervals_rows(&self, index: usize) -> Option<&IntervalsRows> {
        self.rows.get(index)?.intervals.as_ref()
    }

    /// The stepped ramp block's messages and length at `index`, if the composer shows a stepped ramp block there.
    fn stepped_rows(&self, index: usize) -> Option<&SteppedRows> {
        self.rows.get(index)?.stepped.as_ref()
    }

    /// The messages and the length of the pattern block at `index`, if the composer shows a pattern block there.
    fn pattern_rows(&self, index: usize) -> Option<&PatternRows> {
        self.rows.get(index)?.pattern.as_ref()
    }

    /// Shows the message of a refused edit in `message`, or clears it and saves an accepted edit.
    fn apply_edit(&mut self, result: Result<(), LimitError>, message: &gtk::Label) {
        match result {
            Ok(()) => {
                hide(message);
                self.update_watts();
                self.update_lengths();
                self.update_descriptions();
                self.update_total();
                self.autosave();
            }
            Err(error) => show(message, &error.to_string()),
        }
    }

    /// Adds a pattern block with one part per entry of `percents`, each lasting the new part duration, or shows the message of the limit that it breaks.
    fn add_pattern(&mut self, percents: &[u32], sender: &ComponentSender<Self>) {
        let parts: Vec<PatternPart> = percents
            .iter()
            .map(|&target_percent| PatternPart {
                target_percent,
                duration_secs: NEW_PATTERN_PART_SECS,
            })
            .collect();
        let block = Block::pattern(NEW_PATTERN_REPETITIONS, &parts)
            .expect("the new pattern block is within the limits");
        self.add_block(block, sender);
    }

    /// Adds `block` at the end of the workout, or shows the message of the limit that it breaks.
    fn add_block(&mut self, block: Block, sender: &ComponentSender<Self>) {
        match self.workout.add_block(block) {
            Ok(()) => self.blocks_changed(sender),
            Err(error) => show(&self.blocks_message, &error.to_string()),
        }
    }

    /// Clears the blocks message, rebuilds the blocks after a change of the block list, and saves the workout.
    fn blocks_changed(&mut self, sender: &ComponentSender<Self>) {
        hide(&self.blocks_message);
        self.rebuild_blocks(sender);
        self.autosave();
    }

    /// Enables the Ride button, or disables it with the reason beside it, as the trainer and the workout allow.
    fn refresh_ride(&self) {
        let reason = blocked_reason(&self.workout, self.trainer, self.ftp);
        self.ride_button.set_sensitive(reason.is_none());
        match reason {
            Some(text) => {
                self.ride_reason.set_label(&text);
                self.ride_reason.set_visible(true);
            }
            None => self.ride_reason.set_visible(false),
        }
    }

    /// Writes the workout to its file. A failed write shows a message and keeps the workout in memory.
    fn autosave(&self) {
        match self.store.save(&self.workout) {
            Ok(()) => hide(&self.save_error),
            Err(error) => show(
                &self.save_error,
                &format!("The workout could not be saved: {error}"),
            ),
        }
    }
}

impl SimpleComponent for Composer {
    type Init = ComposerInit;
    type Input = ComposerInput;
    type Output = ComposerOutput;
    type Root = adw::NavigationPage;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::NavigationPage::builder()
            .title("Untitled workout")
            .build()
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let ComposerInit {
            store,
            workout,
            ftp,
        } = init;
        root.set_title(&workout.name);

        let name_row = adw::EntryRow::builder().title("Name").build();
        name_row.set_text(&workout.name);
        let name_sender = sender.clone();
        name_row.connect_changed(move |row| {
            name_sender.input(ComposerInput::NameEdited(row.text().to_string()));
        });

        let description_row = adw::EntryRow::builder().title("Description").build();
        description_row.set_text(&workout.description);
        let description_sender = sender.clone();
        description_row.connect_changed(move |row| {
            description_sender.input(ComposerInput::DescriptionEdited(row.text().to_string()));
        });

        let details = adw::PreferencesGroup::new();
        details.add(&name_row);
        details.add(&description_row);
        let name_message = message_label();
        let chart = Chart::new();

        let blocks_box = gtk::Box::new(gtk::Orientation::Vertical, 18);
        let blocks_message = message_label();
        let total = gtk::Label::new(None);
        total.add_css_class("dim-label");
        total.set_xalign(0.0);

        let add_blocks = adw::WrapBox::new();
        add_blocks.set_align(0.0);
        add_blocks.set_child_spacing(6);
        add_blocks.set_line_spacing(6);
        let add_steady = gtk::Button::with_label("Add steady block");
        let steady_sender = sender.clone();
        add_steady.connect_clicked(move |_| steady_sender.input(ComposerInput::AddSteadyBlock));
        let add_cool_down = gtk::Button::with_label("Add cool-down");
        let cool_down_sender = sender.clone();
        add_cool_down
            .connect_clicked(move |_| cool_down_sender.input(ComposerInput::AddCoolDownBlock));
        let add_active = gtk::Button::with_label("Add active block");
        let active_sender = sender.clone();
        add_active.connect_clicked(move |_| active_sender.input(ComposerInput::AddActiveBlock));
        let add_recovery = gtk::Button::with_label("Add recovery block");
        let recovery_sender = sender.clone();
        add_recovery
            .connect_clicked(move |_| recovery_sender.input(ComposerInput::AddRecoveryBlock));
        let add_warm_up = gtk::Button::with_label("Add warm-up");
        let warm_up_sender = sender.clone();
        add_warm_up.connect_clicked(move |_| warm_up_sender.input(ComposerInput::AddWarmUpBlock));
        let add_ramp = gtk::Button::with_label("Add ramp block");
        let ramp_sender = sender.clone();
        add_ramp.connect_clicked(move |_| ramp_sender.input(ComposerInput::AddRampBlock));
        let add_ramp_up = gtk::Button::with_label("Add ramp up");
        let ramp_up_sender = sender.clone();
        add_ramp_up.connect_clicked(move |_| ramp_up_sender.input(ComposerInput::AddRampUpBlock));
        let add_ramp_down = gtk::Button::with_label("Add ramp down");
        let ramp_down_sender = sender.clone();
        add_ramp_down
            .connect_clicked(move |_| ramp_down_sender.input(ComposerInput::AddRampDownBlock));
        let add_intervals = gtk::Button::with_label("Add intervals block");
        let intervals_sender = sender.clone();
        add_intervals
            .connect_clicked(move |_| intervals_sender.input(ComposerInput::AddIntervalsBlock));
        let add_two_part = gtk::Button::with_label("Add two-part pattern");
        let two_part_sender = sender.clone();
        add_two_part
            .connect_clicked(move |_| two_part_sender.input(ComposerInput::AddTwoPartPattern));
        let add_three_part = gtk::Button::with_label("Add three-part pattern");
        let three_part_sender = sender.clone();
        add_three_part
            .connect_clicked(move |_| three_part_sender.input(ComposerInput::AddThreePartPattern));
        let add_free_ride = gtk::Button::with_label("Add free-ride block");
        let free_ride_sender = sender.clone();
        add_free_ride
            .connect_clicked(move |_| free_ride_sender.input(ComposerInput::AddFreeRideBlock));
        add_blocks.append(&add_steady);
        add_blocks.append(&add_cool_down);
        add_blocks.append(&add_warm_up);
        add_blocks.append(&add_active);
        add_blocks.append(&add_recovery);
        add_blocks.append(&add_ramp);
        add_blocks.append(&add_ramp_up);
        add_blocks.append(&add_ramp_down);
        add_blocks.append(&add_intervals);
        add_blocks.append(&add_two_part);
        add_blocks.append(&add_three_part);
        add_blocks.append(&add_free_ride);
        let save_error = message_label();

        let ride_button = gtk::Button::with_label("Ride");
        ride_button.add_css_class("suggested-action");
        let ride_sender = sender.clone();
        ride_button.connect_clicked(move |_| ride_sender.input(ComposerInput::Ride));
        let ride_reason = gtk::Label::new(None);
        ride_reason.add_css_class("dim-label");
        ride_reason.set_wrap(true);
        ride_reason.set_xalign(0.0);
        ride_reason.set_visible(false);

        let column = gtk::Box::new(gtk::Orientation::Vertical, 18);
        column.append(&ride_reason);
        column.append(&details);
        column.append(&name_message);
        column.append(&chart);
        column.append(&blocks_box);
        column.append(&blocks_message);
        column.append(&total);
        column.append(&add_blocks);
        column.append(&save_error);

        let clamp = adw::Clamp::builder()
            .maximum_size(600)
            .child(&column)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .build();
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&clamp)
            .build();
        let header = adw::HeaderBar::new();
        header.pack_end(&primary_menu_button());
        header.pack_end(&ride_button);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&scrolled));
        root.set_child(Some(&toolbar));

        let mut model = Composer {
            page: root.clone(),
            store,
            workout,
            ftp,
            name_message,
            chart,
            blocks_box,
            blocks_message,
            total,
            save_error,
            rows: Vec::new(),
            ride_button,
            ride_reason,
            trainer: None,
        };
        model.rebuild_blocks(&sender);
        model.chart.show(&model.workout, model.ftp);
        model.refresh_ride();
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            ComposerInput::NameEdited(text) => match self.workout.set_name(&text) {
                Ok(()) => {
                    hide(&self.name_message);
                    self.page.set_title(&self.workout.name);
                    self.autosave();
                }
                Err(error) => show(&self.name_message, &error.to_string()),
            },
            ComposerInput::DescriptionEdited(text) => {
                self.workout.set_description(&text);
                self.autosave();
            }
            ComposerInput::TargetEdited { index, text } => {
                let result = parse_target_percent(&text)
                    .and_then(|percent| self.workout.set_steady_target(index, percent));
                if let Some(message) = self.target_message(index, 0) {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::StartEdited { index, text } => {
                let result = parse_target_percent(&text)
                    .map_err(|_| LimitError::InvalidStartTarget)
                    .and_then(|percent| self.workout.set_start(index, percent));
                if let Some(message) = self.target_message(index, 0) {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::EndEdited { index, text } => {
                let result = parse_target_percent(&text)
                    .map_err(|_| LimitError::InvalidEndTarget)
                    .and_then(|percent| self.workout.set_end(index, percent));
                if let Some(message) = self.target_message(index, 1) {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::DurationEdited { index, text } => {
                let result = parse_block_duration(&text)
                    .and_then(|secs| self.workout.set_duration(index, secs));
                if let Some(message) = self
                    .rows
                    .get(index)
                    .and_then(|rows| rows.duration_message.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::RepetitionsEdited { index, text } => {
                let result = parse_repetitions(&text)
                    .and_then(|repetitions| self.workout.set_repetitions(index, repetitions));
                let message = self
                    .intervals_rows(index)
                    .map(|rows| rows.repetitions_message.clone())
                    .or_else(|| {
                        self.pattern_rows(index)
                            .map(|rows| rows.repetitions_message.clone())
                    });
                if let Some(message) = message {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::WorkTargetEdited { index, text } => {
                let result = parse_target_percent(&text)
                    .map_err(|_| LimitError::InvalidWorkTarget)
                    .and_then(|percent| self.workout.set_work_target(index, percent));
                if let Some(message) = self.target_message(index, 0) {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::WorkDurationEdited { index, text } => {
                let result = parse_work_duration(&text)
                    .and_then(|secs| self.workout.set_work_duration(index, secs));
                if let Some(message) = self
                    .intervals_rows(index)
                    .map(|rows| rows.work_duration_message.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::RestTargetEdited { index, text } => {
                let result = parse_target_percent(&text)
                    .map_err(|_| LimitError::InvalidRestTarget)
                    .and_then(|percent| self.workout.set_rest_target(index, percent));
                if let Some(message) = self.target_message(index, 1) {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::RestDurationEdited { index, text } => {
                let result = parse_rest_duration(&text)
                    .and_then(|secs| self.workout.set_rest_duration(index, secs));
                if let Some(message) = self
                    .intervals_rows(index)
                    .map(|rows| rows.rest_duration_message.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::AddSteadyBlock => {
                let block = Block::steady(NEW_BLOCK_TARGET_PERCENT, NEW_BLOCK_SECS)
                    .expect("the new steady block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::AddCoolDownBlock => {
                let block = Block::labelled_steady(
                    Purpose::CoolDown,
                    NEW_COOL_DOWN_PERCENT,
                    NEW_COOL_DOWN_SECS,
                )
                .expect("the new cool-down block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::AddActiveBlock => {
                let block =
                    Block::labelled_steady(Purpose::Active, NEW_ACTIVE_PERCENT, NEW_ACTIVE_SECS)
                        .expect("the new active block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::AddRecoveryBlock => {
                let block = Block::labelled_steady(
                    Purpose::Recovery,
                    NEW_RECOVERY_PERCENT,
                    NEW_RECOVERY_SECS,
                )
                .expect("the new recovery block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::AddWarmUpBlock => {
                let block =
                    Block::labelled_steady(Purpose::WarmUp, NEW_WARM_UP_PERCENT, NEW_WARM_UP_SECS)
                        .expect("the new warm-up block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::WarmUpShapeChosen { index, rising } => {
                let result = if rising {
                    self.workout.make_rising(index)
                } else {
                    self.workout.make_steady(index)
                };
                match result {
                    Ok(()) => self.blocks_changed(&sender),
                    Err(error) => show(&self.blocks_message, &error.to_string()),
                }
            }
            ComposerInput::AddRampBlock => {
                let block =
                    Block::ramp(NEW_RAMP_START_PERCENT, NEW_RAMP_END_PERCENT, NEW_RAMP_SECS)
                        .expect("the new ramp block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::AddRampUpBlock => {
                let block = Block::ramp(
                    NEW_RAMP_UP_START_PERCENT,
                    NEW_RAMP_UP_END_PERCENT,
                    NEW_RAMP_UP_SECS,
                )
                .expect("the new ramp up block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::AddRampDownBlock => {
                let block = Block::ramp(
                    NEW_RAMP_DOWN_START_PERCENT,
                    NEW_RAMP_DOWN_END_PERCENT,
                    NEW_RAMP_DOWN_SECS,
                )
                .expect("the new ramp down block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::RampShapeChosen { index, stepped } => {
                let result = if stepped {
                    self.workout.make_stepped(index)
                } else {
                    self.workout.make_continuous(index)
                };
                match result {
                    Ok(()) => self.blocks_changed(&sender),
                    Err(error) => {
                        show(&self.blocks_message, &error.to_string());
                        self.rebuild_blocks(&sender);
                    }
                }
            }
            ComposerInput::StepsEdited { index, text } => {
                let result =
                    parse_steps(&text).and_then(|steps| self.workout.set_steps(index, steps));
                if let Some(message) = self
                    .stepped_rows(index)
                    .map(|rows| rows.steps_message.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::StepDurationEdited { index, text } => {
                let result = parse_block_duration(&text)
                    .and_then(|secs| self.workout.set_step_duration(index, secs));
                if let Some(message) = self
                    .stepped_rows(index)
                    .map(|rows| rows.step_duration_message.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::AddIntervalsBlock => {
                let block = Block::intervals(
                    NEW_INTERVALS_REPETITIONS,
                    NEW_INTERVALS_WORK_PERCENT,
                    NEW_INTERVALS_WORK_SECS,
                    NEW_INTERVALS_REST_PERCENT,
                    NEW_INTERVALS_REST_SECS,
                )
                .expect("the new intervals block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::AddFreeRideBlock => {
                let block = Block::free_ride(NEW_FREE_RIDE_SECS)
                    .expect("the new free-ride block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::AddTwoPartPattern => {
                self.add_pattern(&NEW_TWO_PART_PATTERN_PERCENTS, &sender);
            }
            ComposerInput::AddThreePartPattern => {
                self.add_pattern(&NEW_THREE_PART_PATTERN_PERCENTS, &sender);
            }
            ComposerInput::PartTargetEdited { index, part, text } => {
                let result = parse_target_percent(&text)
                    .and_then(|percent| self.workout.set_part_target(index, part, percent));
                if let Some(message) = self.target_message(index, part) {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::PartDurationEdited { index, part, text } => {
                let result = parse_block_duration(&text)
                    .and_then(|secs| self.workout.set_part_duration(index, part, secs));
                if let Some(message) = self
                    .pattern_rows(index)
                    .and_then(|rows| rows.duration_messages.get(part).cloned())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::AddPart { index } => match self.workout.add_part(index) {
                Ok(()) => self.blocks_changed(&sender),
                Err(error) => show(&self.blocks_message, &error.to_string()),
            },
            ComposerInput::RemovePart { index, part } => {
                match self.workout.remove_part(index, part) {
                    Ok(()) => self.blocks_changed(&sender),
                    Err(error) => show(&self.blocks_message, &error.to_string()),
                }
            }
            ComposerInput::MoveUp(index) => {
                self.workout.move_block_up(index);
                self.blocks_changed(&sender);
            }
            ComposerInput::MoveDown(index) => {
                self.workout.move_block_down(index);
                self.blocks_changed(&sender);
            }
            ComposerInput::Duplicate(index) => match self.workout.duplicate_block(index) {
                Ok(()) => self.blocks_changed(&sender),
                Err(error) => show(&self.blocks_message, &error.to_string()),
            },
            ComposerInput::Delete(index) => {
                self.workout.delete_block(index);
                self.blocks_changed(&sender);
            }
            ComposerInput::SetFtp(ftp) => {
                self.ftp = Some(ftp);
                self.update_watts();
            }
            ComposerInput::Ride => {
                let _ = sender.output(ComposerOutput::Ride(self.workout.clone()));
            }
            ComposerInput::TrainerConnected(features) => self.trainer = features,
        }
        self.chart.show(&self.workout, self.ftp);
        self.refresh_ride();
    }
}
