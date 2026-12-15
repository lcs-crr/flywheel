//! The composer: one workout's name, description and blocks. Each valid change is saved to the workout's file as it is made, and each refused one shows its message and leaves the file as it was.

use std::cmp::Ordering;

use adw::prelude::*;
use flywheel_core::{
    Block, Ftp, LimitError, PATTERN_PARTS_MAX, PATTERN_PARTS_MIN, PowerTarget, PowerZone, Purpose,
    StepTarget, Workout, WorkoutStep, WorkoutStore, format_mm_ss, format_total,
    parse_block_duration, parse_repetitions, parse_rest_duration, parse_steps,
    parse_target_percent, parse_work_duration, target_watts,
};
use flywheel_trainer::Features;
use relm4::prelude::*;

use crate::chart::Chart;
use crate::primary_menu_button;
use crate::ride::blocked_reason;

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
/// The number of stages a ramp gets when the rider makes it stepped.
const STAGES_FROM_RAMP: u32 = 4;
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
    /// The configured zones the rider can choose as a step target.
    pub power_zones: Vec<PowerZone>,
}

/// One power-target choice in a custom step's target-mode row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PowerTargetChoice {
    /// A single FTP-relative target.
    Percent,
    /// A lower and upper FTP-relative target.
    Range,
    /// A configured zone snapshot.
    Zone {
        name: String,
        lower_percent: u32,
        upper_percent: u32,
    },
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
    /// The rider changed a custom step's ramp start target.
    CustomStartEdited {
        index: usize,
        part: usize,
        text: String,
    },
    /// The rider changed a custom step's ramp end target.
    CustomEndEdited {
        index: usize,
        part: usize,
        text: String,
    },
    /// The rider changed the duration of the block at `index`.
    DurationEdited { index: usize, text: String },
    /// The rider changed a custom step's planned duration.
    CustomDurationEdited {
        index: usize,
        part: usize,
        text: String,
    },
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
    /// The rider pressed Add step on a custom repeat block.
    AddCustomStep { index: usize },
    /// The rider pressed Remove part on part `part` (counted from 0) of the pattern block at `index`.
    RemovePart { index: usize, part: usize },
    /// The rider pressed Remove step on a custom repeat block.
    RemoveCustomStep { index: usize, part: usize },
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
    /// The configured power zones changed while the composer is open.
    SetPowerZones(Vec<PowerZone>),
    /// The rider changed a custom step's name.
    StepNameEdited {
        index: usize,
        part: usize,
        text: String,
    },
    /// The rider changed a custom step's notes.
    StepNotesEdited {
        index: usize,
        part: usize,
        text: String,
    },
    /// The rider changed a custom step's optional cadence target.
    StepCadenceEdited {
        index: usize,
        part: usize,
        text: String,
    },
    /// The rider changed a custom step's optional power target.
    StepPowerEdited {
        index: usize,
        part: usize,
        field: usize,
        text: String,
    },
    /// The rider changed the target mode of a custom step.
    StepPowerChoiceChosen {
        index: usize,
        part: usize,
        choice: PowerTargetChoice,
    },
    /// The rider enabled or disabled a custom step's open-ended setting.
    StepOpenEndedChosen {
        index: usize,
        part: usize,
        open_ended: bool,
    },
    /// The rider chose a steady or rising custom warm-up.
    StepWarmUpShapeChosen {
        index: usize,
        part: usize,
        rising: bool,
    },
    /// The rider chose a continuous or stepped custom ramp.
    StepRampShapeChosen {
        index: usize,
        part: usize,
        stepped: bool,
    },
    /// The rider changed the number of stages in a custom stepped ramp. The handler reads both stage fields, which are saved as a pair.
    StepCountEdited { index: usize, part: usize },
    /// The rider changed one stage's duration in a custom stepped ramp. The handler reads both stage fields, which are saved as a pair.
    CustomStepDurationEdited { index: usize, part: usize },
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
    power_zones: Vec<PowerZone>,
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
    /// The messages for custom steps and repeats, or None for a legacy block.
    custom: Option<CustomRows>,
}

/// The widgets of the custom step or steps in a new custom block.
struct CustomRows {
    steps: Vec<CustomStepRows>,
    repetitions_message: Option<gtk::Label>,
    length: Option<gtk::Label>,
}

/// The messages under one custom step's editable fields.
struct CustomStepRows {
    name: gtk::Label,
    notes: gtk::Label,
    cadence: gtk::Label,
    duration: gtk::Label,
    targets: Vec<TargetRow>,
    /// The Steps and Step duration entries of a stepped ramp step, which are saved as a pair.
    stage_fields: Option<(adw::EntryRow, adw::EntryRow)>,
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

/// The widgets of one target field that change after it is built: the entry the rider types in, the watts beside it, and the message under it.
#[derive(Clone)]
struct TargetRow {
    entry: adw::EntryRow,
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

fn parse_cadence(text: &str) -> Result<Option<u32>, LimitError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(LimitError::InvalidCadence);
    }
    text.parse::<u32>()
        .map(Some)
        .map_err(|_| LimitError::InvalidCadence)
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

/// The target percents a block shows, in the order of its target fields.
fn field_percents(block: &Block) -> Vec<u32> {
    match block {
        Block::Steady { target_percent, .. } => vec![*target_percent],
        Block::Ramp {
            start_percent,
            end_percent,
            ..
        }
        | Block::SteppedRamp {
            start_percent,
            end_percent,
            ..
        } => vec![*start_percent, *end_percent],
        Block::Intervals {
            work_percent,
            rest_percent,
            ..
        } => vec![*work_percent, *rest_percent],
        Block::Pattern { parts, .. } => parts
            .as_slice()
            .iter()
            .map(|part| part.target_percent)
            .collect(),
        Block::Step { step } => step_field_percents(step),
        Block::Repeat { steps, .. } => steps.iter().flat_map(step_field_percents).collect(),
        Block::FreeRide { .. } => Vec::new(),
    }
}

fn step_field_percents(step: &WorkoutStep) -> Vec<u32> {
    match &step.target {
        StepTarget::Power { target } => match target {
            PowerTarget::Percent { percent } => vec![*percent],
            PowerTarget::Range {
                lower_percent,
                upper_percent,
            }
            | PowerTarget::Zone {
                lower_percent,
                upper_percent,
                ..
            } => vec![*lower_percent, *upper_percent],
        },
        StepTarget::Ramp {
            start_percent,
            end_percent,
        }
        | StepTarget::SteppedRamp {
            start_percent,
            end_percent,
            ..
        } => vec![*start_percent, *end_percent],
        StepTarget::FreeRide => Vec::new(),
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
    button.set_size_request(48, 48);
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
        entry: row,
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

fn target_choice_label(choice: &PowerTargetChoice) -> String {
    match choice {
        PowerTargetChoice::Percent => "Single target".to_owned(),
        PowerTargetChoice::Range => "Power range".to_owned(),
        PowerTargetChoice::Zone {
            name,
            lower_percent,
            upper_percent,
        } => format!("{name} ({lower_percent}–{upper_percent}%)"),
    }
}

fn target_choices(target: &PowerTarget, zones: &[PowerZone]) -> Vec<PowerTargetChoice> {
    let mut choices = vec![PowerTargetChoice::Percent, PowerTargetChoice::Range];
    choices.extend(zones.iter().map(|zone| PowerTargetChoice::Zone {
        name: zone.name().to_owned(),
        lower_percent: zone.lower_percent(),
        upper_percent: zone.upper_percent(),
    }));
    if let PowerTarget::Zone {
        name,
        lower_percent,
        upper_percent,
    } = target
    {
        let saved = PowerTargetChoice::Zone {
            name: name.clone(),
            lower_percent: *lower_percent,
            upper_percent: *upper_percent,
        };
        if !choices.contains(&saved) {
            choices.push(saved);
        }
    }
    choices
}

fn target_choice_index(target: &PowerTarget, choices: &[PowerTargetChoice]) -> u32 {
    let index = match target {
        PowerTarget::Percent { .. } => choices
            .iter()
            .position(|choice| *choice == PowerTargetChoice::Percent),
        PowerTarget::Range { .. } => choices
            .iter()
            .position(|choice| *choice == PowerTargetChoice::Range),
        PowerTarget::Zone {
            name,
            lower_percent,
            upper_percent,
        } => choices.iter().position(|choice| {
            *choice
                == PowerTargetChoice::Zone {
                    name: name.clone(),
                    lower_percent: *lower_percent,
                    upper_percent: *upper_percent,
                }
        }),
    }
    .unwrap_or(0);
    u32::try_from(index).unwrap_or(0)
}

/// Adds the target-mode row and its editable fields for one custom power step.
fn power_target_fields(
    group: &adw::PreferencesGroup,
    index: usize,
    part: usize,
    target: &PowerTarget,
    zones: &[PowerZone],
    sender: &ComponentSender<Composer>,
) -> Vec<TargetRow> {
    let choices = target_choices(target, zones);
    let model = gtk::StringList::new(&[]);
    for choice in &choices {
        model.append(&target_choice_label(choice));
    }
    let mode_row = adw::ComboRow::builder()
        .title("Power target type")
        .model(&model)
        .build();
    mode_row.set_selected(target_choice_index(target, &choices));
    let selection = sender.clone();
    mode_row.connect_selected_notify(move |row| {
        if let Some(choice) = choices.get(row.selected() as usize).cloned() {
            selection.input(ComposerInput::StepPowerChoiceChosen {
                index,
                part,
                choice,
            });
        }
    });
    group.add(&mode_row);

    let (lower, upper) = target.bounds_percent();
    match target {
        PowerTarget::Percent { percent } => vec![target_field(
            group,
            "Target",
            *percent,
            move |text| ComposerInput::StepPowerEdited {
                index,
                part,
                field: 0,
                text,
            },
            sender,
        )],
        PowerTarget::Range { .. } | PowerTarget::Zone { .. } => {
            let rows = vec![
                target_field(
                    group,
                    "Lower target",
                    lower,
                    move |text| ComposerInput::StepPowerEdited {
                        index,
                        part,
                        field: 0,
                        text,
                    },
                    sender,
                ),
                target_field(
                    group,
                    "Upper target",
                    upper,
                    move |text| ComposerInput::StepPowerEdited {
                        index,
                        part,
                        field: 1,
                        text,
                    },
                    sender,
                ),
            ];
            // A zone is a snapshot of its configured bounds, so editing a bound would leave a zone name on a range that is not the zone's. The rider switches to Power range, which starts from the same bounds, to change them.
            if matches!(target, PowerTarget::Zone { .. }) {
                for row in &rows {
                    row.entry.set_editable(false);
                }
            }
            rows
        }
    }
}

/// Adds the shape rows of a custom step by what it targets, never by its name, so renaming a step changes no control. A step with a power target or a ramp has a Target shape row to make it Steady or Rising, and a ramp also has a Ramp shape row to make it Continuous or Stepped. A free ride has neither.
fn custom_step_shape_row(
    group: &adw::PreferencesGroup,
    index: usize,
    part: usize,
    target: &StepTarget,
    sender: &ComponentSender<Composer>,
) {
    if matches!(target, StepTarget::FreeRide) {
        return;
    }
    let shapes = gtk::StringList::new(&WARM_UP_SHAPES);
    let row = adw::ComboRow::builder()
        .title("Target shape")
        .model(&shapes)
        .build();
    row.set_selected(u32::from(matches!(
        target,
        StepTarget::Ramp { .. } | StepTarget::SteppedRamp { .. }
    )));
    let choices = sender.clone();
    row.connect_selected_notify(move |row| {
        choices.input(ComposerInput::StepWarmUpShapeChosen {
            index,
            part,
            rising: row.selected() == RISING_SHAPE,
        });
    });
    group.add(&row);
    if matches!(
        target,
        StepTarget::Ramp { .. } | StepTarget::SteppedRamp { .. }
    ) {
        let stepped = matches!(target, StepTarget::SteppedRamp { .. });
        ramp_shape_row_for_step(group, index, part, stepped, sender);
    }
}

fn ramp_shape_row_for_step(
    group: &adw::PreferencesGroup,
    index: usize,
    part: usize,
    stepped: bool,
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
        choices.input(ComposerInput::StepRampShapeChosen {
            index,
            part,
            stepped: row.selected() == 1,
        });
    });
    group.add(&row);
}

fn custom_step_rows(
    group: &adw::PreferencesGroup,
    index: usize,
    part: usize,
    step: &WorkoutStep,
    zones: &[PowerZone],
    sender: &ComponentSender<Composer>,
) -> CustomStepRows {
    let _name_row = entry_row(
        group,
        "Step name",
        &step.name,
        move |text| ComposerInput::StepNameEdited { index, part, text },
        sender,
    );
    let _notes_row = entry_row(
        group,
        "Notes",
        &step.notes,
        move |text| ComposerInput::StepNotesEdited { index, part, text },
        sender,
    );
    let _cadence_row = entry_row(
        group,
        "Cadence target (rpm)",
        &step
            .cadence_target
            .map_or(String::new(), |value| value.to_string()),
        move |text| ComposerInput::StepCadenceEdited { index, part, text },
        sender,
    );
    let open_ended = adw::SwitchRow::builder()
        .title("Open-ended")
        .active(step.open_ended)
        .build();
    let toggle = sender.clone();
    open_ended.connect_active_notify(move |row| {
        toggle.input(ComposerInput::StepOpenEndedChosen {
            index,
            part,
            open_ended: row.is_active(),
        });
    });
    group.add(&open_ended);

    let mut stage_fields = None;
    let targets = match &step.target {
        StepTarget::Power { target } => {
            let fields = power_target_fields(group, index, part, target, zones, sender);
            entry_row(
                group,
                "Duration",
                &format_mm_ss(step.duration_secs),
                move |text| ComposerInput::CustomDurationEdited { index, part, text },
                sender,
            );
            fields
        }
        StepTarget::Ramp {
            start_percent,
            end_percent,
        }
        | StepTarget::SteppedRamp {
            start_percent,
            end_percent,
            ..
        } => {
            let start = target_field(
                group,
                "Start target",
                *start_percent,
                move |text| ComposerInput::CustomStartEdited { index, part, text },
                sender,
            );
            let end = target_field(
                group,
                "End target",
                *end_percent,
                move |text| ComposerInput::CustomEndEdited { index, part, text },
                sender,
            );
            if let StepTarget::SteppedRamp { steps, .. } = &step.target {
                let count_row = entry_row(
                    group,
                    "Steps",
                    &steps.to_string(),
                    move |_| ComposerInput::StepCountEdited { index, part },
                    sender,
                );
                let duration_row = entry_row(
                    group,
                    "Step duration",
                    &format_mm_ss(step.duration_secs / *steps),
                    move |_| ComposerInput::CustomStepDurationEdited { index, part },
                    sender,
                );
                stage_fields = Some((count_row, duration_row));
            } else {
                entry_row(
                    group,
                    "Duration",
                    &format_mm_ss(step.duration_secs),
                    move |text| ComposerInput::CustomDurationEdited { index, part, text },
                    sender,
                );
            }
            vec![start, end]
        }
        StepTarget::FreeRide => {
            entry_row(
                group,
                "Duration",
                &format_mm_ss(step.duration_secs),
                move |text| ComposerInput::CustomDurationEdited { index, part, text },
                sender,
            );
            Vec::new()
        }
    };
    let name = message_label();
    let notes = message_label();
    let cadence = message_label();
    let duration = message_label();
    CustomStepRows {
        name,
        notes,
        cadence,
        duration,
        targets,
        stage_fields,
    }
}

/// What heads a custom step: its name, escaped because a description is read as markup, or "Step" while the name is blank.
fn step_heading(name: &str) -> gtk::glib::GString {
    let shown = if name.trim().is_empty() { "Step" } else { name };
    gtk::glib::markup_escape_text(shown)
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
    zones: &[PowerZone],
    sender: &ComponentSender<Composer>,
) -> (gtk::Box, BlockRows) {
    let group = adw::PreferencesGroup::new();
    group.set_title(&format!("Block {}", index + 1));
    if block.purpose() == Some(Purpose::WarmUp) {
        shape_row(&group, index, matches!(&block, Block::Ramp { .. }), sender);
    }
    let mut custom = None;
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
        Block::Step { step } => {
            group.set_description(Some(&step_heading(&step.name)));
            custom_step_shape_row(&group, index, 0, &step.target, sender);
            let step_rows = custom_step_rows(&group, index, 0, &step, zones, sender);
            let duration = step_rows.duration.clone();
            let target_rows = step_rows.targets.clone();
            custom = Some(CustomRows {
                steps: vec![step_rows],
                repetitions_message: None,
                length: None,
            });
            (target_rows, Some(duration), None, None, None)
        }
        Block::Repeat { repetitions, steps } => {
            group.set_description(Some("Repeated steps"));
            entry_row(
                &group,
                "Repetitions",
                &repetitions.to_string(),
                move |text| ComposerInput::RepetitionsEdited { index, text },
                sender,
            );
            let repetitions_message = message_label();
            let mut step_rows = Vec::new();
            let mut target_rows = Vec::new();
            for (part, step) in steps.iter().enumerate() {
                let number = part + 1;
                let header = adw::ActionRow::builder()
                    .title(format!("Step {number}"))
                    .build();
                header.add_suffix(&block_button(
                    "list-remove-symbolic",
                    &format!("Remove step {number}"),
                    steps.len() > PATTERN_PARTS_MIN,
                    move || ComposerInput::RemoveCustomStep { index, part },
                    sender,
                ));
                group.add(&header);
                custom_step_shape_row(&group, index, part, &step.target, sender);
                let rows = custom_step_rows(&group, index, part, step, zones, sender);
                target_rows.extend(rows.targets.clone());
                step_rows.push(rows);
            }
            let add_step = gtk::Button::with_label("Add step");
            add_step.set_sensitive(steps.len() < PATTERN_PARTS_MAX);
            let add_step_sender = sender.clone();
            add_step.connect_clicked(move |_| {
                add_step_sender.input(ComposerInput::AddCustomStep { index });
            });
            group.add(&add_step);
            let length = gtk::Label::new(None);
            length.add_css_class("dim-label");
            length.set_xalign(0.0);
            custom = Some(CustomRows {
                steps: step_rows,
                repetitions_message: Some(repetitions_message),
                length: Some(length),
            });
            (target_rows, None, None, None, None)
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

    let buttons = adw::WrapBox::new();
    buttons.set_hexpand(true);
    buttons.set_child_spacing(6);
    buttons.set_line_spacing(6);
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
    let container = gtk::Box::new(gtk::Orientation::Vertical, 6);
    container.append(&group);
    container.append(&buttons);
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
    if let Some(custom) = &custom {
        if let Some(message) = &custom.repetitions_message {
            container.append(message);
        }
        for step in &custom.steps {
            container.append(&step.name);
            container.append(&step.notes);
            container.append(&step.cadence);
            // A standalone step already put its duration message in the container as the block's duration message, and a widget has one parent.
            if duration_message.is_none() {
                container.append(&step.duration);
            }
        }
        if let Some(length) = &custom.length {
            container.append(length);
        }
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
            custom,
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
            let (container, rows) = block_widgets(index, count, block, &self.power_zones, sender);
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
            let length = match (&rows.intervals, &rows.stepped, &rows.pattern, &rows.custom) {
                (Some(intervals), _, _, _) => &intervals.length,
                (None, Some(stepped), _, _) => &stepped.length,
                (None, None, Some(pattern), _) => &pattern.length,
                (None, None, None, Some(custom)) => {
                    let Some(length) = custom.length.as_ref() else {
                        continue;
                    };
                    length
                }
                (None, None, None, None) => continue,
            };
            length.set_label(&format!(
                "Block length {}",
                format_total(u64::from(block.duration_secs()))
            ));
        }
    }

    /// Shows the description of each block that has one that can change: a custom step is headed by its current name, whatever it targets, and a legacy stepped ramp block follows its start and end targets.
    fn update_descriptions(&self) {
        for (block, rows) in self.workout.blocks.iter().zip(&self.rows) {
            match block {
                Block::Step { step } => rows.group.set_description(Some(&step_heading(&step.name))),
                Block::SteppedRamp {
                    start_percent,
                    end_percent,
                    ..
                } => rows
                    .group
                    .set_description(Some(stepped_description(*start_percent, *end_percent))),
                _ => {}
            }
        }
    }

    /// Saves the stage count and the stage duration that the two fields of a stepped ramp step show, as one setting: the step lasts the count times the stage duration. Both displayed values are read and checked together, so a refused edit never leaves the saved step apart from what the fields show.
    fn save_stage_fields(&mut self, index: usize, part: usize) -> Result<(), LimitError> {
        let Some((count, step_duration)) = self
            .custom_step_rows(index, part)
            .and_then(|rows| rows.stage_fields.as_ref())
            .map(|(count, duration)| (count.text().to_string(), duration.text().to_string()))
        else {
            return Ok(());
        };
        let count = parse_steps(&count)?;
        let duration_secs = parse_block_duration(&step_duration)?
            .checked_mul(count)
            .ok_or(LimitError::InvalidStepDuration)?;
        self.workout.update_custom_step(index, part, |step| {
            if let StepTarget::SteppedRamp { steps, .. } = &mut step.target {
                *steps = count;
                step.duration_secs = duration_secs;
            }
        })
    }

    /// Shows each target in watts of the FTP, or hides the watts while the FTP is unknown.
    fn update_watts(&self) {
        for (block, rows) in self.workout.blocks.iter().zip(&self.rows) {
            for (percent, target) in field_percents(block).into_iter().zip(&rows.targets) {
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

    fn custom_step_rows(&self, index: usize, part: usize) -> Option<&CustomStepRows> {
        self.rows.get(index)?.custom.as_ref()?.steps.get(part)
    }

    fn custom_step(&self, index: usize, part: usize) -> Option<&WorkoutStep> {
        match self.workout.blocks.get(index)? {
            Block::Step { step } if part == 0 => Some(step),
            Block::Repeat { steps, .. } => steps.get(part),
            _ => None,
        }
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
        let steps: Vec<WorkoutStep> = percents
            .iter()
            .enumerate()
            .map(|(index, &percent)| {
                WorkoutStep::new(
                    format!("Step {}", index + 1),
                    StepTarget::Power {
                        target: PowerTarget::percent(percent)
                            .expect("the new step target is within the limits"),
                    },
                    NEW_PATTERN_PART_SECS,
                )
                .expect("the new custom step is within the limits")
            })
            .collect();
        let block = Block::repeat(NEW_PATTERN_REPETITIONS, &steps)
            .expect("the new pattern block is within the limits");
        self.add_block(block, sender);
    }

    /// Adds `block` at the end of the workout, or shows the message of the limit that it breaks.
    fn add_block(&mut self, block: Block, sender: &ComponentSender<Self>) {
        // The block is added as the custom step a reopened workout would hold, so its range, name, notes, cadence and open-ended setting are editable at once and it exports as it will after a reopen.
        match self.workout.add_block(block.into_custom_steps()) {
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
            mut workout,
            ftp,
            power_zones,
        } = init;
        let converted_legacy_steps = workout.convert_legacy_steps();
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
        let add_cool_down = gtk::Button::with_label("Add cool-down");
        let cool_down_sender = sender.clone();
        add_cool_down
            .connect_clicked(move |_| cool_down_sender.input(ComposerInput::AddCoolDownBlock));
        let add_active = gtk::Button::with_label("Add active block");
        let active_sender = sender.clone();
        add_active.connect_clicked(move |_| active_sender.input(ComposerInput::AddActiveBlock));
        let add_recovery = gtk::Button::with_label("Add recovery");
        let recovery_sender = sender.clone();
        add_recovery
            .connect_clicked(move |_| recovery_sender.input(ComposerInput::AddRecoveryBlock));
        let add_warm_up = gtk::Button::with_label("Add warm-up");
        let warm_up_sender = sender.clone();
        add_warm_up.connect_clicked(move |_| warm_up_sender.input(ComposerInput::AddWarmUpBlock));
        let add_ramp_up = gtk::Button::with_label("Add ramp up");
        let ramp_up_sender = sender.clone();
        add_ramp_up.connect_clicked(move |_| ramp_up_sender.input(ComposerInput::AddRampUpBlock));
        let add_ramp_down = gtk::Button::with_label("Add ramp down");
        let ramp_down_sender = sender.clone();
        add_ramp_down
            .connect_clicked(move |_| ramp_down_sender.input(ComposerInput::AddRampDownBlock));
        let add_two_part = gtk::Button::with_label("Add two-step repeat");
        let two_part_sender = sender.clone();
        add_two_part
            .connect_clicked(move |_| two_part_sender.input(ComposerInput::AddTwoPartPattern));
        let add_three_part = gtk::Button::with_label("Add three-step repeat");
        let three_part_sender = sender.clone();
        add_three_part
            .connect_clicked(move |_| three_part_sender.input(ComposerInput::AddThreePartPattern));
        add_blocks.append(&add_warm_up);
        add_blocks.append(&add_active);
        add_blocks.append(&add_recovery);
        add_blocks.append(&add_cool_down);
        add_blocks.append(&add_two_part);
        add_blocks.append(&add_three_part);
        add_blocks.append(&add_ramp_up);
        add_blocks.append(&add_ramp_down);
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
        crate::focus_scroll::keep_focused_entry_visible(&scrolled);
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
            power_zones,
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
        if converted_legacy_steps {
            model.autosave();
        }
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
            ComposerInput::StepNameEdited { index, part, text } => {
                let result = self
                    .workout
                    .update_custom_step(index, part, |step| step.name = text);
                if let Some(message) = self
                    .custom_step_rows(index, part)
                    .map(|rows| rows.name.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::StepNotesEdited { index, part, text } => {
                let result = self
                    .workout
                    .update_custom_step(index, part, |step| step.notes = text);
                if let Some(message) = self
                    .custom_step_rows(index, part)
                    .map(|rows| rows.notes.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::StepCadenceEdited { index, part, text } => {
                let cadence = parse_cadence(&text);
                let result = cadence.and_then(|cadence| {
                    self.workout
                        .update_custom_step(index, part, |step| step.cadence_target = cadence)
                });
                if let Some(message) = self
                    .custom_step_rows(index, part)
                    .map(|rows| rows.cadence.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::StepPowerEdited {
                index,
                part,
                field,
                text,
            } => {
                let is_range = matches!(
                    self.custom_step(index, part).map(|step| &step.target),
                    Some(StepTarget::Power {
                        target: PowerTarget::Range { .. }
                    })
                );
                let result = if is_range {
                    // The two bounds are one setting: the lower must not pass the upper. Both displayed values are read and checked together, so a refused edit never leaves the saved range apart from what the fields show.
                    let drafts: Option<(String, String)> = self
                        .custom_step_rows(index, part)
                        .and_then(|rows| match rows.targets.as_slice() {
                            [lower, upper] => Some((
                                lower.entry.text().to_string(),
                                upper.entry.text().to_string(),
                            )),
                            _ => None,
                        });
                    match drafts {
                        Some((lower, upper)) => parse_target_percent(&lower)
                            .and_then(|lower| {
                                parse_target_percent(&upper).map(|upper| (lower, upper))
                            })
                            .and_then(|(lower, upper)| {
                                self.workout.update_custom_step(index, part, |step| {
                                    if let StepTarget::Power {
                                        target:
                                            PowerTarget::Range {
                                                lower_percent,
                                                upper_percent,
                                            },
                                    } = &mut step.target
                                    {
                                        *lower_percent = lower;
                                        *upper_percent = upper;
                                    }
                                })
                            }),
                        None => Ok(()),
                    }
                } else {
                    parse_target_percent(&text).and_then(|percent| {
                        self.workout.update_custom_step(index, part, |step| {
                            if let StepTarget::Power {
                                target: PowerTarget::Percent { percent: target },
                            } = &mut step.target
                                && field == 0
                            {
                                *target = percent;
                            }
                        })
                    })
                };
                let messages: Vec<gtk::Label> = self
                    .custom_step_rows(index, part)
                    .map(|rows| rows.targets.iter().map(|row| row.message.clone()).collect())
                    .unwrap_or_default();
                if let Some(message) = messages.get(field).cloned() {
                    let accepted = result.is_ok();
                    self.apply_edit(result, &message);
                    if accepted {
                        // An accepted pair clears the refusal under the other field too.
                        for other in &messages {
                            hide(other);
                        }
                    }
                }
            }
            ComposerInput::StepPowerChoiceChosen {
                index,
                part,
                choice,
            } => {
                let current = self
                    .custom_step(index, part)
                    .map(|step| step.target.clone());
                let target = match (choice, current) {
                    (PowerTargetChoice::Percent, Some(StepTarget::Power { target })) => {
                        Some(PowerTarget::percent(target.midpoint_percent()))
                    }
                    (PowerTargetChoice::Percent, _) => Some(PowerTarget::percent(100)),
                    (PowerTargetChoice::Range, Some(StepTarget::Power { target })) => {
                        let (lower, upper) = target.bounds_percent();
                        Some(PowerTarget::range(lower, upper))
                    }
                    (PowerTargetChoice::Range, _) => Some(PowerTarget::range(100, 100)),
                    (
                        PowerTargetChoice::Zone {
                            name,
                            lower_percent,
                            upper_percent,
                        },
                        _,
                    ) => Some(PowerTarget::zone(name, lower_percent, upper_percent)),
                };
                let result = match target {
                    Some(Ok(target)) => self.workout.update_custom_step(index, part, |step| {
                        step.target = StepTarget::Power { target };
                    }),
                    Some(Err(error)) => Err(error),
                    None => Ok(()),
                };
                match result {
                    Ok(()) => self.blocks_changed(&sender),
                    Err(error) => {
                        show(&self.blocks_message, &error.to_string());
                        self.rebuild_blocks(&sender);
                    }
                }
            }
            ComposerInput::StepOpenEndedChosen {
                index,
                part,
                open_ended,
            } => {
                let result = self.workout.update_custom_step(index, part, |step| {
                    step.open_ended = open_ended;
                });
                if let Some(message) = self
                    .custom_step_rows(index, part)
                    .map(|rows| rows.duration.clone())
                {
                    self.apply_edit(result, &message);
                }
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
            ComposerInput::CustomStartEdited { index, part, text } => {
                let result = parse_target_percent(&text)
                    .map_err(|_| LimitError::InvalidStartTarget)
                    .and_then(|percent| {
                        self.workout.update_custom_step(index, part, |step| {
                            match &mut step.target {
                                StepTarget::Ramp { start_percent, .. }
                                | StepTarget::SteppedRamp { start_percent, .. } => {
                                    *start_percent = percent;
                                }
                                _ => {}
                            }
                        })
                    });
                if let Some(message) = self
                    .custom_step_rows(index, part)
                    .and_then(|rows| rows.targets.first())
                    .map(|target| target.message.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::CustomEndEdited { index, part, text } => {
                let result = parse_target_percent(&text)
                    .map_err(|_| LimitError::InvalidEndTarget)
                    .and_then(|percent| {
                        self.workout.update_custom_step(index, part, |step| {
                            match &mut step.target {
                                StepTarget::Ramp { end_percent, .. }
                                | StepTarget::SteppedRamp { end_percent, .. } => {
                                    *end_percent = percent;
                                }
                                _ => {}
                            }
                        })
                    });
                if let Some(message) = self
                    .custom_step_rows(index, part)
                    .and_then(|rows| rows.targets.get(1))
                    .map(|target| target.message.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::CustomDurationEdited { index, part, text } => {
                let result = parse_block_duration(&text).and_then(|secs| {
                    self.workout.update_custom_step(index, part, |step| {
                        step.duration_secs = secs;
                    })
                });
                if let Some(message) = self
                    .custom_step_rows(index, part)
                    .map(|rows| rows.duration.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::StepWarmUpShapeChosen {
                index,
                part,
                rising,
            } => {
                let current = self
                    .custom_step(index, part)
                    .map(|step| step.target.clone());
                if !matches!(current, Some(StepTarget::FreeRide) | None) {
                    let result = self.workout.update_custom_step(index, part, |step| {
                        let start_percent = match &step.target {
                            StepTarget::Power { target } => target.midpoint_percent(),
                            StepTarget::Ramp { start_percent, .. }
                            | StepTarget::SteppedRamp { start_percent, .. } => *start_percent,
                            StepTarget::FreeRide => return,
                        };
                        step.target = if rising {
                            StepTarget::Ramp {
                                start_percent,
                                end_percent: (start_percent + 30).min(300),
                            }
                        } else {
                            StepTarget::Power {
                                target: PowerTarget::Percent {
                                    percent: start_percent,
                                },
                            }
                        };
                    });
                    match result {
                        Ok(()) => self.blocks_changed(&sender),
                        Err(error) => {
                            show(&self.blocks_message, &error.to_string());
                            self.rebuild_blocks(&sender);
                        }
                    }
                }
            }
            ComposerInput::StepRampShapeChosen {
                index,
                part,
                stepped,
            } => {
                let result = self.workout.update_custom_step(index, part, |step| {
                    step.target = match &step.target {
                        StepTarget::Ramp {
                            start_percent,
                            end_percent,
                        } if stepped => {
                            // Every stage lasts the same, so the length is rounded down to a whole number of seconds a stage, as a stepped ramp block was. A stage lasts two seconds at least, so the step still lasts the five seconds a step needs.
                            step.duration_secs =
                                (step.duration_secs / STAGES_FROM_RAMP).max(2) * STAGES_FROM_RAMP;
                            StepTarget::SteppedRamp {
                                start_percent: *start_percent,
                                end_percent: *end_percent,
                                steps: STAGES_FROM_RAMP,
                            }
                        }
                        StepTarget::SteppedRamp {
                            start_percent,
                            end_percent,
                            ..
                        } if !stepped => StepTarget::Ramp {
                            start_percent: *start_percent,
                            end_percent: *end_percent,
                        },
                        target => target.clone(),
                    };
                });
                match result {
                    Ok(()) => self.blocks_changed(&sender),
                    Err(error) => {
                        show(&self.blocks_message, &error.to_string());
                        self.rebuild_blocks(&sender);
                    }
                }
            }
            ComposerInput::StepCountEdited { index, part, .. } => {
                // Like a stepped ramp block, the step keeps the duration of each stage that the Step duration field shows, so the total moves with the count.
                let result = self.save_stage_fields(index, part);
                if let Some(message) = self
                    .custom_step_rows(index, part)
                    .map(|rows| rows.duration.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::CustomStepDurationEdited { index, part, .. } => {
                let result = self.save_stage_fields(index, part);
                if let Some(message) = self
                    .custom_step_rows(index, part)
                    .map(|rows| rows.duration.clone())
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
                    })
                    .or_else(|| {
                        self.rows
                            .get(index)?
                            .custom
                            .as_ref()?
                            .repetitions_message
                            .clone()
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
            ComposerInput::AddCustomStep { index } => {
                match self.workout.add_custom_repeat_step(index) {
                    Ok(()) => self.blocks_changed(&sender),
                    Err(error) => show(&self.blocks_message, &error.to_string()),
                }
            }
            ComposerInput::RemoveCustomStep { index, part } => {
                match self.workout.remove_custom_repeat_step(index, part) {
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
            ComposerInput::SetPowerZones(zones) => {
                self.power_zones = zones;
                self.rebuild_blocks(&sender);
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
