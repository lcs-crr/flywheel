//! The recording that the replay example plays when none is given must stay readable, so that a change to the format cannot leave the example failing at start-up.

use std::time::Duration;

use flywheel_trainer::replay::Recording;

const SAMPLE: &str = include_str!("../examples/replay/sample.csv");

#[test]
fn the_sample_recording_parses_and_lasts_ten_minutes() {
    let recording = Recording::parse(SAMPLE).expect("the sample recording is valid");

    assert_eq!(recording.period(), Duration::from_secs(600));
}

#[test]
fn the_sample_recording_has_a_gap_to_preview_missing_readings() {
    let recording = Recording::parse(SAMPLE).expect("the sample recording is valid");

    let longest_gap = recording
        .rows()
        .windows(2)
        .map(|pair| pair[1].0 - pair[0].0)
        .max()
        .expect("the recording holds several readings");
    assert!(
        longest_gap >= Duration::from_secs(10),
        "the longest gap is {longest_gap:?}"
    );
}

#[test]
fn the_sample_recording_works_hard_enough_to_show_the_whole_chart() {
    let recording = Recording::parse(SAMPLE).expect("the sample recording is valid");

    let powers = recording
        .rows()
        .iter()
        .filter_map(|(_, reading)| reading.power_watts);
    let (lowest, highest) = powers.fold((i16::MAX, i16::MIN), |(lowest, highest), watts| {
        (lowest.min(watts), highest.max(watts))
    });
    // Around a 200 W FTP, from an easy spin to above threshold.
    assert!(lowest < 140, "the lowest power is {lowest} W");
    assert!(highest > 220, "the highest power is {highest} W");
}
