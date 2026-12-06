//! The replay seam: a recording is read from CSV, a playback decides which readings are due as time passes and as the trainer is started, paused and stopped, and the replay backend offers one trainer that sends those readings once the app has connected to it.

use std::sync::Arc;
use std::time::Duration;

use flywheel_trainer::fake::Command;
use flywheel_trainer::replay::{Playback, Recording, RecordingError, ReplayBackend, TRAINER_ID};
use flywheel_trainer::{Reading, TrainerBackend, TrainerId};
use tokio::sync::broadcast::{Receiver, error::RecvError};

const HEADER: &str = "seconds,power_w,cadence_rpm,speed_kmh,heart_rate_bpm";

/// Three readings a second apart, the second and third with some fields empty.
fn three_seconds() -> String {
    format!(
        "# A comment before the header\n\n{HEADER}\n0,150,90,30.0,120\n1,160,,,\n2,170,92,31.5,\n"
    )
}

fn recording(rows: &str) -> Arc<Recording> {
    Arc::new(Recording::parse(&format!("{HEADER}\n{rows}")).expect("the recording is valid"))
}

fn secs(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

fn powers(readings: &[Reading]) -> Vec<i16> {
    readings
        .iter()
        .map(|reading| reading.power_watts.expect("every reading has power"))
        .collect()
}

fn playing(rows: &str) -> Playback {
    let mut playback = Playback::new(recording(rows));
    playback.observe(Command::Start);
    playback
}

#[test]
fn a_recording_keeps_its_rows_and_leaves_empty_cells_absent() {
    let recording = Recording::parse(&three_seconds()).expect("the recording is valid");

    let rows = recording.rows();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].0, Duration::ZERO);
    assert_eq!(
        rows[0].1,
        Reading {
            power_watts: Some(150),
            cadence_rpm: Some(90.0),
            speed_kmh: Some(30.0),
            heart_rate_bpm: Some(120),
        }
    );
    assert_eq!(rows[1].0, Duration::from_secs(1));
    assert_eq!(
        rows[1].1,
        Reading {
            power_watts: Some(160),
            ..Reading::default()
        }
    );
    assert_eq!(rows[2].1.cadence_rpm, Some(92.0));
    assert_eq!(rows[2].1.heart_rate_bpm, None);
}

#[test]
fn a_recording_lasts_until_a_second_after_its_last_reading() {
    let recording = Recording::parse(&three_seconds()).expect("the recording is valid");

    assert_eq!(recording.period(), Duration::from_secs(3));
}

#[test]
fn power_and_heart_rate_are_rounded_to_whole_numbers() {
    let recording = recording("0,150.6,,,119.4\n");

    let reading = recording.rows()[0].1;
    assert_eq!(reading.power_watts, Some(151));
    assert_eq!(reading.heart_rate_bpm, Some(119));
}

#[test]
fn a_recording_without_the_header_is_refused() {
    assert_eq!(
        Recording::parse("0,150,90,30.0,120\n"),
        Err(RecordingError::MissingHeader)
    );
    assert_eq!(Recording::parse(""), Err(RecordingError::MissingHeader));
}

#[test]
fn a_recording_without_readings_is_refused() {
    assert_eq!(
        Recording::parse(&format!("{HEADER}\n")),
        Err(RecordingError::Empty)
    );
}

#[test]
fn a_bad_row_is_refused_with_its_line_number() {
    let bad_rows = [
        ("0,150,90,30.0\n", "expected 5 cells but found 4"),
        ("0,abc,90,30.0,120\n", "power_w is not a number"),
        ("0,150,-1,30.0,120\n", "cadence_rpm is negative"),
        ("0,40000,90,30.0,120\n", "power_w is outside"),
        ("0,150,90,30.0,300\n", "heart_rate_bpm is outside"),
        (",150,90,30.0,120\n", "seconds is empty"),
        ("-1,150,90,30.0,120\n", "seconds is negative"),
    ];
    for (row, reason) in bad_rows {
        // The two comment lines count, so the row is on line 4.
        let text = format!("# one\n# two\n{HEADER}\n{row}");
        let Err(RecordingError::Row {
            line,
            reason: found,
        }) = Recording::parse(&text)
        else {
            panic!("{row:?} is refused");
        };
        assert_eq!(line, 4, "{row:?}");
        assert!(found.contains(reason), "{row:?} gave {found:?}");
    }
}

#[test]
fn a_row_that_goes_back_in_time_is_refused() {
    let text = format!("{HEADER}\n5,150,,,\n4,150,,,\n");

    assert_eq!(
        Recording::parse(&text),
        Err(RecordingError::Row {
            line: 3,
            reason: "the time goes back".to_owned()
        })
    );
}

#[test]
fn a_playback_sends_nothing_until_it_is_started() {
    let mut playback = Playback::new(recording("0,150,,,\n1,160,,,\n"));

    assert!(playback.advance(secs(5.0)).is_empty());
    assert_eq!(playback.position(), Duration::ZERO);
}

#[test]
fn a_reading_falls_due_once_in_the_stretch_that_starts_at_its_time() {
    let mut playback = playing("0,150,,,\n1,160,,,\n2,170,,,\n");

    assert_eq!(powers(&playback.advance(secs(0.5))), [150]);
    assert!(playback.advance(secs(0.4)).is_empty());
    // The stretch ends exactly at the second reading's time, which is not yet inside it.
    assert!(playback.advance(secs(0.1)).is_empty());
    assert_eq!(powers(&playback.advance(secs(0.1))), [160]);
    assert_eq!(powers(&playback.advance(secs(1.0))), [170]);
}

#[test]
fn a_long_stretch_returns_every_reading_in_order() {
    let mut playback = playing("0,150,,,\n1,160,,,\n2,170,,,\n");

    assert_eq!(powers(&playback.advance(secs(2.5))), [150, 160, 170]);
}

#[test]
fn a_gap_in_the_recording_stays_a_gap() {
    let mut playback = playing("0,150,,,\n5,160,,,\n");

    assert_eq!(powers(&playback.advance(secs(4.0))), [150]);
    assert!(playback.advance(secs(0.5)).is_empty());
    assert_eq!(powers(&playback.advance(secs(1.0))), [160]);
}

#[test]
fn the_recording_starts_again_when_it_ends() {
    let mut playback = playing("0,150,,,\n1,160,,,\n");

    // The period is 2 s, so 5 s plays two rows, two rows again, and the first row of a third pass.
    assert_eq!(
        powers(&playback.advance(secs(5.0))),
        [150, 160, 150, 160, 150]
    );
    assert_eq!(playback.position(), Duration::from_secs(1));
    assert_eq!(powers(&playback.advance(secs(1.0))), [160]);
}

#[test]
fn the_recording_starts_again_exactly_at_its_end() {
    let mut playback = playing("0,150,,,\n1,160,,,\n");

    assert_eq!(powers(&playback.advance(secs(2.0))), [150, 160]);
    assert_eq!(playback.position(), Duration::ZERO);
    assert_eq!(powers(&playback.advance(secs(0.5))), [150]);
}

#[test]
fn a_pause_holds_the_recording_and_a_start_after_it_plays_on() {
    let mut playback = playing("0,150,,,\n1,160,,,\n2,170,,,\n");
    assert_eq!(powers(&playback.advance(secs(1.5))), [150, 160]);

    playback.observe(Command::Pause);
    assert!(!playback.running());
    assert!(playback.advance(secs(10.0)).is_empty());
    assert_eq!(playback.position(), secs(1.5));

    // A resume reaches the trainer as a start.
    playback.observe(Command::Start);
    assert!(playback.running());
    assert_eq!(powers(&playback.advance(secs(1.0))), [170]);
}

#[test]
fn a_stop_rewinds_the_recording() {
    let mut playback = playing("0,150,,,\n1,160,,,\n");
    assert_eq!(powers(&playback.advance(secs(1.5))), [150, 160]);

    playback.observe(Command::Stop);
    assert!(!playback.running());
    assert_eq!(playback.position(), Duration::ZERO);

    playback.observe(Command::Start);
    assert_eq!(powers(&playback.advance(secs(0.5))), [150]);
}

#[test]
fn the_next_reading_is_due_after_the_time_that_is_left() {
    let mut playback = playing("0,150,,,\n1,160,,,\n5,170,,,\n");
    assert_eq!(playback.until_next(), Duration::ZERO);

    playback.advance(secs(0.25));
    assert_eq!(playback.until_next(), secs(0.75));

    playback.advance(secs(1.0));
    assert_eq!(playback.until_next(), secs(3.75));
}

#[test]
fn the_next_reading_after_the_last_is_the_first_of_the_next_pass() {
    let mut playback = playing("1,150,,,\n3,160,,,\n");
    // The period is 4 s. Position 3.5 is past the last reading, and the first of the next pass is at 4 + 1.
    playback.advance(secs(3.5));

    assert_eq!(playback.until_next(), secs(1.5));
}

/// Waits for the first reading that `wanted` accepts, and says what arrived if none does in time.
async fn wait_for(readings: &mut Receiver<Reading>, wanted: impl Fn(&Reading) -> bool) -> Reading {
    let wait = async {
        loop {
            match readings.recv().await {
                Ok(reading) if wanted(&reading) => return reading,
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => panic!("the readings ended"),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .expect("a wanted reading arrives in time")
}

#[tokio::test]
async fn the_backend_offers_one_trainer_and_replays_the_recording_while_it_runs() {
    let backend = ReplayBackend::new(
        Recording::parse(&three_seconds()).expect("the recording is valid"),
        // 500 times real time, so that the three seconds loop every 6 ms.
        500.0,
    );

    let found = backend
        .connected_trainers()
        .await
        .expect("the snapshot is available");
    let found = &found[0];
    assert_eq!(found.id.as_str(), TRAINER_ID);
    assert_eq!(found.name, "Replay trainer");

    let trainer = backend
        .connect(&TrainerId::new(TRAINER_ID))
        .await
        .expect("the trainer connects and grants control");
    let mut readings = trainer.readings();

    // Before the start, the trainer sends the reading of a rider who is not pedalling.
    let idle = wait_for(&mut readings, |reading| reading.power_watts == Some(0)).await;
    assert_eq!(idle.cadence_rpm, Some(0.0));

    trainer.start().await.expect("the trainer starts");
    wait_for(&mut readings, |reading| {
        matches!(reading.power_watts, Some(150 | 160 | 170))
    })
    .await;

    trainer.pause().await.expect("the trainer pauses");
    wait_for(&mut readings, |reading| reading.power_watts == Some(0)).await;
}

#[tokio::test]
async fn the_backend_replays_to_a_trainer_that_connects_again() {
    let backend = ReplayBackend::new(
        Recording::parse(&three_seconds()).expect("the recording is valid"),
        500.0,
    );
    let id = TrainerId::new(TRAINER_ID);
    let first = backend.connect(&id).await.expect("the first connection");
    first.disconnect().await.expect("the logical session ends");

    let second = backend.connect(&id).await.expect("the second connection");
    let mut readings = second.readings();
    second.start().await.expect("the trainer starts");

    wait_for(&mut readings, |reading| {
        matches!(reading.power_watts, Some(150 | 160 | 170))
    })
    .await;
}

#[test]
#[should_panic(expected = "the replay speed is a positive number")]
fn a_backend_refuses_a_speed_that_is_not_positive() {
    let _ = ReplayBackend::new(Recording::parse(&three_seconds()).unwrap(), 0.0);
}
