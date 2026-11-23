//! The workout profile in the composer: power against time, drawn with cairo on a `gtk::DrawingArea`. Screen readers get the sentence that `flywheel_core::summary` writes for the workout, and the same sentence is the read-only `summary` property that the tests read. The chart takes no focus and no clicks.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{cairo, gdk, glib};

use flywheel_core::{
    Ftp, Profile, Shape, Workout, axis_max_percent, format_axis_time, level_ticks, profile,
    summary, target_watts, time_ticks,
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
const FONT_PX: f64 = 11.0;
/// The least gap in pixels between two level labels, so that their text does not overlap.
const LABEL_GAP_PX: f64 = FONT_PX + 2.0;
const EMPTY_TEXT: &str = "Add a block to see the profile";

/// The colours the chart draws with, read from the theme: the text colour for lines and text, and the accent colour for the fills.
#[derive(Clone, Copy)]
struct Palette {
    ink: gdk::RGBA,
    accent: gdk::RGBA,
}

/// What the chart shows: the profile of the workout and the FTP that gives its watts.
#[derive(Default)]
struct Drawing {
    profile: Profile,
    ftp: Option<Ftp>,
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

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Chart {
        /// Shared with the draw function, which is set when the widget is built.
        pub(super) drawing: Rc<RefCell<Drawing>>,
        pub(super) summary: RefCell<String>,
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
            static PROPERTIES: std::sync::LazyLock<[glib::ParamSpec; 1]> =
                std::sync::LazyLock::new(|| {
                    [glib::ParamSpecString::builder("summary")
                        .read_only()
                        .build()]
                });
            PROPERTIES.as_slice()
        }

        fn property(&self, _id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            match pspec.name() {
                "summary" => self.summary.borrow().to_value(),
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

    /// Shows `workout` at `ftp`: the chart is redrawn, and the sentence that screen readers read and the `summary` property are updated.
    pub fn show(&self, workout: &Workout, ftp: Option<Ftp>) {
        let text = summary(workout, ftp);
        {
            let imp = self.imp();
            let mut drawing = imp.drawing.borrow_mut();
            drawing.profile = profile(workout);
            drawing.ftp = ftp;
        }
        self.update_property(&[gtk::accessible::Property::Description(&text)]);
        self.imp().summary.replace(text);
        self.notify("summary");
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

    let right_margin = if drawing.ftp.is_some() {
        MARGIN_RIGHT_WITH_WATTS
    } else {
        MARGIN_RIGHT
    };
    let plot = Plot {
        left: MARGIN_LEFT,
        right: width - right_margin,
        top: MARGIN_TOP,
        bottom: height - MARGIN_BOTTOM,
    };
    if plot.width() <= 0.0 || plot.height() <= 0.0 {
        return;
    }

    let total = profile.total_secs().max(1) as f64;
    let axis_percent = axis_max_percent(profile);
    let axis_max = f64::from(axis_percent);
    let x = |secs: u64| plot.left + secs as f64 / total * plot.width();
    let y = |percent: u32| plot.bottom - f64::from(percent) / axis_max * plot.height();

    let ticks = level_ticks(axis_percent);
    let tick_ys: Vec<f64> = ticks.iter().map(|&percent| y(percent)).collect();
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
        let label = format!("{percent}%");
        let label_x = plot.left - 6.0 - text_width(cr, &label);
        show_text(cr, &label, label_x, tick_y + FONT_PX / 3.0);
        if let Some(ftp) = drawing.ftp {
            let watts = format!("{} W", target_watts(ftp, percent));
            show_text(cr, &watts, plot.right + 6.0, tick_y + FONT_PX / 3.0);
        }
    }

    for segment in profile.segments() {
        let left = x(segment.start_secs);
        let right = x(segment.end_secs);
        match segment.shape {
            Shape::Level {
                start_percent,
                end_percent,
            } => level_shape(
                cr,
                palette,
                (left, right),
                plot.bottom,
                (y(start_percent), y(end_percent)),
            ),
            Shape::Free => hatch_band(cr, palette.ink, (left, right), plot.bottom),
        }
    }

    for secs in time_ticks(profile.total_secs()) {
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

/// Draws a free-ride band from `span` (left and right) on the baseline at `bottom`: a fixed-height box with diagonal hatching and a dashed outline. It is not a level, so it is not filled like one.
fn hatch_band(cr: &cairo::Context, ink: gdk::RGBA, span: (f64, f64), bottom: f64) {
    let (left, right) = span;
    let top = bottom - FREE_BAND_PX;
    let _ = cr.save();
    cr.rectangle(left, top, right - left, FREE_BAND_PX);
    cr.clip();
    set_color(cr, ink, 0.5);
    cr.set_line_width(1.0);
    let mut start = left - FREE_BAND_PX;
    while start < right {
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
        }
    }

    /// Draws `blocks` at `ftp` into a `width` by `height` image and checks that cairo did not fail.
    fn render(blocks: &[Block], ftp: Option<Ftp>, width: i32, height: i32) {
        let mut workout = Workout::new("Chart").expect("the name is valid");
        for &block in blocks {
            workout.add_block(block).expect("the block fits");
        }
        let drawing = Drawing {
            profile: profile(&workout),
            ftp,
        };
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

    #[test]
    fn a_mark_closer_than_the_gap_to_the_last_labelled_one_is_not_labelled() {
        // Marks from the bottom upwards: 10.5 px apart, then 21 px apart, then 10.5 px apart.
        assert_eq!(
            labelled_marks(&[100.0, 89.5, 79.0, 68.5], 13.0),
            [true, false, true, false]
        );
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
}
