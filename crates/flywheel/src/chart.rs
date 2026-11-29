//! The workout profile in the composer: power against time, drawn with cairo on a `gtk::DrawingArea`. Screen readers get the sentence that `flywheel_core::summary` writes for the workout, and the same sentence is the read-only `summary` property that the tests read. The chart itself takes no focus and no clicks; the ride page adds its own scroll, drag and key controllers to its own copy of the chart, and makes that copy focusable so the rider can scroll it from the keyboard.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{cairo, gdk, glib};

use flywheel_core::{
    Ftp, PowerTrace, Profile, Shape, TracePoint, Viewport, Workout, axis_max_percent,
    format_axis_time, level_ticks, profile, summary, target_watts, time_ticks_between,
};

/// The height of the chart in pixels.
const HEIGHT_PX: i32 = 160;
/// The room left of the plot for the percent labels, and right of it for the watts labels.
const MARGIN_LEFT: f64 = 44.0;
const MARGIN_RIGHT: f64 = 12.0;
const MARGIN_RIGHT_WITH_WATTS: f64 = 60.0;
/// The room above the plot, and below it for the time labels.
const MARGIN_TOP: f64 = 10.0;
const MARGIN_BOTTOM: f64 = 24.0;
/// The height of a free-ride band above the baseline. It does not depend on the band's target, which it has none of.
const FREE_BAND_PX: f64 = 16.0;
/// The distance between the hatch lines of a free-ride band.
const HATCH_PX: f64 = 6.0;
/// The width of the Now marker in pixels.
const NOW_WIDTH_PX: f64 = 2.0;
const TRACE_WIDTH_PX: f64 = 2.0;
const FONT_PX: f64 = 11.0;
/// The least gap in pixels between two level labels, so that their text does not overlap.
const LABEL_GAP_PX: f64 = FONT_PX + 2.0;
const EMPTY_TEXT: &str = "Add a block to see the profile";

/// The colours the chart draws with: the text colour for lines and text, the accent colour for the fills, and a fixed warm colour for the rider's power trace, which is neither of them.
#[derive(Clone, Copy)]
struct Palette {
    ink: gdk::RGBA,
    accent: gdk::RGBA,
    trace: gdk::RGBA,
}

/// What the chart shows: the profile of the workout, the FTP that gives its watts, the stretch of time to draw, the top of the vertical scale, the Now marker and the rider's power trace.
struct Drawing {
    profile: Profile,
    ftp: Option<Ftp>,
    /// The start and end of the stretch to draw, in seconds from the start of the workout.
    window: (u64, u64),
    /// The top of the vertical scale in percent of FTP.
    axis_percent: u32,
    /// The moment the Now marker marks, in seconds from the start of the workout, or `None` when there is no marker.
    now_secs: Option<f64>,
    /// The runs of the rider's power trace, each drawn as its own line. It is empty on a chart that shows no ride.
    power_runs: Vec<Vec<TracePoint>>,
}

impl Default for Drawing {
    /// The drawing of an empty workout: no stretch of time, a scale that tops out at 100%, no Now marker and no power trace.
    fn default() -> Self {
        Self {
            profile: Profile::default(),
            ftp: None,
            window: (0, 0),
            axis_percent: 100,
            now_secs: None,
            power_runs: Vec::new(),
        }
    }
}

/// The rectangle the segments are drawn in, inside the margins.
#[derive(Clone, Copy)]
struct Plot {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

impl Plot {
    fn width(self) -> f64 {
        self.right - self.left
    }

    fn height(self) -> f64 {
        self.bottom - self.top
    }
}

/// The rectangle the plot is drawn in, inside the margins of a `width` by `height` chart. The watts labels on the right need more room than the percent labels, so the right margin is wider when `has_ftp` says the watts are shown.
fn plot_rect(width: f64, height: f64, has_ftp: bool) -> Plot {
    let right_margin = if has_ftp {
        MARGIN_RIGHT_WITH_WATTS
    } else {
        MARGIN_RIGHT
    };
    Plot {
        left: MARGIN_LEFT,
        right: width - right_margin,
        top: MARGIN_TOP,
        bottom: height - MARGIN_BOTTOM,
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Chart {
        /// Shared with the draw function, which is set when the widget is built.
        pub(super) drawing: Rc<RefCell<Drawing>>,
        pub(super) summary: RefCell<String>,
        pub(super) segments: RefCell<String>,
        pub(super) power_runs: RefCell<String>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Chart {
        const NAME: &'static str = "FlywheelWorkoutProfile";
        type Type = super::Chart;
        type ParentType = gtk::DrawingArea;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Chart {
        fn constructed(&self) {
            self.parent_constructed();
            let drawing = self.drawing.clone();
            self.obj().set_draw_func(move |area, cr, width, height| {
                draw(
                    cr,
                    f64::from(width),
                    f64::from(height),
                    &drawing.borrow(),
                    palette(area),
                );
            });
        }

        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: std::sync::LazyLock<[glib::ParamSpec; 8]> =
                std::sync::LazyLock::new(|| {
                    [
                        glib::ParamSpecString::builder("summary")
                            .read_only()
                            .build(),
                        glib::ParamSpecString::builder("segments")
                            .read_only()
                            .build(),
                        glib::ParamSpecString::builder("power-runs")
                            .read_only()
                            .build(),
                        glib::ParamSpecUInt64::builder("view-start")
                            .read_only()
                            .build(),
                        glib::ParamSpecUInt64::builder("view-end")
                            .read_only()
                            .build(),
                        glib::ParamSpecDouble::builder("now-secs")
                            .minimum(-1.0)
                            .maximum(f64::MAX)
                            .default_value(-1.0)
                            .read_only()
                            .build(),
                        glib::ParamSpecUInt::builder("axis-percent")
                            .read_only()
                            .build(),
                        glib::ParamSpecDouble::builder("plot-width")
                            .minimum(0.0)
                            .maximum(f64::MAX)
                            .default_value(0.0)
                            .read_only()
                            .build(),
                    ]
                });
            PROPERTIES.as_slice()
        }

        fn property(&self, _id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            match pspec.name() {
                "summary" => self.summary.borrow().to_value(),
                "segments" => self.segments.borrow().to_value(),
                "power-runs" => self.power_runs.borrow().to_value(),
                "view-start" => self.drawing.borrow().window.0.to_value(),
                "view-end" => self.drawing.borrow().window.1.to_value(),
                "now-secs" => self.drawing.borrow().now_secs.unwrap_or(-1.0).to_value(),
                "axis-percent" => self.drawing.borrow().axis_percent.to_value(),
                "plot-width" => self.obj().plot_width_px().to_value(),
                other => unimplemented!("the chart has no property {other}"),
            }
        }
    }

    impl WidgetImpl for Chart {}

    impl DrawingAreaImpl for Chart {}
}

glib::wrapper! {
    /// The profile chart: a drawing area that shows a workout's power against time.
    pub struct Chart(ObjectSubclass<imp::Chart>)
        @extends gtk::DrawingArea, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Chart {
    /// A chart that shows an empty workout until [`Chart::show`] gives it one.
    pub fn new() -> Self {
        let chart: Self = glib::Object::builder().build();
        chart.set_content_height(HEIGHT_PX);
        chart.set_hexpand(true);
        chart.set_can_focus(false);
        chart.update_property(&[gtk::accessible::Property::Label("Workout profile")]);
        chart
    }

    /// Shows `workout` at `ftp` on the whole of its length, with no Now marker: the chart is redrawn, and the sentence that screen readers read and the `summary` property are updated.
    pub fn show(&self, workout: &Workout, ftp: Option<Ftp>) {
        let profile = profile(workout);
        let window = (0, profile.total_secs());
        let text = summary(workout, ftp);
        self.present(profile, ftp, window, None, &text);
    }

    /// Shows `profile` at `ftp` through `view`, with the Now marker at `now_secs` when it is `Some` and none when it is `None`. The vertical scale comes from the whole of `profile`, so the caller passes the profile of the whole workout. `summary` is the sentence that screen readers read, and the chart redraws and updates its `summary` property with it.
    pub fn show_view(
        &self,
        profile: Profile,
        ftp: Option<Ftp>,
        view: Viewport,
        now_secs: Option<f64>,
        summary: &str,
    ) {
        let window = (view.start_secs(), view.end_secs());
        self.present(profile, ftp, window, now_secs, summary);
    }

    /// Shows the rider's power `trace` over the profile, as one line per run in the trace colour, cut at the Now marker. The chart redraws, and its `power-runs` property is updated with the runs. A chart with no FTP or no Now marker draws no trace.
    pub fn show_power(&self, trace: &PowerTrace) {
        let imp = self.imp();
        let text = power_runs_text(trace.runs());
        imp.drawing.borrow_mut().power_runs = trace.runs().to_vec();
        if *imp.power_runs.borrow() != text {
            imp.power_runs.replace(text);
            self.notify("power-runs");
        }
        self.queue_draw();
    }

    /// The width in pixels of the plot at the chart's current allocation: the part inside the margins, which is where the ride page turns a pointer's movement into seconds. It is zero when the chart is too narrow to hold a plot.
    pub(crate) fn plot_width_px(&self) -> f64 {
        let has_ftp = self.imp().drawing.borrow().ftp.is_some();
        plot_rect(f64::from(self.width()), f64::from(self.height()), has_ftp)
            .width()
            .max(0.0)
    }

    /// Sets what the chart draws and notifies each of the view properties whose value changed, then redraws. The vertical scale is taken from `profile`.
    fn present(
        &self,
        profile: Profile,
        ftp: Option<Ftp>,
        window: (u64, u64),
        now_secs: Option<f64>,
        text: &str,
    ) {
        let imp = self.imp();
        let axis_percent = axis_max_percent(&profile);
        let segments = segments_text(&profile);
        let (previous_window, previous_now_secs, previous_axis_percent) = {
            let mut drawing = imp.drawing.borrow_mut();
            let previous = (drawing.window, drawing.now_secs, drawing.axis_percent);
            drawing.profile = profile;
            drawing.ftp = ftp;
            drawing.window = window;
            drawing.now_secs = now_secs;
            drawing.axis_percent = axis_percent;
            previous
        };
        if previous_window.0 != window.0 {
            self.notify("view-start");
        }
        if previous_window.1 != window.1 {
            self.notify("view-end");
        }
        if previous_now_secs != now_secs {
            self.notify("now-secs");
        }
        if previous_axis_percent != axis_percent {
            self.notify("axis-percent");
        }
        // The ride page shows the chart on every tick with the same sentence, so screen readers are told only when it changes.
        if *imp.summary.borrow() != text {
            self.update_property(&[gtk::accessible::Property::Description(text)]);
            imp.summary.replace(text.to_owned());
            self.notify("summary");
        }
        if *imp.segments.borrow() != segments {
            imp.segments.replace(segments);
            self.notify("segments");
        }
        self.queue_draw();
    }
}

impl Default for Chart {
    fn default() -> Self {
        Self::new()
    }
}

/// The colours of `area` in the current theme.
fn palette(area: &gtk::DrawingArea) -> Palette {
    Palette {
        ink: area.color(),
        accent: adw::StyleManager::default().accent_color_rgba(),
        trace: gdk::RGBA::builder()
            .red(0.902)
            .green(0.380)
            .blue(0.0)
            .alpha(1.0)
            .build(),
    }
}

/// Draws `drawing` into a `width` by `height` area in pixels. It is plain cairo, so the tests draw it into an image.
fn draw(cr: &cairo::Context, width: f64, height: f64, drawing: &Drawing, palette: Palette) {
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    cr.set_font_size(FONT_PX);
    let profile = &drawing.profile;
    if profile.segments().is_empty() {
        set_color(cr, palette.ink, 0.8);
        let x = ((width - text_width(cr, EMPTY_TEXT)) / 2.0).max(0.0);
        show_text(cr, EMPTY_TEXT, x, height / 2.0 + FONT_PX / 3.0);
        return;
    }

    let plot = plot_rect(width, height, drawing.ftp.is_some());
    if plot.width() <= 0.0 || plot.height() <= 0.0 {
        return;
    }

    let (window_start, window_end) = drawing.window;
    let span = window_end.saturating_sub(window_start).max(1) as f64;
    let axis_max = f64::from(drawing.axis_percent);
    let at = |secs: f64| plot.left + (secs - window_start as f64) / span * plot.width();
    let x = |secs: u64| at(secs as f64);
    let y = |percent: f64| plot.bottom - percent / axis_max * plot.height();

    let ticks = level_ticks(drawing.axis_percent);
    let tick_ys: Vec<f64> = ticks.iter().map(|&percent| y(f64::from(percent))).collect();
    let labelled = labelled_marks(&tick_ys, LABEL_GAP_PX);
    for ((&percent, &tick_y), labelled) in ticks.iter().zip(&tick_ys).zip(labelled) {
        let line_y = tick_y.round() + 0.5;
        set_color(cr, palette.ink, 0.18);
        cr.set_line_width(1.0);
        cr.move_to(plot.left, line_y);
        cr.line_to(plot.right, line_y);
        let _ = cr.stroke();

        if !labelled {
            continue;
        }
        set_color(cr, palette.ink, 0.8);
        let (label, watts) = tick_labels(percent, drawing.ftp);
        let label_x = plot.left - 6.0 - text_width(cr, &label);
        show_text(cr, &label, label_x, tick_y + FONT_PX / 3.0);
        if let Some(watts) = watts {
            show_text(cr, &watts, plot.right + 6.0, tick_y + FONT_PX / 3.0);
        }
    }

    for segment in profile.segments() {
        if segment.end_secs <= window_start || segment.start_secs >= window_end {
            continue;
        }
        let left = x(segment.start_secs);
        let right = x(segment.end_secs);
        let _ = cr.save();
        // A segment that the window cuts is clipped to the plot. One inside the window is drawn whole, so its outline on the edge of the plot is not halved.
        if segment.start_secs < window_start || segment.end_secs > window_end {
            cr.rectangle(plot.left, plot.top, plot.width(), plot.height());
            cr.clip();
        }
        match segment.shape {
            Shape::Level {
                start_percent,
                end_percent,
            } => level_shape(
                cr,
                palette,
                (left, right),
                plot.bottom,
                (y(f64::from(start_percent)), y(f64::from(end_percent))),
            ),
            Shape::Free => {
                let visible = (left.max(plot.left), right.min(plot.right));
                hatch_band(cr, palette.ink, (left, right), plot.bottom, visible);
            }
        }
        let _ = cr.restore();
    }

    // The rider's power trace is cut at the raw Now marker rather than at the window, so it stays on the plot when the marker is scrolled out of view. It needs an FTP, which gives the watts their height on the scale.
    if let (Some(ftp), Some(now)) = (drawing.ftp, drawing.now_secs) {
        let ftp_watts = f64::from(ftp.watts());
        let place = |point: &TracePoint| {
            let percent = f64::from(point.watts) / ftp_watts * 100.0;
            (at(point.position.as_secs_f64()), y(percent).max(plot.top))
        };
        draw_power_runs(cr, palette.trace, plot, &drawing.power_runs, now, place);
    }

    // The Now marker is drawn over the segments and the trace, and only when the stretch shows the moment it marks.
    let now_secs = drawing
        .now_secs
        .filter(|&now| now >= window_start as f64 && now <= window_end as f64);
    if let Some(now_secs) = now_secs {
        set_color(cr, palette.ink, 0.9);
        cr.rectangle(
            at(now_secs) - NOW_WIDTH_PX / 2.0,
            plot.top,
            NOW_WIDTH_PX,
            plot.height(),
        );
        let _ = cr.fill();
    }

    for secs in time_ticks_between(window_start, window_end) {
        let label = format_axis_time(u64::from(secs));
        let label_width = text_width(cr, &label);
        let start =
            (x(u64::from(secs)) - label_width / 2.0).clamp(0.0, (width - label_width).max(0.0));
        set_color(cr, palette.ink, 0.8);
        show_text(cr, &label, start, height - 6.0);
    }
}

/// Fills a level from `span` (left and right) between `bottom` and the two tops, and outlines it.
fn level_shape(
    cr: &cairo::Context,
    palette: Palette,
    span: (f64, f64),
    bottom: f64,
    tops: (f64, f64),
) {
    let (left, right) = span;
    let (start_top, end_top) = tops;
    cr.move_to(left, bottom);
    cr.line_to(left, start_top);
    cr.line_to(right, end_top);
    cr.line_to(right, bottom);
    cr.close_path();
    set_color(cr, palette.accent, 0.4);
    let _ = cr.fill_preserve();
    set_color(cr, palette.ink, 0.9);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
}

/// Draws a free-ride band from `span` (left and right) on the baseline at `bottom`: a fixed-height box with diagonal hatching and a dashed outline. It is not a level, so it is not filled like one. The hatch lines are spaced from the band's own left edge, so they stay put as the stretch moves, and only those that reach `visible` (the part of the band on the plot) are drawn.
fn hatch_band(
    cr: &cairo::Context,
    ink: gdk::RGBA,
    span: (f64, f64),
    bottom: f64,
    visible: (f64, f64),
) {
    let (left, right) = span;
    let (visible_left, visible_right) = visible;
    let top = bottom - FREE_BAND_PX;
    let _ = cr.save();
    cr.rectangle(left, top, right - left, FREE_BAND_PX);
    cr.clip();
    set_color(cr, ink, 0.5);
    cr.set_line_width(1.0);
    let mut start = left - FREE_BAND_PX;
    // The lines that end before the visible part are skipped, so a band that starts far off the plot costs no more than one that starts on it.
    let skipped = ((visible_left - FREE_BAND_PX - start) / HATCH_PX)
        .floor()
        .max(0.0);
    start += skipped * HATCH_PX;
    while start < visible_right {
        cr.move_to(start, bottom);
        cr.line_to(start + FREE_BAND_PX, top);
        start += HATCH_PX;
    }
    let _ = cr.stroke();
    let _ = cr.restore();

    set_color(cr, ink, 0.9);
    cr.set_line_width(1.0);
    cr.set_dash(&[4.0, 3.0], 0.0);
    cr.rectangle(left, top, right - left, FREE_BAND_PX);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
}

/// The labels of a level tick: its percent of FTP, and the watts of that percent when the FTP is known.
fn tick_labels(percent: u32, ftp: Option<Ftp>) -> (String, Option<String>) {
    (
        format!("{percent}%"),
        ftp.map(|ftp| format!("{} W", target_watts(ftp, percent))),
    )
}

/// The text of the `segments` property: one entry per segment of `profile` in time order, each `<start>-<end> <level>` with the seconds of its ends, joined with `;`. A level reads as one percent when its ends are equal and as `<start>%-><end>%` when it is a ramp, and a free-ride band reads `free`.
fn segments_text(profile: &Profile) -> String {
    profile
        .segments()
        .iter()
        .map(|segment| {
            let level = match segment.shape {
                Shape::Level {
                    start_percent,
                    end_percent,
                } if start_percent == end_percent => format!("{start_percent}%"),
                Shape::Level {
                    start_percent,
                    end_percent,
                } => format!("{start_percent}%->{end_percent}%"),
                Shape::Free => "free".to_owned(),
            };
            format!("{}-{} {}", segment.start_secs, segment.end_secs, level)
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// Draws each run of the rider's power trace as one line in `color`, clipped to `plot`. Each line takes the points up to `now_secs` seconds into the workout, and `place` gives where a point sits on the plot. A run of one point is drawn as a dot.
fn draw_power_runs(
    cr: &cairo::Context,
    color: gdk::RGBA,
    plot: Plot,
    runs: &[Vec<TracePoint>],
    now_secs: f64,
    place: impl Fn(&TracePoint) -> (f64, f64),
) {
    let _ = cr.save();
    cr.rectangle(plot.left, plot.top, plot.width(), plot.height());
    cr.clip();
    set_color(cr, color, 1.0);
    cr.set_line_width(TRACE_WIDTH_PX);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    for run in runs {
        let points: Vec<(f64, f64)> = run
            .iter()
            .filter(|point| point.position.as_secs_f64() <= now_secs)
            .map(&place)
            .collect();
        let Some(&(x, y)) = points.first() else {
            continue;
        };
        cr.move_to(x, y);
        if points.len() == 1 {
            cr.line_to(x, y);
        }
        for &(x, y) in points.iter().skip(1) {
            cr.line_to(x, y);
        }
        let _ = cr.stroke();
    }
    let _ = cr.restore();
}

/// The text of the `power-runs` property: one entry per run in order, each `<start>-<end> <lowest>..<highest>`, with the whole seconds of its first and last points and the lowest and highest watts among them, and the entries joined with `;`.
fn power_runs_text(runs: &[Vec<TracePoint>]) -> String {
    runs.iter()
        .filter_map(|run| {
            let first = run.first()?;
            let last = run.last()?;
            let lowest = run.iter().map(|point| point.watts).min()?;
            let highest = run.iter().map(|point| point.watts).max()?;
            Some(format!(
                "{}-{} {lowest}..{highest}",
                first.position.as_secs(),
                last.position.as_secs()
            ))
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn set_color(cr: &cairo::Context, color: gdk::RGBA, alpha: f64) {
    cr.set_source_rgba(
        f64::from(color.red()),
        f64::from(color.green()),
        f64::from(color.blue()),
        alpha * f64::from(color.alpha()),
    );
}

fn show_text(cr: &cairo::Context, text: &str, x: f64, baseline: f64) {
    cr.move_to(x, baseline);
    let _ = cr.show_text(text);
}

fn text_width(cr: &cairo::Context, text: &str) -> f64 {
    cr.text_extents(text)
        .map_or(0.0, |extents| extents.x_advance())
}

/// Which of the marks at `ys`, listed from the bottom of the plot upwards, get a label: a mark is labelled when it is at least `min_gap` above the last labelled one, and the first always is.
fn labelled_marks(ys: &[f64], min_gap: f64) -> Vec<bool> {
    let mut last: Option<f64> = None;
    ys.iter()
        .map(|&y| {
            let labelled = last.is_none_or(|previous| previous - y >= min_gap);
            if labelled {
                last = Some(y);
            }
            labelled
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flywheel_core::Block;
    use std::ops::RangeInclusive;
    use std::time::Duration;

    fn steady(percent: u32, secs: u32) -> Block {
        Block::steady(percent, secs).expect("a valid steady block")
    }

    fn ramp(start: u32, end: u32, secs: u32) -> Block {
        Block::ramp(start, end, secs).expect("a valid ramp block")
    }

    fn free_ride(secs: u32) -> Block {
        Block::free_ride(secs).expect("a valid free-ride block")
    }

    fn palette() -> Palette {
        Palette {
            ink: gdk::RGBA::builder()
                .red(0.1)
                .green(0.1)
                .blue(0.1)
                .alpha(1.0)
                .build(),
            accent: gdk::RGBA::builder()
                .red(0.2)
                .green(0.4)
                .blue(0.8)
                .alpha(1.0)
                .build(),
            trace: gdk::RGBA::builder()
                .red(0.9)
                .green(0.4)
                .blue(0.0)
                .alpha(1.0)
                .build(),
        }
    }

    /// The profile of `blocks`, built the way the composer builds one.
    fn profile_of(blocks: &[Block]) -> Profile {
        let mut workout = Workout::new("Chart").expect("the name is valid");
        for block in blocks {
            workout.add_block(block.clone()).expect("the block fits");
        }
        profile(&workout)
    }

    /// The drawing of `blocks` as the composer shows it: the whole workout on its own scale.
    fn whole_workout(blocks: &[Block], ftp: Option<Ftp>) -> Drawing {
        let profile = profile_of(blocks);
        Drawing {
            window: (0, profile.total_secs()),
            axis_percent: axis_max_percent(&profile),
            profile,
            ftp,
            now_secs: None,
            power_runs: Vec::new(),
        }
    }

    /// The drawing of `blocks` with no FTP, showing the stretch from `window` on a scale that tops out at `axis_percent`.
    fn drawing_of(blocks: &[Block], window: (u64, u64), axis_percent: u32) -> Drawing {
        Drawing {
            profile: profile_of(blocks),
            ftp: None,
            window,
            axis_percent,
            now_secs: None,
            power_runs: Vec::new(),
        }
    }

    /// Draws `blocks` at `ftp` into a `width` by `height` image and checks that cairo did not fail.
    fn render(blocks: &[Block], ftp: Option<Ftp>, width: i32, height: i32) {
        let drawing = whole_workout(blocks, ftp);
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)
            .expect("the image is created");
        let cr = cairo::Context::new(&surface).expect("the context is created");
        draw(
            &cr,
            f64::from(width),
            f64::from(height),
            &drawing,
            palette(),
        );
        let status = cr.status();
        assert!(
            status.is_ok(),
            "cairo failed drawing {width} by {height}: {status:?}"
        );
    }

    /// The size of the images the pixel tests paint, in pixels.
    const IMAGE_WIDTH: i32 = 600;
    const IMAGE_HEIGHT: i32 = 160;
    /// The plot of a chart of that size with no FTP, in pixels: it runs from x 44 to 588 and from y 10 to 136.
    const PLOT_LEFT: i32 = 44;
    const PLOT_RIGHT: i32 = 588;
    const PLOT_TOP: i32 = 10;
    const PLOT_BOTTOM: i32 = 136;
    /// The right edge of the plot of that size with an FTP, which leaves room for the watts labels: it runs to x 540.
    const PLOT_RIGHT_WITH_WATTS: i32 = 540;

    /// One pixel of a painted image, with its channels as cairo stores them: premultiplied by alpha.
    #[derive(Clone, Copy)]
    struct Pixel {
        red: u8,
        blue: u8,
        alpha: u8,
    }

    impl Pixel {
        /// Whether anything was drawn on this pixel, by a line, a hatch or a fill.
        fn is_drawn(self) -> bool {
            self.alpha > 0
        }

        /// Whether the accent fill of a level covers this pixel. The lines and hatching are grey ink, so a drawn pixel that is bluer than it is red is accent.
        fn is_accent(self) -> bool {
            self.is_drawn() && self.blue > self.red.saturating_add(16)
        }

        /// Whether the rider's power trace covers this pixel, at least partly. The trace is a warm colour with no blue, while the ink is grey and the accent is bluer than it is red, so a pixel that is much redder than it is blue is trace.
        fn is_trace(self) -> bool {
            self.alpha >= 64 && self.red > self.blue.saturating_add(40)
        }
    }

    /// A chart painted into an image, read back one pixel at a time.
    struct Painted {
        stride: usize,
        data: Vec<u8>,
    }

    impl Painted {
        fn pixel(&self, x: i32, y: i32) -> Pixel {
            let offset = usize::try_from(y).expect("the row is on the image") * self.stride
                + usize::try_from(x).expect("the column is on the image") * 4;
            let word = u32::from_ne_bytes(
                self.data[offset..offset + 4]
                    .try_into()
                    .expect("a pixel is four bytes"),
            );
            Pixel {
                red: (word >> 16) as u8,
                blue: word as u8,
                alpha: (word >> 24) as u8,
            }
        }

        /// The first row from the top whose pixel in column `x` is accent, or None when no row is.
        fn accent_top(&self, x: i32) -> Option<i32> {
            (0..IMAGE_HEIGHT).find(|&y| self.pixel(x, y).is_accent())
        }

        fn any_accent(&self, columns: RangeInclusive<i32>, rows: RangeInclusive<i32>) -> bool {
            rows.clone()
                .any(|y| columns.clone().any(|x| self.pixel(x, y).is_accent()))
        }

        fn any_drawn(&self, columns: RangeInclusive<i32>, rows: RangeInclusive<i32>) -> bool {
            rows.clone()
                .any(|y| columns.clone().any(|x| self.pixel(x, y).is_drawn()))
        }

        /// The first row from the top whose pixel in column `x` is the rider's power trace, or None when no row is.
        fn trace_top(&self, x: i32) -> Option<i32> {
            (0..IMAGE_HEIGHT).find(|&y| self.pixel(x, y).is_trace())
        }

        fn any_trace(&self, columns: RangeInclusive<i32>, rows: RangeInclusive<i32>) -> bool {
            rows.clone()
                .any(|y| columns.clone().any(|x| self.pixel(x, y).is_trace()))
        }
    }

    /// Draws `drawing` into a transparent image of the test size and reads the image back.
    fn paint(drawing: &Drawing) -> Painted {
        let mut surface =
            cairo::ImageSurface::create(cairo::Format::ARgb32, IMAGE_WIDTH, IMAGE_HEIGHT)
                .expect("the image is created");
        {
            let cr = cairo::Context::new(&surface).expect("the context is created");
            cr.set_operator(cairo::Operator::Clear);
            let _ = cr.paint();
            cr.set_operator(cairo::Operator::Over);
            draw(
                &cr,
                f64::from(IMAGE_WIDTH),
                f64::from(IMAGE_HEIGHT),
                drawing,
                palette(),
            );
            let status = cr.status();
            assert!(status.is_ok(), "cairo failed drawing: {status:?}");
        }
        surface.flush();
        let stride = usize::try_from(surface.stride()).expect("the stride is positive");
        let data = surface.data().expect("the image can be read").to_vec();
        Painted { stride, data }
    }

    #[test]
    fn a_steady_block_at_the_whole_workouts_scale_fills_the_plot_from_its_start_to_its_end() {
        let painted = paint(&whole_workout(&[steady(100, 600)], None));
        assert!(painted.pixel(PLOT_LEFT + 2, 131).is_accent());
        assert!(painted.pixel(PLOT_RIGHT - 2, PLOT_TOP + 2).is_accent());
        assert!(!painted.pixel(PLOT_LEFT - 4, 60).is_drawn());
        assert!(!painted.pixel(PLOT_RIGHT + 2, 60).is_drawn());
        assert!(!painted.pixel(PLOT_LEFT + 100, PLOT_TOP - 3).is_drawn());
    }

    #[test]
    fn the_outline_of_a_level_on_the_edge_of_the_plot_is_drawn_whole_when_the_window_does_not_cut_it()
     {
        let painted = paint(&whole_workout(&[steady(100, 600)], None));
        assert!(
            painted.pixel(PLOT_LEFT - 1, 60).is_drawn(),
            "the outer half of the left outline is cut off"
        );
        assert!(
            painted.pixel(PLOT_LEFT + 100, PLOT_TOP - 1).is_drawn(),
            "the outer half of the top outline is cut off"
        );
    }

    #[test]
    fn a_stretch_of_only_a_free_ride_band_draws_its_hatching_and_no_level() {
        let blocks = [steady(100, 300), free_ride(300), ramp(50, 100, 300)];
        let painted = paint(&drawing_of(&blocks, (300, 600), 100));
        assert!(
            painted.any_drawn(PLOT_LEFT..=PLOT_RIGHT, PLOT_BOTTOM - 14..=PLOT_BOTTOM - 2),
            "the free-ride band is not hatched"
        );
        assert!(
            !painted.any_accent(PLOT_LEFT..=PLOT_RIGHT, PLOT_TOP..=PLOT_BOTTOM),
            "a level is filled outside its stretch"
        );
    }

    #[test]
    fn a_free_ride_band_that_starts_before_the_stretch_is_hatched_only_from_the_left_edge_of_the_plot()
     {
        let blocks = [free_ride(300), steady(100, 300)];
        let painted = paint(&drawing_of(&blocks, (200, 400), 100));
        assert!(
            painted.any_drawn(PLOT_LEFT..=300, PLOT_BOTTOM - 14..=PLOT_BOTTOM - 2),
            "the visible part of the free-ride band is not hatched"
        );
        assert!(
            !painted.any_accent(PLOT_LEFT..=310, PLOT_TOP..=PLOT_BOTTOM),
            "the steady block is filled before its start"
        );
        assert!(painted.pixel(PLOT_RIGHT - 2, 60).is_accent());
    }

    #[test]
    fn a_stretch_that_ends_inside_a_steady_block_fills_it_to_the_right_edge_of_the_plot() {
        let painted = paint(&drawing_of(&[steady(100, 300)], (0, 150), 100));
        assert!(painted.pixel(PLOT_LEFT + 2, 60).is_accent());
        assert!(painted.pixel(PLOT_RIGHT - 2, 60).is_accent());
        assert!(!painted.pixel(PLOT_RIGHT + 2, 60).is_drawn());
    }

    #[test]
    fn a_stretch_that_starts_inside_a_ramp_draws_the_ramp_at_its_interpolated_height_on_the_left_edge()
     {
        let blocks = [steady(100, 300), free_ride(300), ramp(50, 100, 300)];
        let painted = paint(&drawing_of(&blocks, (750, 900), 100));
        let left_row = painted
            .accent_top(PLOT_LEFT + 1)
            .expect("the ramp is filled at its left edge");
        let expected_row = f64::from(PLOT_BOTTOM) - 0.75 * f64::from(PLOT_BOTTOM - PLOT_TOP);
        assert!(
            (f64::from(left_row) - expected_row).abs() <= 1.5,
            "the ramp starts at row {left_row}, not at its interpolated row {expected_row}"
        );
        let right_row = painted
            .accent_top(PLOT_RIGHT - 2)
            .expect("the ramp is filled at its right edge");
        assert!(
            (f64::from(right_row) - f64::from(PLOT_TOP)).abs() <= 2.0,
            "the ramp ends at row {right_row}, not at the top of the plot"
        );
    }

    #[test]
    fn a_level_keeps_its_height_whichever_stretch_is_drawn_on_the_scale_of_the_whole_workout() {
        let blocks = [steady(100, 300), steady(200, 300)];
        let whole_scale = axis_max_percent(&profile_of(&blocks));
        let first = paint(&drawing_of(&blocks, (0, 300), whole_scale));
        let second = paint(&drawing_of(&blocks, (100, 200), whole_scale));
        let first_row = first
            .accent_top(PLOT_LEFT + 1)
            .expect("the level is filled");
        let second_row = second
            .accent_top(PLOT_LEFT + 1)
            .expect("the level is filled");
        assert_eq!(first_row, second_row);
        let half_way = f64::from(PLOT_BOTTOM) - 0.5 * f64::from(PLOT_BOTTOM - PLOT_TOP);
        assert!(
            (f64::from(second_row) - half_way).abs() <= 1.5,
            "a 100% level is at row {second_row}, not half way up the plot at {half_way}"
        );
    }

    #[test]
    fn the_time_labels_of_a_stretch_are_the_marks_of_that_stretch() {
        assert_eq!(
            time_ticks_between(600, 1_200),
            [600, 720, 840, 960, 1_080, 1_200]
        );
    }

    #[test]
    fn a_mark_closer_than_the_gap_to_the_last_labelled_one_is_not_labelled() {
        // Marks from the bottom upwards: 10.5 px apart, then 21 px apart, then 10.5 px apart.
        assert_eq!(
            labelled_marks(&[100.0, 89.5, 79.0, 68.5], 13.0),
            [true, false, true, false]
        );
    }

    /// A row above the level of a steady 50% block on a 100% scale and clear of every gridline, so only the Now marker can be drawn on it.
    const CLEAR_ROW: i32 = PLOT_TOP + 5;

    /// The drawing of a steady 50% block on a 100% scale, shown through `window` with the Now marker at `now_secs`.
    fn drawing_with_now(window: (u64, u64), now_secs: Option<f64>) -> Drawing {
        Drawing {
            now_secs,
            ..drawing_of(&[steady(50, 1_200)], window, 100)
        }
    }

    #[test]
    fn the_now_marker_is_drawn_from_the_top_to_the_bottom_of_the_plot_at_its_place_in_the_window() {
        // Over the whole of 600 seconds the plot is 544 pixels wide from x 44, so 300 seconds is x 316.
        let painted = paint(&drawing_with_now((0, 600), Some(300.0)));
        assert!(painted.pixel(315, CLEAR_ROW).is_drawn());
        assert!(painted.pixel(316, CLEAR_ROW).is_drawn());
        assert!(painted.pixel(316, PLOT_TOP + 1).is_drawn());
        assert!(!painted.pixel(PLOT_LEFT + 100, CLEAR_ROW).is_drawn());
    }

    #[test]
    fn the_now_marker_moves_with_the_window_it_is_drawn_in() {
        // Through 150 to 750 seconds, 300 seconds is 136 pixels into the plot, so x 180.
        let painted = paint(&drawing_with_now((150, 750), Some(300.0)));
        assert!(painted.pixel(179, CLEAR_ROW).is_drawn());
        assert!(painted.pixel(180, CLEAR_ROW).is_drawn());
        assert!(!painted.pixel(316, CLEAR_ROW).is_drawn());
    }

    #[test]
    fn the_now_marker_is_drawn_at_the_left_and_right_edges_of_the_window() {
        let at_start = paint(&drawing_with_now((0, 600), Some(0.0)));
        assert!(at_start.pixel(PLOT_LEFT, CLEAR_ROW).is_drawn());
        let at_end = paint(&drawing_with_now((0, 600), Some(600.0)));
        assert!(at_end.pixel(PLOT_RIGHT, CLEAR_ROW).is_drawn());
    }

    #[test]
    fn the_now_marker_is_not_drawn_when_it_lies_outside_the_window() {
        let before = paint(&drawing_with_now((300, 900), Some(100.0)));
        assert!(!before.any_drawn(PLOT_LEFT..=PLOT_RIGHT, CLEAR_ROW..=CLEAR_ROW));
        let after = paint(&drawing_with_now((300, 900), Some(1_000.0)));
        assert!(!after.any_drawn(PLOT_LEFT..=PLOT_RIGHT, CLEAR_ROW..=CLEAR_ROW));
    }

    #[test]
    fn the_now_marker_is_not_drawn_when_there_is_no_now() {
        let painted = paint(&drawing_with_now((0, 600), None));
        assert!(!painted.any_drawn(PLOT_LEFT..=PLOT_RIGHT, CLEAR_ROW..=CLEAR_ROW));
    }

    #[test]
    fn the_extremes_draw_without_a_cairo_failure_at_any_size() {
        let ftp = Ftp::new(200).expect("the FTP is valid");
        let sizes = [(0, 0), (1, 1), (10, 10), (640, 160)];
        let peak = [
            Block::steady(300, 21_599).expect("the block is valid"),
            Block::free_ride(1).expect("the block is valid"),
        ];
        let repetitions = [Block::intervals(99, 300, 1, 50, 0).expect("the block is valid")];
        let quick = [Block::steady(100, 1).expect("the block is valid")];
        let cases: [(&[Block], Option<Ftp>); 4] = [
            (&peak, Some(ftp)),
            (&repetitions, None),
            (&quick, Some(ftp)),
            (&[], Some(ftp)),
        ];
        for (blocks, ftp) in cases {
            for (width, height) in sizes {
                render(blocks, ftp, width, height);
            }
        }
    }

    #[test]
    fn segments_text_lists_each_segment_with_its_seconds_and_level_in_order() {
        let text = segments_text(&profile_of(&[steady(100, 1200), steady(110, 1200)]));
        assert_eq!(text, "0-1200 100%;1200-2400 110%");
    }

    #[test]
    fn segments_text_reads_a_ramp_from_its_start_to_its_end_and_a_free_ride_as_free() {
        let text = segments_text(&profile_of(&[ramp(50, 100, 600), free_ride(60)]));
        assert_eq!(text, "0-600 50%->100%;600-660 free");
    }

    #[test]
    fn segments_text_of_an_empty_workout_is_empty() {
        assert_eq!(segments_text(&profile_of(&[])), "");
    }

    #[test]
    fn a_tick_is_labelled_with_its_percent_and_with_the_watts_of_that_percent_when_the_ftp_is_known()
     {
        let ftp = Ftp::new(200).expect("a valid FTP");
        assert_eq!(
            tick_labels(100, Some(ftp)),
            ("100%".to_owned(), Some("200 W".to_owned()))
        );
        assert_eq!(tick_labels(50, None), ("50%".to_owned(), None));
    }

    #[test]
    fn a_110_percent_level_at_an_ftp_of_200_is_drawn_at_110_percent_of_the_axis_height() {
        let drawing = whole_workout(
            &[steady(110, 600)],
            Some(Ftp::new(200).expect("a valid FTP")),
        );
        assert_eq!(drawing.axis_percent, 125);
        let painted = paint(&drawing);
        let top = painted
            .accent_top(PLOT_LEFT + 2)
            .expect("the level is filled");
        let expected = f64::from(PLOT_BOTTOM) - 110.0 / 125.0 * f64::from(PLOT_BOTTOM - PLOT_TOP);
        assert!(
            (f64::from(top) - expected).abs() <= 1.5,
            "a 110% level is at row {top}, not at {expected:.1} on a 125% axis"
        );
    }

    /// One point of the rider's power trace per second from `from` to `to` seconds, each at `watts`.
    fn trace_run(from: u64, to: u64, watts: u32) -> Vec<TracePoint> {
        (from..=to)
            .map(|secs| TracePoint {
                position: Duration::from_secs(secs),
                watts,
            })
            .collect()
    }

    /// A point of the rider's power trace at `millis` milliseconds into the workout.
    fn point_at(millis: u64, watts: u32) -> TracePoint {
        TracePoint {
            position: Duration::from_millis(millis),
            watts,
        }
    }

    /// The drawing of `blocks` at `ftp` on the whole workout's scale, with the power trace `runs` and the Now marker at `now_secs`.
    fn drawing_with_trace(
        blocks: &[Block],
        ftp: Option<Ftp>,
        runs: Vec<Vec<TracePoint>>,
        now_secs: Option<f64>,
    ) -> Drawing {
        Drawing {
            power_runs: runs,
            now_secs,
            ..whole_workout(blocks, ftp)
        }
    }

    /// The column of the plot at `secs` when a workout of `total` seconds is shown whole with an FTP, which is 496 pixels wide from x 44.
    fn column_at(secs: u64, total: u64) -> i32 {
        PLOT_LEFT + i32::try_from(secs * 496 / total).expect("the column is on the image")
    }

    /// The row at `percent` of FTP on a scale that tops out at `axis_max` percent, in the plot of the test size with an FTP.
    fn row_of(percent: f64, axis_max: f64) -> f64 {
        f64::from(PLOT_BOTTOM) - percent / axis_max * f64::from(PLOT_BOTTOM - PLOT_TOP)
    }

    #[test]
    fn a_trace_at_the_ftp_is_drawn_at_the_row_of_100_percent_on_the_scale_of_a_110_percent_level() {
        let ftp = Ftp::new(200).expect("a valid FTP");
        let drawing = drawing_with_trace(
            &[steady(110, 600)],
            Some(ftp),
            vec![trace_run(0, 600, 200)],
            Some(600.0),
        );
        assert_eq!(drawing.axis_percent, 125);
        let painted = paint(&drawing);
        let top = painted
            .trace_top(column_at(300, 600))
            .expect("the trace is drawn over the level");
        let expected = row_of(100.0, 125.0);
        assert!(
            (f64::from(top) - expected).abs() <= 1.5,
            "a 100% trace is at row {top}, not at {expected:.1} on a 125% axis"
        );
    }

    #[test]
    fn a_trace_is_drawn_over_a_free_ride_band() {
        let blocks = [steady(100, 300), free_ride(300), ramp(50, 100, 300)];
        let drawing = drawing_with_trace(
            &blocks,
            Some(Ftp::new(200).expect("a valid FTP")),
            vec![trace_run(300, 600, 20)],
            Some(900.0),
        );
        let painted = paint(&drawing);
        assert!(
            painted.any_trace(
                column_at(320, 900)..=column_at(580, 900),
                PLOT_BOTTOM - 16..=PLOT_BOTTOM - 1
            ),
            "the trace is not drawn over the free-ride band"
        );
    }

    #[test]
    fn a_trace_is_drawn_over_a_ramp_at_the_height_of_its_watts() {
        let blocks = [steady(100, 300), free_ride(300), ramp(50, 100, 300)];
        let drawing = drawing_with_trace(
            &blocks,
            Some(Ftp::new(200).expect("a valid FTP")),
            vec![trace_run(600, 900, 100)],
            Some(900.0),
        );
        let painted = paint(&drawing);
        let top = painted
            .trace_top(column_at(700, 900))
            .expect("the trace is drawn over the ramp");
        let expected = row_of(50.0, f64::from(drawing.axis_percent));
        assert!(
            (f64::from(top) - expected).abs() <= 1.5,
            "a 50% trace over the ramp is at row {top}, not at {expected:.1}"
        );
    }

    #[test]
    fn two_runs_with_a_gap_leave_the_gap_without_trace_and_do_not_join_across_it() {
        let ftp = Ftp::new(200).expect("a valid FTP");
        let drawing = drawing_with_trace(
            &[steady(110, 600)],
            Some(ftp),
            vec![trace_run(0, 100, 200), trace_run(200, 300, 100)],
            Some(600.0),
        );
        let painted = paint(&drawing);
        assert!(painted.any_trace(
            column_at(20, 600)..=column_at(80, 600),
            0..=IMAGE_HEIGHT - 1
        ));
        assert!(painted.any_trace(
            column_at(220, 600)..=column_at(280, 600),
            0..=IMAGE_HEIGHT - 1
        ));
        assert!(
            !painted.any_trace(
                column_at(110, 600)..=column_at(190, 600),
                0..=IMAGE_HEIGHT - 1
            ),
            "the trace is drawn across the gap between two runs"
        );
    }

    #[test]
    fn power_above_the_scale_is_clipped_to_the_top_row_of_the_plot_and_drawn_nowhere_outside_it() {
        let ftp = Ftp::new(200).expect("a valid FTP");
        let drawing = drawing_with_trace(
            &[steady(100, 600)],
            Some(ftp),
            vec![trace_run(0, 600, 300)],
            Some(600.0),
        );
        let painted = paint(&drawing);
        assert_eq!(
            painted.trace_top(column_at(300, 600)),
            Some(PLOT_TOP),
            "the trace above the scale is not on the top row of the plot"
        );
        assert!(
            !painted.any_trace(0..=IMAGE_WIDTH - 1, 0..=PLOT_TOP - 1),
            "the trace is drawn above the plot"
        );
        assert!(
            !painted.any_trace(0..=IMAGE_WIDTH - 1, PLOT_BOTTOM + 1..=IMAGE_HEIGHT - 1),
            "the trace is drawn below the plot"
        );
        assert!(
            !painted.any_trace(0..=PLOT_LEFT - 1, 0..=IMAGE_HEIGHT - 1),
            "the trace is drawn left of the plot"
        );
        assert!(
            !painted.any_trace(
                PLOT_RIGHT_WITH_WATTS + 1..=IMAGE_WIDTH - 1,
                0..=IMAGE_HEIGHT - 1
            ),
            "the trace is drawn right of the plot"
        );
    }

    #[test]
    fn nothing_of_the_trace_is_drawn_past_the_now_marker() {
        let ftp = Ftp::new(200).expect("a valid FTP");
        let drawing = drawing_with_trace(
            &[steady(100, 600)],
            Some(ftp),
            vec![trace_run(0, 600, 200)],
            Some(300.0),
        );
        let painted = paint(&drawing);
        assert!(painted.trace_top(column_at(100, 600)).is_some());
        assert!(
            !painted.any_trace(
                column_at(320, 600)..=PLOT_RIGHT_WITH_WATTS,
                PLOT_TOP..=PLOT_BOTTOM
            ),
            "the trace is drawn past the Now marker"
        );
    }

    #[test]
    fn the_trace_stays_drawn_when_the_now_marker_is_scrolled_out_of_the_window() {
        let ftp = Ftp::new(200).expect("a valid FTP");
        let drawing = Drawing {
            window: (0, 300),
            ..drawing_with_trace(
                &[steady(100, 600)],
                Some(ftp),
                vec![trace_run(0, 600, 200)],
                Some(450.0),
            )
        };
        let painted = paint(&drawing);
        assert!(
            painted.trace_top(column_at(150, 300)).is_some(),
            "the trace before the Now marker is not drawn when the marker is off the window"
        );
    }

    #[test]
    fn nothing_of_the_trace_is_drawn_when_the_ftp_is_none() {
        let ftp = Ftp::new(200).expect("a valid FTP");
        let runs = vec![trace_run(0, 600, 200)];
        let with_ftp =
            drawing_with_trace(&[steady(100, 600)], Some(ftp), runs.clone(), Some(600.0));
        assert!(
            paint(&with_ftp).any_trace(0..=IMAGE_WIDTH - 1, 0..=IMAGE_HEIGHT - 1),
            "the same trace is not drawn when the FTP is known"
        );

        let without_ftp = drawing_with_trace(&[steady(100, 600)], None, runs, Some(600.0));
        assert!(!paint(&without_ftp).any_trace(0..=IMAGE_WIDTH - 1, 0..=IMAGE_HEIGHT - 1));
    }

    #[test]
    fn nothing_of_the_trace_is_drawn_without_a_now_marker() {
        let ftp = Ftp::new(200).expect("a valid FTP");
        let runs = vec![trace_run(0, 600, 200)];
        let with_now =
            drawing_with_trace(&[steady(100, 600)], Some(ftp), runs.clone(), Some(600.0));
        assert!(
            paint(&with_now).any_trace(0..=IMAGE_WIDTH - 1, 0..=IMAGE_HEIGHT - 1),
            "the same trace is not drawn when there is a Now marker"
        );

        let without_now = drawing_with_trace(&[steady(100, 600)], Some(ftp), runs, None);
        assert!(!paint(&without_now).any_trace(0..=IMAGE_WIDTH - 1, 0..=IMAGE_HEIGHT - 1));
    }

    #[test]
    fn a_run_of_one_point_is_drawn_as_a_dot_at_its_place() {
        let ftp = Ftp::new(200).expect("a valid FTP");
        let drawing = drawing_with_trace(
            &[steady(100, 600)],
            Some(ftp),
            vec![vec![point_at(300_000, 200)]],
            Some(600.0),
        );
        let painted = paint(&drawing);
        let column = column_at(300, 600);
        let row = row_of(100.0, f64::from(drawing.axis_percent)).round() as i32;
        assert!(
            painted.any_trace(column - 2..=column + 2, row - 2..=row + 2),
            "a one-point run is not drawn as a dot"
        );
    }

    #[test]
    fn power_runs_text_lists_each_run_with_its_whole_seconds_and_its_lowest_and_highest_watts() {
        let runs = [
            vec![
                point_at(0, 190),
                point_at(30_000, 210),
                point_at(59_900, 200),
            ],
            vec![point_at(120_000, 180), point_at(150_000, 200)],
        ];
        assert_eq!(power_runs_text(&runs), "0-59 190..210;120-150 180..200");
    }

    #[test]
    fn power_runs_text_of_no_runs_is_empty() {
        assert_eq!(power_runs_text(&[]), "");
    }

    #[test]
    fn the_plot_sits_inside_the_margins_when_the_ftp_is_known() {
        let plot = plot_rect(600.0, 160.0, true);
        assert_eq!((plot.left, plot.right), (44.0, 540.0));
        assert_eq!((plot.top, plot.bottom), (10.0, 136.0));
        assert_eq!(plot.height(), 126.0);
    }

    #[test]
    fn the_plot_takes_a_narrower_right_margin_when_the_ftp_is_not_known() {
        let plot = plot_rect(600.0, 160.0, false);
        assert_eq!(plot.right, 588.0);
    }

    #[test]
    fn the_plot_width_is_the_space_between_its_margins() {
        assert_eq!(plot_rect(600.0, 160.0, true).width(), 496.0);
        assert_eq!(plot_rect(600.0, 160.0, false).width(), 544.0);
    }

    #[test]
    fn a_chart_narrower_than_its_margins_has_a_plot_with_no_width() {
        assert!(plot_rect(50.0, 160.0, true).width() <= 0.0);
    }

    #[test]
    fn a_chart_shorter_than_its_margins_has_a_plot_with_no_height() {
        assert!(plot_rect(600.0, 30.0, true).height() <= 0.0);
    }
}
