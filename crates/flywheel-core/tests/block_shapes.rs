//! The small rules of a block: where a stepped ramp with too few steps stays, and what a pattern shows in debug output.

use flywheel_core::{Block, PatternPart, stepped_level};

#[test]
fn a_stepped_ramp_of_fewer_than_two_steps_stays_at_its_start() {
    assert_eq!(stepped_level(40, 80, 1, 0), 40);
    assert_eq!(stepped_level(40, 80, 1, 3), 40);
    assert_eq!(stepped_level(40, 80, 0, 0), 40);
}

#[test]
fn a_pattern_shows_only_the_parts_it_has_in_debug_output() {
    let parts = [
        PatternPart {
            target_percent: 100,
            duration_secs: 60,
        },
        PatternPart {
            target_percent: 50,
            duration_secs: 30,
        },
    ];
    let block = Block::pattern(2, &parts).expect("a valid pattern");

    let text = format!("{block:?}");

    assert!(
        text.contains(
            "PatternParts([PatternPart { target_percent: 100, duration_secs: 60 }, PatternPart { target_percent: 50, duration_secs: 30 }])"
        ),
        "{text}"
    );
}
