//! The composer: one workout's name, description and blocks. Each valid change is saved to the workout's file as it is made, and each refused one shows its message and leaves the file as it was.

use adw::prelude::*;
use flywheel_core::{
    Block, Ftp, LimitError, Workout, WorkoutStore, format_mm_ss, format_total,
    parse_block_duration, parse_target_percent, target_watts,
};
use relm4::prelude::*;

use crate::primary_menu_button;

/// The target of a steady block that Add steady block makes: 100 percent of the FTP.
const NEW_BLOCK_TARGET_PERCENT: u32 = 100;
/// The duration of a steady block that Add steady block makes: five minutes.
const NEW_BLOCK_SECS: u32 = 300;
/// The start target of a ramp block that Add ramp block makes: 50 percent of the FTP.
const NEW_RAMP_START_PERCENT: u32 = 50;
/// The end target of a ramp block that Add ramp block makes: 100 percent of the FTP.
const NEW_RAMP_END_PERCENT: u32 = 100;
/// The duration of a ramp block that Add ramp block makes: ten minutes.
const NEW_RAMP_SECS: u32 = 600;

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
    /// The rider pressed Add ramp block.
    AddRampBlock,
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
}

/// The composer's page. It keeps the workout the rider edits, and the widgets that show what needs to change in place.
pub struct Composer {
    page: adw::NavigationPage,
    store: WorkoutStore,
    workout: Workout,
    ftp: Option<Ftp>,
    name_message: gtk::Label,
    blocks_box: gtk::Box,
    blocks_message: gtk::Label,
    total: gtk::Label,
    save_error: gtk::Label,
    /// The widgets of each block, in the order of the workout's blocks.
    rows: Vec<BlockRows>,
}

/// The widgets of one block that change after it is built: its target fields, and the message under its duration.
struct BlockRows {
    /// One per target field of the block: the target of a steady block, or the start and the end of a ramp block.
    targets: Vec<TargetRow>,
    duration_message: gtk::Label,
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

/// The target percents a block shows, in the order of its target fields: the target of a steady block, or the start and the end of a ramp block.
fn field_percents(block: Block) -> Vec<u32> {
    match block {
        Block::Steady { target_percent, .. } => vec![target_percent],
        Block::Ramp {
            start_percent,
            end_percent,
            ..
        } => vec![start_percent, end_percent],
    }
}

/// A flat icon button for one block. It is insensitive when `enabled` is false, and it sends `make(index)` when pressed.
fn block_button(
    icon: &str,
    tooltip: &str,
    enabled: bool,
    index: usize,
    make: fn(usize) -> ComposerInput,
    sender: &ComponentSender<Composer>,
) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("flat");
    button.set_sensitive(enabled);
    let press = sender.clone();
    button.connect_clicked(move |_| press.input(make(index)));
    button
}

/// Adds the entry row of one target field to `group`, showing `percent`, and returns the row's watts label and message. The text is set before the change signal is connected, so building the row sends no edit.
fn target_field(
    group: &adw::PreferencesGroup,
    title: &str,
    percent: u32,
    index: usize,
    make: fn(usize, String) -> ComposerInput,
    sender: &ComponentSender<Composer>,
) -> TargetRow {
    let row = adw::EntryRow::builder().title(title).build();
    row.set_text(&percent.to_string());
    let watts = gtk::Label::new(None);
    watts.add_css_class("dim-label");
    row.add_suffix(&watts);
    let edits = sender.clone();
    row.connect_changed(move |row| edits.input(make(index, row.text().to_string())));
    group.add(&row);
    TargetRow {
        watts,
        message: message_label(),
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
    let targets = match block {
        Block::Steady { target_percent, .. } => {
            group.set_description(Some("Steady"));
            vec![target_field(
                &group,
                "Target",
                target_percent,
                index,
                |index, text| ComposerInput::TargetEdited { index, text },
                sender,
            )]
        }
        Block::Ramp {
            start_percent,
            end_percent,
            ..
        } => {
            group.set_description(Some("Ramp"));
            vec![
                target_field(
                    &group,
                    "Start target",
                    start_percent,
                    index,
                    |index, text| ComposerInput::StartEdited { index, text },
                    sender,
                ),
                target_field(
                    &group,
                    "End target",
                    end_percent,
                    index,
                    |index, text| ComposerInput::EndEdited { index, text },
                    sender,
                ),
            ]
        }
    };

    let duration = adw::EntryRow::builder().title("Duration").build();
    duration.set_text(&format_mm_ss(block.duration_secs()));
    let duration_sender = sender.clone();
    duration.connect_changed(move |row| {
        duration_sender.input(ComposerInput::DurationEdited {
            index,
            text: row.text().to_string(),
        });
    });
    group.add(&duration);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.append(&block_button(
        "go-up-symbolic",
        "Move block up",
        index > 0,
        index,
        ComposerInput::MoveUp,
        sender,
    ));
    buttons.append(&block_button(
        "go-down-symbolic",
        "Move block down",
        index + 1 < count,
        index,
        ComposerInput::MoveDown,
        sender,
    ));
    buttons.append(&block_button(
        "edit-copy-symbolic",
        "Duplicate block",
        true,
        index,
        ComposerInput::Duplicate,
        sender,
    ));
    buttons.append(&block_button(
        "user-trash-symbolic",
        "Delete block",
        true,
        index,
        ComposerInput::Delete,
        sender,
    ));
    group.set_header_suffix(Some(&buttons));

    let container = gtk::Box::new(gtk::Orientation::Vertical, 6);
    container.append(&group);
    for target in &targets {
        container.append(&target.message);
    }
    let duration_message = message_label();
    container.append(&duration_message);

    (
        container,
        BlockRows {
            targets,
            duration_message,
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
        self.update_total();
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

    /// Shows the message of a refused edit in `message`, or clears it and saves an accepted edit.
    fn apply_edit(&mut self, result: Result<(), LimitError>, message: &gtk::Label) {
        match result {
            Ok(()) => {
                hide(message);
                self.update_watts();
                self.update_total();
                self.autosave();
            }
            Err(error) => show(message, &error.to_string()),
        }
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
    type Output = ();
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
        let add_ramp = gtk::Button::with_label("Add ramp block");
        let ramp_sender = sender.clone();
        add_ramp.connect_clicked(move |_| ramp_sender.input(ComposerInput::AddRampBlock));
        add_blocks.append(&add_steady);
        add_blocks.append(&add_ramp);
        let save_error = message_label();

        let column = gtk::Box::new(gtk::Orientation::Vertical, 18);
        column.append(&details);
        column.append(&name_message);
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
            blocks_box,
            blocks_message,
            total,
            save_error,
            rows: Vec::new(),
        };
        model.rebuild_blocks(&sender);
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
                    .map(|rows| rows.duration_message.clone())
                {
                    self.apply_edit(result, &message);
                }
            }
            ComposerInput::AddSteadyBlock => {
                let block = Block::steady(NEW_BLOCK_TARGET_PERCENT, NEW_BLOCK_SECS)
                    .expect("the new steady block is within the limits");
                self.add_block(block, &sender);
            }
            ComposerInput::AddRampBlock => {
                let block =
                    Block::ramp(NEW_RAMP_START_PERCENT, NEW_RAMP_END_PERCENT, NEW_RAMP_SECS)
                        .expect("the new ramp block is within the limits");
                self.add_block(block, &sender);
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
        }
    }
}
