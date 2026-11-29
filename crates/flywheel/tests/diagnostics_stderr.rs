//! The diagnostics written to the process's standard error, which is where the app sends them. This file installs the global logger, which can be set once per process, so it holds the only test that does.

use flywheel::diagnostics::install_stderr;
use log::LevelFilter;

#[test]
fn the_stderr_logger_lets_through_flywheels_records_up_to_info_and_a_second_install_keeps_it() {
    install_stderr();
    install_stderr();

    assert_eq!(log::max_level(), LevelFilter::Info);
    let logger = log::logger();
    let own = log::Metadata::builder()
        .target("flywheel::test")
        .level(log::Level::Info)
        .build();
    let debug = log::Metadata::builder()
        .target("flywheel::test")
        .level(log::Level::Debug)
        .build();
    let foreign = log::Metadata::builder()
        .target("bluer::session")
        .level(log::Level::Info)
        .build();
    assert!(logger.enabled(&own));
    assert!(!logger.enabled(&debug));
    assert!(!logger.enabled(&foreign));

    log::info!(target: "flywheel::test", "a record from the stderr logger test");
    logger.flush();
}
