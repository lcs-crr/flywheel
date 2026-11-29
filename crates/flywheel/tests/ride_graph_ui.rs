// Checks the ride page's profile graph under Broadway: it is shown on an ordinary ride and on an FTP test, it sits between the readings and the buttons, its now marker follows the ride clock and holds through a pause, its stretch and axis follow the workout, the rider can scroll it by wheel, trackpad or drag, or from the keyboard once Tab has given it the focus (Left and Right move it, Home returns it to following the ride, and Escape still asks before leaving), and it returns to following the ride by itself, it reads out the workout, and it is hidden once the ride is over or stopped. The test moves the clock itself, so a ride of half an hour takes well under a second.

mod common;

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use adw::prelude::*;
use common::app::{
    CountingKeeper, SHOWN_DEADLINE, save, settings_path, workout, workouts_path,
    write_valid_settings,
};
use common::ui::{Ui, run};
use common::widgets::{
    click, controllers_of, descendants, find_action_row, find_button, find_buttons_by_tooltip,
    find_label, press_escape, press_key,
};
use flywheel::{MainWindow, MainWindowInit, RideClock};
use flywheel_core::{
    Block, Ftp, PowerTarget, RAMP_END_PERCENT, RAMP_START_PERCENT, RAMP_STEP_PERCENT,
    RAMP_STEP_SECS, RAMP_WARM_UP_PERCENT, RAMP_WARM_UP_SECS, StepTarget, Viewport, Workout,
    WorkoutStep, summary,
};
use flywheel_trainer::fake::{Command, FakeBackend};
use flywheel_trainer::{Features, Reading};
use relm4::{ComponentController, Controller};
use tempfile::TempDir;

const TRAINER_A_ID: &str = "fake-trainer-1";
const TRAINER_A: &str = "Test Trainer A";
const WORKOUT: &str = "Steady ride";
const RAMP: &str = "Ramp test";
const GRAPH: &str = "ride-profile";
const STOP_QUESTION: &str = "Stop the ride?";
const STOP_RIDE: &str = "Stop ride";
const RECONNECTING: &str = "The trainer disconnected. Reconnecting…";
const RECONNECTED: &str = "Trainer reconnected. Press Resume to continue.";

/// A clock that moves only when the test moves it, so a ride takes no real time.
#[derive(Default)]
struct ManualClock(Mutex<Duration>);

impl ManualClock {
    fn advance(&self, by: Duration) {
        *self.0.lock().expect("the clock is not poisoned") += by;
    }
}

impl RideClock for ManualClock {
    fn now(&self) -> Duration {
        *self.0.lock().expect("the clock is not poisoned")
    }
}

fn secs(count: u64) -> Duration {
    Duration::from_secs(count)
}

fn ride_features() -> Features {
    Features {
        cadence: true,
        power_measurement: true,
        power_target_setting: true,
        ..Features::default()
    }
}

/// A backend with trainer A, which can ride.
fn backend() -> Arc<FakeBackend> {
    let backend = Arc::new(FakeBackend::new());
    backend.add_trainer(TRAINER_A_ID, TRAINER_A, ride_features());
    backend
}

/// A settings folder with an FTP of 200 and one workout of the given steady blocks.
fn folder_with(blocks: &[(u32, u32)]) -> TempDir {
    folder_with_workout(&workout(1, WORKOUT, blocks))
}

/// A settings folder with an FTP of 200 and `saved` in its workouts folder.
fn folder_with_workout(saved: &Workout) -> TempDir {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    save(&workouts_path(&folder), saved);
    folder
}

/// A settings folder with an FTP of 200 and no saved workouts.
fn folder_with_nothing() -> TempDir {
    let folder = TempDir::new().expect("a temporary folder");
    write_valid_settings(&folder);
    folder
}

fn launch(
    ui: &Ui,
    folder: &TempDir,
    backend: &Arc<FakeBackend>,
    clock: &Arc<ManualClock>,
) -> Controller<MainWindow> {
    let controller = ui
        .launch::<MainWindow>(MainWindowInit {
            settings_path: settings_path(folder),
            workouts_dir: workouts_path(folder),
            trainer_backend: backend.clone(),
            ride_clock: clock.clone(),
            screen_keeper: Rc::new(CountingKeeper::default()),
        })
        .detach();
    controller.widget().present();
    controller
}

/// The header bar's trainer button, whose tooltip starts with "Trainer:".
fn status_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .find(|button| {
            button.is_mapped()
                && button
                    .tooltip_text()
                    .is_some_and(|text| text.starts_with("Trainer:"))
        })
}

fn trainer_row(window: &impl IsA<gtk::Widget>) -> Option<adw::ActionRow> {
    let dialog = descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::Dialog>().ok())
        .find(|dialog| dialog.is_mapped() && dialog.title().as_str() == "Trainer")?;
    descendants(&dialog)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .find(|row| row.is_mapped() && row.title().as_str() == TRAINER_A)
}

/// Connects trainer A from the trainer dialog, as the rider does.
fn connect_trainer(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend) {
    let button = status_button(window).expect("the header bar shows the trainer button");
    click(&button);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || backend.active_scans() == 1),
        "the dialog does not start a scan"
    );
    backend.show(TRAINER_A_ID);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || trainer_row(window).is_some()),
        "the trainer dialog does not list trainer A"
    );
    adw::prelude::ActionRowExt::activate(&trainer_row(window).expect("row A"));
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || status_button(window).is_some_and(
            |button| button.tooltip_text().as_deref() == Some("Trainer: connected")
        )),
        "the trainer does not connect"
    );
}

/// The Ride button of the library row called `title`.
fn library_ride_button(window: &impl IsA<gtk::Widget>, title: &str) -> Option<gtk::Button> {
    let row = find_action_row(window, title)?;
    find_button(&row, "Ride")
}

/// The Ride button of the built-in ramp test, which is the first row titled `RAMP`, in the FTP tests section above the workouts.
fn ramp_rows(window: &impl IsA<gtk::Widget>) -> Vec<adw::ActionRow> {
    descendants(window)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .filter(|row| row.is_mapped() && row.title().as_str() == RAMP)
        .collect()
}

fn ramp_ride_button(window: &impl IsA<gtk::Widget>) -> Option<gtk::Button> {
    let row = ramp_rows(window).into_iter().next()?;
    find_button(&row, "Ride")
}

fn shows(window: &impl IsA<gtk::Widget>, text: &str) -> bool {
    find_label(window, text).is_some()
}

fn wait_for_label(ui: &Ui, window: &impl IsA<gtk::Widget>, text: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || shows(window, text)),
        "{text:?} is not shown"
    );
}

/// Moves the clock on by `by`, then lets the ride's timer see it.
fn advance(ui: &Ui, clock: &ManualClock, by: Duration) {
    clock.advance(by);
    ui.pump_for(Duration::from_millis(250));
}

/// Closes the dialogs that are still open, such as the trainer dialog that connecting a trainer leaves shown, and waits until they are gone.
fn close_open_dialogs(ui: &Ui, window: &impl IsA<gtk::Widget>) {
    let open_dialogs = || {
        descendants(window)
            .into_iter()
            .filter_map(|widget| widget.downcast::<adw::Dialog>().ok())
            .filter(|dialog| dialog.is_mapped())
            .collect::<Vec<_>>()
    };
    for dialog in open_dialogs() {
        dialog.close();
    }
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || open_dialogs().is_empty()),
        "a dialog stays open"
    );
}

/// Starts the ride of the workout called `name` from the library, with the trainer connected.
fn start_ride(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend, name: &str) {
    connect_trainer(ui, window, backend);
    // The trainer dialog stays shown after connecting and shows the same readings, so it is closed here. Otherwise a label that the test waits for could come from the dialog instead of the ride page.
    close_open_dialogs(ui, window);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || library_ride_button(window, name)
            .is_some_and(|button| button.is_sensitive())),
        "Ride is not enabled"
    );
    click(&library_ride_button(window, name).expect("the Ride button"));
    wait_for_label(ui, window, "Starting in 5");
}

/// Starts the built-in ramp test from the library, with the trainer connected.
fn start_ramp_test(ui: &Ui, window: &adw::ApplicationWindow, backend: &FakeBackend) {
    connect_trainer(ui, window, backend);
    // The trainer dialog stays shown after connecting, so it is closed here. Otherwise a label that the test waits for could come from the dialog instead of the ride page.
    close_open_dialogs(ui, window);
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || ramp_ride_button(window)
            .is_some_and(|button| button.is_sensitive())),
        "Ride is not enabled"
    );
    click(&ramp_ride_button(window).expect("the Ride button"));
    wait_for_label(ui, window, "Starting in 5");
}

/// Presses the Back button of the ride page, which asks before it stops the ride.
fn press_back(window: &impl IsA<gtk::Widget>) {
    let back = find_buttons_by_tooltip(window, "Back")
        .into_iter()
        .next()
        .expect("the ride has a back button");
    click(&back);
}

/// The ride profile graph on the page, whether it is shown or hidden.
fn graph(window: &impl IsA<gtk::Widget>) -> Option<gtk::Widget> {
    descendants(window)
        .into_iter()
        .find(|widget| widget.widget_name().as_str() == GRAPH)
}

/// The ride profile graph, but only while the rider can see it.
fn shown_graph(window: &impl IsA<gtk::Widget>) -> Option<gtk::Widget> {
    graph(window).filter(|widget| widget.is_mapped())
}

/// The ride time the graph's now marker is at, in seconds, or None while no graph is shown.
fn now_secs(window: &impl IsA<gtk::Widget>) -> Option<f64> {
    shown_graph(window).map(|graph| graph.property::<f64>("now-secs"))
}

/// The stretch of the profile the graph shows, as (start, end) in seconds, or None while no graph is shown.
fn view(window: &impl IsA<gtk::Widget>) -> Option<(u64, u64)> {
    shown_graph(window).map(|graph| {
        (
            graph.property::<u64>("view-start"),
            graph.property::<u64>("view-end"),
        )
    })
}

/// The segments the graph draws, as its `segments` property reads them, or None while no graph is shown.
fn segments(window: &impl IsA<gtk::Widget>) -> Option<String> {
    shown_graph(window).map(|graph| graph.property::<String>("segments"))
}

/// Waits until the graph draws the segments `expected`.
fn wait_for_segments(ui: &Ui, window: &impl IsA<gtk::Widget>, expected: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || segments(window).as_deref()
            == Some(expected)),
        "the graph draws {:?}, not {expected:?}",
        segments(window)
    );
}

/// Presses the Intensity button with the given label, such as "Intensity +5%".
fn press_intensity(window: &impl IsA<gtk::Widget>, label: &str) {
    let button = find_button(window, label).expect("the intensity button is on the ride page");
    click(&button);
}

/// The segments of the built-in ramp test as written: its warm-up, then one block of a minute for each step from the first percent to the last.
fn ramp_test_segments() -> String {
    let mut parts = vec![format!("0-{RAMP_WARM_UP_SECS} {RAMP_WARM_UP_PERCENT}%")];
    let mut start = RAMP_WARM_UP_SECS;
    for percent in (RAMP_START_PERCENT..=RAMP_END_PERCENT).step_by(RAMP_STEP_PERCENT as usize) {
        let end = start + RAMP_STEP_SECS;
        parts.push(format!("{start}-{end} {percent}%"));
        start = end;
    }
    parts.join(";")
}

/// The top of the vertical axis in percent of FTP, or None while no graph is shown.
fn axis_percent(window: &impl IsA<gtk::Widget>) -> Option<u32> {
    shown_graph(window).map(|graph| graph.property::<u32>("axis-percent"))
}

/// The place among the children of `container` of the child that is `widget` or holds it, counted from the first child, or None when `widget` is not in `container`.
fn child_position(
    container: &impl IsA<gtk::Widget>,
    widget: &impl IsA<gtk::Widget>,
) -> Option<usize> {
    let mut child = container.as_ref().first_child();
    let mut position = 0;
    while let Some(current) = child {
        if current == *widget.as_ref() || widget.as_ref().is_ancestor(&current) {
            return Some(position);
        }
        position += 1;
        child = current.next_sibling();
    }
    None
}

/// Waits until the graph shows the ride at `now` seconds into its workout.
fn wait_for_now(ui: &Ui, window: &impl IsA<gtk::Widget>, now: f64) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || now_secs(window) == Some(now)),
        "the graph does not show the ride at {now} s; it shows {:?}",
        now_secs(window)
    );
}

/// Waits until the graph shows the stretch of the profile from `start` to `end` seconds of the workout. `message` says what the rider sees instead, and the failure shows the stretch that is shown.
fn wait_for_view(ui: &Ui, window: &impl IsA<gtk::Widget>, start: u64, end: u64, message: &str) {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || view(window) == Some((start, end))),
        "{message}; it shows {:?}",
        view(window)
    );
}

/// Moves the clock on until the graph shows the ride at `now` seconds, in steps of 100 seconds, as the checkpoints of the thirty-minute workout do, so that the ride passes its blocks one at a time.
fn ride_to(ui: &Ui, window: &impl IsA<gtk::Widget>, clock: &ManualClock, now: u64) {
    // The countdown is five seconds, so the ride is at `now` when the clock reads `now` plus five.
    let target = secs(now + 5);
    while clock.now() < target {
        let step = (target - clock.now()).min(secs(100));
        advance(ui, clock, step);
    }
    wait_for_now(ui, window, now as f64);
}

/// The width in pixels of the plot of the ride graph, which the ride page turns a pointer's movement into seconds with, or None while no graph is shown.
fn plot_width(window: &impl IsA<gtk::Widget>) -> Option<f64> {
    shown_graph(window).map(|graph| graph.property::<f64>("plot-width"))
}

/// The pixel offset of a drag across a quarter of the plot, which moves the view 150 seconds, since the plot shows ten minutes. It waits until the graph has a plot to drag across.
fn quarter_plot_drag(ui: &Ui, window: &impl IsA<gtk::Widget>) -> f64 {
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || plot_width(window)
            .is_some_and(|width| width > 0.0)),
        "the profile has no plot to drag across"
    );
    plot_width(window).expect("the profile has a plot") / 4.0
}

/// Asserts that the ride graph is shown, as `click` asserts that a button is, so that the rider could reach it. `action` says what the rider does to it, for the message.
fn assert_graph_shown(window: &impl IsA<gtk::Widget>, action: &str) {
    assert!(
        shown_graph(window).is_some(),
        "the ride graph is not shown, so the rider cannot {action} it"
    );
}

/// The first controller of type `T` on the ride graph: the scroll controller that the wheel and the trackpad scroll the profile through, or the drag controller that drags it along the time axis.
fn graph_controller<T: IsA<gtk::EventController> + IsA<gtk::glib::Object>>(
    window: &impl IsA<gtk::Widget>,
) -> T {
    let graph = graph(window).expect("the ride page has the graph");
    controllers_of::<T>(&graph)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("the graph has no {} controller", std::any::type_name::<T>()))
}

/// Sends a wheel scroll of `dx` and `dy` notches to the ride graph through its scroll controller, as the wheel does. The clock does not move.
fn send_scroll(window: &impl IsA<gtk::Widget>, dx: f64, dy: f64) {
    assert_graph_shown(window, "scroll");
    let stopped = graph_controller::<gtk::EventControllerScroll>(window)
        .emit_by_name::<bool>("scroll", &[&dx, &dy]);
    assert!(stopped, "the graph does not stop the scroll");
}

/// Presses the primary button on the ride graph and starts a drag there, through the drag controller.
fn drag_begin(window: &impl IsA<gtk::Widget>) {
    assert_graph_shown(window, "drag");
    graph_controller::<gtk::GestureDrag>(window)
        .emit_by_name::<()>("drag-begin", &[&0.0f64, &0.0f64]);
}

/// Moves the drag on the ride graph to `offset_x` pixels from where it began.
fn drag_update(window: &impl IsA<gtk::Widget>, offset_x: f64) {
    assert_graph_shown(window, "drag");
    graph_controller::<gtk::GestureDrag>(window)
        .emit_by_name::<()>("drag-update", &[&offset_x, &0.0f64]);
}

/// Lets go of the drag on the ride graph, at `offset_x` pixels from where it began.
fn drag_end(window: &impl IsA<gtk::Widget>, offset_x: f64) {
    assert_graph_shown(window, "drag");
    graph_controller::<gtk::GestureDrag>(window)
        .emit_by_name::<()>("drag-end", &[&offset_x, &0.0f64]);
}

/// Cancels the drag on the ride graph without a drag-end, as GTK does when it takes the gesture away from the pointer.
fn drag_cancel(window: &impl IsA<gtk::Widget>) {
    assert_graph_shown(window, "drag");
    graph_controller::<gtk::GestureDrag>(window)
        .emit_by_name::<()>("cancel", &[&None::<gtk::gdk::EventSequence>]);
}

/// Whether the Back to now button is shown on the ride page. `find_button` finds only the buttons that are mapped.
fn back_to_now_shown(window: &impl IsA<gtk::Widget>) -> bool {
    find_button(window, "Back to now").is_some()
}

/// How many Tab presses the rider may need to reach the ride graph from the start of the ride page.
const TAB_STEPS: usize = 20;

/// Moves the keyboard focus forward with Tab, as the rider does, until the ride graph has it. It returns whether the graph has the focus within `TAB_STEPS` presses.
///
/// GTK shows focus rings once the window's focus-visible is set, and it sets that from keyboard input. The tests send no key events to the window, so this sets it as the Tab key does; without it the graph would have the focus but not show it.
fn tab_to_graph(window: &adw::ApplicationWindow) -> bool {
    window.set_focus_visible(true);
    for _ in 0..TAB_STEPS {
        if graph(window).is_some_and(|profile| profile.is_focus()) {
            return true;
        }
        window.child_focus(gtk::DirectionType::TabForward);
    }
    graph(window).is_some_and(|profile| profile.is_focus())
}

/// Presses a key while the ride graph has the keyboard focus. The press goes to the graph's key controller, as GTK delivers it to the focused widget, and the result is whether the graph stops it. A press it does not stop goes on to the ride page.
fn press_graph_key(
    window: &impl IsA<gtk::Widget>,
    key: gtk::gdk::Key,
    state: gtk::gdk::ModifierType,
) -> bool {
    assert_graph_shown(window, "press a key on");
    assert!(
        graph(window).is_some_and(|profile| profile.is_focus()),
        "the ride graph does not have the keyboard focus, so the key does not reach it"
    );
    press_key(
        &graph_controller::<gtk::EventControllerKey>(window),
        key,
        state,
    )
}

/// How many pixels deep the focus ring is. The ring's CSS draws it inside the outer edge of the graph, as `outline: 2px` with `outline-offset: -2px`.
const RING_PX: usize = 2;

/// The pixels of the ride graph as GTK drew it: BGRA bytes, four to a pixel, `width` pixels to a row.
struct Pixels {
    width: usize,
    height: usize,
    bytes: Vec<u8>,
}

impl Pixels {
    /// The pixel in column `x` and row `y`, as its blue, green, red and alpha bytes.
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let offset = (y * self.width + x) * 4;
        self.bytes[offset..offset + 4]
            .try_into()
            .expect("a pixel is four bytes")
    }

    /// The position of every pixel in the image, row by row.
    fn positions(&self) -> Vec<(usize, usize)> {
        (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .collect()
    }

    /// The positions of the outer ring, which is `RING_PX` pixels deep on every side.
    fn ring(&self) -> Vec<(usize, usize)> {
        self.positions()
            .into_iter()
            .filter(|&(x, y)| {
                x < RING_PX
                    || y < RING_PX
                    || x + RING_PX >= self.width
                    || y + RING_PX >= self.height
            })
            .collect()
    }

    /// The positions inside the outer ring, where the profile itself is drawn.
    fn inside(&self) -> Vec<(usize, usize)> {
        self.positions()
            .into_iter()
            .filter(|&(x, y)| {
                x >= RING_PX
                    && y >= RING_PX
                    && x + RING_PX < self.width
                    && y + RING_PX < self.height
            })
            .collect()
    }
}

/// How many of `positions` have one pixel in `a` and another in `b`.
fn differing(a: &Pixels, b: &Pixels, positions: &[(usize, usize)]) -> usize {
    positions
        .iter()
        .filter(|&&(x, y)| a.at(x, y) != b.at(x, y))
        .count()
}

/// Draws the ride graph as the window draws it now, and returns its pixels. The graph's paintable is snapshotted into a render node, the window's renderer turns the node into a texture, and the texture is downloaded, so the pixels include the focus ring whenever GTK draws one.
fn draw_graph(profile: &gtk::Widget) -> Pixels {
    let paintable = gtk::WidgetPaintable::new(Some(profile));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(
        &snapshot,
        f64::from(profile.width()),
        f64::from(profile.height()),
    );
    let node = snapshot.to_node().expect("the graph has a render node");
    let renderer = profile
        .native()
        .expect("the graph is in a window")
        .renderer()
        .expect("the window has a renderer");
    let texture = renderer.render_texture(&node, None);
    let width = texture.width() as usize;
    let height = texture.height() as usize;
    let stride = width * 4;
    let mut bytes = vec![0; stride * height];
    texture.download(&mut bytes, stride);
    Pixels {
        width,
        height,
        bytes,
    }
}

/// Waits until GTK has drawn the ride graph in its current state, and returns the graph's pixels. The graph is queued to draw and the test waits for two frames, so that a change of focus has reached the graph's style and its render node before the pixels are read.
fn drawn_pixels(ui: &Ui, window: &impl IsA<gtk::Widget>) -> Pixels {
    let profile = shown_graph(window).expect("the ride graph is shown");
    let frames = profile
        .frame_clock()
        .expect("the ride graph has a frame clock");
    profile.queue_draw();
    let first = frames.frame_counter();
    assert!(
        ui.wait_until(SHOWN_DEADLINE, || frames.frame_counter() >= first + 2),
        "GTK does not draw the ride graph"
    );
    let pixels = draw_graph(&profile);
    assert!(
        pixels.width > 0 && pixels.height > 0,
        "the ride graph has no size to draw"
    );
    pixels
}

/// Asserts that the ride graph has the keyboard focus, or not, and that it shows the focus, or not, so that each picture is of the state that the test means to draw.
fn assert_focus_state(window: &impl IsA<gtk::Widget>, focused: bool, visible: bool) {
    let profile = graph(window).expect("the ride page has the graph");
    assert_eq!(
        profile.has_focus(),
        focused,
        "the ride graph's focus is not as the picture needs"
    );
    assert_eq!(
        profile
            .state_flags()
            .contains(gtk::StateFlags::FOCUS_VISIBLE),
        visible,
        "the ride graph's focus visibility is not as the picture needs"
    );
}

#[test]
fn the_ride_graph_is_shown_from_the_countdown_of_an_ordinary_ride() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        wait_for_now(ui, &window, 0.0);
    });
}

#[test]
fn the_ride_graph_sits_below_the_readings_and_above_the_pause_button() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(15));
        wait_for_label(ui, &window, "Target 50% (100 W)");
        let graph = shown_graph(&window).expect("the ride graph is shown");
        let readings = find_label(&window, "Target 50% (100 W)").expect("the target reading");
        let pause = find_button(&window, "Pause").expect("the Pause button");
        let page = graph
            .parent()
            .and_then(|overlay| overlay.parent())
            .expect("the graph sits in an overlay in the ride page");
        let readings_at =
            child_position(&page, &readings).expect("the readings are in the ride page");
        let graph_at = child_position(&page, &graph).expect("the graph is in the ride page");
        let controls_at =
            child_position(&page, &pause).expect("the Pause button is in the ride page");
        assert!(
            readings_at < graph_at,
            "the graph is child {graph_at} of the page, not below the readings in child {readings_at}"
        );
        assert!(
            graph_at < controls_at,
            "the graph is child {graph_at} of the page, not above the controls in child {controls_at}"
        );
    });
}

#[test]
fn the_ride_page_keeps_its_readings_and_buttons_beside_the_graph() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(15));
        wait_for_label(ui, &window, "Elapsed 0:10");
        wait_for_label(ui, &window, "Target 50% (100 W)");
        assert!(
            shown_graph(&window).is_some(),
            "the ride graph is not shown beside the readings"
        );
        assert!(
            find_button(&window, "Pause").is_some(),
            "the Pause button is gone"
        );
        assert!(
            find_button(&window, "Stop").is_some(),
            "the Stop button is gone"
        );
    });
}

#[test]
fn the_now_marker_is_zero_during_the_countdown_and_then_follows_the_riding_time() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        wait_for_now(ui, &window, 0.0);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Target 50% (100 W)");
        wait_for_now(ui, &window, 0.0);
        advance(ui, &clock, secs(10));
        wait_for_label(ui, &window, "Elapsed 0:10");
        wait_for_now(ui, &window, 10.0);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 15.0);
    });
}

#[test]
fn the_now_marker_holds_through_a_pause_and_resumes_from_the_same_place() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(15));
        wait_for_now(ui, &window, 10.0);

        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");
        advance(ui, &clock, secs(30));
        assert_eq!(
            now_secs(&window),
            Some(10.0),
            "the now marker moved while the ride was paused"
        );

        click(&find_button(&window, "Resume").expect("the Resume button"));
        wait_for_label(ui, &window, "Pause");
        wait_for_now(ui, &window, 10.0);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 15.0);
    });
}

#[test]
fn a_thirty_minute_workout_shows_its_start_then_follows_now_then_its_end() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "the first ten minutes are not shown at the start"
        );

        // Each row is the ride time reached after another 100 seconds, then the stretch the graph should show there.
        let checkpoints: [(f64, u64, u64); 17] = [
            (100.0, 0, 600),
            (200.0, 50, 650),
            (300.0, 150, 750),
            (400.0, 250, 850),
            (500.0, 350, 950),
            (600.0, 450, 1050),
            (700.0, 550, 1150),
            (800.0, 650, 1250),
            (900.0, 750, 1350),
            (1000.0, 850, 1450),
            (1100.0, 950, 1550),
            (1200.0, 1050, 1650),
            (1300.0, 1150, 1750),
            (1400.0, 1200, 1800),
            (1500.0, 1200, 1800),
            (1600.0, 1200, 1800),
            (1700.0, 1200, 1800),
        ];
        for (now, start, end) in checkpoints {
            advance(ui, &clock, secs(100));
            wait_for_now(ui, &window, now);
            assert_eq!(
                view(&window),
                Some((start, end)),
                "the stretch at {now} s of the ride is wrong"
            );
        }
    });
}

#[test]
fn the_vertical_axis_is_the_whole_workouts_peak_and_does_not_change_as_the_ride_progresses() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis at the start is not the 120% block rounded up to 125%"
        );

        advance(ui, &clock, secs(700));
        wait_for_label(ui, &window, "Target 120% (240 W)");
        wait_for_now(ui, &window, 700.0);
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis changed while the ride was in the 120% block"
        );

        advance(ui, &clock, secs(800));
        wait_for_now(ui, &window, 1500.0);
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis changed in the last block"
        );
    });
}

#[test]
fn a_workout_of_ten_minutes_is_shown_whole_from_start_to_finish() {
    run(|ui| {
        let folder = folder_with(&[(50, 300), (100, 300)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "the workout is not shown whole"
        );

        for now in [100.0, 200.0, 300.0, 400.0, 500.0] {
            advance(ui, &clock, secs(100));
            wait_for_now(ui, &window, now);
            assert_eq!(
                view(&window),
                Some((0, 600)),
                "the workout is not shown whole at {now} s"
            );
        }
    });
}

#[test]
fn a_workout_shorter_than_ten_minutes_is_shown_whole_from_start_to_finish() {
    run(|ui| {
        let folder = folder_with(&[(50, 120), (100, 120)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        assert_eq!(
            view(&window),
            Some((0, 240)),
            "the workout is not shown whole"
        );

        for now in [100.0, 200.0] {
            advance(ui, &clock, secs(100));
            wait_for_now(ui, &window, now);
            assert_eq!(
                view(&window),
                Some((0, 240)),
                "the workout is not shown whole at {now} s"
            );
        }
    });
}

#[test]
fn the_graph_reads_out_the_workout_as_the_summary_for_the_ftp_in_settings() {
    run(|ui| {
        let saved = workout(1, WORKOUT, &[(50, 60), (100, 60)]);
        let folder = folder_with_workout(&saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        wait_for_now(ui, &window, 0.0);
        let read_out = shown_graph(&window)
            .expect("the ride graph is shown")
            .property::<String>("summary");
        let ftp = Ftp::new(200).expect("a valid FTP");
        assert_eq!(
            read_out,
            summary(&saved, Some(ftp)),
            "the graph does not read out the workout with the FTP's watts"
        );
    });
}

#[test]
fn the_graph_uses_an_open_ended_steps_planned_duration_for_the_workout_estimate() {
    run(|ui| {
        let open = WorkoutStep {
            open_ended: true,
            ..WorkoutStep::new(
                "Open step",
                StepTarget::Power {
                    target: PowerTarget::percent(100).expect("a valid target"),
                },
                10,
            )
            .expect("a valid step")
        };
        let next = WorkoutStep::new(
            "Next step",
            StepTarget::Power {
                target: PowerTarget::percent(75).expect("a valid target"),
            },
            20,
        )
        .expect("a valid step");
        let mut saved = Workout::new("Open ride").expect("a valid name");
        saved
            .add_block(Block::step(open).expect("a valid step block"))
            .expect("room for the step");
        saved
            .add_block(Block::step(next).expect("a valid step block"))
            .expect("room for the next step");
        let folder = folder_with_workout(&saved);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Open ride");
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        wait_for_segments(ui, &window, "0-10 100%;10-30 75%");
        assert_eq!(view(&window), Some((0, 30)));
        let read_out = shown_graph(&window)
            .expect("the ride graph is shown")
            .property::<String>("summary");
        assert_eq!(
            read_out,
            summary(&saved, Some(Ftp::new(200).expect("a valid FTP")))
        );

        advance(ui, &clock, secs(12));
        wait_for_now(ui, &window, 10.0);
        click(&find_button(&window, "Advance step").expect("the Advance step button"));
        wait_for_label(ui, &window, "Block 2 of 2 · Next step");
        wait_for_now(ui, &window, 10.0);
        assert_eq!(view(&window), Some((0, 30)));
    });
}

#[test]
fn the_graph_is_hidden_on_the_complete_page() {
    run(|ui| {
        let folder = folder_with(&[(50, 60), (100, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Target 50% (100 W)");
        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Block 2 of 2");
        advance(ui, &clock, secs(60));
        wait_for_label(ui, &window, "Workout complete");
        assert!(
            shown_graph(&window).is_none(),
            "the ride graph is shown on the complete page"
        );
    });
}

#[test]
fn the_ride_graph_is_shown_during_an_ftp_test() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window, &backend);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 31");
        wait_for_now(ui, &window, 0.0);
        advance(ui, &clock, secs(60));
        wait_for_now(ui, &window, 60.0);
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "the FTP test is not shown from its start"
        );
    });
}

#[test]
fn the_ride_graph_is_hidden_once_an_ftp_test_is_stopped_from_the_back_button() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window, &backend);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 31");
        wait_for_now(ui, &window, 0.0);

        press_back(&window);
        wait_for_label(ui, &window, STOP_QUESTION);
        click(&find_button(&window, STOP_RIDE).expect("the Stop ride button"));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || ramp_ride_button(&window).is_some()),
            "the library does not show again"
        );
        assert!(
            shown_graph(&window).is_none(),
            "the ride graph is still shown after the FTP test is stopped"
        );
    });
}

#[test]
fn an_intensity_change_splits_the_profile_at_the_ride_place_and_keeps_the_parts_already_ridden() {
    run(|ui| {
        let folder = folder_with(&[(100, 1200), (100, 1200)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        wait_for_segments(ui, &window, "0-1200 100%;1200-2400 100%");
        assert_eq!(
            axis_percent(&window),
            Some(100),
            "the axis at 100% is not 100%"
        );

        advance(ui, &clock, secs(1200));
        wait_for_now(ui, &window, 1200.0);
        press_intensity(&window, "Intensity +5%");
        wait_for_label(ui, &window, "Intensity 105%");
        wait_for_segments(ui, &window, "0-1200 100%;1200-2400 105%");

        press_intensity(&window, "Intensity +5%");
        wait_for_label(ui, &window, "Intensity 110%");
        wait_for_segments(ui, &window, "0-1200 100%;1200-2400 110%");
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis does not fit the 110% part ahead"
        );

        advance(ui, &clock, secs(300));
        wait_for_now(ui, &window, 1500.0);
        press_intensity(&window, "Intensity −5%");
        wait_for_label(ui, &window, "Intensity 105%");
        wait_for_segments(ui, &window, "0-1200 100%;1200-1500 110%;1500-2400 105%");
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis dropped although the 110% part already ridden is still drawn"
        );

        advance(ui, &clock, secs(100));
        wait_for_now(ui, &window, 1600.0);
        assert_eq!(
            segments(&window).as_deref(),
            Some("0-1200 100%;1200-1500 110%;1500-2400 105%"),
            "the clock moved on without a press and the drawn parts changed"
        );
        assert_eq!(
            axis_percent(&window),
            Some(125),
            "the axis changed when the clock moved on"
        );
    });
}

#[test]
fn an_ftp_test_draws_its_plan_as_written_and_its_intensity_buttons_are_disabled() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window, &backend);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 31");
        wait_for_now(ui, &window, 0.0);
        wait_for_segments(ui, &window, &ramp_test_segments());
        for label in ["Intensity −5%", "Intensity +5%"] {
            let button =
                find_button(&window, label).expect("the intensity button is on the ride page");
            assert!(
                !button.is_sensitive(),
                "{label:?} is enabled during an FTP test"
            );
        }
    });
}

/// A reading with only power in it.
fn power(watts: i16) -> Reading {
    Reading {
        power_watts: Some(watts),
        ..Reading::default()
    }
}

/// Features of a trainer that can also simulate a road, which a free-ride block needs.
fn simulating_features() -> Features {
    Features {
        simulation_parameters: true,
        ..ride_features()
    }
}

/// A backend with trainer A, which can ride and simulate a road.
fn simulating_backend() -> Arc<FakeBackend> {
    let backend = Arc::new(FakeBackend::new());
    backend.add_trainer(TRAINER_A_ID, TRAINER_A, simulating_features());
    backend
}

/// The runs of the power trace, as (first second, last second, lowest watts, highest watts), read from the `power-runs` property, or None while no graph is shown.
fn trace_runs(window: &impl IsA<gtk::Widget>) -> Option<Vec<(u64, u64, u32, u32)>> {
    let text = shown_graph(window)?.property::<String>("power-runs");
    Some(
        text.split(';')
            .filter(|run| !run.is_empty())
            .map(parse_run)
            .collect(),
    )
}

/// Reads one run of the `power-runs` text, which is "start-end min..max".
fn parse_run(run: &str) -> (u64, u64, u32, u32) {
    let (seconds, watts) = run
        .split_once(' ')
        .expect("a run is \"start-end min..max\"");
    let (start, end) = seconds
        .split_once('-')
        .expect("a run has a start and an end");
    let (lowest, highest) = watts
        .split_once("..")
        .expect("a run has a lowest and a highest");
    (
        start.parse().expect("a whole second"),
        end.parse().expect("a whole second"),
        lowest.parse().expect("whole watts"),
        highest.parse().expect("whole watts"),
    )
}

/// Whether the power trace ends at `second` and the Now marker is at `second` too, so the trace has caught up with the ride.
fn trace_ends_at(window: &impl IsA<gtk::Widget>, second: u64) -> bool {
    now_secs(window) == Some(second as f64)
        && trace_runs(window).and_then(|runs| runs.last().map(|run| run.1)) == Some(second)
}

/// Rides on until the Now marker reads `to` seconds. At each whole second it injects `watts` on the trainer, then waits until the power trace ends at that second before it moves on. The ride must be shown already.
fn ride_with_power(
    ui: &Ui,
    window: &impl IsA<gtk::Widget>,
    clock: &ManualClock,
    backend: &FakeBackend,
    to: u64,
    watts: i16,
) {
    let fake = backend.last_connected().expect("the trainer");
    let from = now_secs(window).expect("the graph shows the ride") as u64;
    for second in from..=to {
        if second > from {
            advance(ui, clock, secs(1));
        }
        fake.inject_reading(power(watts));
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || trace_ends_at(window, second)),
            "the trace does not end at {second} s; it is {:?} and the Now marker is {:?}",
            trace_runs(window),
            now_secs(window)
        );
    }
}

#[test]
fn the_power_trace_ends_at_the_now_marker_and_its_watts_are_the_power_the_readout_shows() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        // The power is steady, so the readout's average and the trace's are both 180 W wherever the trace is sampled.
        ride_with_power(ui, &window, &clock, &backend, 10, 180);
        wait_for_label(ui, &window, "180 W");

        let runs = trace_runs(&window).expect("the graph shows the ride");
        assert_eq!(runs.len(), 1, "a steady ride is one run");
        assert_eq!(
            (runs[0].0, runs[0].1),
            (0, 10),
            "the run runs from the start of the ride to the Now marker"
        );
        assert_eq!(
            (runs[0].2, runs[0].3),
            (180, 180),
            "the trace shows the 180 W that the readout shows"
        );
    });
}

#[test]
fn a_pause_and_resume_leave_two_runs_and_the_second_starts_where_the_ride_resumes() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        ride_with_power(ui, &window, &clock, &backend, 5, 200);
        let paused = now_secs(&window).expect("the graph shows the ride") as u64;

        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");
        let trace_when_paused = trace_runs(&window);
        let fake = backend.last_connected().expect("the trainer");
        for _ in 0..3 {
            advance(ui, &clock, secs(1));
            fake.inject_reading(power(200));
        }
        assert_eq!(
            now_secs(&window),
            Some(paused as f64),
            "the Now marker does not move while paused"
        );
        assert_eq!(
            trace_runs(&window),
            trace_when_paused,
            "nothing is recorded while paused"
        );

        click(&find_button(&window, "Resume").expect("the Resume button"));
        wait_for_label(ui, &window, "Pause");
        ride_with_power(ui, &window, &clock, &backend, 8, 200);

        let runs = trace_runs(&window).expect("the graph shows the ride");
        assert_eq!(runs.len(), 2, "the pause leaves a break in the trace");
        assert_eq!(
            runs[0].1, paused,
            "the first run ends where the ride paused"
        );
        assert!(
            runs[1].0 >= paused,
            "the second run starts at or after the pause"
        );
        assert_eq!(runs[1].1, 8, "the second run runs to the Now marker");
    });
}

#[test]
fn a_trainer_lost_and_found_again_leaves_a_break_in_the_power_trace() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        ride_with_power(ui, &window, &clock, &backend, 5, 200);

        backend
            .last_connected()
            .expect("the trainer")
            .drop_connection();
        wait_for_label(ui, &window, RECONNECTING);
        advance(ui, &clock, secs(1));
        wait_for_label(ui, &window, RECONNECTED);
        click(&find_button(&window, "Resume").expect("the Resume button"));
        wait_for_label(ui, &window, "Pause");
        ride_with_power(ui, &window, &clock, &backend, 8, 200);

        // The break comes from the pause that losing the trainer causes, as well as from the missing readings.
        let runs = trace_runs(&window).expect("the graph shows the ride");
        assert_eq!(
            runs.len(),
            2,
            "losing the trainer leaves a break in the trace"
        );
        assert_eq!(
            runs[0].1, 5,
            "the first run ends where the trainer was lost"
        );
        assert!(
            runs[1].0 >= 5,
            "the second run starts at or after the place where the trainer was lost"
        );
        assert_eq!(runs[1].1, 8, "the second run runs to the Now marker");
    });
}

#[test]
fn a_free_ride_block_and_a_ramp_are_one_power_trace_across_the_block_boundary() {
    run(|ui| {
        let mut saved = Workout::new("Free ride and ramp").expect("a valid name");
        saved
            .add_block(Block::free_ride(10).expect("a valid free ride"))
            .expect("room for the free ride");
        saved
            .add_block(Block::ramp(50, 100, 10).expect("a valid ramp"))
            .expect("room for the ramp");
        let folder = folder_with_workout(&saved);
        let backend = simulating_backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, "Free ride and ramp");
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        ride_with_power(ui, &window, &clock, &backend, 14, 200);

        let runs = trace_runs(&window).expect("the graph shows the ride");
        assert_eq!(
            runs.len(),
            1,
            "the trace does not break at the block boundary"
        );
        assert_eq!(
            (runs[0].0, runs[0].1),
            (0, 14),
            "the run spans the free ride and the ramp"
        );
    });
}

#[test]
fn power_far_above_the_top_of_the_scale_does_not_change_the_axis_of_the_graph() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);
        ride_with_power(ui, &window, &clock, &backend, 2, 200);
        let axis = axis_percent(&window).expect("the graph shows its axis");

        // 1000 W is 500% of the FTP of 200 W. The average is 1000 W once the window holds only that power.
        ride_with_power(ui, &window, &clock, &backend, 8, 1000);

        let runs = trace_runs(&window).expect("the graph shows the ride");
        assert_eq!(
            runs.last().map(|run| run.3),
            Some(1000),
            "the trace shows the power above the scale"
        );
        assert_eq!(
            axis_percent(&window),
            Some(axis),
            "the axis comes from the workout, not from the power"
        );
    });
}

#[test]
fn an_ftp_test_ride_records_a_power_trace_too() {
    run(|ui| {
        let folder = folder_with_nothing();
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ramp_test(ui, &window, &backend);
        advance(ui, &clock, secs(5));
        wait_for_label(ui, &window, "Block 1 of 31");
        wait_for_now(ui, &window, 0.0);
        ride_with_power(ui, &window, &clock, &backend, 3, 200);

        let runs = trace_runs(&window).expect("the graph shows the ride");
        assert_eq!(runs.len(), 1, "the FTP test's ride is one run");
        assert_eq!((runs[0].0, runs[0].1), (0, 3));
    });
}

#[test]
fn no_power_trace_is_recorded_during_the_countdown() {
    run(|ui| {
        let folder = folder_with(&[(50, 60)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        let fake = backend.last_connected().expect("the trainer");
        for _ in 0..4 {
            advance(ui, &clock, secs(1));
            fake.inject_reading(power(200));
        }
        wait_for_label(ui, &window, "Starting in 1");
        assert_eq!(
            now_secs(&window),
            Some(0.0),
            "the ride is still in its countdown"
        );
        assert_eq!(
            trace_runs(&window),
            Some(Vec::new()),
            "nothing is recorded during the countdown"
        );

        // Once the ride starts, the same power is recorded, so the empty trace above is not a trace that never records.
        advance(ui, &clock, secs(1));
        ride_with_power(ui, &window, &clock, &backend, 2, 200);
        let runs = trace_runs(&window).expect("the graph shows the ride");
        assert_eq!(runs.len(), 1);
        assert_eq!((runs[0].0, runs[0].1), (0, 2));
    });
}

#[test]
fn a_wheel_notch_back_moves_the_profile_thirty_seconds_earlier_and_shows_back_to_now() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        assert_eq!(
            view(&window),
            Some((750, 1350)),
            "the profile does not follow the ride before the scroll"
        );

        send_scroll(&window, 0.0, -1.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((720, 1320))),
            "a notch back does not move the profile 30 s earlier; it shows {:?}",
            view(&window)
        );
        assert!(
            back_to_now_shown(&window),
            "the Back to now button is not shown after a scroll"
        );
    });
}

#[test]
fn a_wheel_notch_back_at_the_start_of_the_ride_leaves_the_profile_and_hides_back_to_now() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 0.0);

        send_scroll(&window, 0.0, -1.0);
        // The view already starts at the beginning of the workout, so a notch back cannot move it and there is nothing to wait for.
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "the profile moved back past the start of the workout"
        );
        assert!(
            !back_to_now_shown(&window),
            "the Back to now button is shown although the profile did not move"
        );
    });
}

#[test]
fn a_wheel_notch_forward_moves_the_profile_later_and_scrolling_on_reaches_the_end_of_the_workout() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);

        // From the following view at 750 s, each notch moves the start 30 s later, and the view stops at the end of the workout.
        for notch in 1..=20_u64 {
            send_scroll(&window, 0.0, 1.0);
            let start = (750 + 30 * notch).min(1_200);
            assert!(
                ui.wait_until(SHOWN_DEADLINE, || view(&window)
                    == Some((start, start + 600))),
                "notch {notch} does not show the profile from {start} s; it shows {:?}",
                view(&window)
            );
        }
        assert_eq!(
            view(&window).map(|(_, end)| end),
            Some(1_800),
            "the profile does not end at the end of the workout"
        );
    });
}

#[test]
fn a_vertical_wheel_and_a_horizontal_wheel_both_scroll_the_profile() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);

        send_scroll(&window, 0.0, -1.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((720, 1320))),
            "the vertical wheel does not scroll the profile; it shows {:?}",
            view(&window)
        );

        send_scroll(&window, -1.0, 0.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((690, 1290))),
            "the horizontal wheel does not scroll the profile; it shows {:?}",
            view(&window)
        );
    });
}

#[test]
fn a_drag_to_the_right_shows_earlier_time_and_a_drag_to_the_left_shows_later_time_by_the_drag_distance()
 {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        // A quarter of the plot is 150 seconds, so the view moves from 750 s to 600 s.
        let offset = quarter_plot_drag(ui, &window);

        drag_begin(&window);
        drag_update(&window, offset);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((600, 1_200))),
            "a drag to the right does not show the profile from 600 s; it shows {:?}",
            view(&window)
        );
        assert!(
            back_to_now_shown(&window),
            "the Back to now button is not shown after a drag"
        );
        drag_end(&window, offset);

        drag_begin(&window);
        drag_update(&window, -offset);
        // The second drag starts from where the first left the view, so the same distance back brings the view to where it began, 750 s.
        let later = 750;
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window)
                == Some((later, later + 600))),
            "a drag to the left does not show the profile from {later} s; it shows {:?}",
            view(&window)
        );
        drag_end(&window, -offset);
    });
}

#[test]
fn while_the_profile_is_scrolled_away_the_clock_moves_on_but_the_profile_stays_where_the_rider_put_it()
 {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        send_scroll(&window, 0.0, -1.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((720, 1320))),
            "the scroll does not move the profile; it shows {:?}",
            view(&window)
        );

        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 905.0);
        assert_eq!(
            view(&window),
            Some((720, 1320)),
            "the profile moved while the clock advanced"
        );
        assert!(
            back_to_now_shown(&window),
            "the Back to now button is not shown while the profile is away"
        );
    });
}

#[test]
fn back_to_now_returns_the_profile_to_following_the_ride_and_hides_the_button() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        send_scroll(&window, 0.0, -1.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((720, 1320))),
            "the scroll does not move the profile; it shows {:?}",
            view(&window)
        );
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 905.0);

        click(&find_button(&window, "Back to now").expect("the Back to now button is shown"));
        let following = Viewport::following(905, 1_800);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window)
                == Some((following.start_secs(), following.end_secs()))),
            "Back to now does not return the profile to following the ride; it shows {:?}",
            view(&window)
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !back_to_now_shown(&window)),
            "the Back to now button stays shown after it is pressed"
        );
    });
}

#[test]
fn the_profile_returns_to_following_the_ride_ten_seconds_after_the_last_scroll() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        send_scroll(&window, 0.0, -1.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((720, 1320))),
            "the scroll does not move the profile; it shows {:?}",
            view(&window)
        );

        advance(ui, &clock, secs(9));
        assert_eq!(
            view(&window),
            Some((720, 1320)),
            "the profile returned to following 9 s after the scroll"
        );

        send_scroll(&window, 0.0, -1.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((690, 1290))),
            "the second scroll does not move the profile; it shows {:?}",
            view(&window)
        );

        advance(ui, &clock, secs(9));
        assert_eq!(
            view(&window),
            Some((690, 1290)),
            "the profile returned to following 9 s after the last scroll"
        );
        assert!(
            back_to_now_shown(&window),
            "the Back to now button is hidden before the profile returns"
        );

        advance(ui, &clock, secs(2));
        let following = Viewport::following(920, 1_800);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window)
                == Some((following.start_secs(), following.end_secs()))),
            "the profile does not return to following 10 s after the last scroll; it shows {:?}",
            view(&window)
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !back_to_now_shown(&window)),
            "the Back to now button stays shown after the profile returns"
        );
    });
}

#[test]
fn the_profile_returns_to_following_during_a_pause_once_ten_seconds_pass_without_a_scroll() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");

        send_scroll(&window, 0.0, -1.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((720, 1320))),
            "the scroll does not move the profile while paused; it shows {:?}",
            view(&window)
        );

        advance(ui, &clock, secs(10));
        let following = Viewport::following(900, 1_800);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window)
                == Some((following.start_secs(), following.end_secs()))),
            "the profile does not return to following during the pause; it shows {:?}",
            view(&window)
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !back_to_now_shown(&window)),
            "the Back to now button stays shown after the profile returns during the pause"
        );
        assert!(
            shows(&window, "Resume"),
            "the ride resumed during the pause"
        );
        assert_eq!(
            now_secs(&window),
            Some(900.0),
            "the now marker moved while the ride was paused"
        );
    });
}

#[test]
fn scrolling_during_the_countdown_riding_and_a_pause_never_changes_the_ride_its_targets_or_the_clock()
 {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        let trainer = backend.last_connected().expect("the trainer is connected");

        // During the countdown, a notch forward moves the profile and nothing else.
        let targets = trainer.target_history();
        send_scroll(&window, 0.0, 1.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((30, 630))),
            "the notch during the countdown does not move the profile; it shows {:?}",
            view(&window)
        );
        assert!(
            shows(&window, "Starting in 5"),
            "the countdown moved during a scroll"
        );
        assert_eq!(
            trainer.target_history(),
            targets,
            "the trainer was sent a target by a scroll during the countdown"
        );

        // While riding, a notch back moves the profile and nothing else.
        ride_to(ui, &window, &clock, 300);
        assert!(
            shows(&window, "Block 1 of 3"),
            "the ride is not in its first block"
        );
        assert!(
            shows(&window, "Target 100% (200 W)"),
            "the ride does not show its target"
        );
        let before = view(&window);
        let targets = trainer.target_history();
        send_scroll(&window, 0.0, -2.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) != before),
            "the notch while riding does not move the profile"
        );
        assert!(
            shows(&window, "Block 1 of 3"),
            "a scroll while riding changed the block"
        );
        assert!(
            shows(&window, "Target 100% (200 W)"),
            "a scroll while riding changed the target"
        );
        assert_eq!(
            trainer.target_history(),
            targets,
            "a scroll while riding sent the trainer a target"
        );
        assert_eq!(
            now_secs(&window),
            Some(300.0),
            "a scroll while riding moved the now marker"
        );

        // While paused, a notch forward moves the profile and nothing else.
        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");
        let before = view(&window);
        let targets = trainer.target_history();
        send_scroll(&window, 0.0, 3.0);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) != before),
            "the notch while paused does not move the profile"
        );
        assert!(
            shows(&window, "Resume"),
            "a scroll while paused resumed the ride"
        );
        assert!(
            shows(&window, "Block 1 of 3"),
            "a scroll while paused changed the block"
        );
        assert_eq!(
            trainer.target_history(),
            targets,
            "a scroll while paused sent the trainer a target"
        );
        assert_eq!(
            now_secs(&window),
            Some(300.0),
            "a scroll while paused moved the now marker"
        );

        click(&find_button(&window, "Resume").expect("the Resume button"));
        wait_for_label(ui, &window, "Pause");
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 305.0);
    });
}

#[test]
fn a_workout_of_ten_minutes_or_less_cannot_be_scrolled_and_shows_no_back_to_now_button() {
    run(|ui| {
        let folder = folder_with(&[(100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 300);
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "the workout is not shown whole"
        );

        send_scroll(&window, 0.0, 1.0);
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "a notch forward scrolled a workout of ten minutes"
        );
        assert!(
            !back_to_now_shown(&window),
            "the Back to now button is shown for a workout of ten minutes"
        );

        send_scroll(&window, 0.0, -1.0);
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "a notch back scrolled a workout of ten minutes"
        );
        assert!(
            !back_to_now_shown(&window),
            "the Back to now button is shown after a notch back on a workout of ten minutes"
        );
    });
}

#[test]
fn a_drag_held_still_for_more_than_ten_seconds_keeps_the_profile_away_until_it_is_let_go() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        // A quarter of the plot is 150 seconds, so the view moves from 750 s to 600 s.
        let offset = quarter_plot_drag(ui, &window);

        drag_begin(&window);
        drag_update(&window, offset);
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((600, 1_200))),
            "the drag does not move the profile; it shows {:?}",
            view(&window)
        );

        // The rider holds the drag still. The motion stops, but the drag is not over, so the profile must not return to following the ride.
        advance(ui, &clock, secs(10));
        assert_eq!(
            view(&window),
            Some((600, 1_200)),
            "the profile returned to following the ride while the drag was still held"
        );
        assert!(
            back_to_now_shown(&window),
            "the Back to now button hid while the drag was still held"
        );
        drag_end(&window, offset);
    });
}

#[test]
fn a_drag_held_still_for_more_than_ten_seconds_returns_the_profile_ten_seconds_after_it_is_let_go()
{
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        // A quarter of the plot is 150 seconds, so the view moves from 750 s to 600 s.
        let offset = quarter_plot_drag(ui, &window);

        drag_begin(&window);
        drag_update(&window, offset);
        wait_for_view(
            ui,
            &window,
            600,
            1_200,
            "the drag does not move the profile",
        );

        // The rider holds the drag still for 15 s, and then lets go. The wait for the return starts at the release, not at the last motion.
        advance(ui, &clock, secs(15));
        drag_end(&window, offset);
        ui.pump_for(Duration::from_millis(250));

        advance(ui, &clock, secs(9));
        assert_eq!(
            view(&window),
            Some((600, 1_200)),
            "the profile returned to following the ride 9 s after the drag was let go"
        );
        advance(ui, &clock, secs(2));
        let following = Viewport::following(926, 1_800);
        wait_for_view(
            ui,
            &window,
            following.start_secs(),
            following.end_secs(),
            "the profile does not return to following the ride 10 s after the drag was let go",
        );
    });
}

#[test]
fn a_drag_cancelled_while_held_still_returns_the_profile_ten_seconds_after_the_cancel() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        // A quarter of the plot is 150 seconds, so the view moves from 750 s to 600 s.
        let offset = quarter_plot_drag(ui, &window);

        drag_begin(&window);
        drag_update(&window, offset);
        wait_for_view(
            ui,
            &window,
            600,
            1_200,
            "the drag does not move the profile",
        );

        // The rider holds the drag still for 15 s, and then GTK cancels it without a drag-end. The wait for the return starts at the cancel.
        advance(ui, &clock, secs(15));
        drag_cancel(&window);
        ui.pump_for(Duration::from_millis(250));

        advance(ui, &clock, secs(9));
        assert_eq!(
            view(&window),
            Some((600, 1_200)),
            "the profile returned to following the ride 9 s after the drag was cancelled"
        );
        advance(ui, &clock, secs(2));
        let following = Viewport::following(926, 1_800);
        wait_for_view(
            ui,
            &window,
            following.start_secs(),
            following.end_secs(),
            "the profile does not return to following the ride 10 s after the drag was cancelled",
        );
    });
}

#[test]
fn tab_moves_the_keyboard_focus_to_the_ride_graph_and_the_graph_shows_it_has_focus() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        start_ride(ui, &window, &backend, WORKOUT);

        assert!(
            tab_to_graph(&window),
            "Tab does not move the keyboard focus to the ride graph within {TAB_STEPS} presses"
        );
        let profile = graph(&window).expect("the ride page has the graph");
        assert!(
            profile.has_focus(),
            "the ride graph is not the focus of the window"
        );
        assert!(
            profile
                .state_flags()
                .contains(gtk::StateFlags::FOCUS_VISIBLE),
            "the ride graph has the focus but does not show it"
        );
    });
}

#[test]
fn the_focused_profile_draws_a_focus_ring_only_while_the_focus_is_visible() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();
        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        assert!(tab_to_graph(&window), "Tab does not reach the ride graph");

        // The three pictures differ in one thing each: the focus, and whether it is shown.
        assert_focus_state(&window, true, true);
        let focused = drawn_pixels(ui, &window);
        window.set_focus_visible(false);
        assert_focus_state(&window, true, false);
        let hidden = drawn_pixels(ui, &window);
        window.set_focus_visible(true);
        gtk::prelude::GtkWindowExt::set_focus(&window, None::<&gtk::Widget>);
        assert_focus_state(&window, false, false);
        let unfocused = drawn_pixels(ui, &window);
        assert_eq!(
            (focused.width, focused.height),
            (hidden.width, hidden.height),
            "the graph changes size while the focus changes"
        );
        assert_eq!(
            (focused.width, focused.height),
            (unfocused.width, unfocused.height),
            "the graph changes size while the focus changes"
        );

        // With the focus hidden, the graph draws exactly as it does with no focus at all.
        assert!(
            hidden.bytes == unfocused.bytes,
            "the graph draws differently with its focus hidden than without the focus"
        );

        // The focus ring is drawn in the outer pixels, and only while the focus is shown.
        let ring = focused.ring();
        let most_of_the_ring = ring.len() * 9 / 10;
        assert!(
            differing(&focused, &hidden, &ring) >= most_of_the_ring,
            "the focused graph has no focus ring that the hidden focus lacks"
        );
        assert!(
            differing(&focused, &unfocused, &ring) >= most_of_the_ring,
            "the focused graph has no focus ring that the unfocused graph lacks"
        );

        // The profile itself is drawn the same in all three, and it is not blank, so equal blank pictures cannot pass.
        let inside = focused.inside();
        assert_eq!(
            differing(&focused, &hidden, &inside),
            0,
            "the focus changes the profile inside the ring"
        );
        assert_eq!(
            differing(&focused, &unfocused, &inside),
            0,
            "the focus changes the profile inside the ring"
        );
        let colours: HashSet<[u8; 4]> = inside.iter().map(|&(x, y)| focused.at(x, y)).collect();
        assert!(
            colours.len() > 1,
            "the profile is drawn with one colour, so the pictures prove nothing"
        );

        // The ring stands out from what is under it: its top row differs from the row just inside it.
        let across_the_top: Vec<(usize, usize)> = (RING_PX..focused.width - RING_PX)
            .map(|x| (x, RING_PX - 1))
            .collect();
        let beside: Vec<(usize, usize)> =
            across_the_top.iter().map(|&(x, _)| (x, RING_PX)).collect();
        let standing_out = across_the_top
            .iter()
            .zip(&beside)
            .filter(|(ring_pixel, inside_pixel)| {
                focused.at(ring_pixel.0, ring_pixel.1) != focused.at(inside_pixel.0, inside_pixel.1)
            })
            .count();
        assert!(
            standing_out >= across_the_top.len() * 9 / 10,
            "the focus ring does not stand out from the pixels beside it"
        );
    });
}

#[test]
fn left_and_right_move_the_profile_thirty_seconds_and_show_back_to_now() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        assert_eq!(view(&window), Some((750, 1350)));
        assert!(
            tab_to_graph(&window),
            "Tab does not move the keyboard focus to the ride graph"
        );

        let none = gtk::gdk::ModifierType::empty();
        assert!(
            press_graph_key(&window, gtk::gdk::Key::Left, none),
            "the ride graph does not take Left"
        );
        wait_for_view(
            ui,
            &window,
            720,
            1320,
            "Left does not move the profile 30 s earlier",
        );
        assert!(
            back_to_now_shown(&window),
            "the Back to now button is not shown after Left"
        );

        assert!(
            press_graph_key(&window, gtk::gdk::Key::Right, none),
            "the ride graph does not take Right"
        );
        wait_for_view(
            ui,
            &window,
            750,
            1350,
            "Right does not move the profile 30 s later",
        );
        assert!(
            press_graph_key(&window, gtk::gdk::Key::Right, none),
            "the ride graph does not take Right"
        );
        wait_for_view(
            ui,
            &window,
            780,
            1380,
            "a second Right does not move the profile 30 s later",
        );
    });
}

#[test]
fn many_right_presses_stop_the_profile_at_the_end_of_the_workout() {
    run(|ui| {
        // The workout is three blocks of ten minutes, and each press of Right moves the profile by one step of KEY_STEP seconds.
        const WORKOUT_SECS: u64 = 3 * 600;
        const KEY_STEP: u64 = 30;
        const PRESSES_PAST_END: u64 = 5;
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        assert!(tab_to_graph(&window), "Tab does not reach the ride graph");

        // The profile starts where it follows the ride at 900 s. The last start the workout allows is where it follows the end.
        let following = Viewport::following(900, WORKOUT_SECS);
        let last = Viewport::following(WORKOUT_SECS, WORKOUT_SECS);
        assert_eq!(
            view(&window),
            Some((following.start_secs(), following.end_secs())),
            "the profile does not start by following the ride at 900 s"
        );
        // The presses that reach the last start are counted from the distance between the two, and the presses past that do nothing.
        let presses_to_end = (last.start_secs() - following.start_secs()).div_ceil(KEY_STEP);
        for _ in 0..presses_to_end + PRESSES_PAST_END {
            assert!(
                press_graph_key(
                    &window,
                    gtk::gdk::Key::Right,
                    gtk::gdk::ModifierType::empty()
                ),
                "the ride graph does not take Right"
            );
        }
        wait_for_view(
            ui,
            &window,
            last.start_secs(),
            last.end_secs(),
            "the profile does not stop at the end of the workout",
        );
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(
            view(&window),
            Some((last.start_secs(), last.end_secs())),
            "the profile moves past the end of the workout"
        );
        assert!(
            back_to_now_shown(&window),
            "Back to now is hidden at the end of the workout"
        );
    });
}

#[test]
fn a_left_press_at_the_start_of_the_workout_does_nothing_and_shows_no_back_to_now() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "the profile does not start at the start of the workout"
        );
        assert!(tab_to_graph(&window), "Tab does not reach the ride graph");

        assert!(
            press_graph_key(
                &window,
                gtk::gdk::Key::Left,
                gtk::gdk::ModifierType::empty()
            ),
            "the ride graph does not take Left"
        );
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(
            view(&window),
            Some((0, 600)),
            "Left moves the profile before the start of the workout"
        );
        assert!(
            !back_to_now_shown(&window),
            "Back to now is shown after Left at the start of the workout"
        );
    });
}

#[test]
fn home_returns_the_profile_to_following_the_ride_and_hides_back_to_now() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        assert!(tab_to_graph(&window), "Tab does not reach the ride graph");
        assert!(
            press_graph_key(
                &window,
                gtk::gdk::Key::Left,
                gtk::gdk::ModifierType::empty()
            ),
            "the ride graph does not take Left"
        );
        wait_for_view(
            ui,
            &window,
            720,
            1320,
            "Left does not move the profile 30 s earlier",
        );

        assert!(
            press_graph_key(
                &window,
                gtk::gdk::Key::Home,
                gtk::gdk::ModifierType::empty()
            ),
            "the ride graph does not take Home"
        );
        let following = Viewport::following(900, 1_800);
        wait_for_view(
            ui,
            &window,
            following.start_secs(),
            following.end_secs(),
            "Home does not return the profile to following the ride",
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !back_to_now_shown(&window)),
            "Back to now stays shown after Home returns the profile to following the ride"
        );
    });
}

#[test]
fn home_while_the_profile_already_follows_the_ride_does_nothing() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        assert!(tab_to_graph(&window), "Tab does not reach the ride graph");

        assert!(
            press_graph_key(
                &window,
                gtk::gdk::Key::Home,
                gtk::gdk::ModifierType::empty()
            ),
            "the ride graph does not take Home"
        );
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(
            view(&window),
            Some((750, 1350)),
            "Home moves the profile that follows the ride"
        );
        assert!(
            !back_to_now_shown(&window),
            "Back to now is shown after Home while following"
        );
    });
}

#[test]
fn the_keys_return_the_profile_to_following_ten_seconds_after_the_last_key_press() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        assert!(tab_to_graph(&window), "Tab does not reach the ride graph");
        let none = gtk::gdk::ModifierType::empty();

        assert!(
            press_graph_key(&window, gtk::gdk::Key::Left, none),
            "the ride graph does not take Left"
        );
        wait_for_view(
            ui,
            &window,
            720,
            1320,
            "Left does not move the profile 30 s earlier",
        );

        advance(ui, &clock, secs(9));
        assert_eq!(
            view(&window),
            Some((720, 1320)),
            "the profile returned to following 9 s after the key press"
        );

        assert!(
            press_graph_key(&window, gtk::gdk::Key::Left, none),
            "the ride graph does not take Left"
        );
        wait_for_view(
            ui,
            &window,
            690,
            1290,
            "a second Left does not move the profile 30 s earlier",
        );

        advance(ui, &clock, secs(9));
        assert_eq!(
            view(&window),
            Some((690, 1290)),
            "the profile returned to following 9 s after the last key press"
        );
        assert!(
            back_to_now_shown(&window),
            "Back to now is hidden before the profile returns"
        );

        advance(ui, &clock, secs(2));
        let following = Viewport::following(920, 1_800);
        wait_for_view(
            ui,
            &window,
            following.start_secs(),
            following.end_secs(),
            "the profile does not return to following 10 s after the last key press",
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || !back_to_now_shown(&window)),
            "the Back to now button stays shown after the profile returns"
        );
    });
}

#[test]
fn escape_on_the_focused_graph_still_asks_before_leaving_and_does_not_stop_the_ride() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 300);
        assert!(tab_to_graph(&window), "Tab does not reach the ride graph");

        assert!(
            !press_graph_key(
                &window,
                gtk::gdk::Key::Escape,
                gtk::gdk::ModifierType::empty()
            ),
            "the ride graph takes Escape, so the ride page cannot ask before leaving"
        );
        press_escape(&window, WORKOUT);
        wait_for_label(ui, &window, STOP_QUESTION);
        let trainer = backend.last_connected().expect("the trainer is connected");
        assert_eq!(
            trainer.commands(),
            vec![Command::Start],
            "Escape sent the trainer a command before the rider answered the question"
        );
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 305.0);
    });
}

#[test]
fn keys_during_the_countdown_riding_and_a_pause_never_change_the_ride_its_targets_or_the_clock() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        let trainer = backend.last_connected().expect("the trainer is connected");
        assert!(tab_to_graph(&window), "Tab does not reach the ride graph");
        let none = gtk::gdk::ModifierType::empty();

        // During the countdown, Right moves the profile and nothing else.
        let targets = trainer.target_history();
        assert!(
            press_graph_key(&window, gtk::gdk::Key::Right, none),
            "the ride graph does not take Right"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) == Some((30, 630))),
            "Right during the countdown does not move the profile; it shows {:?}",
            view(&window)
        );
        assert!(
            shows(&window, "Starting in 5"),
            "the countdown moved during a key press"
        );
        assert_eq!(
            trainer.target_history(),
            targets,
            "the trainer was sent a target by a key press during the countdown"
        );

        // While riding, Left moves the profile and nothing else.
        ride_to(ui, &window, &clock, 300);
        assert!(
            shows(&window, "Block 1 of 3"),
            "the ride is not in its first block"
        );
        assert!(
            shows(&window, "Target 100% (200 W)"),
            "the ride does not show its target"
        );
        let before = view(&window);
        let targets = trainer.target_history();
        assert!(
            press_graph_key(&window, gtk::gdk::Key::Left, none),
            "the ride graph does not take Left"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) != before),
            "Left while riding does not move the profile"
        );
        assert!(
            shows(&window, "Block 1 of 3"),
            "a key press while riding changed the block"
        );
        assert!(
            shows(&window, "Target 100% (200 W)"),
            "a key press while riding changed the target"
        );
        assert_eq!(
            trainer.target_history(),
            targets,
            "a key press while riding sent the trainer a target"
        );
        assert_eq!(
            now_secs(&window),
            Some(300.0),
            "a key press while riding moved the now marker"
        );

        // While paused, Right moves the profile and nothing else.
        click(&find_button(&window, "Pause").expect("the Pause button"));
        wait_for_label(ui, &window, "Resume");
        let before = view(&window);
        let targets = trainer.target_history();
        assert!(
            press_graph_key(&window, gtk::gdk::Key::Right, none),
            "the ride graph does not take Right"
        );
        assert!(
            ui.wait_until(SHOWN_DEADLINE, || view(&window) != before),
            "Right while paused does not move the profile"
        );
        assert!(
            shows(&window, "Resume"),
            "a key press while paused resumed the ride"
        );
        assert!(
            shows(&window, "Block 1 of 3"),
            "a key press while paused changed the block"
        );
        assert_eq!(
            trainer.target_history(),
            targets,
            "a key press while paused sent the trainer a target"
        );
        assert_eq!(
            now_secs(&window),
            Some(300.0),
            "a key press while paused moved the now marker"
        );

        click(&find_button(&window, "Resume").expect("the Resume button"));
        wait_for_label(ui, &window, "Pause");
        advance(ui, &clock, secs(5));
        wait_for_now(ui, &window, 305.0);
    });
}

#[test]
fn other_keys_and_control_alt_or_shift_with_left_right_or_home_do_not_move_the_profile() {
    run(|ui| {
        let folder = folder_with(&[(100, 600), (120, 600), (100, 600)]);
        let backend = backend();
        let clock = Arc::new(ManualClock::default());
        let controller = launch(ui, &folder, &backend, &clock);
        let window = controller.widget().clone();

        start_ride(ui, &window, &backend, WORKOUT);
        ride_to(ui, &window, &clock, 900);
        assert!(tab_to_graph(&window), "Tab does not reach the ride graph");

        let none = gtk::gdk::ModifierType::empty();
        for (key, state) in [
            (gtk::gdk::Key::Up, none),
            (gtk::gdk::Key::Down, none),
            (gtk::gdk::Key::Page_Up, none),
            (gtk::gdk::Key::Page_Down, none),
            (gtk::gdk::Key::Left, gtk::gdk::ModifierType::CONTROL_MASK),
            (gtk::gdk::Key::Right, gtk::gdk::ModifierType::CONTROL_MASK),
            (gtk::gdk::Key::Home, gtk::gdk::ModifierType::CONTROL_MASK),
            (gtk::gdk::Key::Right, gtk::gdk::ModifierType::SHIFT_MASK),
            (gtk::gdk::Key::Left, gtk::gdk::ModifierType::ALT_MASK),
        ] {
            assert!(
                !press_graph_key(&window, key, state),
                "the ride graph takes {key:?} held with {state:?}"
            );
        }
        ui.pump_for(Duration::from_millis(250));
        assert_eq!(
            view(&window),
            Some((750, 1350)),
            "a key the profile does not take moved it"
        );
        assert!(
            !back_to_now_shown(&window),
            "a key the profile does not take shows Back to now"
        );
    });
}
