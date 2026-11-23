//! The ride page: the countdown, the block that the ride is in, the pause and stop buttons, the complete page, and the message when the trainer is lost. The page owns the ride's session, and it reads the clock on a timer while it is open.

use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use flywheel_core::{LiveReadings, Ride, RideState, format_total};
use flywheel_trainer::{Reading, Trainer};
use gtk::glib;
use relm4::prelude::*;
use relm4::tokio::sync::broadcast::error::RecvError;
use relm4::tokio::sync::oneshot;

use crate::ride::{CommandQueue, RideClock, Session};

/// How often the page reads the clock, so its labels are at most this late.
const TICK: Duration = Duration::from_millis(100);

const COUNTDOWN_PAGE: &str = "countdown";
const RIDING_PAGE: &str = "riding";
const COMPLETE_PAGE: &str = "complete";

/// What the ride page starts from.
pub struct RideScreenInit {
    /// The workout's name, which the page's title shows.
    pub workout_name: String,
    /// The ride, planned and at the FTP.
    pub ride: Ride,
    /// The trainer that the ride sends its commands to.
    pub trainer: Arc<dyn Trainer>,
    /// The clock that the ride reads its time from.
    pub clock: Arc<dyn RideClock>,
}

/// What the ride page reacts to.
#[derive(Debug)]
pub enum RideScreenInput {
    /// The timer fired, so the ride takes the time that passed.
    Tick,
    /// The rider pressed Pause or Resume.
    TogglePause,
    /// The rider pressed Stop, or Back to library on the complete page.
    Stop,
    /// The trainer disconnected, so the ride pauses and says so.
    TrainerLost,
    /// The trainer sent a reading, which arrived at `at` on the ride clock.
    Reading { at: Duration, reading: Reading },
    /// The rider pressed Skip block.
    SkipBlock,
    /// The rider pressed Intensity −5%.
    Easier,
    /// The rider pressed Intensity +5%.
    Harder,
    /// The rider pressed Grade −1%, on a free ride.
    GradeDown,
    /// The rider pressed Grade +1%, on a free ride.
    GradeUp,
    /// The window is closing. The trainer is told to stop, and `done` is sent once it has taken every command so far.
    Flush(oneshot::Sender<()>),
}

/// What the ride page reports to the workspace.
#[derive(Debug)]
pub enum RideOutput {
    /// The rider left the ride, so the workspace goes back to the library.
    Leave,
}

/// The ride page. It keeps the session, and the labels and buttons that change while the ride runs.
pub struct RideScreen {
    session: Session,
    timer: Option<glib::SourceId>,
    lost: bool,
    stack: gtk::Stack,
    controls: gtk::Box,
    pause: gtk::Button,
    lost_message: gtk::Label,
    countdown: gtk::Label,
    block: gtk::Label,
    part: gtk::Label,
    target: gtk::Label,
    time_left: gtk::Label,
    elapsed: gtk::Label,
    complete_elapsed: gtk::Label,
    /// The readings of this ride, so far, and the clock that stamps them.
    readings: LiveReadings,
    clock: Arc<dyn RideClock>,
    readings_task: ReadingsTask,
    intensity: gtk::Label,
    workout_left: gtk::Label,
    next: gtk::Label,
    power: gtk::Label,
    cadence: gtk::Label,
    heart_rate: gtk::Label,
    tuning: gtk::Box,
    easier: gtk::Button,
    harder: gtk::Button,
    skip: gtk::Button,
    grade: gtk::Label,
    grades: gtk::Box,
    grade_down: gtk::Button,
    grade_up: gtk::Button,
}

/// The task that forwards the trainer's readings to the page. It stops when the page is dropped.
struct ReadingsTask(Option<relm4::JoinHandle<()>>);

impl ReadingsTask {
    /// Stops the task, once. No reading reaches the page after this.
    fn stop(&mut self) {
        if let Some(task) = self.0.take() {
            task.abort();
        }
    }
}

impl Drop for ReadingsTask {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A small line of text, for a label that is secondary to the page's main text.
fn small(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("caption");
    label
}

/// A large line of text, for the main thing on a page.
fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("title-1");
    label.set_wrap(true);
    label
}

/// A line of text under the heading.
fn detail(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("title-4");
    label.set_wrap(true);
    label
}

/// A centred column of the given widgets.
fn column(children: &[&gtk::Widget]) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.set_valign(gtk::Align::Center);
    for child in children {
        column.append(*child);
    }
    column
}

/// The road grade in words, with a true minus sign for a downhill, as the grade buttons have.
fn grade_text(percent: i32) -> String {
    if percent < 0 {
        format!("Grade −{}%", percent.unsigned_abs())
    } else {
        format!("Grade {percent}%")
    }
}

impl SimpleComponent for RideScreen {
    type Init = RideScreenInit;
    type Input = RideScreenInput;
    type Output = RideOutput;
    type Root = adw::NavigationPage;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::NavigationPage::builder().title("Ride").build()
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        root.set_title(&init.workout_name);

        let countdown = heading("");
        let countdown_page = column(&[countdown.upcast_ref()]);

        let block = heading("");
        let part = detail("");
        let target = detail("");
        let grade = detail("");
        grade.set_visible(false);
        let time_left = detail("");
        let workout_left = detail("");
        let next = detail("");
        let power = detail("— W");
        let cadence = detail("— rpm");
        let heart_rate = detail("— bpm");
        heart_rate.set_visible(false);
        let live = gtk::Box::new(gtk::Orientation::Horizontal, 24);
        live.set_halign(gtk::Align::Center);
        live.append(&power);
        live.append(&cadence);
        live.append(&heart_rate);
        let elapsed = detail("");
        let intensity = small("Intensity 100%");
        let riding_page = column(&[
            block.upcast_ref(),
            part.upcast_ref(),
            target.upcast_ref(),
            grade.upcast_ref(),
            time_left.upcast_ref(),
            workout_left.upcast_ref(),
            next.upcast_ref(),
            live.upcast_ref(),
            elapsed.upcast_ref(),
            intensity.upcast_ref(),
        ]);

        let complete_title = heading("Workout complete");
        let complete_elapsed = detail("");
        let back = gtk::Button::with_label("Back to library");
        back.add_css_class("pill");
        back.set_halign(gtk::Align::Center);
        let back_sender = sender.clone();
        back.connect_clicked(move |_| back_sender.input(RideScreenInput::Stop));
        let complete_page = column(&[
            complete_title.upcast_ref(),
            complete_elapsed.upcast_ref(),
            back.upcast_ref(),
        ]);

        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::None);
        stack.set_vexpand(true);
        stack.add_named(&countdown_page, Some(COUNTDOWN_PAGE));
        stack.add_named(&riding_page, Some(RIDING_PAGE));
        stack.add_named(&complete_page, Some(COMPLETE_PAGE));

        let lost_message = gtk::Label::new(Some("The trainer disconnected."));
        lost_message.add_css_class("error");
        lost_message.set_wrap(true);
        lost_message.set_visible(false);

        let pause = gtk::Button::with_label("Pause");
        let pause_sender = sender.clone();
        pause.connect_clicked(move |_| pause_sender.input(RideScreenInput::TogglePause));
        let stop = gtk::Button::with_label("Stop");
        stop.add_css_class("destructive-action");
        let stop_sender = sender.clone();
        stop.connect_clicked(move |_| stop_sender.input(RideScreenInput::Stop));
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        controls.set_halign(gtk::Align::Center);
        controls.append(&pause);
        controls.append(&stop);

        let easier = gtk::Button::with_label("Intensity −5%");
        let easier_sender = sender.clone();
        easier.connect_clicked(move |_| easier_sender.input(RideScreenInput::Easier));
        let harder = gtk::Button::with_label("Intensity +5%");
        let harder_sender = sender.clone();
        harder.connect_clicked(move |_| harder_sender.input(RideScreenInput::Harder));
        let skip = gtk::Button::with_label("Skip block");
        let skip_sender = sender.clone();
        skip.connect_clicked(move |_| skip_sender.input(RideScreenInput::SkipBlock));
        let tuning = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        tuning.set_halign(gtk::Align::Center);
        tuning.append(&easier);
        tuning.append(&harder);
        tuning.append(&skip);

        let grade_down = gtk::Button::with_label("Grade −1%");
        let grade_down_sender = sender.clone();
        grade_down.connect_clicked(move |_| grade_down_sender.input(RideScreenInput::GradeDown));
        let grade_up = gtk::Button::with_label("Grade +1%");
        let grade_up_sender = sender.clone();
        grade_up.connect_clicked(move |_| grade_up_sender.input(RideScreenInput::GradeUp));
        let grades = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        grades.set_halign(gtk::Align::Center);
        grades.set_visible(false);
        grades.append(&grade_down);
        grades.append(&grade_up);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
        content.set_margin_top(24);
        content.set_margin_bottom(24);
        content.set_margin_start(12);
        content.set_margin_end(12);
        content.append(&stack);
        content.append(&lost_message);
        content.append(&tuning);
        content.append(&grades);
        content.append(&controls);

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());
        toolbar.set_content(Some(&content));
        root.set_child(Some(&toolbar));

        let clock = init.clock.clone();
        let mut trainer_readings = init.trainer.readings();
        let input = sender.input_sender().clone();
        let forward_clock = clock.clone();
        let readings_task = relm4::spawn(async move {
            loop {
                match trainer_readings.recv().await {
                    Ok(reading) => {
                        let at = forward_clock.now();
                        if input
                            .send(RideScreenInput::Reading { at, reading })
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });

        let mut session = Session::new(init.ride, init.clock, CommandQueue::new(init.trainer));
        session.start();

        let tick = sender.clone();
        let timer = glib::timeout_add_local(TICK, move || {
            tick.input(RideScreenInput::Tick);
            glib::ControlFlow::Continue
        });

        let model = RideScreen {
            session,
            timer: Some(timer),
            lost: false,
            stack,
            controls,
            pause,
            lost_message,
            countdown,
            block,
            part,
            target,
            time_left,
            elapsed,
            complete_elapsed,
            readings: LiveReadings::default(),
            clock,
            readings_task: ReadingsTask(Some(readings_task)),
            intensity,
            workout_left,
            next,
            power,
            cadence,
            heart_rate,
            tuning,
            easier,
            harder,
            skip,
            grade,
            grades,
            grade_down,
            grade_up,
        };
        model.refresh();
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            RideScreenInput::Tick => self.session.tick(),
            RideScreenInput::TogglePause => match self.session.ride().state() {
                RideState::Paused => self.session.resume(),
                RideState::Countdown | RideState::Riding => self.session.pause(),
                RideState::Ready | RideState::Complete | RideState::Stopped => {}
            },
            RideScreenInput::Stop => {
                self.session.stop();
                let _ = sender.output(RideOutput::Leave);
            }
            RideScreenInput::TrainerLost => {
                if matches!(
                    self.session.ride().state(),
                    RideState::Countdown | RideState::Riding | RideState::Paused
                ) {
                    self.session.pause();
                    self.lost = true;
                }
            }
            RideScreenInput::Reading { at, reading } => self.record(at, reading),
            RideScreenInput::SkipBlock => self.session.skip_block(),
            RideScreenInput::Easier => self.session.nudge_down(),
            RideScreenInput::Harder => self.session.nudge_up(),
            RideScreenInput::GradeDown => self.session.grade_down(),
            RideScreenInput::GradeUp => self.session.grade_up(),
            RideScreenInput::Flush(done) => {
                self.session.stop();
                let flushed = self.session.flushed();
                glib::spawn_future_local(async move {
                    let _ = flushed.await;
                    let _ = done.send(());
                });
            }
        }
        self.refresh();
    }

    fn shutdown(&mut self, _widgets: &mut Self::Widgets, _output: relm4::Sender<Self::Output>) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        self.readings_task.stop();
        self.session.stop();
    }
}

impl RideScreen {
    /// Shows the page that the ride is on, with its numbers, and the controls that it allows.
    fn refresh(&self) {
        let ride = self.session.ride();
        let elapsed = format_total(ride.elapsed().as_secs());
        match ride.state() {
            RideState::Complete => {
                self.complete_elapsed
                    .set_label(&format!("Elapsed {elapsed}"));
                self.stack.set_visible_child_name(COMPLETE_PAGE);
            }
            RideState::Stopped => {}
            _ => match ride.block_index() {
                Some(index) => {
                    self.block.set_label(&format!(
                        "Block {} of {}",
                        index + 1,
                        ride.plan().blocks().len()
                    ));
                    match ride.part_label() {
                        Some(label) => {
                            self.part.set_label(&label.to_string());
                            self.part.set_visible(true);
                        }
                        None => self.part.set_visible(false),
                    }
                    match ride.grade_percent() {
                        Some(percent) => {
                            self.target.set_label("Free ride");
                            self.grade.set_label(&grade_text(percent));
                            self.grade.set_visible(true);
                        }
                        None => {
                            self.target.set_label(&format!(
                                "Target {}% ({} W)",
                                ride.target_percent().unwrap_or(0),
                                ride.target_watts().unwrap_or(0)
                            ));
                            self.grade.set_visible(false);
                        }
                    }
                    let left = ride.time_left_in_block().unwrap_or_default();
                    self.time_left
                        .set_label(&format!("{} left in block", format_total(left.as_secs())));
                    self.elapsed.set_label(&format!("Elapsed {elapsed}"));
                    self.refresh_live(ride);
                    self.stack.set_visible_child_name(RIDING_PAGE);
                }
                None => {
                    self.countdown.set_label(&format!(
                        "Starting in {}",
                        ride.countdown_secs_left().unwrap_or(0)
                    ));
                    self.stack.set_visible_child_name(COUNTDOWN_PAGE);
                }
            },
        }
        let over = matches!(ride.state(), RideState::Complete | RideState::Stopped);
        self.controls.set_visible(!over);
        let paused = ride.state() == RideState::Paused;
        self.pause
            .set_label(if paused { "Resume" } else { "Pause" });
        self.pause.set_sensitive(!self.lost);
        self.lost_message.set_visible(self.lost);
        self.refresh_tuning(ride, over);
    }
}

/// The readings and the controls of the ride, which the page keeps in step with the ride.
impl RideScreen {
    /// Keeps the trainer's reading with the time it arrived at, for the power, cadence and heart rate that the page shows.
    fn record(&mut self, at: Duration, reading: Reading) {
        if let Some(watts) = reading.power_watts {
            self.readings.record_power(at, watts);
        }
        if let Some(rpm) = reading.cadence_rpm {
            let rpm = rpm.round().clamp(0.0, f32::from(u16::MAX)) as u16;
            self.readings.record_cadence(at, rpm);
        }
        if let Some(bpm) = reading.heart_rate_bpm {
            self.readings.record_heart_rate(at, bpm);
        }
    }

    /// The labels of a riding page that change while the ride runs: the intensity, the time left in the workout, the next block, and the live readings. A dash stands for a reading that is missing or stale, and the heart rate is shown only once the trainer has reported one.
    fn refresh_live(&self, ride: &Ride) {
        let workout_left = ride.time_left_in_workout().unwrap_or_default();
        self.workout_left.set_label(&format!(
            "{} left in workout",
            format_total(workout_left.as_secs())
        ));
        match ride.next_text() {
            Some(text) => {
                self.next.set_label(&text);
                self.next.set_visible(true);
            }
            None => self.next.set_visible(false),
        }
        self.intensity
            .set_label(&format!("Intensity {}%", ride.nudge_percent()));

        let now = self.clock.now();
        let power = match self.readings.power_average(now) {
            Some(watts) => format!("{watts} W"),
            None => "— W".to_owned(),
        };
        self.power.set_label(&power);
        let cadence = match self.readings.cadence(now) {
            Some(rpm) => format!("{rpm} rpm"),
            None => "— rpm".to_owned(),
        };
        self.cadence.set_label(&cadence);
        let heart_rate = match self.readings.heart_rate(now) {
            Some(bpm) => format!("{bpm} bpm"),
            None => "— bpm".to_owned(),
        };
        self.heart_rate.set_label(&heart_rate);
        self.heart_rate
            .set_visible(self.readings.heart_rate_reported());
    }

    /// Shows the intensity and skip buttons while the ride is on. Skip is allowed only while a block is being ridden, so not in the countdown, and the intensity buttons stop at their limits and are off during a free ride. The grade buttons show only during a free ride, and stop at their limits.
    fn refresh_tuning(&self, ride: &Ride, over: bool) {
        self.tuning.set_visible(!over);
        self.skip
            .set_sensitive(ride.block_index().is_some() && !over);
        self.easier.set_sensitive(ride.can_nudge_down());
        self.harder.set_sensitive(ride.can_nudge_up());
        self.grades
            .set_visible(ride.grade_percent().is_some() && !over);
        self.grade_down.set_sensitive(ride.can_grade_down());
        self.grade_up.set_sensitive(ride.can_grade_up());
    }
}
