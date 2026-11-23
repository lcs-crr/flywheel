//! The ride page: the countdown, the block that the ride is in, the pause and stop buttons, the complete page, and the message when the trainer is lost. The page owns the ride's session, and it reads the clock on a timer while it is open.

use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use flywheel_core::{Ride, RideState, format_total};
use flywheel_trainer::Trainer;
use gtk::glib;
use relm4::prelude::*;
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
        let time_left = detail("");
        let elapsed = detail("");
        let riding_page = column(&[
            block.upcast_ref(),
            part.upcast_ref(),
            target.upcast_ref(),
            time_left.upcast_ref(),
            elapsed.upcast_ref(),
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

        let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
        content.set_margin_top(24);
        content.set_margin_bottom(24);
        content.set_margin_start(12);
        content.set_margin_end(12);
        content.append(&stack);
        content.append(&lost_message);
        content.append(&controls);

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());
        toolbar.set_content(Some(&content));
        root.set_child(Some(&toolbar));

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
                    self.target.set_label(&format!(
                        "Target {}% ({} W)",
                        ride.target_percent().unwrap_or(0),
                        ride.target_watts().unwrap_or(0)
                    ));
                    let left = ride.time_left_in_block().unwrap_or_default();
                    self.time_left
                        .set_label(&format!("{} left in block", format_total(left.as_secs())));
                    self.elapsed.set_label(&format!("Elapsed {elapsed}"));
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
    }
}
