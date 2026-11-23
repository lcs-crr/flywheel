//! The rules for an FTP the rider enters: a whole number of watts from `Ftp::MIN` to `Ftp::MAX`, both included.

use std::str::FromStr;

use flywheel_core::{Ftp, FtpError};

#[test]
fn the_bounds_are_50_and_600_watts() {
    assert_eq!(Ftp::MIN, 50);
    assert_eq!(Ftp::MAX, 600);
}

#[test]
fn ftp_accepts_both_bounds() {
    assert_eq!(Ftp::new(50).map(Ftp::watts), Ok(50));
    assert_eq!(Ftp::new(600).map(Ftp::watts), Ok(600));
}

#[test]
fn ftp_rejects_values_just_outside_the_bounds_and_zero_or_negative_values() {
    for watts in [49, 601, 0, -1] {
        assert!(Ftp::new(watts).is_err(), "{watts} W is accepted as an FTP");
    }
}

#[test]
fn ftp_reads_a_whole_number_the_rider_typed() {
    assert_eq!(Ftp::from_str("200").map(Ftp::watts), Ok(200));
    assert_eq!(Ftp::from_str(" 250 ").map(Ftp::watts), Ok(250));
}

#[test]
fn ftp_rejects_text_that_is_not_a_whole_number() {
    for text in ["", "abc", "200.5", "2 00"] {
        assert!(
            matches!(Ftp::from_str(text), Err(FtpError::NotAWholeNumber)),
            "{text:?} is not a whole number but was not rejected as one"
        );
    }
}

#[test]
fn ftp_reports_a_whole_number_outside_the_bounds_as_out_of_range() {
    assert!(matches!(
        Ftp::from_str("601"),
        Err(FtpError::OutOfRange { watts: 601 })
    ));
}
