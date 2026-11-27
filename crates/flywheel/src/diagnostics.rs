//! The diagnostics of the app: the messages that Flywheel emits through the `log` facade. The app writes them to its stderr, where the system's journal keeps them, and it keeps no file of its own.

use std::io::{self, Write};
use std::sync::{Mutex, PoisonError};

use log::{Level, LevelFilter, Log, Metadata, Record, SetLoggerError};

/// The crates whose records are written: Flywheel's own. A record's target starts with the name of its crate, so only the first segment of a target is compared.
const OWN_CRATES: [&str; 3] = ["flywheel", "flywheel_core", "flywheel_trainer"];

/// Where the logger writes its lines: the process's stderr, or a writer that a test installs.
enum Output {
    Stderr,
    Writer(Mutex<Box<dyn Write + Send>>),
}

/// The logger. It writes each record that [`accepts`] lets through as one line, `flywheel: <message>`, and drops the rest.
struct Logger {
    output: Output,
}

/// The logger that [`install_stderr`] sets. It is a static, so it needs no allocation.
static STDERR: Logger = Logger {
    output: Output::Stderr,
};

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        accepts(metadata.target(), metadata.level())
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        // Each line is written in one call while the output is locked, so lines from different threads do not mix. A failed write is ignored, because a broken stderr must not stop the app.
        match &self.output {
            Output::Stderr => {
                let _ = writeln!(io::stderr().lock(), "flywheel: {}", record.args());
            }
            Output::Writer(writer) => {
                let mut writer = writer.lock().unwrap_or_else(PoisonError::into_inner);
                let _ = writeln!(writer, "flywheel: {}", record.args());
            }
        }
    }

    fn flush(&self) {}
}

/// Whether a record with `target` at `level` is written. It must be at Info or above, and the first segment of its target must be one of Flywheel's own crates. The whole segment is compared, so `flywheelish` and `flywheel_extra` are not Flywheel's, and neither are the records of bluer.
fn accepts(target: &str, level: Level) -> bool {
    level <= Level::Info
        && target
            .split("::")
            .next()
            .is_some_and(|crate_name| OWN_CRATES.contains(&crate_name))
}

/// Installs the stderr writer as the global logger and lets through the records up to Info. A logger that is already set stays in place, so the app can call this without checking.
pub fn install_stderr() {
    if log::set_logger(&STDERR).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

/// Installs a logger that writes its lines to `sink` instead of stderr, with the same filter as [`install_stderr`]. A test uses it to capture the lines. It fails when a logger is already set, because the global logger can be set only once per process.
pub fn install(sink: impl Write + Send + 'static) -> Result<(), SetLoggerError> {
    let logger: &'static Logger = Box::leak(Box::new(Logger {
        output: Output::Writer(Mutex::new(Box::new(sink))),
    }));
    let result = log::set_logger(logger);
    if result.is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
    result
}
