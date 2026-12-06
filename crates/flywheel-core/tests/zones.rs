//! The standard power-zone sets that Preferences offers.

use flywheel_core::{PowerZone, StandardZoneCount};

fn zone(name: &str, lower_percent: u32, upper_percent: u32) -> PowerZone {
    PowerZone::new(name, lower_percent, upper_percent).expect("the expected zone is valid")
}

fn bands(zones: &[PowerZone]) -> Vec<(&str, u32, u32)> {
    zones
        .iter()
        .map(|zone| (zone.name(), zone.lower_percent(), zone.upper_percent()))
        .collect()
}

#[test]
fn the_six_zone_set_matches_the_agreed_names_and_bands() {
    assert_eq!(
        bands(&StandardZoneCount::Six.zones()),
        [
            ("Active recovery", 1, 55),
            ("Endurance", 56, 75),
            ("Tempo", 76, 90),
            ("Lactate threshold", 91, 105),
            ("VO2 max", 106, 120),
            ("Anaerobic capacity", 121, 150),
        ]
    );
}

#[test]
fn the_seven_zone_set_adds_neuromuscular_power_to_the_six_zone_set() {
    let six = StandardZoneCount::Six.zones();
    let mut expected = bands(&six);
    expected.push(("Neuromuscular power", 151, 300));

    assert_eq!(bands(&StandardZoneCount::Seven.zones()), expected);
}

#[test]
fn the_eight_zone_set_inserts_sweet_spot_and_narrows_tempo() {
    assert_eq!(
        bands(&StandardZoneCount::Eight.zones()),
        [
            ("Active recovery", 1, 55),
            ("Endurance", 56, 75),
            ("Tempo", 76, 87),
            ("Sweet spot", 88, 94),
            ("Lactate threshold", 95, 105),
            ("VO2 max", 106, 120),
            ("Anaerobic capacity", 121, 150),
            ("Neuromuscular power", 151, 300),
        ]
    );
}

#[test]
fn each_standard_set_is_valid_ordered_and_contiguous() {
    for count in StandardZoneCount::ALL {
        let zones = count.zones();
        let expected_count = match count {
            StandardZoneCount::Six => 6,
            StandardZoneCount::Seven => 7,
            StandardZoneCount::Eight => 8,
        };
        assert_eq!(zones.len(), expected_count, "{count:?} has the wrong size");
        assert_eq!(
            zones.first().map(PowerZone::lower_percent),
            Some(1),
            "{count:?} does not start at 1%"
        );
        let top = match count {
            StandardZoneCount::Six => 150,
            StandardZoneCount::Seven | StandardZoneCount::Eight => 300,
        };
        assert_eq!(
            zones.last().map(PowerZone::upper_percent),
            Some(top),
            "{count:?} does not end at {top}%"
        );
        for pair in zones.windows(2) {
            assert_eq!(
                pair[0].upper_percent() + 1,
                pair[1].lower_percent(),
                "{count:?} is not contiguous at {}",
                pair[1].name()
            );
        }
        assert_eq!(zone("Active recovery", 1, 55), zones[0]);
    }
}

#[test]
fn the_choice_offers_six_seven_and_eight_zones_by_index() {
    assert_eq!(
        StandardZoneCount::from_index(0),
        Some(StandardZoneCount::Six)
    );
    assert_eq!(
        StandardZoneCount::from_index(1),
        Some(StandardZoneCount::Seven)
    );
    assert_eq!(
        StandardZoneCount::from_index(2),
        Some(StandardZoneCount::Eight)
    );
    assert_eq!(StandardZoneCount::from_index(3), None);

    let labels: Vec<&str> = StandardZoneCount::ALL
        .iter()
        .map(|count| count.label())
        .collect();
    assert_eq!(labels, ["6 zones", "7 zones", "8 zones"]);

    for (index, count) in StandardZoneCount::ALL.into_iter().enumerate() {
        assert_eq!(count.index() as usize, index);
        assert_eq!(StandardZoneCount::from_index(count.index()), Some(count));
    }
}
