//! The note that tells the rider what an import changed or left out: one sentence for each kind, with its count agreeing with its noun.

use flywheel_core::ImportNote;

#[test]
fn each_kind_of_note_reads_as_one_sentence_with_its_count() {
    let cases = [
        (
            ImportNote::NameMissing,
            "The file has no name, so the file name is used.",
        ),
        (ImportNote::NameCut, "The name was cut to 100 characters."),
        (
            ImportNote::PowerClamped(2),
            "2 power targets were held within 1% to 300% of FTP.",
        ),
        (
            ImportNote::DurationClamped(3),
            "3 durations were held within 1 second to 6 hours.",
        ),
        (
            ImportNote::RepetitionsClamped(1),
            "1 repeat count was held within 1 to 99 repetitions and within six hours.",
        ),
        (
            ImportNote::CadenceDropped(2),
            "2 cadence settings were left out.",
        ),
        (ImportNote::TextDropped(1), "1 text event was left out."),
        (
            ImportNote::ElementsDropped(2),
            "2 unreadable elements were left out.",
        ),
        (
            ImportNote::TooLongDropped(1),
            "1 block was left out, as the workout would pass six hours.",
        ),
        (
            ImportNote::SectionsDropped(1),
            "1 unknown section was left out.",
        ),
        (
            ImportNote::LinesDropped(3),
            "3 unreadable lines were left out.",
        ),
        (
            ImportNote::PointsDropped(1),
            "1 point that goes back in time was left out.",
        ),
        (
            ImportNote::PointsDropped(2),
            "2 points that go back in time were left out.",
        ),
        (
            ImportNote::ShortSegmentsDropped(1),
            "1 segment shorter than half a second was left out.",
        ),
        (
            ImportNote::ShortSegmentsDropped(4),
            "4 segments shorter than half a second were left out.",
        ),
        (
            ImportNote::WattsConverted(200),
            "Converted watts to percent of your FTP of 200 W.",
        ),
        (
            ImportNote::FtpDiffers(250),
            "The file was written for an FTP of 250 W.",
        ),
    ];
    for (note, text) in cases {
        assert_eq!(note.to_string(), text, "{note:?}");
    }
}
