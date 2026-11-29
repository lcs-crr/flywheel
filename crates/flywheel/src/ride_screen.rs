//! The ride page: the countdown, the block that the ride is in, the pause and stop buttons, the complete page, the message when the trainer is lost, and the question that a ride in progress asks before it is left. An FTP test is ridden here too, with its intensity and skipping refused, and it ends with a dialog that offers the FTP it scored. The page owns the ride's session, and it reads the clock on a timer while it is open.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use flywheel_core::{
    Ftp, FtpTest, IntensityChange, LiveReadings, PowerLog, PowerTrace, Profile, Ride, RideState,
    Score, Shortfall, StepTarget, TestOutcome, TracePoint, ViewControl, Viewport, Workout,
    format_total, profile, retry_delay, summary,
};
use flywheel_trainer::{DiscoveredTrainer, Reading, Trainer};
use gtk::{gdk, glib};
use relm4::prelude::*;
use relm4::tokio::sync::broadcast::error::RecvError;
use relm4::tokio::sync::oneshot;

use crate::chart::Chart;
use crate::ride::{CommandQueue, RideClock, Session};
use crate::screen_keeper::{ScreenHold, ScreenKeeper};
use crate::trainer_status::ConnectedTrainer;

/// How often the page reads the clock, so its labels are at most this late.
const TICK: Duration = Duration::from_millis(100);
/// The height of the profile on the ride page in pixels, a little shorter than the composer's.
const GRAPH_HEIGHT_PX: i32 = 140;

/// The focus ring of the profile on the ride page. GTK draws no focus ring for a plain drawing area, so the rule draws the outline itself, in the theme's accent colour and only while the focus is visible, as keyboard focus is.
const GRAPH_FOCUS_CSS: &str = "#ride-profile:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent-color) 50%, transparent); outline-offset: -2px; }";

/// Adds `GRAPH_FOCUS_CSS` to the display once for the whole process, so that the ride pages do not each add a provider.
fn load_graph_focus_css() {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        let Some(display) = gdk::Display::default() else {
            return;
        };
        let provider = gtk::CssProvider::new();
        provider.load_from_string(GRAPH_FOCUS_CSS);
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
}

const COUNTDOWN_PAGE: &str = "countdown";
const RIDING_PAGE: &str = "riding";
const COMPLETE_PAGE: &str = "complete";

/// The responses of the stop dialog. Keep riding is the default and the close response.
const KEEP: &str = "keep";
const STOP: &str = "stop";
const STOP_QUESTION: &str = "Stop the ride?";
const STOP_BODY: &str = "The trainer will be told to stop and the ride cannot be resumed.";
/// The response that leaves a voided test, and the one that begins it again.
const ABORT: &str = "abort";
const RESTART: &str = "restart";
const VOID_QUESTION: &str = "The test is void";
const VOID_BODY: &str = "The ride paused in the effort, which voids the test, so it gives no FTP. Restart begins the test again from its warm-up.";

/// What the page says about the trainer: while a reconnect is due, when the trainer has no device to reconnect to, and once a reconnect has worked.
const RECONNECTING: &str = "The trainer disconnected. Reconnecting…";
const LOST: &str = "The trainer disconnected.";
const RECONNECTED: &str = "Trainer reconnected. Press Resume to continue.";
/// The tooltip of the intensity and skip buttons while an FTP test runs, which says why they are off.
const LOCKED_TOOLTIP: &str = "Not available during an FTP test";
/// The line that the complete page shows when the test ended because the power stayed below the target.
const SHORTFALL_NOTE: &str = "Power stayed below the target, so the test ended.";

/// What the ride page starts from.
pub struct RideScreenInit {
    /// The workout that the ride is, whose name the page's title shows. An FTP test is scored from it.
    pub workout: Workout,
    /// The ride, planned and at the FTP. An FTP test is made with `Ride::test`.
    pub ride: Ride,
    /// The trainer that the ride sends its commands to.
    pub trainer: Arc<dyn Trainer>,
    /// The clock that the ride reads its time from.
    pub clock: Arc<dyn RideClock>,
    /// The keeper that holds the screen awake from the first countdown tick until the page closes.
    pub screen_keeper: Rc<dyn ScreenKeeper>,
    /// The FTP test that this ride is, or None for an ordinary ride. A test ends with its score.
    pub test: Option<FtpTest>,
}

/// What the ride page reacts to.
#[derive(Debug)]
pub enum RideScreenInput {
    /// The timer fired, so the ride takes the time that passed.
    Tick,
    /// The rider pressed Pause or Resume.
    TogglePause,
    /// The rider pressed Stop, or Back to library on the complete page. The ride ends without asking.
    Stop,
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
    /// The rider pressed the back button or Escape. A ride in progress asks first.
    RequestLeave,
    /// The window is closing. A ride in progress asks first. `done` is sent once the trainer has been told to stop, and it is dropped if the rider keeps riding.
    Close(oneshot::Sender<()>),
    /// The rider answered the stop dialog with this response.
    Answered(String),
    /// The rider answered the void dialog of a paused effort with this response.
    VoidAnswered(String),
    /// The trainer dropped the link, so the ride pauses. `Some` names the trainer that a reconnect is made to. `None` means the rider ended the link, so nothing is retried.
    TrainerLost(Option<DiscoveredTrainer>),
    /// A reconnect to the lost trainer worked, so the ride carries on with this trainer once the rider resumes.
    TrainerConnected(ConnectedTrainer),
    /// A reconnect that the page asked for failed, so the page waits and asks again.
    ReconnectFailed,
    /// The rider scrolled the profile, by this many seconds: later in the workout for a positive step, and earlier for a negative one.
    ScrollGraph { seconds: f64 },
    /// The rider pressed the profile and began to drag it.
    GraphDragBegin,
    /// The rider's drag of the profile has moved the pointer this many seconds since the drag began, positive when it moved to the right.
    GraphDragged { offset_secs: f64 },
    /// The drag of the profile has ended, because the rider let go of it or GTK cancelled it. It may arrive after the drag has already ended, and then it does nothing.
    GraphDragEnd,
    /// The rider pressed Back to now, which returns the profile to following the ride.
    BackToNow,
}

/// What the ride page reports to the workspace.
#[derive(Debug)]
pub enum RideOutput {
    /// The rider left the ride, so the workspace goes back to the library.
    Leave,
    /// The trainer is lost, so the workspace asks the trainer status to reconnect to it.
    Reconnect(DiscoveredTrainer),
    /// The rider chose to set the FTP to the score of the FTP test they finished.
    FtpChosen(Ftp),
    /// The rider chose to restart a voided FTP test, so the workspace starts it again on a fresh ride, once the trainer has taken the stop of this one.
    Restart(Workout, FtpTest),
}

/// A trainer the ride lost. `device` is the trainer a reconnect is made to, and None when the rider ended the link. `failures` counts the reconnects that failed, and `next_attempt` is the clock reading at which the next one is due. `in_flight` is set while a reconnect that was asked for has not been answered.
struct Lost {
    device: Option<DiscoveredTrainer>,
    failures: u32,
    next_attempt: Duration,
    in_flight: bool,
}

/// The stop dialog that is open. It is held while the dialog is shown, so that a second request to leave or close does not open another one. The close is kept when the window asked to close, so that the dialog can finish the close.
struct Asking {
    close: Option<oneshot::Sender<()>>,
}

/// An FTP test in progress: its kind and workout, the power that it has scored so far, the shortfall that would end it, and whether a pause in its effort has voided it.
struct TestRun {
    kind: FtpTest,
    workout: Workout,
    log: PowerLog,
    shortfall: Shortfall,
    voided: bool,
}

/// How a ride ended, which says what the complete page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// The last block was completed.
    Completed,
    /// The rider pressed Stop.
    Stopped,
    /// The power stayed below the target for too long.
    Shortfall,
}

/// What the chart was last shown with: the view, the place in the workout, the length and last entry of the intensity history, and the number of power runs and their last point.
type GraphKey = (
    Viewport,
    Duration,
    usize,
    IntensityChange,
    usize,
    Option<TracePoint>,
);

/// The ride page. It keeps the session, and the labels and buttons that change while the ride runs.
pub struct RideScreen {
    session: Session,
    timer: Option<glib::SourceId>,
    /// The trainer that the ride lost, while it is paused for it.
    lost: Option<Lost>,
    /// Whether a reconnect has worked, and the rider has not yet pressed Resume.
    reconnected: bool,
    page: adw::NavigationPage,
    asking: Option<Asking>,
    keeper: Rc<dyn ScreenKeeper>,
    /// The hold on the screen. It is taken on the first tick and dropped when the page shuts down.
    awake: Option<Box<dyn ScreenHold>>,
    /// The FTP test that is running, or None for an ordinary ride and once a test has ended.
    test: Option<TestRun>,
    stack: gtk::Stack,
    /// The profile of the workout as it was planned, built once, and the summary sentence that the chart reads to screen readers.
    base_profile: Profile,
    graph_summary: String,
    graph: Chart,
    /// The key that the chart was last shown with, so that it is redrawn only when one of its parts changes.
    graph_key: Cell<Option<GraphKey>>,
    /// The rider's control of the viewport over the profile: it follows the ride until the rider scrolls it away.
    view_control: ViewControl,
    /// The start of the viewport when a drag of the profile began, so that the drag sets the view relative to where it began. None when no drag is in progress.
    drag_origin: Option<f64>,
    /// The overlay that holds the profile and the Back to now button on it.
    graph_overlay: gtk::Overlay,
    /// The button that returns the profile to following the ride. It is shown only while the view is away from the ride.
    back_to_now: gtk::Button,
    controls: gtk::Box,
    pause: gtk::Button,
    lost_message: gtk::Label,
    countdown: gtk::Label,
    block: gtk::Label,
    part: gtk::Label,
    step_details: gtk::Label,
    target: gtk::Label,
    time_left: gtk::Label,
    elapsed: gtk::Label,
    complete_elapsed: gtk::Label,
    test_note: gtk::Label,
    /// The readings of this ride, so far, and the clock that stamps them.
    readings: LiveReadings,
    clock: Arc<dyn RideClock>,
    readings_task: ReadingsTask,
    /// The rider's power over this ride, sampled on each tick, which the graph draws over the ridden part of the profile.
    power_trace: PowerTrace,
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

/// Forwards the readings of `trainer` to the page, stamped with the ride clock. The task runs until the returned handle is stopped or dropped, or until the page has gone.
fn forward_readings(
    trainer: &dyn Trainer,
    clock: Arc<dyn RideClock>,
    sender: &ComponentSender<RideScreen>,
) -> ReadingsTask {
    let mut readings = trainer.readings();
    let input = sender.input_sender().clone();
    ReadingsTask(Some(relm4::spawn(async move {
        loop {
            match readings.recv().await {
                Ok(reading) => {
                    let at = clock.now();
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
    })))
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

fn ride_target_text(ride: &Ride) -> String {
    let watts = ride.target_watts().unwrap_or(0);
    if let Some(step) = ride.current_step()
        && let StepTarget::Power { target } = &step.target
    {
        let (lower, upper) = target.bounds_percent();
        return if lower == upper {
            format!("Target {lower}% ({watts} W)")
        } else {
            format!("Target {lower}–{upper}% ({watts} W)")
        };
    }
    format!("Target {}% ({watts} W)", ride.target_percent().unwrap_or(0))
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
        root.set_title(&init.workout.name);
        let base_profile = profile(&init.workout);
        let graph_summary = summary(&init.workout, Some(init.ride.ftp()));
        // The navigation view's own gesture and Escape would pop the page without asking, so the page takes those away and the back button and Escape below ask instead.
        root.set_can_pop(false);

        let countdown = heading("");
        let countdown_page = column(&[countdown.upcast_ref()]);

        let block = heading("");
        let part = detail("");
        let step_details = small("");
        // A note can be longer than the page is wide, so it wraps, and a long word breaks too rather than running off the page.
        step_details.set_wrap(true);
        step_details.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        step_details.set_visible(false);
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
            step_details.upcast_ref(),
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
        let test_note = detail(SHORTFALL_NOTE);
        test_note.set_visible(false);
        let back = gtk::Button::with_label("Back to library");
        back.add_css_class("pill");
        back.set_halign(gtk::Align::Center);
        let back_sender = sender.clone();
        back.connect_clicked(move |_| back_sender.input(RideScreenInput::Stop));
        let complete_page = column(&[
            complete_title.upcast_ref(),
            complete_elapsed.upcast_ref(),
            test_note.upcast_ref(),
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

        load_graph_focus_css();
        let graph = Chart::new();
        graph.set_widget_name("ride-profile");
        graph.set_content_height(GRAPH_HEIGHT_PX);
        graph.update_property(&[gtk::accessible::Property::Label("Ride profile")]);
        // The rider reaches the profile with Tab and scrolls it from the keyboard, so it takes focus here, on the ride page's copy only.
        graph.set_can_focus(true);
        graph.set_focusable(true);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let scroll_chart = graph.clone();
        let scroll_sender = sender.clone();
        scroll.connect_scroll(move |controller, dx, dy| {
            let seconds = scroll_seconds(dx, dy, controller.unit(), scroll_chart.plot_width_px());
            scroll_sender.input(RideScreenInput::ScrollGraph { seconds });
            glib::Propagation::Stop
        });
        graph.add_controller(scroll);

        // Left, Right and Home scroll the profile from the keyboard while it has the focus. Any other key, and Escape in particular, goes on to the page.
        let graph_keys = gtk::EventControllerKey::new();
        let graph_key_sender = sender.clone();
        graph_keys.connect_key_pressed(move |_, key, _, state| {
            match key_action(key, state) {
                Some(GraphKeyAction::Scroll { seconds }) => {
                    graph_key_sender.input(RideScreenInput::ScrollGraph { seconds });
                }
                Some(GraphKeyAction::BackToNow) => {
                    graph_key_sender.input(RideScreenInput::BackToNow)
                }
                None => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        graph.add_controller(graph_keys);

        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        let drag_begin_sender = sender.clone();
        drag.connect_drag_begin(move |_, _, _| {
            drag_begin_sender.input(RideScreenInput::GraphDragBegin);
        });
        let drag_chart = graph.clone();
        let drag_sender = sender.clone();
        drag.connect_drag_update(move |_, offset_x, _| {
            let offset_secs = Viewport::seconds_for_pixels(offset_x, drag_chart.plot_width_px());
            drag_sender.input(RideScreenInput::GraphDragged { offset_secs });
        });
        let drag_end_sender = sender.clone();
        drag.connect_drag_end(move |_, _, _| {
            drag_end_sender.input(RideScreenInput::GraphDragEnd);
        });
        // GTK can cancel a drag without a drag-end, so a cancel ends the drag too, or the view would stay held.
        let drag_cancel_sender = sender.clone();
        drag.connect_cancel(move |_, _| {
            drag_cancel_sender.input(RideScreenInput::GraphDragEnd);
        });
        graph.add_controller(drag);

        let back_to_now = gtk::Button::with_label("Back to now");
        back_to_now.set_widget_name("back-to-now");
        back_to_now.set_halign(gtk::Align::End);
        back_to_now.set_valign(gtk::Align::Start);
        back_to_now.set_margin_top(8);
        back_to_now.set_margin_end(8);
        back_to_now.set_visible(false);
        let back_sender = sender.clone();
        back_to_now.connect_clicked(move |_| back_sender.input(RideScreenInput::BackToNow));

        let graph_overlay = gtk::Overlay::new();
        graph_overlay.set_child(Some(&graph));
        graph_overlay.add_overlay(&back_to_now);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
        content.set_margin_top(24);
        content.set_margin_bottom(24);
        content.set_margin_start(12);
        content.set_margin_end(12);
        content.append(&stack);
        content.append(&graph_overlay);
        content.append(&lost_message);
        content.append(&tuning);
        content.append(&grades);
        content.append(&controls);

        let leave = gtk::Button::from_icon_name("go-previous-symbolic");
        leave.set_tooltip_text(Some("Back"));
        let leave_sender = sender.clone();
        leave.connect_clicked(move |_| leave_sender.input(RideScreenInput::RequestLeave));
        let header = adw::HeaderBar::new();
        header.pack_start(&leave);

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&content));
        root.set_child(Some(&toolbar));

        let clock = init.clock.clone();
        let readings_task = forward_readings(init.trainer.as_ref(), clock.clone(), &sender);
        let keys = gtk::EventControllerKey::new();
        let key_sender = sender.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                key_sender.input(RideScreenInput::RequestLeave);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        root.add_controller(keys);

        let test = init.test.map(|kind| TestRun {
            kind,
            workout: init.workout.clone(),
            log: PowerLog::new(),
            shortfall: Shortfall::new(),
            voided: false,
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
            lost: None,
            reconnected: false,
            page: root.clone(),
            asking: None,
            keeper: init.screen_keeper,
            awake: None,
            test,
            stack,
            base_profile,
            graph_summary,
            graph,
            graph_key: Cell::new(None),
            view_control: ViewControl::default(),
            drag_origin: None,
            graph_overlay,
            back_to_now,
            controls,
            pause,
            lost_message,
            countdown,
            block,
            part,
            step_details,
            target,
            time_left,
            elapsed,
            complete_elapsed,
            test_note,
            readings: LiveReadings::default(),
            clock,
            readings_task,
            power_trace: PowerTrace::default(),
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
            RideScreenInput::Tick => {
                self.sync(&sender);
                // A drag that is still held keeps the view away, however long the rider holds it still.
                if self.drag_origin.is_none() {
                    self.view_control.tick(self.clock.now());
                }
                // The trace samples the ride after sync has brought it up to date, and at the same clock time as the Power readout.
                self.power_trace
                    .sample(self.session.ride(), &self.readings, self.clock.now());
                if self.awake.is_none() {
                    self.awake = Some(self.keeper.keep_awake());
                }
                self.reconnect_if_due(&sender);
            }
            RideScreenInput::TogglePause => match self.session.ride().state() {
                RideState::Paused => {
                    self.reconnected = false;
                    self.resume_ride();
                }
                RideState::Countdown | RideState::Riding => self.pause_ride(&sender),
                RideState::Ready | RideState::Complete | RideState::Stopped => {}
            },
            RideScreenInput::Stop => self.stop(&sender),
            RideScreenInput::RequestLeave => {
                if self.asking.is_none() {
                    if self.in_progress() {
                        self.ask(None, &sender);
                    } else {
                        self.leave(&sender);
                    }
                }
            }
            RideScreenInput::Reading { at, reading } => {
                // The reading is kept first, so the test's check of the power sees it.
                let power = reading.power_watts;
                self.record(at, reading);
                if self.test.is_some() {
                    self.sync(&sender);
                    self.record_power_sample(power);
                }
            }
            RideScreenInput::SkipBlock => {
                let open_ended = self
                    .session
                    .ride()
                    .current_step()
                    .is_some_and(|step| step.open_ended);
                if open_ended {
                    self.session.advance_step();
                } else {
                    self.session.skip_block();
                }
                // Moving on from a step can be within the join gap of the last point, so the run is ended here.
                self.power_trace.end_run();
            }
            RideScreenInput::Easier => self.session.nudge_down(),
            RideScreenInput::Harder => self.session.nudge_up(),
            RideScreenInput::GradeDown => self.session.grade_down(),
            RideScreenInput::GradeUp => self.session.grade_up(),
            RideScreenInput::Close(done) => {
                if self.asking.is_none() {
                    if self.in_progress() {
                        self.ask(Some(done), &sender);
                    } else {
                        self.end_ride();
                        self.flush(done);
                    }
                }
            }
            RideScreenInput::Answered(response) => {
                if let Some(asking) = self.asking.take()
                    && response == STOP
                {
                    // A test that is left is not scored, so the complete page and its dialog never come.
                    self.test = None;
                    self.end_ride();
                    match asking.close {
                        Some(done) => self.flush(done),
                        None => {
                            let _ = sender.output(RideOutput::Leave);
                        }
                    }
                }
            }
            RideScreenInput::VoidAnswered(response) => {
                // The voided test is over. Restart begins it again once the trainer has taken its stop; Abort leaves it without a score.
                if let Some(test) = self.test.take() {
                    self.end_ride();
                    if response == RESTART {
                        let restart = RideOutput::Restart(test.workout, test.kind);
                        self.after_flush(move || {
                            let _ = sender.output(restart);
                        });
                    } else {
                        let _ = sender.output(RideOutput::Leave);
                    }
                }
            }
            RideScreenInput::TrainerLost(device) => {
                if self.in_progress() {
                    self.pause_ride(&sender);
                    self.reconnected = false;
                    self.lost = Some(Lost {
                        device,
                        failures: 0,
                        next_attempt: self.session.now() + retry_delay(0),
                        in_flight: false,
                    });
                }
            }
            RideScreenInput::TrainerConnected(trainer) => {
                if self.lost.take().is_some() {
                    let trainer = trainer.trainer();
                    self.session
                        .switch_trainer(CommandQueue::new(trainer.clone()));
                    // The live readings follow the new trainer, so the old subscription stops first.
                    self.readings_task.stop();
                    self.readings_task =
                        forward_readings(trainer.as_ref(), self.clock.clone(), &sender);
                    self.reconnected = true;
                }
            }
            RideScreenInput::ReconnectFailed => {
                let now = self.session.now();
                if let Some(lost) = self.lost.as_mut() {
                    lost.failures += 1;
                    lost.in_flight = false;
                    lost.next_attempt = now + retry_delay(lost.failures);
                }
            }
            RideScreenInput::ScrollGraph { seconds } => {
                let (position, total) = self.workout_place();
                self.view_control
                    .scroll_by(seconds, position, total, self.clock.now());
            }
            RideScreenInput::GraphDragBegin => {
                let (position, total) = self.workout_place();
                self.drag_origin = Some(self.view_control.start_secs(position, total));
            }
            RideScreenInput::GraphDragged { offset_secs } => {
                if let Some(origin) = self.drag_origin {
                    let (position, total) = self.workout_place();
                    self.view_control.scroll_to(
                        origin - offset_secs,
                        position,
                        total,
                        self.clock.now(),
                    );
                }
            }
            RideScreenInput::GraphDragEnd => {
                // The wait for the return starts at the release, so a drag held still for longer than the wait does not return the view at once.
                if self.drag_origin.take().is_some() {
                    self.view_control.restart_wait(self.clock.now());
                }
            }
            RideScreenInput::BackToNow => self.view_control.back_to_now(),
        }
        self.refresh();
    }

    fn shutdown(&mut self, _widgets: &mut Self::Widgets, _output: relm4::Sender<Self::Output>) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        self.readings_task.stop();
        self.awake.take();
        self.session.stop();
    }
}

impl RideScreen {
    /// Whether the ride has started and not yet ended, so that leaving it would cut it short.
    fn in_progress(&self) -> bool {
        matches!(
            self.session.ride().state(),
            RideState::Countdown | RideState::Riding | RideState::Paused
        )
    }

    /// Ends the ride and tells the workspace to go back to the library.
    fn leave(&mut self, sender: &ComponentSender<Self>) {
        self.end_ride();
        let _ = sender.output(RideOutput::Leave);
    }

    /// Ends the ride, and drops any reconnect that is still waiting, so that no retry starts once the rider has left.
    fn end_ride(&mut self) {
        self.lost = None;
        self.session.stop();
    }

    /// Asks the workspace to reconnect to the lost trainer once its wait is over. Only one reconnect is asked for at a time, and a trainer that the rider ended is never reconnected.
    fn reconnect_if_due(&mut self, sender: &ComponentSender<Self>) {
        let now = self.session.now();
        let Some(lost) = self.lost.as_mut() else {
            return;
        };
        let Some(device) = lost.device.clone() else {
            return;
        };
        if lost.in_flight || now < lost.next_attempt {
            return;
        }
        lost.in_flight = true;
        let _ = sender.output(RideOutput::Reconnect(device));
    }

    /// Runs `then` once the trainer has taken its stop, which the ride has asked for already.
    fn after_flush(&self, then: impl FnOnce() + 'static) {
        let flushed = self.session.flushed();
        glib::spawn_future_local(async move {
            let _ = flushed.await;
            then();
        });
    }

    /// Ends the ride once the trainer has taken its stop, and then sends `done`.
    fn flush(&self, done: oneshot::Sender<()>) {
        self.after_flush(move || {
            let _ = done.send(());
        });
    }

    /// Opens the stop dialog over the ride page. `close` is the window's close that the dialog may finish.
    fn ask(&mut self, close: Option<oneshot::Sender<()>>, sender: &ComponentSender<Self>) {
        let dialog = adw::AlertDialog::new(Some(STOP_QUESTION), Some(STOP_BODY));
        dialog.add_response(KEEP, "Keep riding");
        dialog.add_response(STOP, "Stop ride");
        dialog.set_response_appearance(STOP, adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some(KEEP));
        dialog.set_close_response(KEEP);
        let answers = sender.clone();
        dialog.connect_response(None, move |_, response| {
            answers.input(RideScreenInput::Answered(response.to_owned()));
        });
        dialog.present(Some(&self.page));
        self.asking = Some(Asking { close });
    }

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
                    let position = format!("Block {} of {}", index + 1, ride.plan().blocks().len());
                    let text = match (ride.purpose(), ride.current_step()) {
                        (_, Some(step)) => format!("{position} · {}", step.name),
                        (Some(purpose), None) => format!("{position} · {}", purpose.label()),
                        (None, None) => position,
                    };
                    self.block.set_label(&text);
                    match ride.part_label() {
                        Some(label) => {
                            self.part.set_label(&label.to_string());
                            self.part.set_visible(true);
                        }
                        None => self.part.set_visible(false),
                    }
                    if let Some(step) = ride.current_step() {
                        self.step_details.set_label(&step.notes);
                        self.step_details.set_visible(!step.notes.is_empty());
                    } else {
                        self.step_details.set_visible(false);
                    }
                    match ride.grade_percent() {
                        Some(percent) => {
                            self.target.set_label("Free ride");
                            self.grade.set_label(&grade_text(percent));
                            self.grade.set_visible(true);
                        }
                        None => {
                            self.target.set_label(&ride_target_text(ride));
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
        self.graph_overlay.set_visible(!over);
        self.back_to_now
            .set_visible(!over && self.view_control.is_away());
        if !over {
            self.refresh_graph(ride);
        }
        let paused = ride.state() == RideState::Paused;
        self.pause
            .set_label(if paused { "Resume" } else { "Pause" });
        self.pause.set_sensitive(self.lost.is_none());
        let notice = match &self.lost {
            Some(Lost {
                device: Some(_), ..
            }) => Some(RECONNECTING),
            Some(Lost { device: None, .. }) => Some(LOST),
            None if self.reconnected => Some(RECONNECTED),
            None => None,
        };
        match notice {
            Some(text) => {
                self.lost_message.set_label(text);
                self.lost_message.set_visible(true);
            }
            None => self.lost_message.set_visible(false),
        }
        if self.lost.is_some() {
            self.lost_message.add_css_class("error");
        } else {
            self.lost_message.remove_css_class("error");
        }
        self.refresh_tuning(ride, over);
    }
}

/// The FTP test of the ride: its power log, its shortfall, and how it ends.
impl RideScreen {
    /// Pauses the ride and the trainer, and then starts the test's power log and shortfall again on resume. A pause in an FTP test's effort voids the test.
    fn pause_ride(&mut self, sender: &ComponentSender<Self>) {
        let in_effort = self.test.as_ref().is_some_and(|test| {
            test.kind
                .in_effort(&test.workout, self.session.ride().elapsed())
        });
        self.session.pause();
        self.power_trace.end_run();
        self.break_test_window();
        if in_effort {
            self.void_test(sender);
        }
    }

    /// Asks what to do with a voided test: Abort leaves it without a score, and Restart begins it again. The dialog shows once per ride, so a second pause or a dropped trainer in the same effort adds nothing.
    fn void_test(&mut self, sender: &ComponentSender<Self>) {
        let Some(test) = self.test.as_mut() else {
            return;
        };
        if test.voided {
            return;
        }
        test.voided = true;
        let dialog = adw::AlertDialog::new(Some(VOID_QUESTION), Some(VOID_BODY));
        dialog.add_response(ABORT, "Abort");
        dialog.add_response(RESTART, "Restart");
        dialog.set_close_response(ABORT);
        let answers = sender.clone();
        dialog.connect_response(None, move |_, response| {
            answers.input(RideScreenInput::VoidAnswered(response.to_owned()));
        });
        dialog.present(Some(&self.page));
    }

    /// Resumes the ride and the trainer, and starts the test's power log and shortfall again from here.
    fn resume_ride(&mut self) {
        self.session.resume();
        self.power_trace.end_run();
        self.break_test_window();
    }

    /// Ends the stretch of riding that the power log keeps, and the shortfall in progress, so that no minute spans a pause and no shortfall is carried over it.
    fn break_test_window(&mut self) {
        if let Some(test) = self.test.as_mut() {
            test.log.break_window();
            test.shortfall.reset();
        }
    }

    /// Stops the ride. A running FTP test ends and shows its score, and an ordinary ride, or a test that has ended already, leaves the page.
    fn stop(&mut self, sender: &ComponentSender<Self>) {
        if self.test.is_some() {
            self.end_ride();
            self.finish(Ending::Stopped, sender);
        } else {
            self.leave(sender);
        }
    }

    /// Gives the ride the time that has passed. While an FTP test runs, this also ends the test when its last block is complete, and when the power has fallen short for too long, which stops the trainer once.
    fn sync(&mut self, sender: &ComponentSender<Self>) {
        self.session.tick();
        let Some(test) = self.test.as_mut() else {
            return;
        };
        let ride = self.session.ride();
        let ending = match ride.state() {
            RideState::Complete => Some(Ending::Completed),
            RideState::Riding => {
                // Only the ramp test ends on a shortfall. An effort test rides its warm-up, routine and efforts whatever the power.
                let step = match test.kind {
                    FtpTest::Ramp => ride
                        .block_index()
                        .filter(|&index| test.kind.scores_block(index)),
                    FtpTest::TwentyMinute | FtpTest::EightMinute => None,
                };
                let target = ride.target_watts().unwrap_or(0);
                let power = self
                    .readings
                    .power_average(self.clock.now())
                    .map_or(0, |watts| u32::try_from(watts).unwrap_or(0));
                test.shortfall
                    .observe(ride.elapsed(), step, target, power)
                    .then_some(Ending::Shortfall)
            }
            RideState::Ready | RideState::Countdown | RideState::Paused | RideState::Stopped => {
                None
            }
        };
        match ending {
            Some(Ending::Completed) => self.finish(Ending::Completed, sender),
            Some(Ending::Shortfall) => {
                self.session.stop();
                self.finish(Ending::Shortfall, sender);
            }
            Some(Ending::Stopped) | None => {}
        }
    }

    /// Keeps a power reading of the test in its log, at the ride time it was taken, while the ride is riding a block that the test scores. The warm-up and the free parts of a ride are not kept.
    fn record_power_sample(&mut self, power: Option<i16>) {
        let Some(power) = power else {
            return;
        };
        let ride = self.session.ride();
        let Some(test) = self.test.as_mut() else {
            return;
        };
        if ride.state() != RideState::Riding {
            return;
        }
        if !ride
            .block_index()
            .is_some_and(|index| test.kind.scores_block(index))
        {
            return;
        }
        test.log
            .record(ride.elapsed(), u32::try_from(power).unwrap_or(0));
    }

    /// Ends the FTP test that is running, if one is. The complete page shows the ride's time, and a dialog offers the FTP that the test scored, or says that there is no result.
    fn finish(&mut self, ending: Ending, sender: &ComponentSender<Self>) {
        let Some(test) = self.test.take() else {
            return;
        };
        let ride = self.session.ride();
        self.complete_elapsed.set_label(&format!(
            "Elapsed {}",
            format_total(ride.elapsed().as_secs())
        ));
        self.test_note.set_visible(ending == Ending::Shortfall);
        self.stack.set_visible_child_name(COMPLETE_PAGE);
        let outcome = match ending {
            Ending::Completed => TestOutcome::Ran {
                elapsed: ride.elapsed(),
            },
            Ending::Stopped | Ending::Shortfall => TestOutcome::Stopped,
        };
        match test.kind.result(&test.workout, &test.log, outcome) {
            Some(score) => self.present_score(score, test.kind, ride.ftp(), sender),
            None => self.present_no_result(test.kind, outcome),
        }
    }

    /// Asks whether to set the FTP to the score's FTP, when the current FTP is `current`. The text names the power that the test measured: the best minute of the ramp test, the average of the 20-minute test's effort, or the better average of the 8-minute test's two efforts. Only the set response sends it, so keeping the FTP, or closing the dialog, changes nothing.
    fn present_score(
        &self,
        score: Score,
        kind: FtpTest,
        current: Ftp,
        sender: &ComponentSender<Self>,
    ) {
        let ftp = score.ftp;
        let watts = ftp.watts();
        let measured = match kind {
            FtpTest::Ramp => "Your best minute averaged",
            FtpTest::TwentyMinute => "Your effort averaged",
            FtpTest::EightMinute => "Your better effort averaged",
        };
        let dialog = adw::AlertDialog::new(
            Some(&format!("Set your FTP to {watts} W?")),
            Some(&format!(
                "{measured} {} W, and {}% of that is {watts} W. Your current FTP is {} W.",
                score.measured,
                kind.score_percent(),
                current.watts()
            )),
        );
        dialog.add_response("keep", &format!("Keep {} W", current.watts()));
        dialog.add_response("set", &format!("Set FTP to {watts} W"));
        dialog.set_response_appearance("set", adw::ResponseAppearance::Suggested);
        dialog.set_close_response("keep");
        dialog.set_default_response(Some("keep"));
        let sender = sender.clone();
        dialog.connect_response(None, move |_, response| {
            if response == "set" {
                let _ = sender.output(RideOutput::FtpChosen(ftp));
            }
        });
        dialog.present(Some(&self.stack));
    }

    /// Says that the test has no result. The ramp test needs a full minute above the warm-up, and the 20-minute test needs its effort ridden to the end. The 8-minute test needs both efforts ridden to the end, and when the ride got that far, its better average gave no valid FTP.
    fn present_no_result(&self, kind: FtpTest, outcome: TestOutcome) {
        let body = match (kind, outcome) {
            (FtpTest::Ramp, _) => {
                "The test needs at least one full minute of power above the warm-up."
            }
            (FtpTest::TwentyMinute, _) => "The test needs the whole effort to ride to its end.",
            (FtpTest::EightMinute, TestOutcome::Ran { .. }) => {
                "The efforts did not give a valid FTP."
            }
            (FtpTest::EightMinute, _) => "The test needs both efforts to ride to their end.",
        };
        let dialog = adw::AlertDialog::new(Some("No FTP result"), Some(body));
        dialog.add_response("close", "Close");
        dialog.set_close_response("close");
        dialog.set_default_response(Some("close"));
        dialog.present(Some(&self.stack));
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

    /// The ride's place in the workout, in whole seconds, and the length of the workout: what the viewport is worked out from.
    fn workout_place(&self) -> (u64, u64) {
        (
            self.session.ride().position().as_secs(),
            self.base_profile.total_secs(),
        )
    }

    /// Shows the profile as the trainer was sent its targets, through the viewport that follows the ride, with the Now marker at the ride's place in the workout. Parts already ridden keep the targets they were sent, and only the parts ahead follow a later change of intensity. The power trace is shown with it, and the chart is redrawn only when the view, the place, the intensity history or the power trace has changed since it was last shown. The history only grows by appending or by replacing its last entry, so its length and last entry say whether it changed, and the trace's run count and last point say the same for it.
    fn refresh_graph(&self, ride: &Ride) {
        let position = ride.position();
        let history = ride.intensity_history();
        let latest = *history
            .last()
            .expect("a ride starts with its intensity in the history");
        let view = self
            .view_control
            .viewport(position.as_secs(), self.base_profile.total_secs());
        let runs = self.power_trace.runs();
        let last_point = runs.last().and_then(|run| run.last()).copied();
        let key = (
            view,
            position,
            history.len(),
            latest,
            runs.len(),
            last_point,
        );
        if self.graph_key.get() == Some(key) {
            return;
        }
        self.graph_key.set(Some(key));
        let shown = self.base_profile.as_sent(history);
        self.graph.show_view(
            shown,
            Some(ride.ftp()),
            view,
            Some(position.as_secs_f64()),
            &self.graph_summary,
        );
        self.graph.show_power(&self.power_trace);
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
        let cadence = match ride.current_step().and_then(|step| step.cadence_target) {
            Some(target) => format!("Cadence target {target} rpm · {cadence}"),
            None => cadence,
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

    /// Shows the intensity and skip buttons while the ride is on. Skip is allowed only while a block is being ridden, so not in the countdown. The intensity buttons stop at their limits, and both they and skip are off during an FTP test, which says so in their tooltips. The grade buttons show only during a free ride, and stop at their limits.
    fn refresh_tuning(&self, ride: &Ride, over: bool) {
        self.tuning.set_visible(!over);
        let locked = (self.test.is_some() && !over).then_some(LOCKED_TOOLTIP);
        for button in [&self.easier, &self.harder, &self.skip] {
            button.set_tooltip_text(locked);
        }
        self.skip
            .set_label(if ride.current_step().is_some_and(|step| step.open_ended) {
                "Advance step"
            } else {
                "Skip block"
            });
        self.skip.set_sensitive(ride.can_skip());
        self.easier.set_sensitive(ride.can_nudge_down());
        self.harder.set_sensitive(ride.can_nudge_up());
        self.grades
            .set_visible(ride.grade_percent().is_some() && !over);
        self.grade_down.set_sensitive(ride.can_grade_down());
        self.grade_up.set_sensitive(ride.can_grade_up());
    }
}

/// How far one notch of a mouse wheel moves the profile on the ride page, in seconds.
const WHEEL_STEP_SECS: f64 = 30.0;

/// How far one press of the Left or Right key moves the profile on the ride page, in seconds.
const KEY_STEP_SECS: f64 = 30.0;

/// How far a scroll moves the profile, in seconds, from its deltas on each axis and the unit they come in. A wheel moves it by `WHEEL_STEP_SECS` a notch, and a trackpad moves it by its pixels, converted through the plot's width. The two axes add up, so a vertical wheel scrolls the profile sideways too.
fn scroll_seconds(dx: f64, dy: f64, unit: gdk::ScrollUnit, plot_width_px: f64) -> f64 {
    let delta = dx + dy;
    match unit {
        gdk::ScrollUnit::Surface => Viewport::seconds_for_pixels(delta, plot_width_px),
        _ => delta * WHEEL_STEP_SECS,
    }
}

/// What a key press does to the profile on the ride page.
#[derive(Debug, Clone, Copy, PartialEq)]
enum GraphKeyAction {
    /// Moves the profile by `seconds`, as `RideScreenInput::ScrollGraph` does: later for a positive step and earlier for a negative one.
    Scroll { seconds: f64 },
    /// Returns the profile to following the ride now, as `RideScreenInput::BackToNow` does.
    BackToNow,
}

/// The action that a key press with `state` held does to the profile on the ride page, or None when the profile does not take the key. Left and Right move it a step earlier and later, and Home (or the keypad's Home) returns it to following the ride. The keypad's arrows count as the arrow keys. A press with Control, Alt or Shift held is left to the page, and Caps Lock does not count.
fn key_action(key: gdk::Key, state: gdk::ModifierType) -> Option<GraphKeyAction> {
    let held = gdk::ModifierType::CONTROL_MASK
        | gdk::ModifierType::ALT_MASK
        | gdk::ModifierType::SHIFT_MASK;
    if state.intersects(held) {
        return None;
    }
    match key {
        gdk::Key::Left | gdk::Key::KP_Left => Some(GraphKeyAction::Scroll {
            seconds: -KEY_STEP_SECS,
        }),
        gdk::Key::Right | gdk::Key::KP_Right => Some(GraphKeyAction::Scroll {
            seconds: KEY_STEP_SECS,
        }),
        gdk::Key::Home | gdk::Key::KP_Home => Some(GraphKeyAction::BackToNow),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_notch_up_or_down_moves_the_profile_thirty_seconds_on_either_axis() {
        assert_eq!(
            scroll_seconds(0.0, 1.0, gdk::ScrollUnit::Wheel, 496.0),
            30.0
        );
        assert_eq!(
            scroll_seconds(0.0, -1.0, gdk::ScrollUnit::Wheel, 496.0),
            -30.0
        );
        assert_eq!(
            scroll_seconds(1.0, 0.0, gdk::ScrollUnit::Wheel, 496.0),
            30.0
        );
        assert_eq!(
            scroll_seconds(-1.0, 0.0, gdk::ScrollUnit::Wheel, 496.0),
            -30.0
        );
    }

    #[test]
    fn a_scroll_on_both_axes_moves_the_profile_by_the_sum_of_the_two() {
        assert_eq!(
            scroll_seconds(1.0, 1.0, gdk::ScrollUnit::Wheel, 496.0),
            60.0
        );
        assert_eq!(
            scroll_seconds(2.0, -1.0, gdk::ScrollUnit::Wheel, 496.0),
            30.0
        );
    }

    #[test]
    fn a_trackpad_scroll_moves_the_profile_by_its_pixels_converted_through_the_plot_width() {
        assert_eq!(
            scroll_seconds(0.0, 248.0, gdk::ScrollUnit::Surface, 496.0),
            300.0
        );
        assert_eq!(
            scroll_seconds(-248.0, 0.0, gdk::ScrollUnit::Surface, 496.0),
            -300.0
        );
    }

    #[test]
    fn a_trackpad_scroll_moves_the_profile_by_nothing_while_the_plot_has_no_width() {
        assert_eq!(
            scroll_seconds(0.0, 100.0, gdk::ScrollUnit::Surface, 0.0),
            0.0
        );
        assert_eq!(
            scroll_seconds(0.0, 100.0, gdk::ScrollUnit::Surface, -4.0),
            0.0
        );
    }

    #[test]
    fn left_and_right_move_the_profile_thirty_seconds_earlier_and_later() {
        let none = gdk::ModifierType::empty();
        assert_eq!(
            key_action(gdk::Key::Left, none),
            Some(GraphKeyAction::Scroll { seconds: -30.0 })
        );
        assert_eq!(
            key_action(gdk::Key::Right, none),
            Some(GraphKeyAction::Scroll { seconds: 30.0 })
        );
    }

    #[test]
    fn the_keypad_left_and_right_move_the_profile_like_the_arrow_keys() {
        let none = gdk::ModifierType::empty();
        assert_eq!(
            key_action(gdk::Key::KP_Left, none),
            Some(GraphKeyAction::Scroll { seconds: -30.0 })
        );
        assert_eq!(
            key_action(gdk::Key::KP_Right, none),
            Some(GraphKeyAction::Scroll { seconds: 30.0 })
        );
        for held in [
            gdk::ModifierType::CONTROL_MASK,
            gdk::ModifierType::ALT_MASK,
            gdk::ModifierType::SHIFT_MASK,
        ] {
            assert_eq!(
                key_action(gdk::Key::KP_Left, held),
                None,
                "{held:?} with KP_Left"
            );
            assert_eq!(
                key_action(gdk::Key::KP_Right, held),
                None,
                "{held:?} with KP_Right"
            );
        }
    }

    #[test]
    fn home_and_the_keypad_home_return_the_profile_to_following_now() {
        let none = gdk::ModifierType::empty();
        assert_eq!(
            key_action(gdk::Key::Home, none),
            Some(GraphKeyAction::BackToNow)
        );
        assert_eq!(
            key_action(gdk::Key::KP_Home, none),
            Some(GraphKeyAction::BackToNow)
        );
    }

    #[test]
    fn a_key_with_control_alt_or_shift_held_is_left_to_the_page() {
        for held in [
            gdk::ModifierType::CONTROL_MASK,
            gdk::ModifierType::ALT_MASK,
            gdk::ModifierType::SHIFT_MASK,
        ] {
            assert_eq!(key_action(gdk::Key::Left, held), None, "{held:?} with Left");
            assert_eq!(
                key_action(gdk::Key::Right, held),
                None,
                "{held:?} with Right"
            );
            assert_eq!(key_action(gdk::Key::Home, held), None, "{held:?} with Home");
        }
    }

    #[test]
    fn caps_lock_does_not_stop_the_keys() {
        let caps = gdk::ModifierType::LOCK_MASK;
        assert_eq!(
            key_action(gdk::Key::Right, caps),
            Some(GraphKeyAction::Scroll { seconds: 30.0 })
        );
        assert_eq!(
            key_action(gdk::Key::Home, caps),
            Some(GraphKeyAction::BackToNow)
        );
    }

    #[test]
    fn other_keys_are_left_to_the_page_so_escape_still_leaves() {
        let none = gdk::ModifierType::empty();
        for key in [
            gdk::Key::Escape,
            gdk::Key::Up,
            gdk::Key::Down,
            gdk::Key::Tab,
            gdk::Key::Page_Up,
        ] {
            assert_eq!(key_action(key, none), None, "{key:?}");
        }
    }
}
