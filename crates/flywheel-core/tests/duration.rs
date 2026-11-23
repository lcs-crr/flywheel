//! The mm:ss times the composer reads and writes, and the total time the library shows.

use flywheel_core::{MmSsError, format_mm_ss, format_total, parse_mm_ss};

#[test]
fn mm_ss_reads_minutes_and_seconds_with_or_without_a_leading_zero() {
    assert_eq!(parse_mm_ss("05:00"), Ok(300));
    assert_eq!(parse_mm_ss("5:00"), Ok(300));
    assert_eq!(parse_mm_ss("0:01"), Ok(1));
    assert_eq!(parse_mm_ss("59:59"), Ok(3599));
    assert_eq!(parse_mm_ss("2:30"), Ok(150));
    assert_eq!(parse_mm_ss(" 2:30 "), Ok(150));
}

#[test]
fn minutes_may_exceed_fifty_nine_up_to_six_hours() {
    assert_eq!(parse_mm_ss("60:00"), Ok(3600));
    assert_eq!(parse_mm_ss("360:00"), Ok(21600));
}

#[test]
fn mm_ss_rejects_a_missing_colon_and_extra_colons() {
    assert_eq!(parse_mm_ss("300"), Err(MmSsError::Format));
    assert_eq!(parse_mm_ss(""), Err(MmSsError::Format));
    assert_eq!(parse_mm_ss("1:2:3"), Err(MmSsError::Format));
}

#[test]
fn mm_ss_rejects_empty_parts() {
    assert_eq!(parse_mm_ss(":30"), Err(MmSsError::Empty));
    assert_eq!(parse_mm_ss("5:"), Err(MmSsError::Empty));
}

#[test]
fn mm_ss_rejects_anything_that_is_not_digits() {
    for text in ["a:00", "5:x0", "+5:00", "-5:00", "5.0:00", "5 :00", "5:0 0"] {
        assert_eq!(
            parse_mm_ss(text),
            Err(MmSsError::NotDigits),
            "{text:?} was not rejected for its characters"
        );
    }
}

#[test]
fn mm_ss_rejects_seconds_above_fifty_nine() {
    assert_eq!(parse_mm_ss("5:60"), Err(MmSsError::SecondsOutOfRange));
    assert_eq!(parse_mm_ss("5:99"), Err(MmSsError::SecondsOutOfRange));
}

#[test]
fn mm_ss_rejects_zero() {
    assert_eq!(parse_mm_ss("0:00"), Err(MmSsError::Zero));
    assert_eq!(parse_mm_ss("00:00"), Err(MmSsError::Zero));
}

#[test]
fn mm_ss_rejects_minutes_too_large_to_count() {
    assert_eq!(
        parse_mm_ss("99999999999999999999:00"),
        Err(MmSsError::TooLong)
    );
}

#[test]
fn mm_ss_is_written_with_two_digits_of_minutes_and_seconds() {
    assert_eq!(format_mm_ss(1), "00:01");
    assert_eq!(format_mm_ss(300), "05:00");
    assert_eq!(format_mm_ss(3599), "59:59");
    assert_eq!(format_mm_ss(21600), "360:00");
}

#[test]
fn a_formatted_mm_ss_reads_back_to_the_same_seconds() {
    for secs in [1, 59, 60, 61, 299, 3599, 3600, 21599, 21600] {
        assert_eq!(parse_mm_ss(&format_mm_ss(secs)), Ok(secs), "{secs} s");
    }
}

#[test]
fn the_total_time_is_m_ss_below_an_hour_and_h_mm_ss_from_an_hour() {
    assert_eq!(format_total(0), "0:00");
    assert_eq!(format_total(45), "0:45");
    assert_eq!(format_total(300), "5:00");
    assert_eq!(format_total(3599), "59:59");
    assert_eq!(format_total(3600), "1:00:00");
    assert_eq!(format_total(3661), "1:01:01");
    assert_eq!(format_total(21600), "6:00:00");
}
