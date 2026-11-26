//! A recorded ride played back through a trainer, so the interface can be previewed without one. The replay backend offers a single trainer, and once the app has connected to it, the trainer sends the readings of a recording at the times they were recorded, whatever the ride asks of it. It accepts target powers, grades and run commands as the fake trainer does and ignores them.
//!
//! The recording plays only while the trainer is running, from a start or a resume until a pause or a stop. A pause holds the recording where it was, and a stop rewinds it. When the recording ends it starts again. While the trainer is not running it sends a reading of no power and no cadence once a second, like a real trainer under a rider who has stopped pedalling.

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use async_trait::async_trait;

use crate::backend::{Scan, TrainerBackend, TrainerId};
use crate::fake::{Command, FakeBackend, FakeTrainer};
use crate::{ConnectionState, Features, Reading, Trainer, TrainerError};

/// The ID of the one trainer that the replay backend offers.
pub const TRAINER_ID: &str = "replay-trainer";
/// The name of that trainer, as the rider reads it in the trainer dialog.
const TRAINER_NAME: &str = "Replay trainer";
/// The first line of a recording, after any blank or comment lines.
pub const HEADER: &str = "seconds,power_w,cadence_rpm,speed_kmh,heart_rate_bpm";
/// How long a recording lasts beyond its last reading before it starts again, so that the last reading holds for a second like the others.
const TAIL: Duration = Duration::from_secs(1);
/// How often a trainer that is not running sends its reading of no power, in real time.
const IDLE_PERIOD: Duration = Duration::from_secs(1);
/// The longest the replay waits before it looks at the trainer's commands again, in real time. It bounds how late a pause or a stop is noticed.
const LONGEST_WAIT: Duration = Duration::from_millis(20);
/// The shortest wait, so that a reading that is due now does not spin the task.
const SHORTEST_WAIT: Duration = Duration::from_millis(1);
/// What a trainer that is not running sends.
const IDLE: Reading = Reading {
    speed_kmh: Some(0.0),
    cadence_rpm: Some(0.0),
    power_watts: Some(0),
    heart_rate_bpm: None,
};

/// Why a recording could not be read. A row error names its line, counted from 1 over the whole text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RecordingError {
    #[error(
        "the recording must begin with the header line seconds,power_w,cadence_rpm,speed_kmh,heart_rate_bpm"
    )]
    MissingHeader,
    #[error("line {line}: {reason}")]
    Row { line: usize, reason: String },
    #[error("the recording holds no readings")]
    Empty,
}

/// The readings of one ride, each with the time since the start of the ride that it was taken at. The times never go back.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    rows: Vec<(Duration, Reading)>,
}

impl Recording {
    /// Reads a recording from CSV text. The first line that is neither blank nor a `#` comment is the header, which must be `seconds,power_w,cadence_rpm,speed_kmh,heart_rate_bpm`. Each row after it is one reading: its time in seconds, then power in watts, cadence in rpm, speed in km/h and heart rate in bpm. An empty cell means the trainer sent no value for that field. Rows must not go back in time, and a second with no row is a gap.
    pub fn parse(text: &str) -> Result<Self, RecordingError> {
        let mut lines = text
            .lines()
            .enumerate()
            .map(|(index, line)| (index + 1, line.trim()))
            .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'));
        if !matches!(lines.next(), Some((_, header)) if header == HEADER) {
            return Err(RecordingError::MissingHeader);
        }
        let mut rows: Vec<(Duration, Reading)> = Vec::new();
        for (line, text) in lines {
            let row = |reason: String| RecordingError::Row { line, reason };
            let (at, reading) = parse_row(text).map_err(row)?;
            if rows.last().is_some_and(|(last, _)| at < *last) {
                return Err(RecordingError::Row {
                    line,
                    reason: "the time goes back".to_owned(),
                });
            }
            rows.push((at, reading));
        }
        if rows.is_empty() {
            return Err(RecordingError::Empty);
        }
        Ok(Self { rows })
    }

    /// The readings with their times, in order.
    pub fn rows(&self) -> &[(Duration, Reading)] {
        &self.rows
    }

    /// How long one play of the recording lasts: until a second after its last reading.
    pub fn period(&self) -> Duration {
        let (last, _) = self.rows.last().expect("a recording holds a reading");
        *last + TAIL
    }

    /// The readings taken from `from` up to, but not including, `to`.
    fn between(&self, from: Duration, to: Duration) -> impl Iterator<Item = Reading> + '_ {
        let start = self.rows.partition_point(|(at, _)| *at < from);
        let end = self.rows.partition_point(|(at, _)| *at < to);
        self.rows[start..end].iter().map(|(_, reading)| *reading)
    }
}

fn parse_row(text: &str) -> Result<(Duration, Reading), String> {
    let cells: Vec<&str> = text.split(',').collect();
    let [seconds, power, cadence, speed, heart_rate] = cells[..] else {
        return Err(format!("expected 5 cells but found {}", cells.len()));
    };
    let at = number(seconds, "seconds")?.ok_or("seconds is empty")?;
    if at < 0.0 {
        return Err("seconds is negative".to_owned());
    }
    let reading = Reading {
        power_watts: number(power, "power_w")?
            .map(|watts| whole(watts, i16::MIN.into(), i16::MAX.into(), "power_w"))
            .transpose()?
            .map(|watts| watts as i16),
        cadence_rpm: non_negative(cadence, "cadence_rpm")?,
        speed_kmh: non_negative(speed, "speed_kmh")?,
        heart_rate_bpm: number(heart_rate, "heart_rate_bpm")?
            .map(|bpm| whole(bpm, 0.0, u8::MAX.into(), "heart_rate_bpm"))
            .transpose()?
            .map(|bpm| bpm as u8),
    };
    Ok((Duration::from_secs_f64(at), reading))
}

/// The number in a cell, or None for an empty cell.
fn number(cell: &str, name: &str) -> Result<Option<f64>, String> {
    let cell = cell.trim();
    if cell.is_empty() {
        return Ok(None);
    }
    match cell.parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(Some(value)),
        _ => Err(format!("{name} is not a number")),
    }
}

fn non_negative(cell: &str, name: &str) -> Result<Option<f32>, String> {
    match number(cell, name)? {
        Some(value) if value < 0.0 => Err(format!("{name} is negative")),
        value => Ok(value.map(|value| value as f32)),
    }
}

/// `value` rounded to whole units, if that lies within `min` to `max`.
fn whole(value: f64, min: f64, max: f64, name: &str) -> Result<f64, String> {
    let rounded = value.round();
    if (min..=max).contains(&rounded) {
        Ok(rounded)
    } else {
        Err(format!("{name} is outside {min} to {max}"))
    }
}

/// Where a recording has got to as it plays, and whether it is playing. It holds no clock: whoever drives it says how much time has passed, which keeps it testable without waiting.
#[derive(Debug, Clone)]
pub struct Playback {
    recording: Arc<Recording>,
    position: Duration,
    running: bool,
}

impl Playback {
    /// A recording that is stopped and at its start.
    pub fn new(recording: Arc<Recording>) -> Self {
        Self {
            recording,
            position: Duration::ZERO,
            running: false,
        }
    }

    /// Whether the recording is playing.
    pub fn running(&self) -> bool {
        self.running
    }

    /// How far into the recording it has got.
    pub fn position(&self) -> Duration {
        self.position
    }

    /// Follows a run command of the trainer. A start, which is also what a resume sends, plays the recording from where it is. A pause holds it there. A stop holds it and rewinds it to its start.
    pub fn observe(&mut self, command: Command) {
        match command {
            Command::Start => self.running = true,
            Command::Pause => self.running = false,
            Command::Stop => {
                self.running = false;
                self.position = Duration::ZERO;
            }
        }
    }

    /// Plays on by `by` of recording time and returns the readings that fell due, oldest first. A reading is due once, in the stretch that starts at its time. When the recording ends it starts again. Nothing is due while the recording is not playing.
    pub fn advance(&mut self, by: Duration) -> Vec<Reading> {
        let mut due = Vec::new();
        if !self.running {
            return due;
        }
        let period = self.recording.period();
        let mut from = self.position;
        let mut left = by;
        while !left.is_zero() {
            let to = (from + left).min(period);
            due.extend(self.recording.between(from, to));
            left -= to - from;
            from = if to == period { Duration::ZERO } else { to };
        }
        self.position = from;
        due
    }

    /// How much recording time passes before the next reading is due. It is zero when one is due now.
    pub fn until_next(&self) -> Duration {
        let rows = self.recording.rows();
        let next = rows.partition_point(|(at, _)| *at < self.position);
        match rows.get(next) {
            Some((at, _)) => *at - self.position,
            None => self.recording.period() - self.position + rows[0].0,
        }
    }
}

/// A backend with one trainer, which replays a recording once the app has connected to it. Every call to [`TrainerBackend::connect`] must run inside a Tokio runtime, because it starts the task that sends the readings.
pub struct ReplayBackend {
    inner: FakeBackend,
    recording: Arc<Recording>,
    speed: f64,
}

impl ReplayBackend {
    /// A backend that plays `recording` at `speed` times real time, which must be greater than zero and finite.
    pub fn new(recording: Recording, speed: f64) -> Self {
        assert!(
            speed.is_finite() && speed > 0.0,
            "the replay speed is a positive number"
        );
        let inner = FakeBackend::new();
        inner.add_trainer(
            TRAINER_ID,
            TRAINER_NAME,
            Features {
                average_speed: true,
                cadence: true,
                heart_rate: true,
                power_measurement: true,
                power_target_setting: true,
                simulation_parameters: true,
                ..Features::default()
            },
        );
        Self {
            inner,
            recording: Arc::new(recording),
            speed,
        }
    }
}

#[async_trait]
impl TrainerBackend for ReplayBackend {
    async fn scan(&self) -> Result<Scan, TrainerError> {
        let scan = self.inner.scan().await?;
        self.inner.show(TRAINER_ID);
        Ok(scan)
    }

    async fn connect(&self, id: &TrainerId) -> Result<Arc<dyn Trainer>, TrainerError> {
        let trainer = self.inner.connect(id).await?;
        let fake = self
            .inner
            .last_connected()
            .expect("a connection that succeeded is the last one made");
        tokio::spawn(replay(
            Arc::downgrade(&fake),
            Arc::clone(&self.recording),
            self.speed,
        ));
        Ok(trainer)
    }
}

/// Sends `trainer` the readings of `recording` for as long as it stays connected. It wakes when the next reading is due, and at least every [`LONGEST_WAIT`] to see the trainer's commands, and it plays by the time that really passed, so a late wake does not make the recording drift.
async fn replay(trainer: Weak<FakeTrainer>, recording: Arc<Recording>, speed: f64) {
    let mut playback = Playback::new(recording);
    let mut seen = 0;
    let mut idle_for = IDLE_PERIOD;
    let mut last = Instant::now();
    loop {
        let Some(trainer) = trainer.upgrade() else {
            return;
        };
        if *trainer.connection_state().borrow() != ConnectionState::Connected {
            return;
        }
        let now = Instant::now();
        let elapsed = now - last;
        last = now;
        for reading in playback.advance(elapsed.mul_f64(speed)) {
            trainer.inject_reading(reading);
        }
        let commands = trainer.commands();
        for command in &commands[seen..] {
            playback.observe(*command);
        }
        seen = commands.len();
        let wait = if playback.running() {
            idle_for = IDLE_PERIOD;
            playback
                .until_next()
                .div_f64(speed)
                .clamp(SHORTEST_WAIT, LONGEST_WAIT)
        } else {
            idle_for += elapsed;
            if idle_for >= IDLE_PERIOD {
                idle_for = Duration::ZERO;
                trainer.inject_reading(IDLE);
            }
            LONGEST_WAIT
        };
        drop(trainer);
        tokio::time::sleep(wait).await;
    }
}
